//! 抽奖引擎（设计文档 §9.4 / §11.5，红线 T1 / F1 / F2）。纯函数，无 IO。
//!
//! 随机性只有两个来源：
//! - **种子**：`crypto::random_bytes::<32>()`（OS 熵，`getrandom`）；
//! - **洗牌**：由“种子 + 轮次 + 第几次抽取”确定性派生的 ChaCha20 流，因此可复算（`fairness_verify`）。
//!
//! 算法 `v1-fisher-yates-chacha20`：
//! 1. 内定人员（若在候选里）先占名额，顺序按人员 id；
//! 2. 其余候选按权重展开（权重 w → w 份），Fisher–Yates 洗牌；
//! 3. 依序取不重复的人，直到凑满本批名额。
//!
//! 洗牌的均匀整数一律用拒绝采样，避免取模偏差。

use crate::constants::{CLAIM_CODE_ALPHABET, CLAIM_CODE_LEN};
use crate::crypto::{random_below, random_bytes};
use crate::{CoreError, ErrorCode};
use rand_chacha::rand_core::{Rng, SeedableRng};
use rand_chacha::ChaCha20Rng;
use sha2::{Digest, Sha256};

pub const ROUND_DRAFT: i64 = 0;
pub const ROUND_FROZEN: i64 = 1;
pub const ROUND_DRAWING: i64 = 2;
pub const ROUND_PENDING: i64 = 3;
pub const ROUND_FINISHED: i64 = 4;
pub const ROUND_VOIDED: i64 = 5;

/// 重复策略：0 轮内唯一 / 1 活动内唯一（默认）/ 2 允许重复。
pub const POLICY_ROUND: i64 = 0;
pub const POLICY_ACTIVITY: i64 = 1;
pub const POLICY_ANY: i64 = 2;

pub const KIND_NORMAL: i64 = 0;
pub const KIND_REDRAW: i64 = 1;
/// 抽奖品场次的容器轮次。
pub const KIND_GAME: i64 = 2;

pub fn round_status_label(s: i64) -> &'static str {
    match s {
        ROUND_DRAFT => "草稿",
        ROUND_FROZEN => "已冻结",
        ROUND_DRAWING => "开奖中",
        ROUND_PENDING => "待确认",
        ROUND_FINISHED => "已完成",
        ROUND_VOIDED => "已作废",
        _ => "未知",
    }
}

/// 轮次动作（对应 §10.2-E 命令）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundAction {
    Freeze,
    Unfreeze,
    Start,
    Draw,
    Finish,
    Confirm,
    Void,
}

/// 轮次状态机（§9.2，2026-12-20 修订：作废仅限待确认态）。非法迁移返回 E4004。
pub fn next_round_status(cur: i64, action: RoundAction) -> Result<i64, CoreError> {
    use RoundAction::*;
    let next = match (cur, action) {
        (ROUND_DRAFT, Freeze) => ROUND_FROZEN,
        (ROUND_FROZEN, Unfreeze) => ROUND_DRAFT,
        (ROUND_FROZEN, Start) => ROUND_DRAWING,
        (ROUND_DRAWING, Draw) => ROUND_DRAWING,
        (ROUND_DRAWING, Finish) => ROUND_PENDING,
        (ROUND_PENDING, Confirm) => ROUND_FINISHED,
        (ROUND_PENDING, Void) => ROUND_VOIDED,
        _ => {
            return Err(CoreError::with_msg(
                ErrorCode::IllegalTransition,
                format!(
                    "当前轮次状态为“{}”，不能执行此操作。请刷新轮次状态后重试。",
                    round_status_label(cur)
                ),
            ))
        }
    };
    Ok(next)
}

pub fn validate_repeat_policy(p: i64) -> Result<(), CoreError> {
    if (POLICY_ROUND..=POLICY_ANY).contains(&p) {
        Ok(())
    } else {
        Err(CoreError::with_msg(
            ErrorCode::InvalidParam,
            "重复中奖策略只能是：轮内唯一、活动内唯一、允许重复。",
        ))
    }
}

// ---------------------------------------------------------------- commit-reveal

pub type Seed = [u8; 32];

/// 生成一轮的种子（OS 熵）。
pub fn new_seed() -> Result<Seed, CoreError> {
    random_bytes::<32>()
}

/// `seed_hash = SHA256("commit-v1" || seed || round_id)`（round_id 为 8 字节大端），十六进制。
pub fn seed_hash(seed: &Seed, round_id: i64) -> String {
    let mut h = Sha256::new();
    h.update(b"commit-v1");
    h.update(seed);
    h.update(round_id.to_be_bytes());
    hex::encode(h.finalize())
}

/// 池成员（冻结时固化）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub participant_id: i64,
    pub staff_no: String,
    pub weight: i64,
}

/// `member_hash = SHA256("pool-v2\n" ‖ 逐行 "id|weight\n"，按 participant_id 升序)`，十六进制。
///
/// v2 起不再把工号等个人信息纳入哈希（PV-48）：匿名化清除姓名/工号后仍可复算名单指纹。
pub fn member_hash(members: &[Member]) -> String {
    let mut sorted: Vec<&Member> = members.iter().collect();
    sorted.sort_by_key(|m| m.participant_id);
    let mut h = Sha256::new();
    h.update(b"pool-v2\n");
    for m in sorted {
        h.update(format!("{}|{}\n", m.participant_id, m.weight).as_bytes());
    }
    hex::encode(h.finalize())
}

/// 候选列表指纹（写入 draw_event，复算时比对）：`SHA256("id:weight,")`，按传入顺序（调用方已升序）。
pub fn eligible_hash(eligible: &[(i64, i64)]) -> String {
    let mut h = Sha256::new();
    h.update(b"eligible-v1\n");
    for (id, w) in eligible {
        h.update(format!("{id}:{w},").as_bytes());
    }
    hex::encode(h.finalize())
}

// ---------------------------------------------------------------- 洗牌

/// 第 `draw_index` 次抽取的确定性 RNG。
fn draw_rng(seed: &Seed, round_id: i64, draw_index: i64) -> ChaCha20Rng {
    let mut h = Sha256::new();
    h.update(b"draw-v1");
    h.update(seed);
    h.update(round_id.to_be_bytes());
    h.update(draw_index.to_be_bytes());
    let key: [u8; 32] = h.finalize().into();
    ChaCha20Rng::from_seed(key)
}

/// `[0, n)` 均匀整数（拒绝采样）。
fn below(rng: &mut ChaCha20Rng, n: u32) -> u32 {
    let limit = u32::MAX - (u32::MAX % n);
    loop {
        let v = rng.next_u32();
        if v < limit {
            return v % n;
        }
    }
}

/// 抽取结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    pub participant_id: i64,
    pub is_fixed: bool,
}

/// 从候选中确定性抽取 `batch` 人。
///
/// - `eligible`：`(participant_id, weight)`，须按 id 升序、无重复；
/// - `fixed`：内定且在候选中的人员 id（升序）；先占名额，最多 `batch` 人；
/// - 候选不足 `batch` 时返回实际可抽数量（调用方决定是否报 E4007）。
pub fn pick(
    seed: &Seed,
    round_id: i64,
    draw_index: i64,
    eligible: &[(i64, i64)],
    fixed: &[i64],
    batch: usize,
) -> Vec<Picked> {
    let mut out: Vec<Picked> = Vec::with_capacity(batch);
    for id in fixed {
        if out.len() >= batch {
            break;
        }
        if eligible.iter().any(|(e, _)| e == id) {
            out.push(Picked {
                participant_id: *id,
                is_fixed: true,
            });
        }
    }
    let mut rng = draw_rng(seed, round_id, draw_index);
    let mut bag: Vec<i64> = Vec::new();
    for (id, w) in eligible {
        if out.iter().any(|p| p.participant_id == *id) {
            continue;
        }
        for _ in 0..(*w).clamp(1, 10) {
            bag.push(*id);
        }
    }
    // Fisher–Yates（自后向前）
    let mut i = bag.len();
    while i > 1 {
        let j = below(&mut rng, i as u32) as usize;
        bag.swap(i - 1, j);
        i -= 1;
    }
    for id in bag {
        if out.len() >= batch {
            break;
        }
        if !out.iter().any(|p| p.participant_id == id) {
            out.push(Picked {
                participant_id: id,
                is_fixed: false,
            });
        }
    }
    out
}

// ---------------------------------------------------------------- 抽奖品（逐人抽签）

/// 抽奖品算法版本。
pub const GAME_ALGO_VER: &str = "g1-tickets-chacha20";

/// 全部签（奖项 `ap_id`，空签为 0）按种子做 Fisher–Yates 洗牌；第 k 个上场的人拿第 k 张。
/// 不放回抽取：奖品不会超发，中奖概率等于剩余奖签占比。
pub fn shuffle_tickets(seed: &Seed, game_id: i64, items: &[(i64, i64)], blanks: i64) -> Vec<i64> {
    let mut bag: Vec<i64> = Vec::new();
    for (ap, qty) in items {
        bag.resize(bag.len() + usize::try_from(*qty).unwrap_or(0), *ap);
    }
    bag.resize(bag.len() + usize::try_from(blanks).unwrap_or(0), 0);
    let mut rng = draw_rng(seed, game_id, 0);
    let mut i = bag.len();
    while i > 1 {
        let j = below(&mut rng, i as u32) as usize;
        bag.swap(i - 1, j);
        i -= 1;
    }
    bag
}

/// 公示哈希：同时锁定种子与签的构成，开场后改数量或空签都会对不上。
pub fn game_hash(seed: &Seed, game_id: i64, items: &[(i64, i64)], blanks: i64) -> String {
    let mut h = Sha256::new();
    h.update(b"game-v1");
    h.update(seed);
    h.update(game_id.to_be_bytes());
    for (ap, qty) in items {
        h.update(format!("{ap}:{qty}\n"));
    }
    h.update(format!("blank:{blanks}"));
    hex::encode(h.finalize())
}

// ---------------------------------------------------------------- 领奖码

/// 生成领奖码（OS 熵 + 拒绝采样；字符集已剔除易混淆字符）。唯一性由库约束 + 重试保证。
pub fn new_claim_code() -> Result<String, CoreError> {
    let alphabet = CLAIM_CODE_ALPHABET.as_bytes();
    let mut s = String::with_capacity(CLAIM_CODE_LEN);
    for _ in 0..CLAIM_CODE_LEN {
        let i = random_below(alphabet.len() as u32)? as usize;
        s.push(alphabet[i] as char);
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(n: i64) -> Vec<(i64, i64)> {
        (1..=n).map(|i| (i, 1)).collect()
    }

    #[test]
    fn state_machine_follows_diagram() {
        use RoundAction::*;
        assert_eq!(
            next_round_status(ROUND_DRAFT, Freeze).unwrap(),
            ROUND_FROZEN
        );
        assert_eq!(
            next_round_status(ROUND_FROZEN, Unfreeze).unwrap(),
            ROUND_DRAFT
        );
        assert_eq!(
            next_round_status(ROUND_FROZEN, Start).unwrap(),
            ROUND_DRAWING
        );
        assert_eq!(
            next_round_status(ROUND_DRAWING, Draw).unwrap(),
            ROUND_DRAWING
        );
        assert_eq!(
            next_round_status(ROUND_DRAWING, Finish).unwrap(),
            ROUND_PENDING
        );
        assert_eq!(
            next_round_status(ROUND_PENDING, Confirm).unwrap(),
            ROUND_FINISHED
        );
        assert_eq!(
            next_round_status(ROUND_PENDING, Void).unwrap(),
            ROUND_VOIDED
        );
    }

    #[test]
    fn illegal_transitions_are_e4004() {
        use RoundAction::*;
        for (s, a) in [
            (ROUND_DRAWING, Void),
            (ROUND_FINISHED, Void),
            (ROUND_FINISHED, Confirm),
            (ROUND_DRAFT, Draw),
            (ROUND_DRAFT, Start),
            (ROUND_VOIDED, Confirm),
            (ROUND_PENDING, Draw),
            (ROUND_DRAWING, Unfreeze),
        ] {
            let e = next_round_status(s, a).unwrap_err();
            assert_eq!(e.code, ErrorCode::IllegalTransition, "{s} {a:?}");
        }
    }

    #[test]
    fn seed_hash_is_deterministic_and_bound_to_round() {
        let seed = [7u8; 32];
        assert_eq!(seed_hash(&seed, 1), seed_hash(&seed, 1));
        assert_ne!(seed_hash(&seed, 1), seed_hash(&seed, 2));
        assert_ne!(seed_hash(&seed, 1), seed_hash(&[8u8; 32], 1));
        assert_eq!(seed_hash(&seed, 1).len(), 64);
    }

    #[test]
    fn member_hash_ignores_input_order_but_not_content() {
        let a = Member {
            participant_id: 1,
            staff_no: "A".into(),
            weight: 1,
        };
        let b = Member {
            participant_id: 2,
            staff_no: "B".into(),
            weight: 2,
        };
        assert_eq!(
            member_hash(&[a.clone(), b.clone()]),
            member_hash(&[b.clone(), a.clone()])
        );
        // v2：工号不参与哈希（匿名化后仍可复算）
        let mut a2 = a.clone();
        a2.staff_no = "ANON-1".into();
        assert_eq!(
            member_hash(&[a.clone(), b.clone()]),
            member_hash(&[a2, b.clone()])
        );
        let mut b2 = b.clone();
        b2.weight = 3;
        assert_ne!(member_hash(&[a.clone(), b]), member_hash(&[a, b2]));
    }

    #[test]
    fn pick_is_reproducible_and_distinct() {
        let seed = [1u8; 32];
        let p = pool(50);
        let a = pick(&seed, 9, 0, &p, &[], 10);
        let b = pick(&seed, 9, 0, &p, &[], 10);
        assert_eq!(a, b);
        assert_eq!(a.len(), 10);
        let mut ids: Vec<_> = a.iter().map(|x| x.participant_id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 10);
        // 换抽取序号 / 种子 / 轮次结果应不同
        assert_ne!(a, pick(&seed, 9, 1, &p, &[], 10));
        assert_ne!(a, pick(&[2u8; 32], 9, 0, &p, &[], 10));
        assert_ne!(a, pick(&seed, 10, 0, &p, &[], 10));
    }

    #[test]
    fn pick_returns_fewer_when_pool_small() {
        let r = pick(&[3u8; 32], 1, 0, &pool(3), &[], 10);
        assert_eq!(r.len(), 3);
    }

    #[test]
    fn fixed_occupy_first_and_are_flagged() {
        let r = pick(&[3u8; 32], 1, 0, &pool(20), &[5, 7], 4);
        assert_eq!(
            r[0],
            Picked {
                participant_id: 5,
                is_fixed: true
            }
        );
        assert_eq!(
            r[1],
            Picked {
                participant_id: 7,
                is_fixed: true
            }
        );
        assert!(r[2..].iter().all(|p| !p.is_fixed));
        assert_eq!(r.len(), 4);
        // 内定多于名额：截断
        let r = pick(&[3u8; 32], 1, 0, &pool(20), &[1, 2, 3], 2);
        assert_eq!(r.len(), 2);
        assert!(r.iter().all(|p| p.is_fixed));
        // 内定不在候选里：忽略
        let r = pick(&[3u8; 32], 1, 0, &pool(5), &[99], 2);
        assert!(r.iter().all(|p| !p.is_fixed));
    }

    #[test]
    fn weights_bias_selection() {
        // 人员 1 权重 10，其余权重 1：单抽时应显著更常中
        let mut p = pool(10);
        p[0].1 = 10;
        let mut hits = 0;
        for i in 0..2000 {
            let r = pick(&[9u8; 32], i, 0, &p, &[], 1);
            if r[0].participant_id == 1 {
                hits += 1;
            }
        }
        // 期望 10/19≈52.6%
        assert!((900..1200).contains(&hits), "hits={hits}");
    }

    /// §19.2 公平性：单抽 100 人池，20000 次，卡方检验（df=99，α=0.001 临界值≈148.2）。
    #[test]
    fn uniformity_chi_square() {
        let n = 100usize;
        let trials = 20000i64;
        let p = pool(n as i64);
        let mut cnt = vec![0f64; n];
        for t in 0..trials {
            let seed = {
                let mut s = [0u8; 32];
                s[..8].copy_from_slice(&t.to_le_bytes());
                s
            };
            let r = pick(&seed, 1, 0, &p, &[], 1);
            cnt[(r[0].participant_id - 1) as usize] += 1.0;
        }
        let e = trials as f64 / n as f64;
        let chi: f64 = cnt.iter().map(|c| (c - e) * (c - e) / e).sum();
        assert!(chi < 148.2, "chi2={chi}");
    }

    /// §19.2 全量版：10000 人池累计 100 万人次，每人中奖频次卡方检验（α=0.01）。
    /// 耗时长，CI 用 `--release -- --ignored` 执行。
    #[test]
    #[ignore = "大样本，仅 release 下运行"]
    fn uniformity_chi_square_full_scale() {
        let n = 10_000usize;
        let p = pool(n as i64);
        let mut cnt = vec![0f64; n];
        for t in 0..10_000u64 {
            let mut s = [0u8; 32];
            s[..8].copy_from_slice(&(t + 7_000_000).to_le_bytes());
            for x in pick(&s, 3, 0, &p, &[], 100) {
                cnt[(x.participant_id - 1) as usize] += 1.0;
            }
        }
        let e = 1_000_000f64 / n as f64;
        let chi: f64 = cnt.iter().map(|c| (c - e) * (c - e) / e).sum();
        // df=9999，α=0.01 临界值≈10330
        assert!(chi < 10_330.0, "chi2={chi}");
    }

    /// 位置无偏：批量抽 5 人，每个人入选概率应约等于 5/50。
    #[test]
    fn batch_inclusion_is_uniform() {
        let p = pool(50);
        let trials = 10000i64;
        let mut cnt = vec![0f64; 50];
        for t in 0..trials {
            let mut s = [0u8; 32];
            s[..8].copy_from_slice(&(t + 1_000_000).to_le_bytes());
            for x in pick(&s, 2, 0, &p, &[], 5) {
                cnt[(x.participant_id - 1) as usize] += 1.0;
            }
        }
        let e = trials as f64 * 5.0 / 50.0;
        let chi: f64 = cnt.iter().map(|c| (c - e) * (c - e) / e).sum();
        // df=49，α=0.001 临界值≈85.4
        assert!(chi < 85.4, "chi2={chi}");
    }

    #[test]
    fn claim_code_shape() {
        for _ in 0..200 {
            let c = new_claim_code().unwrap();
            assert_eq!(c.len(), CLAIM_CODE_LEN);
            assert!(c.chars().all(|ch| CLAIM_CODE_ALPHABET.contains(ch)));
        }
        assert_ne!(new_claim_code().unwrap(), new_claim_code().unwrap());
    }

    #[test]
    fn eligible_hash_changes_with_content() {
        assert_ne!(
            eligible_hash(&[(1, 1), (2, 1)]),
            eligible_hash(&[(1, 1), (2, 2)])
        );
    }
}
