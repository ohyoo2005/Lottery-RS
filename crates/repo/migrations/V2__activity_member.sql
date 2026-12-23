-- V2：活动名单池（设计文档 R9 / activity_pool_copy 所需，V1 基线缺该表，见 pending-validation PV-15）。
-- 名单库全局一份；活动只“引用”参与成员。冻结（M3）时由此表固化为 pool_snapshot/pool_member。
CREATE TABLE activity_member (
  activity_id    INTEGER NOT NULL REFERENCES activity(id),
  participant_id INTEGER NOT NULL REFERENCES participant(id),
  added_at       INTEGER NOT NULL,
  PRIMARY KEY (activity_id, participant_id)
);
CREATE INDEX idx_activity_member_participant ON activity_member(participant_id);
