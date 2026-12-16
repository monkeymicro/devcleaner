//! Task registry: one handle that dispatches every cleanup module by id.

use crate::dev_cache::DevCacheTask;
use crate::duplicates::DuplicateTask;
use crate::installer::InstallerTask;
use crate::ops::{HelperTask, RunCommandTask, TrashTask};
use crate::orphans::OrphanTask;
use crate::toolchains::ToolchainTask;
use crate::scanner::DirectoryScanner;
use crate::task::{CleanerTask, ScanRequest};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

pub struct Engine {
    tasks: HashMap<&'static str, Arc<dyn CleanerTask>>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        let mut tasks: HashMap<&'static str, Arc<dyn CleanerTask>> = HashMap::new();
        let all: Vec<Arc<dyn CleanerTask>> = vec![
            Arc::new(DirectoryScanner::new()),
            Arc::new(DevCacheTask::new()),
            Arc::new(InstallerTask::new()),
            Arc::new(DuplicateTask::new()),
            Arc::new(OrphanTask::new()),
            Arc::new(ToolchainTask::new()),
            Arc::new(TrashTask::new()),
            Arc::new(RunCommandTask::new()),
            Arc::new(HelperTask::new()),
        ];
        for task in all {
            tasks.insert(task.id(), task);
        }
        Self { tasks }
    }

    pub fn task(&self, id: &str) -> Option<Arc<dyn CleanerTask>> {
        self.tasks.get(id).cloned()
    }

    pub fn task_ids(&self) -> Vec<&'static str> {
        let mut ids: Vec<&'static str> = self.tasks.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Starts a task from a JSON request. Recognised top-level keys:
    /// `root`, `workers`, `max_depth`; everything else lands in `options`.
    pub fn start_json(&self, task_id: &str, request_json: &str) -> Result<(), String> {
        let Some(task) = self.task(task_id) else {
            return Err(format!("未知任务：{}", task_id));
        };
        let value: Value = if request_json.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(request_json).map_err(|e| format!("请求 JSON 解析失败：{}", e))?
        };
        let request = ScanRequest {
            root: value.get("root").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            workers: value.get("workers").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
            max_depth: value.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(32) as usize,
            options: value,
        };
        if task.start(request, None) {
            Ok(())
        } else {
            Err("任务正忙，请稍候再试".to_string())
        }
    }

    pub fn cancel(&self, task_id: &str) -> bool {
        match self.task(task_id) {
            Some(task) => {
                task.cancel();
                true
            }
            None => false,
        }
    }
}
