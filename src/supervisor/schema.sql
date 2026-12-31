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
-- A command and its high-water mark commit together. Never replay old comments.
CREATE TABLE IF NOT EXISTS mission_issue_cursor (
    mission INTEGER PRIMARY KEY REFERENCES missions(id) ON DELETE CASCADE,
    last_comment INTEGER NOT NULL,
    comment_count INTEGER NOT NULL,
    updated_at TEXT NOT NULL
);
-- Per-recipient baseline. Issue zero marks a completed first scan, even if empty.
CREATE TABLE IF NOT EXISTS supervisor_issue_feed (
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    issue INTEGER NOT NULL,
    github_state TEXT NOT NULL,
    stage TEXT NOT NULL,
    PRIMARY KEY(bot,owner,issue)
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
-- A successful Telegram getMe binds the issue inbox to this runtime's bot.
CREATE TABLE IF NOT EXISTS supervisor_gateway (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    bot INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS supervisor_chats (
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    thread TEXT NOT NULL UNIQUE COLLATE NOCASE,
    PRIMARY KEY(bot,owner)
);
-- A direct turn may have edited files before a crash. Never replay it automatically.
CREATE TABLE IF NOT EXISTS supervisor_active_turn (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL
);
-- One disposable status per direct turn. Only the poller owns message_id.
CREATE TABLE IF NOT EXISTS supervisor_progress (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    started INTEGER NOT NULL DEFAULT (unixepoch()),
    stage TEXT NOT NULL DEFAULT '启动 Codex',
    operations INTEGER NOT NULL DEFAULT 0,
    message_id INTEGER,
    next_at INTEGER NOT NULL DEFAULT (unixepoch()+2),
    final_notice INTEGER
);
-- Only the current Master turn may invoke its optional release tool.
CREATE TABLE IF NOT EXISTS supervisor_release_context (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    nonce TEXT NOT NULL,
    message_hash TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS supervisor_questions (
    id INTEGER PRIMARY KEY,
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    question TEXT NOT NULL,
    mission INTEGER REFERENCES missions(id)
);
CREATE TABLE IF NOT EXISTS supervisor_images (
    question_id INTEGER PRIMARY KEY REFERENCES supervisor_questions(id) ON DELETE CASCADE,
    path TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS supervisor_publications (
    code TEXT PRIMARY KEY,
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    request TEXT NOT NULL,
    digest TEXT NOT NULL,
    expires INTEGER NOT NULL,
    status TEXT NOT NULL,
    result TEXT
);
