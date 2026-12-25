-- V5：抽奖品玩法（逐人抽签，含空签）。中奖记录仍落 win_record，每个奖项对应一个 draw_round(kind=2) 作为容器。
CREATE TABLE prize_game (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  activity_id   INTEGER NOT NULL REFERENCES activity(id),
  name          TEXT    NOT NULL,
  status        INTEGER NOT NULL DEFAULT 2,
  blank_count   INTEGER NOT NULL CHECK (blank_count >= 0),
  allow_winners INTEGER NOT NULL DEFAULT 0,
  seed          BLOB    NOT NULL,
  seed_hash     TEXT    NOT NULL,
  algo_ver      TEXT    NOT NULL,
  created_by    TEXT    NOT NULL,
  created_at    INTEGER NOT NULL,
  closed_at     INTEGER,
  void_reason   TEXT
);
CREATE TABLE prize_game_item (
  game_id  INTEGER NOT NULL REFERENCES prize_game(id),
  ap_id    INTEGER NOT NULL REFERENCES activity_prize(id),
  round_id INTEGER NOT NULL REFERENCES draw_round(id),
  qty      INTEGER NOT NULL CHECK (qty > 0),
  PRIMARY KEY (game_id, ap_id)
);
CREATE TABLE prize_game_turn (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  game_id        INTEGER NOT NULL REFERENCES prize_game(id),
  seq            INTEGER NOT NULL,
  participant_id INTEGER NOT NULL REFERENCES participant(id),
  ap_id          INTEGER REFERENCES activity_prize(id),
  win_id         INTEGER REFERENCES win_record(id),
  drawn_by       TEXT    NOT NULL,
  created_at     INTEGER NOT NULL,
  UNIQUE (game_id, seq),
  UNIQUE (game_id, participant_id)
);
