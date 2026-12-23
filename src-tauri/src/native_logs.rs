//! whisper.cpp, llama.cpp, its audio front end (`mtmd`) and their ggml print to stderr by default,
//! and `mtmd`'s debug lines include the prompt, which carries the latest transcript text. Only
//! errors are kept.

use std::ffi::{c_char, c_uint, c_void, CStr};
use std::sync::Once;

/// `GGML_LOG_LEVEL_ERROR` in ggml.h.
const ERROR_LEVEL: c_uint = 4;

type NativeLogCallback = unsafe extern "C" fn(c_uint, *const c_char, *mut c_void);

// Declared by hand: llama-cpp-2 has no wrapper for the `mtmd` logger.
extern "C" {
    fn llama_log_set(callback: Option<NativeLogCallback>, user_data: *mut c_void);
    #[cfg(target_os = "macos")]
    fn mtmd_helper_log_set(callback: Option<NativeLogCallback>, user_data: *mut c_void);
}

/// Routes whisper.cpp's logging through the app's logger. Call it before each use.
pub(crate) fn relay_whisper() {
    static INSTALLED: Once = Once::new();
    // SAFETY: the setter only stores the pointer to a static function that
    // ignores `user_data`. It also covers whisper.cpp's own copy of ggml.
    INSTALLED.call_once(|| unsafe {
        whisper_rs::set_log_callback(Some(relay), std::ptr::null_mut());
    });
}

/// The same for llama.cpp. Process-wide; safe to repeat.
pub(crate) fn relay_llama() {
    // SAFETY: each setter only stores the pointer to a static function that
    // ignores `user_data`. `llama_log_set` also covers llama.cpp's ggml.
    unsafe {
        llama_log_set(Some(relay), std::ptr::null_mut());
        #[cfg(target_os = "macos")]
        mtmd_helper_log_set(Some(relay), std::ptr::null_mut());
    }
}

unsafe extern "C" fn relay(level: c_uint, text: *const c_char, _user_data: *mut c_void) {
    if text.is_null() {
        return;
    }
    // SAFETY: the native side passes a NUL-terminated string valid for this call.
    let text = unsafe { CStr::from_ptr(text) };
    if let Some(message) = relayed(level, &text.to_string_lossy()) {
        log::error!(target: "native", "{message}");
    }
}

fn relayed(level: c_uint, text: &str) -> Option<String> {
    (level == ERROR_LEVEL).then(|| text.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_native_errors_reach_the_app_log() {
        // Levels from ggml.h: none, debug, info, warn, continuation.
        for level in [0, 1, 2, 3, 5] {
            assert_eq!(relayed(level, "add_text: spoken words\n"), None, "{level}");
        }
        assert_eq!(
            relayed(ERROR_LEVEL, "failed to load\n").as_deref(),
            Some("failed to load")
        );
    }
}
