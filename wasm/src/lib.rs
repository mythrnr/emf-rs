#![no_std]

extern crate alloc;

use alloc::string::{String, ToString};

use wasm_bindgen::prelude::*;

/// Converts EMF binary data to an SVG string.
///
/// # Arguments
///
/// - `buf` - Byte array of a EMF file
///
/// # Returns
///
/// - SVG string (UTF-8)
///
/// # Errors
///
/// - On failure, returns a JsValue containing error details
///
/// # Example
///
/// ```js
/// import { convertEmf2Svg } from "emf-wasm";
///
/// // svg is a string containing SVG data
/// const svg = convertEmf2Svg(emfBytes);
/// ```
#[wasm_bindgen(js_name = convertEmf2Svg)]
pub fn convert_emf_to_svg(buf: &[u8]) -> Result<String, JsValue> {
    // When the `console_error_panic_hook` feature is enabled, we can call
    // the `set_panic_hook` function at least once during
    // initialization, and then we will get better error messages if
    // our code ever panics.
    //
    // For more details see
    // https://github.com/rustwasm/console_error_panic_hook#readme
    #[cfg(feature = "console_error_panic_hook")]
    console_error_panic_hook::set_once();

    set_log_level("info")?;

    let output = emf_core::converter::convert_to_svg(buf)
        .map_err(|err| JsValue::from(err.to_string()))?;

    Ok(String::from_utf8_lossy(&output).to_string())
}

/// Sets the log level (only when the `tracing` feature is enabled).
///
/// Only the first level takes effect, and a conversion sets "info" when
/// none has been set.
///
/// # Arguments
///
/// - `level` - "error", "warn", "info", "debug" or "trace"
///
/// # Errors
///
/// - On an unknown level, returns a JsValue containing error details
///
/// # Example
///
/// ```js
/// import { setLogLevel } from "emf-wasm";
/// setLogLevel("debug");
/// // Now debug logs will be shown in the browser console (if tracing feature is enabled)
/// ```
#[cfg(feature = "tracing")]
#[wasm_bindgen(js_name = setLogLevel)]
pub fn set_log_level(level: &str) -> Result<(), JsValue> {
    static INITIALIZED: core::sync::atomic::AtomicBool =
        core::sync::atomic::AtomicBool::new(false);

    let config = tracing_wasm::WASMLayerConfigBuilder::new()
        .set_max_level(level.parse().map_err(|_| {
            JsValue::from(alloc::format!("unknown log level: {level}"))
        })?)
        .build();

    if !INITIALIZED.swap(true, core::sync::atomic::Ordering::AcqRel) {
        tracing_wasm::set_as_global_default_with_config(config);
    }

    Ok(())
}

/// Sets the log level (no-op if `tracing` feature is disabled).
///
/// # Errors
///
/// - Never, the signature matches the one with the `tracing` feature
#[cfg(not(feature = "tracing"))]
#[wasm_bindgen(js_name = setLogLevel)]
pub fn set_log_level(_: &str) -> Result<(), JsValue> {
    Ok(())
}

#[cfg(all(test, feature = "tracing", target_arch = "wasm32"))]
mod tests {
    use wasm_bindgen_test::wasm_bindgen_test;

    use super::set_log_level;

    #[wasm_bindgen_test]
    fn an_unknown_log_level_is_an_error() {
        let error = set_log_level("verbose").unwrap_err();

        assert_eq!(
            error.as_string().as_deref(),
            Some("unknown log level: verbose"),
        );
        // The rejected level must not count as the first one.
        assert!(set_log_level("warn").is_ok());
    }
}
