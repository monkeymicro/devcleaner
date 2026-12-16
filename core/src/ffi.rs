//! C ABI exported by the cdylib. All strings are UTF-8.

use crate::engine::Engine;
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Opaque engine handle. Tasks are addressed by their stable string id
/// (`directory_scan`, `dev_cache`, `installers`, `duplicates`, `trash`,
/// `run_command`). Events are queued inside the engine and pulled with
/// `dc_engine_poll*`.
#[repr(C)]
pub struct DcEngine {
    inner: Engine,
}

unsafe fn cstr_to_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    CStr::from_ptr(ptr).to_str().ok().map(|s| s.to_owned())
}

fn leak_cstring(text: String) -> *mut c_char {
    CString::new(text).unwrap_or_else(|_| CString::new("").unwrap()).into_raw()
}

#[no_mangle]
pub extern "C" fn dc_version() -> *const c_char {
    static VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");
    VERSION.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn dc_default_scan_root() -> *const c_char {
    thread_local! {
        static ROOT: CString = CString::new(crate::default_scan_root()).unwrap_or_else(|_| CString::new(".").unwrap());
    }
    ROOT.with(|r| r.as_ptr())
}

#[no_mangle]
pub extern "C" fn dc_is_protected_path(utf8_path: *const c_char) -> i32 {
    catch_unwind(|| match unsafe { cstr_to_string(utf8_path) } {
        Some(p) => i32::from(crate::is_protected_path(&p)),
        None => 1,
    })
    .unwrap_or(1)
}

#[no_mangle]
pub extern "C" fn dc_is_link_like(utf8_path: *const c_char) -> i32 {
    catch_unwind(|| match unsafe { cstr_to_string(utf8_path) } {
        Some(p) => i32::from(crate::is_link_like(std::path::Path::new(&p))),
        None => 0,
    })
    .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn dc_engine_create() -> *mut DcEngine {
    catch_unwind(|| Box::into_raw(Box::new(DcEngine { inner: Engine::new() }))).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn dc_engine_destroy(engine: *mut DcEngine) {
    if engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        drop(Box::from_raw(engine));
    }));
}

/// Returns 0 on success, 1 invalid arguments, 2 task busy, 3 internal error.
#[no_mangle]
pub extern "C" fn dc_engine_start(engine: *mut DcEngine, task_id: *const c_char, request_json: *const c_char) -> i32 {
    if engine.is_null() {
        return 1;
    }
    let (Some(task_id), Some(request)) = (unsafe { cstr_to_string(task_id) }, unsafe { cstr_to_string(request_json) })
    else {
        return 1;
    };
    match catch_unwind(AssertUnwindSafe(|| unsafe { &*engine }.inner.start_json(&task_id, &request))) {
        Ok(Ok(())) => 0,
        Ok(Err(message)) => {
            if message.contains("正忙") {
                2
            } else {
                1
            }
        }
        Err(_) => 3,
    }
}

#[no_mangle]
pub extern "C" fn dc_engine_cancel(engine: *mut DcEngine, task_id: *const c_char) -> i32 {
    if engine.is_null() {
        return 1;
    }
    let Some(task_id) = (unsafe { cstr_to_string(task_id) }) else { return 1 };
    match catch_unwind(AssertUnwindSafe(|| unsafe { &*engine }.inner.cancel(&task_id))) {
        Ok(true) => 0,
        _ => 1,
    }
}

#[no_mangle]
pub extern "C" fn dc_engine_running(engine: *mut DcEngine, task_id: *const c_char) -> i32 {
    if engine.is_null() {
        return 0;
    }
    let Some(task_id) = (unsafe { cstr_to_string(task_id) }) else { return 0 };
    catch_unwind(AssertUnwindSafe(|| {
        unsafe { &*engine }
            .inner
            .task(&task_id)
            .map(|t| i32::from(t.running()))
            .unwrap_or(0)
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn dc_engine_poll(engine: *mut DcEngine, task_id: *const c_char) -> *mut c_char {
    let text = poll_inner(engine, task_id, 0);
    leak_cstring(text)
}

#[no_mangle]
pub extern "C" fn dc_engine_poll_wait(engine: *mut DcEngine, task_id: *const c_char, timeout_ms: i32) -> *mut c_char {
    let text = poll_inner(engine, task_id, timeout_ms.max(0) as u64);
    leak_cstring(text)
}

fn poll_inner(engine: *mut DcEngine, task_id: *const c_char, timeout_ms: u64) -> String {
    if engine.is_null() {
        return String::new();
    }
    let Some(task_id) = (unsafe { cstr_to_string(task_id) }) else { return String::new() };
    catch_unwind(AssertUnwindSafe(|| {
        let engine = unsafe { &*engine };
        match engine.inner.task(&task_id) {
            Some(task) => {
                if timeout_ms > 0 {
                    task.poll_wait(timeout_ms)
                } else {
                    task.poll()
                }
            }
            None => String::new(),
        }
    }))
    .unwrap_or_default()
}

/// JSON array of mounted drives / filesystems (path, name, label, fs, kind,
/// total, free). Release the returned string with `dc_free`.
#[no_mangle]
pub extern "C" fn dc_list_drives() -> *mut c_char {
    let text = catch_unwind(|| {
        let drives = crate::platform::list_drives();
        serde_json::to_string(&drives).unwrap_or_else(|_| "[]".to_string())
    })
    .unwrap_or_else(|_| "[]".to_string());
    leak_cstring(text)
}

/// Absolute path of the operations log file (UTF-8). Valid until the next
/// call on the same thread.
#[no_mangle]
pub extern "C" fn dc_operation_log_path() -> *const c_char {
    thread_local! {
        static PATH: CString = CString::new(crate::oplog::log_path().to_string_lossy().to_string())
            .unwrap_or_else(|_| CString::new("").unwrap());
    }
    PATH.with(|p| p.as_ptr())
}

#[no_mangle]
pub extern "C" fn dc_free(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        drop(CString::from_raw(ptr));
    }
}
