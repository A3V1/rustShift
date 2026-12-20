-- Additive migration. Old runs remain readable without fabricated metadata.
CREATE TABLE IF NOT EXISTS runs (
  id INTEGER PRIMARY KEY, total INTEGER NOT NULL, passed INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS failures (
  run_id INTEGER NOT NULL REFERENCES runs(id), case_id TEXT NOT NULL,
  fingerprint TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(run_id, case_id)
);
CREATE INDEX IF NOT EXISTS failure_group ON failures(run_id, fingerprint);
CREATE TABLE IF NOT EXISTS run_details (
  run_id INTEGER PRIMARY KEY REFERENCES runs(id),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  version TEXT NOT NULL, report TEXT NOT NULL, case_ids TEXT NOT NULL, target_p95_us INTEGER
);
CREATE INDEX IF NOT EXISTS by_version ON run_details(version,run_id);
