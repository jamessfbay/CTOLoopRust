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
-- GitHub completion is not a successful local verification receipt.
CREATE TABLE IF NOT EXISTS mission_manual_done (
    mission INTEGER PRIMARY KEY REFERENCES missions(id) ON DELETE CASCADE,
    closed_at TEXT NOT NULL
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
CREATE TABLE IF NOT EXISTS supervisor_routing (
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    preferences TEXT NOT NULL,
    PRIMARY KEY(bot,owner)
);
CREATE TABLE IF NOT EXISTS supervisor_cli_preferences (
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    provider TEXT NOT NULL CHECK(provider IN ('codex','antigravity','grok')),
    PRIMARY KEY(bot,owner)
);
CREATE TABLE IF NOT EXISTS supervisor_chats (
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    provider TEXT NOT NULL DEFAULT 'codex',
    thread TEXT NOT NULL COLLATE NOCASE,
    UNIQUE(provider,thread),
    PRIMARY KEY(bot,owner,provider)
);
-- A direct turn may have edited files before a crash. Never replay it automatically.
CREATE TABLE IF NOT EXISTS supervisor_active_turn (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL
);
-- One disposable status per direct turn or active Issue. Only the poller owns message_id.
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
-- Separate ownership keeps Issue cleanup independent of private chat recovery.
CREATE TABLE IF NOT EXISTS supervisor_issue_progress (
    progress_id INTEGER PRIMARY KEY REFERENCES supervisor_progress(id) ON DELETE CASCADE,
    issue INTEGER NOT NULL,
    title TEXT NOT NULL,
    stage TEXT NOT NULL,
    expires_at INTEGER
);
-- A session handle identifies one running turn, never a resumable thread.
-- Issue zero denotes the private Telegram Main.
CREATE TABLE IF NOT EXISTS supervisor_live_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    bot INTEGER NOT NULL,
    owner INTEGER NOT NULL,
    issue INTEGER NOT NULL,
    turn INTEGER UNIQUE REFERENCES mission_turns(id) ON DELETE CASCADE,
    progress INTEGER REFERENCES supervisor_progress(id) ON DELETE CASCADE,
    started INTEGER NOT NULL DEFAULT (unixepoch()),
    thread TEXT,
    stopping INTEGER NOT NULL DEFAULT 0,
    UNIQUE(bot,owner,issue)
);
CREATE TRIGGER IF NOT EXISTS register_issue_main
AFTER INSERT ON mission_turns WHEN NEW.role='master' AND NEW.state='running'
BEGIN
    INSERT INTO supervisor_live_sessions(bot,owner,issue,turn)
    SELECT bot,owner,issue,NEW.id FROM missions WHERE id=NEW.mission
      AND issue IS NOT NULL AND state='running' AND attempt=NEW.attempt;
END;
CREATE TRIGGER IF NOT EXISTS forget_issue_main
AFTER UPDATE OF state ON mission_turns WHEN NEW.state!='running'
BEGIN
    DELETE FROM supervisor_live_sessions WHERE turn=NEW.id;
END;
CREATE INDEX IF NOT EXISTS progress_by_issue ON supervisor_issue_progress(issue);
-- Only the latest sanitized public update, never a transcript.
CREATE TABLE IF NOT EXISTS supervisor_commentary (
    progress_id INTEGER PRIMARY KEY REFERENCES supervisor_progress(id) ON DELETE CASCADE,
    body TEXT NOT NULL
);
-- Count each observed child thread only once per turn.
CREATE TABLE IF NOT EXISTS supervisor_started_agents (
    progress_id INTEGER NOT NULL REFERENCES supervisor_progress(id) ON DELETE CASCADE,
    thread TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'unknown' CHECK(role IN ('unknown','advisor','project','worker')),
    repository TEXT,
    active INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (progress_id, thread)
);
CREATE TRIGGER IF NOT EXISTS clear_finished_commentary
AFTER UPDATE OF final_notice ON supervisor_progress WHEN NEW.final_notice IS NOT NULL
BEGIN
    DELETE FROM supervisor_commentary WHERE progress_id=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS clear_inactive_issue_commentary
AFTER UPDATE OF stage ON supervisor_issue_progress WHEN NEW.stage!='agent:working'
BEGIN
    DELETE FROM supervisor_commentary WHERE progress_id=NEW.progress_id;
END;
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
CREATE TABLE IF NOT EXISTS supervisor_approvals (
    notice INTEGER PRIMARY KEY REFERENCES mission_notices(id) ON DELETE CASCADE,
    nonce TEXT NOT NULL UNIQUE,
    deadline INTEGER NOT NULL,
    answer INTEGER CHECK(answer IN (0,1))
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
-- Trusted broker output for this turn only. Do not parse model text for buttons.
CREATE TABLE IF NOT EXISTS supervisor_release_previews (
    nonce TEXT PRIMARY KEY,
    code TEXT NOT NULL REFERENCES supervisor_publications(code),
    description TEXT NOT NULL
);
CREATE TRIGGER IF NOT EXISTS forget_turn_preview
AFTER DELETE ON supervisor_release_context
BEGIN
    DELETE FROM supervisor_release_previews WHERE nonce=OLD.nonce;
END;
CREATE TABLE IF NOT EXISTS supervisor_release_prompts (
    notice INTEGER PRIMARY KEY REFERENCES mission_notices(id) ON DELETE CASCADE,
    code TEXT NOT NULL REFERENCES supervisor_publications(code),
    last_part INTEGER NOT NULL
);
