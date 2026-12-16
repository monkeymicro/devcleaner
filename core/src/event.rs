//! Shared NDJSON event queue used by every cleanup task.

use crate::task::EventSink;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

const MAX_EVENT_QUEUE: usize = 4096;

#[derive(Default)]
struct QueueState {
    events: VecDeque<String>,
    sink: Option<EventSink>,
}

pub struct EventQueue {
    state: Mutex<QueueState>,
    cv: Condvar,
}

impl Default for EventQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl EventQueue {
    pub fn new() -> Self {
        Self { state: Mutex::new(QueueState::default()), cv: Condvar::new() }
    }

    /// Clears pending events and installs an optional push sink.
    pub fn reset(&self, sink: Option<EventSink>) {
        let mut st = self.state.lock().unwrap();
        st.events.clear();
        st.sink = sink;
    }

    pub fn emit(&self, line: String) {
        let sink = {
            let mut st = self.state.lock().unwrap();
            if st.events.len() >= MAX_EVENT_QUEUE {
                st.events.pop_front();
            }
            st.events.push_back(line.clone());
            self.cv.notify_all();
            st.sink.clone()
        };
        if let Some(cb) = sink {
            cb(line);
        }
    }

    pub fn emit_json<T: Serialize>(&self, value: &T) {
        match serde_json::to_string(value) {
            Ok(line) => self.emit(line),
            Err(_) => self.emit("{\"type\":\"error\",\"message\":\"事件序列化失败\"}".to_string()),
        }
    }

    pub fn poll(&self) -> String {
        let mut st = self.state.lock().unwrap();
        let mut out = String::new();
        while let Some(line) = st.events.pop_front() {
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    pub fn poll_wait(&self, timeout_ms: u64, running: &AtomicBool) -> String {
        {
            let st = self.state.lock().unwrap();
            if st.events.is_empty() && running.load(Ordering::SeqCst) && timeout_ms > 0 {
                let _ = self.cv.wait_timeout(st, Duration::from_millis(timeout_ms)).unwrap();
            }
        }
        self.poll()
    }

    /// Blocks until `running` is false and the queue is drained.
    pub fn drain(&self, running: &AtomicBool) -> String {
        let mut out = String::new();
        loop {
            out.push_str(&self.poll_wait(50, running));
            if !running.load(Ordering::SeqCst) {
                out.push_str(&self.poll());
                break;
            }
        }
        out
    }

    pub fn notify(&self) {
        self.cv.notify_all();
    }
}
