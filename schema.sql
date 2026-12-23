PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS matches (
    match_id INTEGER PRIMARY KEY,
    source_row INTEGER UNIQUE,
    match_date TEXT,
    kickoff TEXT,
    league TEXT,
    home_team TEXT,
    away_team TEXT,
    ht_score_raw TEXT,
    second_half_score_raw TEXT,
    ft_score_raw TEXT,
    ht_home_goals INTEGER,
    ht_away_goals INTEGER,
    second_half_home_goals INTEGER,
    second_half_away_goals INTEGER,
    ft_home_goals INTEGER,
    ft_away_goals INTEGER,
    first_half_result TEXT,
    second_half_result TEXT,
    full_time_result TEXT,
    total_goals INTEGER,
    total_goals_group TEXT CHECK (total_goals_group IN ('TG01', 'TG23', 'TG45', 'TG6+') OR total_goals_group IS NULL),
    both_teams_scored INTEGER CHECK (both_teams_scored IN (0, 1) OR both_teams_scored IS NULL),
    season TEXT
);

CREATE TABLE IF NOT EXISTS odds (
    match_id INTEGER NOT NULL,
    market TEXT NOT NULL,
    outcome TEXT NOT NULL,
    odd REAL CHECK (odd IS NULL OR odd > 1.0),
    PRIMARY KEY (match_id, market, outcome),
    FOREIGN KEY (match_id) REFERENCES matches(match_id) ON DELETE CASCADE
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS source_fields (
    match_id INTEGER NOT NULL,
    field_name TEXT NOT NULL,
    raw_value TEXT NOT NULL,
    PRIMARY KEY (match_id, field_name),
    FOREIGN KEY (match_id) REFERENCES matches(match_id) ON DELETE CASCADE
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS import_quarantine (
    quarantine_id INTEGER PRIMARY KEY,
    source_row INTEGER NOT NULL,
    field_name TEXT,
    raw_value TEXT,
    reason TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS import_runs (
    import_id INTEGER PRIMARY KEY,
    source_file TEXT NOT NULL,
    match_count INTEGER NOT NULL,
    odds_count INTEGER NOT NULL,
    source_field_count INTEGER NOT NULL,
    imported_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_matches_date ON matches(match_date);
CREATE INDEX IF NOT EXISTS idx_matches_league_date ON matches(league, match_date);
CREATE INDEX IF NOT EXISTS idx_matches_home_date ON matches(home_team, match_date);
CREATE INDEX IF NOT EXISTS idx_matches_away_date ON matches(away_team, match_date);
CREATE INDEX IF NOT EXISTS idx_odds_market_outcome_odd
    ON odds(market, outcome, odd, match_id) WHERE odd IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_source_fields_name_value
    ON source_fields(field_name, raw_value);
