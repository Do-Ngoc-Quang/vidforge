CREATE TABLE workspaces (id TEXT PRIMARY KEY, slug TEXT UNIQUE NOT NULL, name TEXT NOT NULL);
CREATE TABLE projects (
  id TEXT PRIMARY KEY, workspace_id TEXT NOT NULL REFERENCES workspaces(id),
  title TEXT NOT NULL, aspect_ratio TEXT NOT NULL DEFAULT '16:9',
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE scenes (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
  idx INTEGER NOT NULL, narration TEXT NOT NULL, visual_prompt TEXT NOT NULL,
  duration_ms INTEGER, UNIQUE (project_id, idx));
CREATE TABLE assets (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
  scene_id TEXT REFERENCES scenes(id),
  kind TEXT NOT NULL CHECK (kind IN ('video','image','voice','music','proxy','export')),
  version INTEGER NOT NULL DEFAULT 1, path TEXT NOT NULL, meta_json TEXT, created_at TEXT NOT NULL);
CREATE TABLE tracks (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
  kind TEXT NOT NULL CHECK (kind IN ('video','audio','text')), idx INTEGER NOT NULL);
CREATE TABLE clips (
  id TEXT PRIMARY KEY, track_id TEXT NOT NULL REFERENCES tracks(id),
  asset_id TEXT REFERENCES assets(id), start_ms INTEGER NOT NULL,
  in_ms INTEGER NOT NULL DEFAULT 0, out_ms INTEGER, volume REAL NOT NULL DEFAULT 1.0,
  transform_json TEXT);
CREATE TABLE jobs (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
  scene_id TEXT REFERENCES scenes(id),
  kind TEXT NOT NULL CHECK (kind IN ('script','voice','video','proxy','export')),
  provider TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('queued','running','succeeded','failed','canceled')),
  progress REAL, request_json TEXT NOT NULL, result_json TEXT, error TEXT,
  idempotency_key TEXT NOT NULL, remote_id TEXT, attempts INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE edits (
  id INTEGER PRIMARY KEY AUTOINCREMENT, project_id TEXT NOT NULL REFERENCES projects(id),
  op_json TEXT NOT NULL, inverse_json TEXT NOT NULL, undone INTEGER NOT NULL DEFAULT 0);
