ALTER TABLE cards ADD COLUMN photo TEXT;
ALTER TABLE encounters ADD COLUMN photo TEXT;

CREATE TABLE photos (
  id TEXT PRIMARY KEY,
  owner TEXT NOT NULL,
  ready INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX cards_photo ON cards (photo);
CREATE INDEX encounters_photo ON encounters (photo);
