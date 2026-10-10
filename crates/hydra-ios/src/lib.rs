//! Hydra inside the HydraFE app: the table, every character's session and
//! the web page, run on the phone and served to it alone, through a few C
//! calls (`include/hydra.h`) the app makes from Swift.
//!
//! - `hydra_start(data_dir)`: start Hydra (once), its data under the app's
//!   folder, and answer `{"url": ...}` once its page is served on
//!   `127.0.0.1`, or `{"error": ...}`.
//! - `hydra_stop()`: quit every character in order and stop.
//! - `hydra_status()`: `{"running": ..., "url": ..., "characters": ...}`.
//! - `hydra_asleep()`, `hydra_awake()`: the app left the screen, or came
//!   back to it (`run`).
//! - `hydra_log_to(log)`: Hydra's messages handed to the app line by line.
//! - `hydra_string_free(s)`: a string these returned, given back.
//!
//! Each string returned is Hydra's own; the app copies it and gives it back
//! once. No call panics across the boundary: what fails is said in JSON.
//!
//! No Lich runs on a phone (`hydra-table` without `lich`), and no window
//! is drawn: the page is the phone's frontend.

#![expect(
    unsafe_code,
    reason = "the C calls the app makes, and the standard error handed to it"
)]

use std::ffi::{CStr, CString, c_char};

mod log;
mod run;

/// `text` as a string Hydra owns until the app gives it back. JSON has no
/// NUL in it; one would give NULL rather than a panic.
fn to_c(text: &str) -> *mut c_char {
    CString::new(text).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// Start Hydra with what it keeps under `data_dir`, and answer where its
/// page is.
///
/// # Safety
///
/// `data_dir` is NULL or a NUL-terminated UTF-8 C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydra_start(data_dir: *const c_char) -> *mut c_char {
    if data_dir.is_null() {
        return to_c(&serde_json::json!({ "error": "no data folder was given" }).to_string());
    }
    // SAFETY: the caller gives a NUL-terminated C string, as the header says.
    let dir = unsafe { CStr::from_ptr(data_dir) };
    let answer = match dir.to_str() {
        Ok(dir) => match run::start(std::path::Path::new(dir)) {
            Ok(url) => serde_json::json!({ "url": url }),
            Err(why) => serde_json::json!({ "error": why }),
        },
        Err(why) => serde_json::json!({ "error": format!("the data folder is not UTF-8: {why}") }),
    };
    to_c(&answer.to_string())
}

/// Quit every character in order and stop Hydra.
#[unsafe(no_mangle)]
pub extern "C" fn hydra_stop() {
    run::stop();
}

/// Whether Hydra runs, where its page is, and how many characters play.
#[unsafe(no_mangle)]
pub extern "C" fn hydra_status() -> *mut c_char {
    to_c(&run::status().to_string())
}

/// The app is leaving the screen.
#[unsafe(no_mangle)]
pub extern "C" fn hydra_asleep() {
    run::asleep();
}

/// The app is on the screen again.
#[unsafe(no_mangle)]
pub extern "C" fn hydra_awake() {
    run::awake();
}

/// Hand each line Hydra writes to its standard error to `log`.
#[unsafe(no_mangle)]
pub extern "C" fn hydra_log_to(log: Option<extern "C" fn(*const c_char)>) {
    if let Some(log) = log {
        log::hand_to(log);
    }
}

/// Give back a string one of these calls returned.
///
/// # Safety
///
/// `text` is NULL, or a string a `hydra_` call returned and not yet given
/// back; it is not used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hydra_string_free(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: it came from `CString::into_raw` in `to_c`, once.
        drop(unsafe { CString::from_raw(text) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text`, read and given back, as the app does.
    fn read(text: *mut c_char) -> serde_json::Value {
        assert!(!text.is_null());
        // SAFETY: a string `to_c` made.
        let said = unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned();
        // SAFETY: given back once.
        unsafe { hydra_string_free(text) };
        serde_json::from_str(&said).unwrap()
    }

    /// No data folder is said as an error, not a crash.
    #[test]
    fn no_data_folder_is_an_error() {
        // SAFETY: NULL is allowed.
        let said = read(unsafe { hydra_start(std::ptr::null()) });
        assert!(said["error"].is_string(), "{said}");
    }

    /// Started, Hydra serves its page to this device with its pairing, and
    /// says so; a second start answers the same; stopped, it is not running.
    #[test]
    fn hydra_starts_serves_its_page_here_and_stops() {
        let dir = std::env::temp_dir().join(format!("hydra-ios-{}", std::process::id()));
        let path = CString::new(dir.to_string_lossy().as_bytes()).unwrap();
        // SAFETY: a NUL-terminated string.
        let started = read(unsafe { hydra_start(path.as_ptr()) });
        let url = started["url"].as_str().unwrap_or_default().to_owned();
        assert!(url.starts_with("http://127.0.0.1:"), "{started}");
        assert!(url.contains("/#pairing="), "{started}");
        // SAFETY: as above.
        let again = read(unsafe { hydra_start(path.as_ptr()) });
        assert_eq!(again["url"], url.as_str(), "the same Hydra");
        let status = read(hydra_status());
        assert_eq!(status["running"], true, "{status}");
        assert_eq!(status["characters"], 0);
        hydra_asleep();
        hydra_awake();
        hydra_stop();
        assert_eq!(read(hydra_status())["running"], false);
        let _ = std::fs::remove_dir_all(dir);
    }
}
