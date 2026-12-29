CREATE TABLE IF NOT EXISTS rsi_binding (
    repository TEXT PRIMARY KEY,
    scope TEXT NOT NULL,
    epoch TEXT NOT NULL,
    active TEXT NOT NULL,
    canary TEXT,
    percent INTEGER NOT NULL DEFAULT 0,
    expires INTEGER NOT NULL DEFAULT 0,
    round INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS rsi_versions (
    repository TEXT NOT NULL,
    version TEXT NOT NULL,
    policy TEXT NOT NULL,
    PRIMARY KEY (repository, version)
);
CREATE TABLE IF NOT EXISTS rsi_routes (
    run_id INTEGER PRIMARY KEY REFERENCES runs(id),
    repository TEXT NOT NULL,
    issue INTEGER NOT NULL,
    version TEXT NOT NULL,
    round INTEGER,
    started INTEGER NOT NULL,
    policy TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS rsi_routes_cohort ON rsi_routes(repository, round, version, issue);
CREATE TABLE IF NOT EXISTS rsi_jobs (
    repository TEXT NOT NULL,
    id TEXT NOT NULL,
    request TEXT NOT NULL,
    receipt TEXT,
    PRIMARY KEY (repository, id)
);
CREATE TABLE IF NOT EXISTS rsi_panels (
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    kind TEXT NOT NULL,
    pairs TEXT NOT NULL,
    PRIMARY KEY (repository, snapshot, kind)
);
CREATE TABLE IF NOT EXISTS rsi_feedback (
    run_id INTEGER PRIMARY KEY REFERENCES rsi_routes(run_id)
);
CREATE TABLE IF NOT EXISTS rsi_worker_fence (
    repository TEXT NOT NULL,
    epoch TEXT NOT NULL,
    generation INTEGER NOT NULL,
    PRIMARY KEY (repository, epoch)
);
CREATE TABLE IF NOT EXISTS rsi_panel_usage (
    repository TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    kind TEXT NOT NULL,
    usage TEXT NOT NULL,
    PRIMARY KEY (repository, snapshot, kind)
);
