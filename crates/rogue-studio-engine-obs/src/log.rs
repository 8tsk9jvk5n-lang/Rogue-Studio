//! Routes libobs log output into `tracing`, through the redaction filter.
//!
//! libobs calls the handler with a C `va_list`. On every target we support
//! (x86_64 System V, x86_64 Windows, aarch64 Apple) a `va_list` function
//! parameter is passed as a single pointer-sized value, so it can be handed
//! straight to `vsnprintf` as an opaque pointer. (aarch64 Linux passes it
//! differently; that target is not supported.)

use std::ffi::{CStr, c_char, c_int, c_void};

use rogue_studio_core::redact::sanitize;

use crate::ffi::{LOG_ERROR, LOG_INFO, LOG_WARNING};

// MSVC moved vsnprintf into this import library; MinGW exports it from msvcrt.
#[cfg_attr(all(windows, target_env = "msvc"), link(name = "legacy_stdio_definitions"))]
unsafe extern "C" {
    fn vsnprintf(buf: *mut c_char, size: usize, fmt: *const c_char, args: *mut c_void) -> c_int;
}

pub unsafe extern "C" fn handler(level: c_int, msg: *const c_char, args: *mut c_void, _param: *mut c_void) {
    if msg.is_null() {
        return;
    }
    let mut buf = [0 as c_char; 4096];
    // SAFETY: buf is valid for its length; msg/args come from libobs as a
    // matching format string and argument list.
    let text = unsafe {
        let n = vsnprintf(buf.as_mut_ptr(), buf.len(), msg, args);
        if n < 0 {
            return;
        }
        CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
    };
    let text = sanitize(text.trim_end());
    if text.is_empty() {
        return;
    }
    match level {
        l if l <= LOG_ERROR => tracing::error!(target: "libobs", "{text}"),
        l if l <= LOG_WARNING => tracing::warn!(target: "libobs", "{text}"),
        l if l <= LOG_INFO => tracing::info!(target: "libobs", "{text}"),
        _ => tracing::debug!(target: "libobs", "{text}"),
    }
}
