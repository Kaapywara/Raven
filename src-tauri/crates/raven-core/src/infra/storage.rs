use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use rusqlite::{params, Connection};

use crate::domain::models::{
    DownloadState, ExportFormat, HistoryRecord, Platform, QualityPreset, QueueJobSnapshot,
    RavenError,
};

const CURRENT_SCHEMA_VERSION: i64 = 1;

/// Local SQLite storage with versioned transactional migrations for Raven history & settings.
/// Never persists credentials, tokens, or blocked-content attempts.
#[derive(Clone)]
pub struct RavenStorage {
    conn: Arc<Mutex<Connection>>,
}

impl RavenStorage {
    pub fn open(db_path: &Path) -> Result<Self, RavenError> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                RavenError::Execution(format!("falha ao criar diretório do banco SQLite: {e}"))
            })?;
        }
        let conn = Connection::open(db_path)
            .map_err(|e| RavenError::Execution(format!("falha ao abrir SQLite: {e}")))?;
        Self::init_conn(conn)
    }

    pub fn open_in_memory() -> Result<Self, RavenError> {
        let conn = Connection::open_in_memory()
            .map_err(|e| RavenError::Execution(format!("falha ao abrir SQLite em memória: {e}")))?;
        Self::init_conn(conn)
    }

    fn init_conn(mut conn: Connection) -> Result<Self, RavenError> {
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        conn.pragma_update(None, "foreign_keys", "ON").ok();
        Self::run_migrations(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn run_migrations(conn: &mut Connection) -> Result<(), RavenError> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )
        .map_err(|e| RavenError::Execution(format!("falha ao criar schema_migrations: {e}")))?;

        let current: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);

        if current > CURRENT_SCHEMA_VERSION {
            return Err(RavenError::Execution(format!(
                "versão do banco ({current}) é mais nova que esta versão do Raven ({CURRENT_SCHEMA_VERSION})."
            )));
        }

        if current < 1 {
            let tx = conn.transaction().map_err(|e| {
                RavenError::Execution(format!("falha ao iniciar transação de migração: {e}"))
            })?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS downloads (
                    id TEXT PRIMARY KEY,
                    sanitized_url TEXT NOT NULL,
                    platform TEXT NOT NULL,
                    title TEXT NOT NULL,
                    export_format TEXT NOT NULL,
                    quality TEXT NOT NULL,
                    state TEXT NOT NULL,
                    output_path TEXT,
                    bytes_written INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_downloads_created_at ON downloads(created_at DESC);
                CREATE INDEX IF NOT EXISTS idx_downloads_title ON downloads(title);

                CREATE TABLE IF NOT EXISTS settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );",
            )
            .map_err(|e| RavenError::Execution(format!("falha na migração v1: {e}")))?;

            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![1i64, Utc::now().to_rfc3339()],
            )
            .map_err(|e| RavenError::Execution(format!("falha ao registrar migração v1: {e}")))?;

            tx.commit().map_err(|e| {
                RavenError::Execution(format!("falha ao concluir migração v1: {e}"))
            })?;
        }

        Ok(())
    }

    pub fn is_history_enabled(&self) -> Result<bool, RavenError> {
        Ok(self.get_setting("history_enabled")?.as_deref() != Some("false"))
    }

    pub fn set_history_enabled(&self, enabled: bool) -> Result<(), RavenError> {
        self.set_setting("history_enabled", if enabled { "true" } else { "false" })
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, RavenError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| RavenError::Execution("lock SQLite indisponível.".into()))?;
        let mut stmt = guard
            .prepare("SELECT value FROM settings WHERE key = ?1")
            .map_err(|e| RavenError::Execution(format!("erro SQLite prepare: {e}")))?;
        let mut rows = stmt
            .query(params![key])
            .map_err(|e| RavenError::Execution(format!("erro SQLite query: {e}")))?;
        if let Some(row) = rows
            .next()
            .map_err(|e| RavenError::Execution(format!("erro SQLite row: {e}")))?
        {
            let v: String = row
                .get(0)
                .map_err(|e| RavenError::Execution(format!("erro SQLite get: {e}")))?;
            return Ok(Some(v));
        }
        Ok(None)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), RavenError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| RavenError::Execution("lock SQLite indisponível.".into()))?;
        guard
            .execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|e| RavenError::Execution(format!("falha ao salvar configuração: {e}")))?;
        Ok(())
    }

    /// Persists a completed download record if history is enabled.
    /// Uses only the sanitized URL (tokens redacted) and ignores non-completed/blocked jobs.
    pub fn record_completed_job(&self, snap: &QueueJobSnapshot) -> Result<bool, RavenError> {
        if snap.state != DownloadState::Completed || !self.is_history_enabled()? {
            return Ok(false);
        }

        let platform =
            serde_json::to_string(&snap.platform).unwrap_or_else(|_| "\"generic\"".into());
        let format =
            serde_json::to_string(&snap.export_format).unwrap_or_else(|_| "\"mp4\"".into());
        let quality = serde_json::to_string(&snap.quality).unwrap_or_else(|_| "\"best\"".into());
        let state = serde_json::to_string(&snap.state).unwrap_or_else(|_| "\"completed\"".into());

        let guard = self
            .conn
            .lock()
            .map_err(|_| RavenError::Execution("lock SQLite indisponível.".into()))?;
        guard
            .execute(
                "INSERT OR REPLACE INTO downloads
                 (id, sanitized_url, platform, title, export_format, quality, state, output_path, bytes_written, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    snap.id,
                    snap.sanitized_url,
                    platform.trim_matches('"'),
                    snap.title,
                    format.trim_matches('"'),
                    quality.trim_matches('"'),
                    state.trim_matches('"'),
                    snap.output_path,
                    snap.downloaded_bytes as i64,
                    Utc::now().to_rfc3339(),
                ],
            )
            .map_err(|e| RavenError::Execution(format!("falha ao gravar histórico: {e}")))?;

        Ok(true)
    }

    pub fn search_history(
        &self,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<HistoryRecord>, RavenError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| RavenError::Execution("lock SQLite indisponível.".into()))?;
        let capped_limit = limit.clamp(1, 200) as i64;
        let q = query.map(str::trim).filter(|s| !s.is_empty());

        let mut records = Vec::new();
        if let Some(term) = q {
            let pattern = format!("%{term}%");
            let mut stmt = guard
                .prepare(
                    "SELECT id, sanitized_url, platform, title, export_format, quality, state, output_path, bytes_written, created_at
                     FROM downloads
                     WHERE title LIKE ?1 OR sanitized_url LIKE ?1 OR platform LIKE ?1
                     ORDER BY created_at DESC
                     LIMIT ?2",
                )
                .map_err(|e| RavenError::Execution(format!("erro na busca do histórico: {e}")))?;
            let rows = stmt
                .query_map(params![pattern, capped_limit], parse_history_row)
                .map_err(|e| RavenError::Execution(format!("erro ao listar histórico: {e}")))?;
            for r in rows.flatten() {
                records.push(r);
            }
        } else {
            let mut stmt = guard
                .prepare(
                    "SELECT id, sanitized_url, platform, title, export_format, quality, state, output_path, bytes_written, created_at
                     FROM downloads
                     ORDER BY created_at DESC
                     LIMIT ?1",
                )
                .map_err(|e| RavenError::Execution(format!("erro ao preparar histórico: {e}")))?;
            let rows = stmt
                .query_map(params![capped_limit], parse_history_row)
                .map_err(|e| RavenError::Execution(format!("erro ao listar histórico: {e}")))?;
            for r in rows.flatten() {
                records.push(r);
            }
        }

        Ok(records)
    }

    pub fn clear_history(&self) -> Result<usize, RavenError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| RavenError::Execution("lock SQLite indisponível.".into()))?;
        let deleted = guard
            .execute("DELETE FROM downloads", [])
            .map_err(|e| RavenError::Execution(format!("falha ao limpar histórico: {e}")))?;
        Ok(deleted)
    }
}

fn parse_history_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryRecord> {
    let platform_raw: String = row.get(2)?;
    let format_raw: String = row.get(4)?;
    let quality_raw: String = row.get(5)?;
    let state_raw: String = row.get(6)?;
    let bytes: i64 = row.get(8)?;

    Ok(HistoryRecord {
        id: row.get(0)?,
        sanitized_url: row.get(1)?,
        platform: serde_json::from_str(&format!("\"{platform_raw}\"")).unwrap_or(Platform::Generic),
        title: row.get(3)?,
        export_format: serde_json::from_str(&format!("\"{format_raw}\""))
            .unwrap_or(ExportFormat::Mp4),
        quality: serde_json::from_str(&format!("\"{quality_raw}\"")).unwrap_or(QualityPreset::Best),
        state: serde_json::from_str(&format!("\"{state_raw}\""))
            .unwrap_or(DownloadState::Completed),
        output_path: row.get(7)?,
        bytes_written: bytes.max(0) as u64,
        created_at: row.get(9)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_completed_job(id: &str, title: &str) -> QueueJobSnapshot {
        QueueJobSnapshot {
            id: id.into(),
            url: "https://example.com/v.mp4?token=secret".into(),
            sanitized_url: "https://example.com/v.mp4?token=REDACTED".into(),
            title: title.into(),
            platform: Platform::DirectHttp,
            export_format: ExportFormat::Mp4,
            quality: QualityPreset::P720,
            destination_dir: "/tmp".into(),
            state: DownloadState::Completed,
            percent: Some(100.0),
            downloaded_bytes: 2048,
            total_bytes: Some(2048),
            speed_bytes_per_sec: None,
            eta_seconds: Some(0),
            output_path: Some("/tmp/v.mp4".into()),
            message: None,
            error: None,
            warnings: vec![],
            retries: 0,
        }
    }

    #[test]
    fn records_searches_disables_and_clears_history() {
        let storage = RavenStorage::open_in_memory().unwrap();
        assert!(storage.is_history_enabled().unwrap());

        assert!(storage
            .record_completed_job(&sample_completed_job("1", "Documentário Corvo"))
            .unwrap());

        let found = storage.search_history(Some("Corvo"), 20).unwrap();
        assert_eq!(found.len(), 1);
        assert!(!found[0].sanitized_url.contains("secret"));

        // Disabling history prevents new writes without erasing existing records
        storage.set_history_enabled(false).unwrap();
        assert!(!storage
            .record_completed_job(&sample_completed_job("2", "Outro vídeo"))
            .unwrap());
        assert_eq!(storage.search_history(None, 20).unwrap().len(), 1);

        // Clearing removes all records
        assert_eq!(storage.clear_history().unwrap(), 1);
        assert!(storage.search_history(None, 20).unwrap().is_empty());
    }
}
