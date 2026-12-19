-- V1 基线（设计文档 §8.3 / §8.4）。红线 T5：本文件一经发布永不修改，变更请新增 V2+。
-- 时间约定：全部 INTEGER unix epoch 毫秒（UTC）。

CREATE TABLE participant (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  staff_no    TEXT    NOT NULL,
  name        TEXT    NOT NULL,
  department  TEXT    NOT NULL DEFAULT '',
  ptype       INTEGER NOT NULL DEFAULT 0,
  phone_enc   BLOB,
  phone_mask  TEXT,
  photo       BLOB,
  weight      INTEGER NOT NULL DEFAULT 1 CHECK (weight BETWEEN 1 AND 10),
  tags        TEXT    NOT NULL DEFAULT '[]',
  status      INTEGER NOT NULL DEFAULT 0,
  sort_order  INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  UNIQUE(staff_no)
);
CREATE INDEX idx_participant_name   ON participant(name);
CREATE INDEX idx_participant_dept   ON participant(department);
CREATE INDEX idx_participant_status ON participant(status, sort_order);

CREATE TABLE activity (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  name         TEXT    NOT NULL,
  description  TEXT    NOT NULL DEFAULT '',
  draw_mode    INTEGER NOT NULL DEFAULT 1,
  style_config TEXT    NOT NULL DEFAULT '',
  status       INTEGER NOT NULL DEFAULT 0,
  plan_start   INTEGER,
  plan_end     INTEGER,
  created_by   TEXT    NOT NULL,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
);
CREATE INDEX idx_activity_status ON activity(status);

CREATE TABLE prize (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  name       TEXT    NOT NULL,
  level      INTEGER NOT NULL DEFAULT 0,
  icon       BLOB,
  remark     TEXT    NOT NULL DEFAULT '',
  is_enabled INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE activity_prize (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  activity_id INTEGER NOT NULL REFERENCES activity(id),
  prize_id    INTEGER NOT NULL REFERENCES prize(id),
  total_qty   INTEGER NOT NULL CHECK (total_qty >= 0),
  sort_order  INTEGER NOT NULL DEFAULT 0,
  unlock_hint TEXT    NOT NULL DEFAULT '',
  UNIQUE(activity_id, prize_id)
);

CREATE TABLE draw_round (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  activity_id      INTEGER NOT NULL REFERENCES activity(id),
  ap_id            INTEGER NOT NULL REFERENCES activity_prize(id),
  name             TEXT    NOT NULL,
  kind             INTEGER NOT NULL DEFAULT 0,
  parent_round_id  INTEGER REFERENCES draw_round(id),
  status           INTEGER NOT NULL DEFAULT 0,
  repeat_policy    INTEGER NOT NULL DEFAULT 1,
  batch_size       INTEGER NOT NULL DEFAULT 1 CHECK (batch_size BETWEEN 1 AND 100),
  drawn_count      INTEGER NOT NULL DEFAULT 0,
  pool_snapshot_id INTEGER REFERENCES pool_snapshot(id),
  seed             BLOB,
  seed_hash        TEXT,
  algo_ver         TEXT    NOT NULL DEFAULT 'v1-fisher-yates-chacha20',
  created_by       TEXT    NOT NULL,
  created_at       INTEGER NOT NULL,
  frozen_at        INTEGER,
  started_at       INTEGER,
  finished_at      INTEGER,
  voided_at        INTEGER,
  void_reason      TEXT
);
CREATE INDEX idx_round_activity ON draw_round(activity_id, status);

CREATE TABLE pool_snapshot (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  round_id    INTEGER NOT NULL UNIQUE REFERENCES draw_round(id),
  taken_at    INTEGER NOT NULL,
  member_hash TEXT    NOT NULL,
  total       INTEGER NOT NULL
);

CREATE TABLE pool_member (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  snapshot_id    INTEGER NOT NULL REFERENCES pool_snapshot(id),
  participant_id INTEGER NOT NULL REFERENCES participant(id),
  staff_no       TEXT    NOT NULL,
  name           TEXT    NOT NULL,
  department     TEXT    NOT NULL,
  weight         INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX idx_pool_member_snap ON pool_member(snapshot_id);

CREATE TABLE win_record (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  round_id       INTEGER NOT NULL REFERENCES draw_round(id),
  activity_id    INTEGER NOT NULL REFERENCES activity(id),
  ap_id          INTEGER NOT NULL REFERENCES activity_prize(id),
  participant_id INTEGER NOT NULL REFERENCES participant(id),
  prize_name     TEXT    NOT NULL,
  prize_level    INTEGER NOT NULL,
  staff_no       TEXT    NOT NULL,
  name           TEXT    NOT NULL,
  department     TEXT    NOT NULL,
  ptype          INTEGER NOT NULL,
  seq            INTEGER NOT NULL,
  draw_time      INTEGER NOT NULL,
  drawn_by       TEXT    NOT NULL,
  claim_status   INTEGER NOT NULL DEFAULT 0,
  claim_code     TEXT    NOT NULL,
  claimed_at     INTEGER,
  claim_operator TEXT,
  forfeit_reason TEXT,
  void_reason    TEXT,
  is_fixed       INTEGER NOT NULL DEFAULT 0,
  created_at     INTEGER NOT NULL,
  UNIQUE(round_id, seq),
  UNIQUE(claim_code)
);
CREATE INDEX idx_win_activity ON win_record(activity_id, claim_status);
CREATE INDEX idx_win_participant ON win_record(participant_id);

CREATE TABLE staff_prize_rule (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  activity_id    INTEGER REFERENCES activity(id),
  prize_id       INTEGER NOT NULL REFERENCES prize(id),
  participant_id INTEGER NOT NULL REFERENCES participant(id),
  rule_type      INTEGER NOT NULL,
  reason         TEXT    NOT NULL DEFAULT '',
  created_by     TEXT    NOT NULL,
  created_at     INTEGER NOT NULL,
  UNIQUE(activity_id, prize_id, participant_id, rule_type)
);

CREATE TABLE role (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  code        TEXT    NOT NULL UNIQUE,
  name        TEXT    NOT NULL,
  permissions TEXT    NOT NULL DEFAULT '[]',
  remark      TEXT    NOT NULL DEFAULT '',
  is_system   INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE sys_user (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  username        TEXT    NOT NULL UNIQUE,
  display_name    TEXT    NOT NULL,
  password_hash   TEXT    NOT NULL,
  role_id         INTEGER NOT NULL REFERENCES role(id),
  status          INTEGER NOT NULL DEFAULT 1,
  must_change_pwd INTEGER NOT NULL DEFAULT 0,
  failed_attempts INTEGER NOT NULL DEFAULT 0,
  locked_until    INTEGER,
  last_login_at   INTEGER,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL
);

CREATE TABLE session (
  token_hash  TEXT    PRIMARY KEY,
  user_id     INTEGER NOT NULL REFERENCES sys_user(id),
  window_kind TEXT    NOT NULL DEFAULT 'admin',
  created_at  INTEGER NOT NULL,
  expires_at  INTEGER NOT NULL
);

CREATE TABLE audit_log (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  seq         INTEGER NOT NULL UNIQUE,
  ts          INTEGER NOT NULL,
  user_id     INTEGER,
  username    TEXT    NOT NULL,
  action      TEXT    NOT NULL,
  target_kind TEXT    NOT NULL DEFAULT '',
  target_id   TEXT    NOT NULL DEFAULT '',
  detail      TEXT    NOT NULL DEFAULT '{}',
  prev_hash   TEXT    NOT NULL,
  hash        TEXT    NOT NULL
);
CREATE TRIGGER audit_log_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'E5006: 审计日志只增，禁止修改'); END;
CREATE TRIGGER audit_log_no_delete BEFORE DELETE ON audit_log
BEGIN SELECT RAISE(ABORT, 'E5006: 审计日志只增，禁止删除'); END;

CREATE TABLE draw_event (
  id       INTEGER PRIMARY KEY AUTOINCREMENT,
  round_id INTEGER NOT NULL REFERENCES draw_round(id),
  ts       INTEGER NOT NULL,
  actor    TEXT    NOT NULL,
  kind     TEXT    NOT NULL,
  payload  TEXT    NOT NULL DEFAULT '{}'
);
CREATE INDEX idx_draw_event_round ON draw_event(round_id, ts);

CREATE TABLE setting (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_by TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE dict_item (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  dtype      TEXT    NOT NULL,
  code       TEXT    NOT NULL,
  name       TEXT    NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  is_enabled INTEGER NOT NULL DEFAULT 1,
  UNIQUE(dtype, code)
);

CREATE TABLE sensitive_word (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  word       TEXT    NOT NULL UNIQUE,
  category   INTEGER NOT NULL,
  is_enabled INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE help_article (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  category   TEXT    NOT NULL,
  title      TEXT    NOT NULL,
  content    TEXT    NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  updated_by TEXT    NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE backup_record (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  created_at     INTEGER NOT NULL,
  kind           INTEGER NOT NULL,
  file_path      TEXT    NOT NULL,
  file_size      INTEGER NOT NULL,
  sha256         TEXT    NOT NULL,
  schema_version INTEGER NOT NULL,
  is_encrypted   INTEGER NOT NULL DEFAULT 0,
  rows_summary   TEXT    NOT NULL DEFAULT '{}',
  status         INTEGER NOT NULL DEFAULT 1,
  remark         TEXT    NOT NULL DEFAULT ''
);

CREATE TABLE app_meta ( key TEXT PRIMARY KEY, value TEXT NOT NULL );

-- 派生视图（§8.4）：remaining 不落列，由有效中奖记录实时计算（作废不占名额）
CREATE VIEW v_activity_prize_progress AS
SELECT
  ap.id AS ap_id, ap.activity_id, ap.prize_id,
  ap.total_qty,
  COALESCE(w.valid_count, 0) AS drawn_qty,
  ap.total_qty - COALESCE(w.valid_count, 0) AS remaining_qty
FROM activity_prize ap
LEFT JOIN (
  SELECT ap_id, COUNT(*) AS valid_count
  FROM win_record
  WHERE claim_status IN (0, 1, 2)
  GROUP BY ap_id
) w ON w.ap_id = ap.id;

-- drawn_count 由触发器维护（§8.4 备注）：统计本轮未作废的中奖记录
CREATE TRIGGER trg_win_insert_drawn_count AFTER INSERT ON win_record
BEGIN
  UPDATE draw_round SET drawn_count =
    (SELECT COUNT(*) FROM win_record WHERE round_id = NEW.round_id AND claim_status <> 3)
  WHERE id = NEW.round_id;
END;
CREATE TRIGGER trg_win_status_drawn_count AFTER UPDATE OF claim_status ON win_record
BEGIN
  UPDATE draw_round SET drawn_count =
    (SELECT COUNT(*) FROM win_record WHERE round_id = NEW.round_id AND claim_status <> 3)
  WHERE id = NEW.round_id;
END;
