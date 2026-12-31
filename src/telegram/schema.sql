CREATE TABLE IF NOT EXISTS telegram_input (
    bot_id INTEGER PRIMARY KEY,
    next_offset INTEGER NOT NULL,
    received_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS telegram_subscriptions (
    bot_id INTEGER NOT NULL,
    repository TEXT NOT NULL,
    chat_id INTEGER NOT NULL,
    subscribed_at INTEGER NOT NULL,
    PRIMARY KEY (bot_id, repository, chat_id)
);

CREATE TABLE IF NOT EXISTS telegram_issue_polls (
    bot_id INTEGER NOT NULL,
    repository TEXT NOT NULL,
    checked_through INTEGER NOT NULL,
    PRIMARY KEY (bot_id, repository)
);

CREATE TABLE IF NOT EXISTS telegram_issue_snapshots (
    bot_id INTEGER NOT NULL,
    repository TEXT NOT NULL,
    issue_number INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    snapshot TEXT NOT NULL,
    PRIMARY KEY (bot_id, repository, issue_number)
);

CREATE TABLE IF NOT EXISTS telegram_outbox (
    id INTEGER PRIMARY KEY,
    bot_id INTEGER NOT NULL,
    repository TEXT NOT NULL,
    chat_id INTEGER NOT NULL,
    message TEXT NOT NULL,
    retry_at INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (bot_id, repository, chat_id)
        REFERENCES telegram_subscriptions (bot_id, repository, chat_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS telegram_outbox_due ON telegram_outbox (bot_id, retry_at, id);

-- Short-lived, single-use choices attached to one private outbox message.
CREATE TABLE IF NOT EXISTS telegram_cancel_choices (
    notice INTEGER NOT NULL,
    issue INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    attempt INTEGER NOT NULL,
    state TEXT NOT NULL,
    expires INTEGER NOT NULL,
    PRIMARY KEY (notice, issue)
);
CREATE TABLE IF NOT EXISTS telegram_close_choices (
    notice INTEGER NOT NULL,
    session INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    PRIMARY KEY (notice, session)
);
