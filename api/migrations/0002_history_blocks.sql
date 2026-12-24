-- 受け取った名刺。data は交換した時点の相手の名刺(JSON)
CREATE TABLE encounters (
  id INTEGER PRIMARY KEY,
  owner TEXT NOT NULL,   -- 受け取った人の key_hash
  partner TEXT NOT NULL, -- 渡した人の key_hash
  data TEXT NOT NULL,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX encounters_owner ON encounters (owner, id);
CREATE INDEX encounters_partner ON encounters (partner);

CREATE TABLE blocks (
  id INTEGER PRIMARY KEY,
  owner TEXT NOT NULL,
  blocked TEXT NOT NULL,
  name TEXT NOT NULL, -- ブロックした時点の相手の名前(一覧に出す)
  UNIQUE (owner, blocked)
);
CREATE INDEX blocks_blocked ON blocks (blocked);
