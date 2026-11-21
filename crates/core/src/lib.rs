//! Project store, job queue and workspace config (SQLite). No Tauri dependency.
use serde::{Deserialize, Serialize};
use sqlx::{sqlite::SqliteConnectOptions, FromRow, SqlitePool};
use std::path::{Path, PathBuf};

pub mod workspace;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("workspace.toml: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("{0}")]
    Msg(String),
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Project {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub aspect_ratio: String,
    pub topic: String,
    pub outline: String,
    pub checklist_json: String,
    pub ready: bool,
    #[serde(default)]
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub youtube_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct LibraryItem {
    pub id: String,
    pub workspace_id: String,
    pub kind: String,
    pub name: String,
    pub path: String,
    pub duration_ms: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Idea {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub note: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Scene {
    pub id: String,
    pub project_id: String,
    pub idx: i64,
    pub narration: String,
    pub visual_prompt: String,
    pub duration_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Asset {
    pub id: String,
    pub project_id: String,
    pub scene_id: Option<String>,
    pub kind: String,
    pub version: i64,
    pub path: String,
    pub meta_json: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Track {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub idx: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow)]
pub struct Clip {
    pub id: String,
    pub track_id: String,
    pub asset_id: Option<String>,
    pub start_ms: i64,
    pub in_ms: i64,
    pub out_ms: Option<i64>,
    pub volume: f64,
    pub transform_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Job {
    pub id: String,
    pub project_id: String,
    pub scene_id: Option<String>,
    pub kind: String,
    pub provider: String,
    pub status: String,
    pub progress: Option<f64>,
    pub request_json: String,
    pub result_json: Option<String>,
    pub error: Option<String>,
    pub idempotency_key: String,
    pub remote_id: Option<String>,
    pub attempts: i64,
    pub log: String,
    pub created_at: String,
    pub updated_at: String,
}

fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Default tracks of a new project: video, voice, music, text.
pub const DEFAULT_TRACKS: [(&str, i64); 4] = [("video", 0), ("audio", 1), ("audio", 2), ("text", 3)];

#[derive(Clone)]
pub struct Store {
    pub pool: SqlitePool,
}

impl Store {
    pub async fn open(path: &Path) -> Result<Self> {
        let opts = SqliteConnectOptions::new().filename(path).create_if_missing(true).foreign_keys(true);
        Self::from_pool(SqlitePool::connect_with(opts).await?).await
    }

    pub async fn memory() -> Result<Self> {
        // one connection: each in-memory connection is its own database
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().in_memory(true).foreign_keys(true))
            .await?;
        Self::from_pool(pool).await
    }

    async fn from_pool(pool: SqlitePool) -> Result<Self> {
        sqlx::migrate!().run(&pool).await?;
        Ok(Self { pool })
    }

    // ---- workspaces / projects ----

    /// Upsert a workspace row; the id is the slug.
    pub async fn sync_workspace(&self, slug: &str, name: &str) -> Result<()> {
        sqlx::query("INSERT INTO workspaces (id, slug, name) VALUES (?1, ?1, ?2) ON CONFLICT(id) DO UPDATE SET name = excluded.name")
            .bind(slug).bind(name).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn create_project(&self, workspace_id: &str, title: &str, topic: &str, aspect_ratio: &str, checklist_len: usize) -> Result<Project> {
        let id = uid();
        let checklist = serde_json::to_string(&vec![false; checklist_len]).unwrap();
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO projects (id, workspace_id, title, aspect_ratio, topic, checklist_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, datetime('now'), datetime('now'))")
            .bind(&id).bind(workspace_id).bind(title).bind(aspect_ratio).bind(topic).bind(checklist)
            .execute(&mut *tx).await?;
        for (kind, idx) in DEFAULT_TRACKS {
            sqlx::query("INSERT INTO tracks (id, project_id, kind, idx) VALUES (?1, ?2, ?3, ?4)")
                .bind(uid()).bind(&id).bind(kind).bind(idx).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        self.project(&id).await
    }

    pub async fn projects(&self) -> Result<Vec<Project>> {
        Ok(sqlx::query_as("SELECT * FROM projects ORDER BY updated_at DESC").fetch_all(&self.pool).await?)
    }

    pub async fn project(&self, id: &str) -> Result<Project> {
        sqlx::query_as("SELECT * FROM projects WHERE id = ?1").bind(id).fetch_optional(&self.pool).await?
            .ok_or_else(|| Error::Msg(format!("không có dự án {id}")))
    }

    pub async fn update_project(&self, p: &Project) -> Result<()> {
        sqlx::query("UPDATE projects SET title = ?2, aspect_ratio = ?3, topic = ?4, outline = ?5, checklist_json = ?6, ready = ?7, updated_at = datetime('now') WHERE id = ?1")
            .bind(&p.id).bind(&p.title).bind(&p.aspect_ratio).bind(&p.topic).bind(&p.outline).bind(&p.checklist_json).bind(p.ready)
            .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn set_archived(&self, id: &str, archived: bool) -> Result<()> {
        sqlx::query("UPDATE projects SET archived = ?2 WHERE id = ?1").bind(id).bind(archived).execute(&self.pool).await?;
        Ok(())
    }

    /// Mark published (now) with an optional link, or clear with `published = false`.
    pub async fn set_published(&self, id: &str, published: bool, url: &str) -> Result<()> {
        sqlx::query("UPDATE projects SET published_at = CASE WHEN ?2 THEN COALESCE(published_at, datetime('now')) END, youtube_url = ?3, updated_at = datetime('now') WHERE id = ?1")
            .bind(id).bind(published).bind(if published { url } else { "" }).execute(&self.pool).await?;
        Ok(())
    }

    /// Pad (false) or cut every project checklist of a workspace to `n` items.
    /// A project that gains unticked items is no longer ready.
    pub async fn resize_checklists(&self, workspace_id: &str, n: usize) -> Result<()> {
        let rows: Vec<(String, String)> = sqlx::query_as("SELECT id, checklist_json FROM projects WHERE workspace_id = ?1").bind(workspace_id).fetch_all(&self.pool).await?;
        for (id, json) in rows {
            let mut ticks: Vec<bool> = serde_json::from_str(&json).unwrap_or_default();
            if ticks.len() != n {
                let grew = n > ticks.len();
                ticks.resize(n, false);
                sqlx::query("UPDATE projects SET checklist_json = ?2, ready = ready AND NOT ?3 WHERE id = ?1")
                    .bind(id).bind(serde_json::to_string(&ticks).unwrap()).bind(grew).execute(&self.pool).await?;
            }
        }
        Ok(())
    }

    // ---- library ----

    pub async fn library(&self, workspace_id: &str) -> Result<Vec<LibraryItem>> {
        Ok(sqlx::query_as("SELECT * FROM library WHERE workspace_id = ?1 ORDER BY kind, created_at DESC").bind(workspace_id).fetch_all(&self.pool).await?)
    }

    pub async fn library_item(&self, id: &str) -> Result<LibraryItem> {
        sqlx::query_as("SELECT * FROM library WHERE id = ?1").bind(id).fetch_optional(&self.pool).await?
            .ok_or_else(|| Error::Msg("mục thư viện không còn".into()))
    }

    pub async fn add_library_item(&self, workspace_id: &str, kind: &str, name: &str, path: &str, duration_ms: Option<i64>) -> Result<LibraryItem> {
        let id = uid();
        sqlx::query("INSERT INTO library (id, workspace_id, kind, name, path, duration_ms, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, datetime('now'))")
            .bind(&id).bind(workspace_id).bind(kind).bind(name).bind(path).bind(duration_ms).execute(&self.pool).await?;
        self.library_item(&id).await
    }

    pub async fn delete_library_item(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM library WHERE id = ?1").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    // ---- ideas ----

    pub async fn ideas(&self, workspace_id: &str) -> Result<Vec<Idea>> {
        Ok(sqlx::query_as("SELECT * FROM ideas WHERE workspace_id = ?1 ORDER BY created_at DESC, rowid DESC").bind(workspace_id).fetch_all(&self.pool).await?)
    }

    pub async fn add_idea(&self, workspace_id: &str, title: &str, note: &str) -> Result<Idea> {
        let id = uid();
        sqlx::query("INSERT INTO ideas (id, workspace_id, title, note, created_at) VALUES (?1, ?2, ?3, ?4, datetime('now'))")
            .bind(&id).bind(workspace_id).bind(title).bind(note).execute(&self.pool).await?;
        Ok(sqlx::query_as("SELECT * FROM ideas WHERE id = ?1").bind(&id).fetch_one(&self.pool).await?)
    }

    pub async fn delete_idea(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM ideas WHERE id = ?1").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// New project in the idea's workspace (topic = idea note or title); the idea is removed.
    pub async fn idea_to_project(&self, id: &str, aspect_ratio: &str, checklist_len: usize) -> Result<Project> {
        let idea: Idea = sqlx::query_as("SELECT * FROM ideas WHERE id = ?1").bind(id).fetch_optional(&self.pool).await?
            .ok_or_else(|| Error::Msg("ý tưởng không còn".into()))?;
        let topic = if idea.note.trim().is_empty() { &idea.title } else { &idea.note };
        let p = self.create_project(&idea.workspace_id, &idea.title, topic, aspect_ratio, checklist_len).await?;
        self.delete_idea(id).await?;
        Ok(p)
    }

    /// New project with the same settings and script (scenes text only, no media).
    pub async fn duplicate_project(&self, id: &str, title: &str) -> Result<Project> {
        let src = self.project(id).await?;
        let n = serde_json::from_str::<Vec<bool>>(&src.checklist_json).map(|v| v.len()).unwrap_or(0);
        let mut p = self.create_project(&src.workspace_id, title, &src.topic, &src.aspect_ratio, n).await?;
        p.outline = src.outline.clone();
        self.update_project(&p).await?;
        let scenes: Vec<(String, String)> = self.scenes(id).await?.into_iter().map(|s| (s.narration, s.visual_prompt)).collect();
        self.replace_scenes(&p.id, &scenes).await?;
        self.project(&p.id).await
    }

    // ---- scenes ----

    /// Set scene order to `ids` (must be exactly the project's scenes).
    pub async fn reorder_scenes(&self, project_id: &str, ids: &[String]) -> Result<()> {
        let mut current: Vec<String> = self.scenes(project_id).await?.into_iter().map(|s| s.id).collect();
        let mut wanted = ids.to_vec();
        current.sort();
        wanted.sort();
        if current != wanted {
            return Err(Error::Msg("danh sách cảnh không khớp dự án".into()));
        }
        let mut tx = self.pool.begin().await?;
        // move out of the way first: (project_id, idx) is UNIQUE
        sqlx::query("UPDATE scenes SET idx = -idx - 1 WHERE project_id = ?1").bind(project_id).execute(&mut *tx).await?;
        for (i, id) in ids.iter().enumerate() {
            sqlx::query("UPDATE scenes SET idx = ?2 WHERE id = ?1").bind(id).bind(i as i64).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn scenes(&self, project_id: &str) -> Result<Vec<Scene>> {
        Ok(sqlx::query_as("SELECT * FROM scenes WHERE project_id = ?1 ORDER BY idx").bind(project_id).fetch_all(&self.pool).await?)
    }

    pub async fn scene(&self, id: &str) -> Result<Scene> {
        sqlx::query_as("SELECT * FROM scenes WHERE id = ?1").bind(id).fetch_optional(&self.pool).await?
            .ok_or_else(|| Error::Msg(format!("không có cảnh {id}")))
    }

    /// Replace the script: old scenes are removed; their assets and jobs are kept but detached.
    pub async fn replace_scenes(&self, project_id: &str, scenes: &[(String, String)]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for sql in ["UPDATE assets SET scene_id = NULL WHERE project_id = ?1", "UPDATE jobs SET scene_id = NULL WHERE project_id = ?1"] {
            sqlx::query(sql).bind(project_id).execute(&mut *tx).await?;
        }
        sqlx::query("DELETE FROM scenes WHERE project_id = ?1").bind(project_id).execute(&mut *tx).await?;
        for (i, (narration, prompt)) in scenes.iter().enumerate() {
            sqlx::query("INSERT INTO scenes (id, project_id, idx, narration, visual_prompt) VALUES (?1, ?2, ?3, ?4, ?5)")
                .bind(uid()).bind(project_id).bind(i as i64).bind(narration).bind(prompt).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn add_scene(&self, project_id: &str) -> Result<Scene> {
        let id = uid();
        sqlx::query("INSERT INTO scenes (id, project_id, idx, narration, visual_prompt) VALUES (?1, ?2, (SELECT COALESCE(MAX(idx), -1) + 1 FROM scenes WHERE project_id = ?2), '', '')")
            .bind(&id).bind(project_id).execute(&self.pool).await?;
        self.scene(&id).await
    }

    pub async fn update_scene(&self, id: &str, narration: &str, visual_prompt: &str) -> Result<()> {
        sqlx::query("UPDATE scenes SET narration = ?2, visual_prompt = ?3 WHERE id = ?1")
            .bind(id).bind(narration).bind(visual_prompt).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn set_scene_duration(&self, id: &str, duration_ms: i64) -> Result<()> {
        sqlx::query("UPDATE scenes SET duration_ms = ?2 WHERE id = ?1").bind(id).bind(duration_ms).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn delete_scene(&self, id: &str) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for sql in ["UPDATE assets SET scene_id = NULL WHERE scene_id = ?1", "UPDATE jobs SET scene_id = NULL WHERE scene_id = ?1"] {
            sqlx::query(sql).bind(id).execute(&mut *tx).await?;
        }
        sqlx::query("DELETE FROM scenes WHERE id = ?1").bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    // ---- assets ----

    /// Add an asset; `version` is one more than the latest of the same scene and kind, old versions stay.
    pub async fn add_asset(&self, project_id: &str, scene_id: Option<&str>, kind: &str, path: &str, meta_json: Option<&str>) -> Result<Asset> {
        let id = uid();
        sqlx::query(
            "INSERT INTO assets (id, project_id, scene_id, kind, version, path, meta_json, created_at)
             VALUES (?1, ?2, ?3, ?4, (SELECT COALESCE(MAX(version), 0) + 1 FROM assets WHERE project_id = ?2 AND scene_id IS ?3 AND kind = ?4), ?5, ?6, datetime('now'))",
        )
        .bind(&id).bind(project_id).bind(scene_id).bind(kind).bind(path).bind(meta_json)
        .execute(&self.pool).await?;
        self.asset(&id).await
    }

    /// Next version number for a scene's asset kind (used to name files before the asset row exists).
    pub async fn next_version(&self, project_id: &str, scene_id: Option<&str>, kind: &str) -> Result<i64> {
        let (v,): (i64,) = sqlx::query_as("SELECT COALESCE(MAX(version), 0) + 1 FROM assets WHERE project_id = ?1 AND scene_id IS ?2 AND kind = ?3")
            .bind(project_id).bind(scene_id).bind(kind).fetch_one(&self.pool).await?;
        Ok(v)
    }

    pub async fn assets(&self, project_id: &str) -> Result<Vec<Asset>> {
        Ok(sqlx::query_as("SELECT * FROM assets WHERE project_id = ?1 ORDER BY created_at, version").bind(project_id).fetch_all(&self.pool).await?)
    }

    pub async fn asset(&self, id: &str) -> Result<Asset> {
        sqlx::query_as("SELECT * FROM assets WHERE id = ?1").bind(id).fetch_optional(&self.pool).await?
            .ok_or_else(|| Error::Msg(format!("không có tài sản {id}")))
    }

    // ---- timeline ----

    pub async fn tracks(&self, project_id: &str) -> Result<Vec<Track>> {
        Ok(sqlx::query_as("SELECT * FROM tracks WHERE project_id = ?1 ORDER BY idx").bind(project_id).fetch_all(&self.pool).await?)
    }

    pub async fn clips(&self, project_id: &str) -> Result<Vec<Clip>> {
        Ok(sqlx::query_as("SELECT c.* FROM clips c JOIN tracks t ON t.id = c.track_id WHERE t.project_id = ?1 ORDER BY t.idx, c.start_ms, c.id")
            .bind(project_id).fetch_all(&self.pool).await?)
    }

    async fn write_clips(tx: &mut sqlx::SqliteConnection, project_id: &str, clips: &[Clip]) -> Result<()> {
        sqlx::query("DELETE FROM clips WHERE track_id IN (SELECT id FROM tracks WHERE project_id = ?1)").bind(project_id).execute(&mut *tx).await?;
        for c in clips {
            let owned: Option<(String,)> = sqlx::query_as("SELECT id FROM tracks WHERE id = ?1 AND project_id = ?2").bind(&c.track_id).bind(project_id).fetch_optional(&mut *tx).await?;
            if owned.is_none() {
                return Err(Error::Msg(format!("track {} không thuộc dự án", c.track_id)));
            }
            sqlx::query("INSERT INTO clips (id, track_id, asset_id, start_ms, in_ms, out_ms, volume, transform_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")
                .bind(&c.id).bind(&c.track_id).bind(&c.asset_id).bind(c.start_ms.max(0)).bind(c.in_ms.max(0)).bind(c.out_ms).bind(c.volume).bind(&c.transform_json)
                .execute(&mut *tx).await?;
        }
        Ok(())
    }

    /// Replace the project's clips with `after` and record the change in `edits` for undo.
    /// Edits are whole-timeline snapshots: simple and always invertible.
    pub async fn apply_edit(&self, project_id: &str, after: Vec<Clip>) -> Result<()> {
        let before = self.clips(project_id).await?;
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM edits WHERE project_id = ?1 AND undone = 1").bind(project_id).execute(&mut *tx).await?;
        Self::write_clips(&mut tx, project_id, &after).await?;
        sqlx::query("INSERT INTO edits (project_id, op_json, inverse_json) VALUES (?1, ?2, ?3)")
            .bind(project_id).bind(serde_json::to_string(&after).unwrap()).bind(serde_json::to_string(&before).unwrap())
            .execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Undo (`redo = false`) or redo the latest edit. Returns false when there is nothing to do.
    pub async fn undo_redo(&self, project_id: &str, redo: bool) -> Result<bool> {
        let sql = if redo {
            "SELECT id, op_json FROM edits WHERE project_id = ?1 AND undone = 1 ORDER BY id ASC LIMIT 1"
        } else {
            "SELECT id, inverse_json FROM edits WHERE project_id = ?1 AND undone = 0 ORDER BY id DESC LIMIT 1"
        };
        let Some((id, json)): Option<(i64, String)> = sqlx::query_as(sql).bind(project_id).fetch_optional(&self.pool).await? else {
            return Ok(false);
        };
        let clips: Vec<Clip> = serde_json::from_str(&json).map_err(|e| Error::Msg(e.to_string()))?;
        let mut tx = self.pool.begin().await?;
        Self::write_clips(&mut tx, project_id, &clips).await?;
        sqlx::query("UPDATE edits SET undone = ?2 WHERE id = ?1").bind(id).bind(!redo).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(true)
    }

    // ---- jobs ----

    pub async fn enqueue(&self, project_id: &str, scene_id: Option<&str>, kind: &str, provider: &str, request_json: &str) -> Result<Job> {
        let id = uid();
        sqlx::query(
            "INSERT INTO jobs (id, project_id, scene_id, kind, provider, status, request_json, idempotency_key, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'queued', ?6, ?7, datetime('now'), datetime('now'))",
        )
        .bind(&id).bind(project_id).bind(scene_id).bind(kind).bind(provider).bind(request_json).bind(uid())
        .execute(&self.pool).await?;
        self.job(&id).await
    }

    pub async fn job(&self, id: &str) -> Result<Job> {
        sqlx::query_as("SELECT * FROM jobs WHERE id = ?1").bind(id).fetch_optional(&self.pool).await?
            .ok_or_else(|| Error::Msg(format!("không có tác vụ {id}")))
    }

    pub async fn jobs(&self, project_id: Option<&str>) -> Result<Vec<Job>> {
        Ok(sqlx::query_as("SELECT * FROM jobs WHERE ?1 IS NULL OR project_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT 200")
            .bind(project_id).fetch_all(&self.pool).await?)
    }

    pub async fn queued(&self) -> Result<Vec<Job>> {
        Ok(sqlx::query_as("SELECT * FROM jobs WHERE status = 'queued' ORDER BY created_at, rowid").fetch_all(&self.pool).await?)
    }

    /// queued -> running. Returns false if the job was no longer queued (e.g. canceled meanwhile).
    pub async fn start_job(&self, id: &str) -> Result<bool> {
        let r = sqlx::query("UPDATE jobs SET status = 'running', attempts = attempts + 1, updated_at = datetime('now') WHERE id = ?1 AND status = 'queued'")
            .bind(id).execute(&self.pool).await?;
        Ok(r.rows_affected() == 1)
    }

    pub async fn set_progress(&self, id: &str, progress: Option<f64>) -> Result<()> {
        sqlx::query("UPDATE jobs SET progress = ?2, updated_at = datetime('now') WHERE id = ?1").bind(id).bind(progress).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn set_remote_id(&self, id: &str, remote_id: &str) -> Result<()> {
        sqlx::query("UPDATE jobs SET remote_id = ?2, updated_at = datetime('now') WHERE id = ?1").bind(id).bind(remote_id).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn append_log(&self, id: &str, line: &str) -> Result<()> {
        sqlx::query("UPDATE jobs SET log = log || ?2 || char(10) WHERE id = ?1").bind(id).bind(line).execute(&self.pool).await?;
        Ok(())
    }

    /// Finish a running job. Only touches running jobs so a cancel is never overwritten.
    pub async fn finish_job(&self, id: &str, status: &str, result_json: Option<&str>, error: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE jobs SET status = ?2, result_json = ?3, error = ?4, progress = CASE WHEN ?2 = 'succeeded' THEN 1.0 ELSE progress END, updated_at = datetime('now') WHERE id = ?1 AND status = 'running'")
            .bind(id).bind(status).bind(result_json).bind(error).execute(&self.pool).await?;
        Ok(())
    }

    /// queued/running -> canceled.
    pub async fn cancel_job(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE jobs SET status = 'canceled', updated_at = datetime('now') WHERE id = ?1 AND status IN ('queued', 'running')")
            .bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// failed/canceled -> queued with a fresh idempotency key (a new run, not a resend).
    pub async fn retry_job(&self, id: &str) -> Result<()> {
        let r = sqlx::query("UPDATE jobs SET status = 'queued', progress = NULL, error = NULL, result_json = NULL, remote_id = NULL, idempotency_key = ?2, updated_at = datetime('now') WHERE id = ?1 AND status IN ('failed', 'canceled')")
            .bind(id).bind(uid()).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::Msg("chỉ thử lại được tác vụ lỗi hoặc đã hủy".into()));
        }
        Ok(())
    }

    /// Put a job left `running` by a previous session back in the queue, keeping its remote_id and key.
    pub async fn requeue(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE jobs SET status = 'queued', updated_at = datetime('now') WHERE id = ?1 AND status = 'running'").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// Remove finished (succeeded) jobs of a project; failed and canceled stay for retry.
    pub async fn clear_succeeded_jobs(&self, project_id: &str) -> Result<u64> {
        Ok(sqlx::query("DELETE FROM jobs WHERE project_id = ?1 AND status = 'succeeded'").bind(project_id).execute(&self.pool).await?.rows_affected())
    }

    /// Remove failed and canceled jobs (their scene may be gone, so a retry can never work).
    pub async fn clear_failed_jobs(&self, project_id: &str) -> Result<u64> {
        Ok(sqlx::query("DELETE FROM jobs WHERE project_id = ?1 AND status IN ('failed', 'canceled')").bind(project_id).execute(&self.pool).await?.rows_affected())
    }

    /// Jobs left `running` by a previous session.
    pub async fn interrupted(&self) -> Result<Vec<Job>> {
        Ok(sqlx::query_as("SELECT * FROM jobs WHERE status = 'running'").fetch_all(&self.pool).await?)
    }
}

/// Media folder of a project: `<data>/<project_id>/media`.
pub fn media_dir(data_dir: &Path, project_id: &str) -> PathBuf {
    data_dir.join(project_id).join("media")
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn setup() -> (Store, Project) {
        let s = Store::memory().await.unwrap();
        s.sync_workspace("w", "W").await.unwrap();
        let p = s.create_project("w", "T", "chủ đề", "16:9", 3).await.unwrap();
        (s, p)
    }

    #[tokio::test]
    async fn job_lifecycle() {
        let (s, p) = setup().await;
        let j = s.enqueue(&p.id, None, "video", "mock_video", "{}").await.unwrap();
        assert!(s.start_job(&j.id).await.unwrap());
        assert!(!s.start_job(&j.id).await.unwrap());
        assert_eq!(s.interrupted().await.unwrap().len(), 1);
        s.cancel_job(&j.id).await.unwrap();
        s.finish_job(&j.id, "succeeded", None, None).await.unwrap(); // must not override cancel
        assert_eq!(s.job(&j.id).await.unwrap().status, "canceled");
        let key = s.job(&j.id).await.unwrap().idempotency_key;
        s.retry_job(&j.id).await.unwrap();
        let j2 = s.job(&j.id).await.unwrap();
        assert_eq!(j2.status, "queued");
        assert_ne!(j2.idempotency_key, key);
    }

    #[tokio::test]
    async fn asset_versions_and_scene_delete() {
        let (s, p) = setup().await;
        s.replace_scenes(&p.id, &[("a".into(), "pa".into()), ("b".into(), "pb".into())]).await.unwrap();
        let sc = s.scenes(&p.id).await.unwrap();
        let a1 = s.add_asset(&p.id, Some(&sc[0].id), "video", "x1", None).await.unwrap();
        let a2 = s.add_asset(&p.id, Some(&sc[0].id), "video", "x2", None).await.unwrap();
        assert_eq!((a1.version, a2.version), (1, 2));
        assert_eq!(s.next_version(&p.id, Some(&sc[1].id), "video").await.unwrap(), 1);
        s.delete_scene(&sc[0].id).await.unwrap();
        assert_eq!(s.asset(&a1.id).await.unwrap().scene_id, None);
        let added = s.add_scene(&p.id).await.unwrap();
        assert_eq!(added.idx, 2);
        let ids: Vec<String> = s.scenes(&p.id).await.unwrap().iter().rev().map(|x| x.id.clone()).collect();
        s.reorder_scenes(&p.id, &ids).await.unwrap();
        assert_eq!(s.scenes(&p.id).await.unwrap()[0].id, added.id);
        assert!(s.reorder_scenes(&p.id, &ids[..1]).await.is_err());
        let d = s.duplicate_project(&p.id, "T2").await.unwrap();
        assert_eq!(s.scenes(&d.id).await.unwrap().len(), 2);
        assert!(s.assets(&d.id).await.unwrap().is_empty());
        s.set_archived(&p.id, true).await.unwrap();
        assert!(s.project(&p.id).await.unwrap().archived);
    }

    #[tokio::test]
    async fn ideas_and_publish() {
        let (s, p) = setup().await;
        let i = s.add_idea(&p.workspace_id, "Ý tưởng", "").await.unwrap();
        assert_eq!(s.ideas(&p.workspace_id).await.unwrap().len(), 1);
        let np = s.idea_to_project(&i.id, "16:9", 2).await.unwrap();
        assert_eq!((np.title.as_str(), np.topic.as_str()), ("Ý tưởng", "Ý tưởng"));
        assert!(s.ideas(&p.workspace_id).await.unwrap().is_empty());
        s.set_published(&p.id, true, "https://youtu.be/x").await.unwrap();
        let q = s.project(&p.id).await.unwrap();
        assert!(q.published_at.is_some() && q.youtube_url == "https://youtu.be/x");
        s.set_published(&p.id, false, "ignored").await.unwrap();
        let q = s.project(&p.id).await.unwrap();
        assert!(q.published_at.is_none() && q.youtube_url.is_empty());
        let mut r = s.project(&p.id).await.unwrap();
        r.ready = true;
        s.update_project(&r).await.unwrap();
        s.resize_checklists(&p.workspace_id, 4).await.unwrap();
        let r = s.project(&p.id).await.unwrap();
        assert_eq!(r.checklist_json, "[false,false,false,false]");
        assert!(!r.ready);
        let li = s.add_library_item(&p.workspace_id, "intro", "Intro", "x.mp4", Some(3000)).await.unwrap();
        assert!(s.add_library_item(&p.workspace_id, "logo", "L", "x.png", None).await.is_err());
        assert_eq!(s.library(&p.workspace_id).await.unwrap().len(), 1);
        s.delete_library_item(&li.id).await.unwrap();
        assert!(s.library(&p.workspace_id).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn undo_redo_timeline() {
        let (s, p) = setup().await;
        let t = s.tracks(&p.id).await.unwrap();
        let clip = |id: &str, start| Clip { id: id.into(), track_id: t[3].id.clone(), asset_id: None, start_ms: start, in_ms: 0, out_ms: Some(1000), volume: 1.0, transform_json: None };
        s.apply_edit(&p.id, vec![clip("a", 0)]).await.unwrap();
        s.apply_edit(&p.id, vec![clip("a", 500), clip("b", 2000)]).await.unwrap();
        assert!(s.undo_redo(&p.id, false).await.unwrap());
        assert_eq!(s.clips(&p.id).await.unwrap(), vec![clip("a", 0)]);
        assert!(s.undo_redo(&p.id, true).await.unwrap());
        assert_eq!(s.clips(&p.id).await.unwrap().len(), 2);
        assert!(!s.undo_redo(&p.id, true).await.unwrap());
        s.undo_redo(&p.id, false).await.unwrap();
        s.apply_edit(&p.id, vec![]).await.unwrap(); // new edit drops the redo branch
        assert!(!s.undo_redo(&p.id, true).await.unwrap());
        // a clip on another project's track is rejected
        let mut bad = clip("c", 0);
        bad.track_id = "nope".into();
        assert!(s.apply_edit(&p.id, vec![bad]).await.is_err());
    }
}
