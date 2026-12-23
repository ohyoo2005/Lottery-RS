//! 认证命令（设计文档 §10.2-A）：auth_login / auth_logout / auth_me / auth_change_password。
//! 只做编排：取锁 → 调 repo → 组 DTO。出入参全是纯 JSON（红线 T4）。

use crate::envelope::ApiResponse;
use crate::guard::{authorize, lock_db, run, Access};
use lottery_core::crypto::MasterKey;
use lottery_core::permission::effective_permissions;
use lottery_core::CoreError;
use lottery_repo::auth::{self, LoginOk, LoginReq, SessionCtx};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// 应用共享状态：单写连接（设计文档 §6.2.1）。
pub struct AppState {
    pub db: Mutex<Connection>,
    /// 主密钥：只驻留内存（红线 T3）；需要恢复码时为 `None`。
    pub master_key: Mutex<Option<MasterKey>>,
    /// 启动信息（首次运行初始密码/恢复码、密钥状态），直到操作者确认已保存。
    pub boot: Mutex<crate::boot::BootInfo>,
    /// 备份目录（由壳层在启动时设置；测试/未设置时备份类命令返回 E1008）。
    pub backup_dir: Mutex<Option<std::path::PathBuf>>,
    /// 启动自愈（D1）提示，登录后在运维页展示。
    pub recover_note: Mutex<Option<lottery_repo::sys::RecoverNote>>,
    /// 后台降级告警（自动备份失败等）：登录后由前端读取并展示，直到被确认（D10）。
    pub alerts: Mutex<Vec<String>>,
}

impl AppState {
    /// 记录一条降级告警（去重，最多保留 20 条）。
    pub fn push_alert(&self, msg: &str) {
        if let Ok(mut a) = self.alerts.lock() {
            if !a.iter().any(|x| x == msg) {
                a.push(msg.to_string());
                if a.len() > 20 {
                    a.remove(0);
                }
            }
        }
    }

    pub fn new(conn: Connection) -> Self {
        Self {
            db: Mutex::new(conn),
            master_key: Mutex::new(None),
            boot: Mutex::new(crate::boot::BootInfo::default()),
            backup_dir: Mutex::new(None),
            recover_note: Mutex::new(None),
            alerts: Mutex::new(Vec::new()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub role_code: String,
    pub must_change_pwd: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MeDto {
    pub user: UserDto,
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoginDto {
    /// 会话令牌：前端只放内存，禁止写入任何浏览器存储（红线 T2）。
    pub token: String,
    #[serde(flatten)]
    pub me: MeDto,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginArgs {
    pub username: String,
    pub password: String,
    #[serde(default = "default_window")]
    pub window_kind: String,
}

fn default_window() -> String {
    "admin".to_string()
}

fn me_of(ctx: &SessionCtx) -> MeDto {
    MeDto {
        user: UserDto {
            id: ctx.user.id,
            username: ctx.user.username.clone(),
            display_name: ctx.user.display_name.clone(),
            role_code: ctx.user.role_code.clone(),
            must_change_pwd: ctx.user.must_change_pwd,
        },
        // 返回展开继承后的有效权限，前端不重复实现继承规则
        permissions: effective_permissions(&ctx.permissions)
            .into_iter()
            .map(String::from)
            .collect(),
    }
}

fn login_dto(ok: LoginOk) -> LoginDto {
    LoginDto {
        me: me_of(&ok.ctx),
        token: ok.token,
    }
}

pub fn auth_login(state: &AppState, args: LoginArgs, now: i64) -> ApiResponse<LoginDto> {
    run(|| {
        let mut conn = lock_db(&state.db)?;
        auth::login(
            &mut conn,
            &LoginReq {
                username: &args.username,
                password: &args.password,
                window_kind: &args.window_kind,
            },
            now,
        )
        .map(login_dto)
    })
}

pub fn auth_logout(state: &AppState, token: &str, now: i64) -> ApiResponse<()> {
    run(|| {
        let mut conn = lock_db(&state.db)?;
        auth::logout(&mut conn, token, now)
    })
}

pub fn auth_me(state: &AppState, token: &str, now: i64) -> ApiResponse<MeDto> {
    run(|| {
        let conn = lock_db(&state.db)?;
        let ctx = authorize(&conn, token, Access::Session, now)?;
        Ok::<_, CoreError>(me_of(&ctx))
    })
}

pub fn auth_change_password(
    state: &AppState,
    token: &str,
    old: &str,
    new: &str,
    now: i64,
) -> ApiResponse<LoginDto> {
    run(|| {
        let mut conn = lock_db(&state.db)?;
        authorize(&conn, token, Access::Session, now)?;
        auth::change_password(&mut conn, token, old, new, now).map(login_dto)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lottery_repo::auth::bootstrap_admin;
    use lottery_repo::open_in_memory_migrated;
    use serde_json::Value;

    const T0: i64 = 9_000_000;

    fn state() -> (AppState, String) {
        let mut c = open_in_memory_migrated().unwrap();
        let pwd = bootstrap_admin(&mut c, T0).unwrap().unwrap();
        (AppState::new(c), pwd)
    }

    fn json<T: Serialize>(r: ApiResponse<T>) -> Value {
        serde_json::to_value(r).unwrap()
    }

    fn args(u: &str, p: &str) -> LoginArgs {
        LoginArgs {
            username: u.into(),
            password: p.into(),
            window_kind: "admin".into(),
        }
    }

    #[test]
    fn full_flow_login_me_change_password_logout() {
        let (st, pwd) = state();
        let v = json(auth_login(&st, args("admin", &pwd), T0));
        assert_eq!(v["ok"], true);
        assert_eq!(v["data"]["user"]["mustChangePwd"], true);
        assert_eq!(v["data"]["permissions"].as_array().unwrap().len(), 53);
        let tok = v["data"]["token"].as_str().unwrap().to_string();

        let me = json(auth_me(&st, &tok, T0 + 1));
        assert_eq!(me["data"]["user"]["username"], "admin");

        let v2 = json(auth_change_password(
            &st,
            &tok,
            &pwd,
            "NewPassw0rd9",
            T0 + 2,
        ));
        assert_eq!(v2["ok"], true);
        assert_eq!(v2["data"]["user"]["mustChangePwd"], false);
        let tok2 = v2["data"]["token"].as_str().unwrap().to_string();
        assert_eq!(
            json(auth_me(&st, &tok, T0 + 3))["code"],
            "E1002",
            "旧令牌已失效"
        );

        assert_eq!(json(auth_logout(&st, &tok2, T0 + 4))["ok"], true);
        assert_eq!(json(auth_me(&st, &tok2, T0 + 5))["code"], "E1002");
    }

    #[test]
    fn errors_carry_code_and_actionable_chinese_message() {
        let (st, _) = state();
        let v = json(auth_login(&st, args("admin", "Wrong-pass1"), T0));
        assert_eq!(v["ok"], false);
        assert_eq!(v["code"], "E2001");
        assert!(v["msg"].as_str().unwrap().contains("请"));
    }

    #[test]
    fn response_never_contains_password_or_hash() {
        let (st, pwd) = state();
        let raw = serde_json::to_string(&auth_login(&st, args("admin", &pwd), T0)).unwrap();
        assert!(!raw.contains(&pwd) && !raw.contains("argon2") && !raw.contains("passwordHash"));
    }
}
