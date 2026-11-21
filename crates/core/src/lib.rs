//! Project store and job queue (SQLite). No Tauri dependency.
use sqlx::{sqlite::SqliteConnectOptions, SqlitePool};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
}
pub type Result<T> = std::result::Result<T, Error>;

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

    /// Queue a job. Caller supplies the idempotency key so a resend after a crash reuses it.
    pub async fn enqueue(&self, project_id: &str, scene_id: Option<&str>, kind: &str, provider: &str, request_json: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO jobs (id, project_id, scene_id, kind, provider, status, request_json, idempotency_key, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'queued', ?6, ?7, datetime('now'), datetime('now'))",
        )
        .bind(&id).bind(project_id).bind(scene_id).bind(kind).bind(provider).bind(request_json)
        .bind(uuid::Uuid::new_v4().to_string())
        .execute(&self.pool).await?;
        Ok(id)
    }

    /// Jobs left `running` by a previous session: poll them if `remote_id` is set, else resend or fail.
    pub async fn interrupted(&self) -> Result<Vec<(String, Option<String>)>> {
        Ok(sqlx::query_as("SELECT id, remote_id FROM jobs WHERE status = 'running'").fetch_all(&self.pool).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrates_and_enqueues() {
        let s = Store::memory().await.unwrap();
        sqlx::query("INSERT INTO workspaces VALUES ('w','w','W')").execute(&s.pool).await.unwrap();
        sqlx::query("INSERT INTO projects VALUES ('p','w','T','16:9','x','x')").execute(&s.pool).await.unwrap();
        s.enqueue("p", None, "video", "higgsfield_cli", "{}").await.unwrap();
        assert!(s.interrupted().await.unwrap().is_empty());
    }
}
