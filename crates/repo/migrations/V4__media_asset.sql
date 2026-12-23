-- V4：大屏素材（背景图、背景音乐、抽奖音效）。随数据库一起备份与恢复。
CREATE TABLE media_asset (
  kind        TEXT PRIMARY KEY CHECK (kind IN ('stage_background','bgm','sfx_spin','sfx_win')),
  mime        TEXT NOT NULL,
  data        BLOB NOT NULL,
  updated_by  TEXT NOT NULL,
  updated_at  INTEGER NOT NULL
);
