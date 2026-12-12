use std::collections::HashMap;
use std::ffi::OsStr;
use std::sync::Arc;
use tokio::process::Command;
use tokio::sync::{watch, Mutex};

/// Builds a `tokio::process::Command` that suppresses console window flashes on Windows GUI builds.
pub fn hidden_command<S: AsRef<OsStr>>(program: S) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[derive(Default, Clone)]
pub struct TaskRegistry {
    tasks: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
}

impl TaskRegistry {
    pub async fn register(&self, task_id: &str) -> watch::Receiver<bool> {
        let (tx, rx) = watch::channel(false);
        let mut guard = self.tasks.lock().await;
        guard.insert(task_id.to_string(), tx);
        rx
    }

    pub async fn cancel(&self, task_id: &str) -> bool {
        let guard = self.tasks.lock().await;
        if let Some(tx) = guard.get(task_id) {
            let _ = tx.send(true);
            true
        } else {
            false
        }
    }

    pub async fn remove(&self, task_id: &str) {
        let mut guard = self.tasks.lock().await;
        guard.remove(task_id);
    }
}
