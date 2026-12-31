CREATE TABLE IF NOT EXISTS missions (
    id INTEGER PRIMARY KEY,
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    issue INTEGER UNIQUE,
    goal TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('queued','running','paused','blocked','stopped','done')),
    revision INTEGER NOT NULL DEFAULT 0,
    round INTEGER NOT NULL DEFAULT 0,
    target INTEGER NOT NULL,
    attempt INTEGER NOT NULL DEFAULT 0,
    last TEXT NOT NULL DEFAULT '',
    updated TEXT NOT NULL,
    creation_key TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS mission_sessions (
    mission INTEGER REFERENCES missions(id),
    role TEXT NOT NULL,
    thread TEXT NOT NULL UNIQUE COLLATE NOCASE,
    cwd TEXT NOT NULL,
    PRIMARY KEY(mission,role)
);
CREATE TABLE IF NOT EXISTS mission_turns (
    id INTEGER PRIMARY KEY,
    mission INTEGER NOT NULL REFERENCES missions(id),
    attempt INTEGER NOT NULL,
    round INTEGER NOT NULL,
    role TEXT NOT NULL,
    input_hash TEXT NOT NULL,
    authority TEXT NOT NULL,
    output_hash TEXT,
    state TEXT NOT NULL DEFAULT 'running',
    started TEXT NOT NULL,
    finished TEXT
);
CREATE TABLE IF NOT EXISTS mission_guidance (
    id INTEGER PRIMARY KEY,
    mission INTEGER NOT NULL REFERENCES missions(id),
    text TEXT NOT NULL,
    published INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS mission_rounds (
    mission INTEGER NOT NULL REFERENCES missions(id),
    attempt INTEGER NOT NULL,
    round INTEGER NOT NULL,
    report TEXT NOT NULL,
    success INTEGER NOT NULL,
    complete INTEGER NOT NULL,
    published INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY(mission,attempt)
);
CREATE TABLE IF NOT EXISTS mission_notices (
    id INTEGER PRIMARY KEY,
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    mission INTEGER REFERENCES missions(id),
    message TEXT NOT NULL,
    sent_id INTEGER,
    retry_at INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS mission_unsent ON mission_notices(bot, retry_at, id) WHERE sent_id IS NULL;
CREATE INDEX IF NOT EXISTS mission_replies ON mission_notices(bot,owner,sent_id);
CREATE TABLE IF NOT EXISTS mission_input (
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    message_id INTEGER NOT NULL,
    PRIMARY KEY(bot,owner,message_id)
);
