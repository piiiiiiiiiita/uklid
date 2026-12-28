use crate::scan::{self, Report};
use std::{
    ffi::{c_char, CStr, CString},
    path::PathBuf,
    sync::{atomic::Ordering::Relaxed, Mutex},
};

static CURRENT: Mutex<Option<Report>> = Mutex::new(None);

fn owned(s: String) -> *mut c_char {
    CString::new(s).map_or(std::ptr::null_mut(), CString::into_raw)
}

#[no_mangle]
pub extern "C" fn uklid_progress() -> u64 {
    scan::COUNT.load(Relaxed)
}

#[no_mangle]
pub extern "C" fn uklid_cancel() {
    scan::CANCEL.store(true, Relaxed);
}

#[no_mangle]
pub extern "C" fn uklid_begin() {
    scan::CANCEL.store(false, Relaxed);
    scan::COUNT.store(0, Relaxed);
}

// Call with a UTF-8 string (empty for the default scope). The caller frees each result once.
#[no_mangle]
pub unsafe extern "C" fn uklid_scan(path: *const c_char) -> *mut c_char {
    if path.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(|| {
        let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
        *current = None;
        let Ok(s) = CStr::from_ptr(path).to_str() else {
            return std::ptr::null_mut();
        };
        match scan::scan(if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }) {
            Ok(report) => {
                let Ok(json) = serde_json::to_string(&report) else {
                    return std::ptr::null_mut();
                };
                *current = Some(report);
                owned(json)
            }
            Err(error) => owned(serde_json::json!({"error":error}).to_string()),
        }
    })
    .unwrap_or(std::ptr::null_mut())
}

#[cfg(not(target_os = "ios"))]
fn report_action(
    action: impl FnOnce(&mut Report) -> Result<serde_json::Value, &'static str>,
) -> *mut c_char {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
        let result = current
            .as_mut()
            .ok_or("Nejdřív spusťte nový sken.")
            .and_then(action);
        owned(
            result
                .unwrap_or_else(|error| serde_json::json!({"error":error}))
                .to_string(),
        )
    }))
    .unwrap_or(std::ptr::null_mut())
}

// Only numeric scan IDs cross the preview boundary. Each preview invalidates its predecessor.
#[cfg(target_os = "macos")]
#[no_mangle]
pub unsafe extern "C" fn uklid_brew_preview(ids: *const c_char) -> *mut c_char {
    report_action(|report| {
        report.brew_plan = None;
        if ids.is_null() {
            return Err("Neplatný výběr.");
        }
        let ids: Vec<u64> = serde_json::from_slice(CStr::from_ptr(ids).to_bytes())
            .map_err(|_| "Neplatný výběr.")?;
        crate::inventory::brew::preview(report, &ids)
    })
}

#[cfg(target_os = "macos")]
#[no_mangle]
pub extern "C" fn uklid_brew_uninstall(confirmed: u64) -> *mut c_char {
    report_action(|report| {
        let (token, plan) = report.brew_plan.take().ok_or("Výběr už neplatí.")?;
        if token != confirmed {
            return Err("Výběr se změnil.");
        }
        plan.execute()
    })
}

#[cfg(not(target_os = "ios"))]
#[no_mangle]
pub unsafe extern "C" fn uklid_docker_preview(ids: *const c_char) -> *mut c_char {
    report_action(|report| {
        report.docker_plan = None;
        if ids.is_null() {
            return Err("Neplatný výběr Dockeru.");
        }
        let ids: Vec<u64> = serde_json::from_slice(CStr::from_ptr(ids).to_bytes())
            .map_err(|_| "Neplatný výběr Dockeru.")?;
        crate::inventory::docker::preview(report, &ids)
    })
}

#[cfg(not(target_os = "ios"))]
#[no_mangle]
pub extern "C" fn uklid_docker_remove(confirmed: u64) -> *mut c_char {
    report_action(|report| {
        let (token, plan) = report
            .docker_plan
            .take()
            .ok_or("Výběr Dockeru už neplatí.")?;
        if token != confirmed {
            return Err("Výběr Dockeru se změnil.");
        }
        plan.execute()
    })
}

#[cfg(not(target_os = "ios"))]
#[no_mangle]
pub unsafe extern "C" fn uklid_sdk_preview(ids: *const c_char) -> *mut c_char {
    report_action(|report| {
        report.sdk_plan = None;
        if ids.is_null() {
            return Err("Neplatný výběr SDK.");
        }
        let ids: Vec<u64> = serde_json::from_slice(CStr::from_ptr(ids).to_bytes())
            .map_err(|_| "Neplatný výběr SDK.")?;
        crate::inventory::sdk::preview(report, &ids)
    })
}

#[cfg(not(target_os = "ios"))]
#[no_mangle]
pub extern "C" fn uklid_sdk_remove(
    confirmed: u64,
    recycle: Option<crate::inventory::sdk::Recycle>,
) -> *mut c_char {
    report_action(|report| {
        let (token, plan) = report.sdk_plan.take().ok_or("Výběr SDK už neplatí.")?;
        if token != confirmed {
            return Err("Výběr SDK se změnil.");
        }
        plan.execute(recycle)
    })
}

// A selection is single-use and scoped to the most recent completed scan.
// No path provided by the UI can become a removal target.
#[no_mangle]
pub extern "C" fn uklid_take(id: u64) -> *mut c_char {
    std::panic::catch_unwind(|| {
        let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = current.as_mut() {
            if let Some(index) = r.candidates.iter().position(|c| c.id == id) {
                let c = r.candidates.swap_remove(index);
                if c.unchanged() {
                    if let Ok(s) = c.path.into_os_string().into_string() {
                        return owned(s);
                    }
                }
            }
        }
        std::ptr::null_mut()
    })
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn uklid_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}
