CREATE TABLE IF NOT EXISTS findings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    severity INTEGER NOT NULL,
    likelihood INTEGER NOT NULL,
    days_open INTEGER NOT NULL,
    repeat_count INTEGER NOT NULL,
    risk_score REAL NULL,
    scored_at TEXT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS findings_risk_score_index ON findings (risk_score);
