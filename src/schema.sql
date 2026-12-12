CREATE TABLE IF NOT EXISTS execution_results (
    id INTEGER PRIMARY KEY, run_id INTEGER,
    repository TEXT NOT NULL, issue_number INTEGER,
    task_name TEXT NOT NULL, backend TEXT NOT NULL,
    requested_backend TEXT NOT NULL, status TEXT NOT NULL,
    skills TEXT NOT NULL, payload TEXT NOT NULL,
    created_at TEXT NOT NULL,
    FOREIGN KEY(run_id) REFERENCES runs(id)
);

CREATE TABLE IF NOT EXISTS runs (
    id INTEGER PRIMARY KEY, repository TEXT NOT NULL DEFAULT '',
    issue_number INTEGER NOT NULL, branch TEXT,
    status TEXT NOT NULL, detail TEXT, created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS run_decisions (
    id INTEGER PRIMARY KEY, run_id INTEGER NOT NULL,
    phase TEXT NOT NULL, decision TEXT NOT NULL,
    reason TEXT NOT NULL, evidence TEXT NOT NULL,
    result TEXT NOT NULL, created_at TEXT NOT NULL,
    FOREIGN KEY(run_id) REFERENCES runs(id)
);

CREATE TABLE IF NOT EXISTS durable_workflows (
    id TEXT PRIMARY KEY, repository TEXT NOT NULL,
    issue_number INTEGER, kind TEXT NOT NULL, state TEXT NOT NULL,
    status TEXT NOT NULL, payload TEXT NOT NULL,
    iteration INTEGER NOT NULL DEFAULT 0,
    recovery_attempts INTEGER NOT NULL DEFAULT 0,
    lease_owner TEXT, lease_expires_at TEXT, heartbeat_at TEXT,
    progress_key TEXT NOT NULL DEFAULT '', progress_at TEXT NOT NULL,
    next_wake_at TEXT NOT NULL, deadline_at TEXT,
    result TEXT NOT NULL DEFAULT '', last_error TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS workflow_watches (
    id INTEGER PRIMARY KEY, workflow_id TEXT NOT NULL,
    event_type TEXT NOT NULL, resource_id TEXT NOT NULL,
    last_observation TEXT NOT NULL DEFAULT '', next_check_at TEXT NOT NULL,
    deadline_at TEXT, active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
    FOREIGN KEY(workflow_id) REFERENCES durable_workflows(id)
);

CREATE TABLE IF NOT EXISTS workflow_events (
    id INTEGER PRIMARY KEY, event_key TEXT NOT NULL UNIQUE,
    workflow_id TEXT NOT NULL, event_type TEXT NOT NULL,
    resource_id TEXT NOT NULL, payload TEXT NOT NULL,
    created_at TEXT NOT NULL, processed_at TEXT,
    FOREIGN KEY(workflow_id) REFERENCES durable_workflows(id)
);

CREATE TABLE IF NOT EXISTS workflow_attempts (
    id INTEGER PRIMARY KEY, workflow_id TEXT NOT NULL,
    iteration INTEGER NOT NULL, owner TEXT NOT NULL,
    state TEXT NOT NULL, status TEXT NOT NULL,
    started_at TEXT NOT NULL, heartbeat_at TEXT NOT NULL,
    progress_key TEXT NOT NULL DEFAULT '', finished_at TEXT,
    detail TEXT NOT NULL DEFAULT '',
    FOREIGN KEY(workflow_id) REFERENCES durable_workflows(id)
);

CREATE INDEX IF NOT EXISTS durable_workflows_due
    ON durable_workflows(status, next_wake_at);

CREATE INDEX IF NOT EXISTS workflow_watches_due
    ON workflow_watches(active, next_check_at);

CREATE INDEX IF NOT EXISTS workflow_events_pending
    ON workflow_events(workflow_id, processed_at);

CREATE INDEX IF NOT EXISTS workflow_attempts_by_workflow
    ON workflow_attempts(workflow_id, id);

CREATE TABLE IF NOT EXISTS workflow_evidence (
    id INTEGER PRIMARY KEY, run_id INTEGER NOT NULL REFERENCES runs(id),
    item TEXT NOT NULL, phase TEXT NOT NULL, data TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS evidence_run ON workflow_evidence(run_id, id);
CREATE TABLE IF NOT EXISTS workflow_spend (
    run_id INTEGER PRIMARY KEY REFERENCES runs(id), calls INTEGER DEFAULT 0,
    tokens INTEGER DEFAULT 0, started REAL NOT NULL, outstanding INTEGER DEFAULT 0
);
