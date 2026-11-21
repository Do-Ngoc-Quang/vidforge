-- Reusable media per workspace: intro, outro, background music, stock shots.
CREATE TABLE library (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id),
  kind TEXT NOT NULL CHECK (kind IN ('intro', 'outro', 'music', 'shot')),
  name TEXT NOT NULL,
  path TEXT NOT NULL,
  duration_ms INTEGER,
  created_at TEXT NOT NULL
);
CREATE INDEX library_ws ON library(workspace_id, kind);
