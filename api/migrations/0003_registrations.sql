-- 回線(IPのハッシュ)ごとの、その日の新規登録数。古い日の行は登録のたびに消す
CREATE TABLE registrations (
  source TEXT NOT NULL,
  day TEXT NOT NULL,
  count INTEGER NOT NULL,
  PRIMARY KEY (source, day)
);
