//! 统一响应包络（§10.1）：
//! 成功 `{"ok":true,"data":...}`；失败 `{"ok":false,"code":"E4002","msg":"...","detail":{...}}`。

use lottery_core::CoreError;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum ApiResponse<T: Serialize> {
    Ok {
        ok: bool,
        data: T,
    },
    Err {
        ok: bool,
        code: &'static str,
        msg: String,
        detail: serde_json::Value,
    },
}

impl<T: Serialize> ApiResponse<T> {
    pub fn ok(data: T) -> Self {
        ApiResponse::Ok { ok: true, data }
    }

    pub fn is_ok(&self) -> bool {
        matches!(self, ApiResponse::Ok { .. })
    }

    pub fn err(e: &CoreError) -> Self {
        ApiResponse::Err {
            ok: false,
            code: e.code.code(),
            msg: e.msg.clone(),
            detail: serde_json::Value::Null,
        }
    }
}

impl<T: Serialize> From<Result<T, CoreError>> for ApiResponse<T> {
    fn from(r: Result<T, CoreError>) -> Self {
        match r {
            Ok(v) => Self::ok(v),
            Err(e) => Self::err(&e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lottery_core::ErrorCode;

    #[test]
    fn error_envelope_shape() {
        let r: ApiResponse<()> = Err(CoreError::new(ErrorCode::PoolTooSmall)).into();
        let v = serde_json::to_value(r).unwrap();
        assert_eq!(v["ok"], false);
        assert_eq!(v["code"], "E4002");
        assert!(v["msg"].as_str().unwrap().contains("名单池"));
    }
}
