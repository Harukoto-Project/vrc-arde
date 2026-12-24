-- key_hash は持ち主の鍵のSHA-256。id は本人が決める公開ID。
-- 名刺の中身は data(JSON)に入れるので、項目を増やしてもテーブルは変えなくていい。
CREATE TABLE cards (
  key_hash TEXT PRIMARY KEY,
  id TEXT NOT NULL UNIQUE,
  data TEXT NOT NULL,
  updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
