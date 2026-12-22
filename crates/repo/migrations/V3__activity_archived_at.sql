-- V3：活动归档时间（PV-47）。保留期清除以归档时间起算，而非 updated_at 近似。
ALTER TABLE activity ADD COLUMN archived_at INTEGER;
UPDATE activity SET archived_at = updated_at WHERE status = 4;

-- 密码修改时间（PV-17：密码有效期）。
ALTER TABLE sys_user ADD COLUMN pwd_changed_at INTEGER;
UPDATE sys_user SET pwd_changed_at = created_at;
