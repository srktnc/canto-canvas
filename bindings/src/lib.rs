//! Versioned, single-call C ABI. No application or allocator handles cross calls.
use base64::{Engine, engine::general_purpose::STANDARD};
use canto_canvas::ui::{Action, Pointer, Ui};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    panic::catch_unwind,
    time::Duration,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    ui: String,
    #[serde(default)]
    css: String,
    width: u32,
    height: u32,
    #[serde(default)]
    elapsed_ms: u64,
    #[serde(default)]
    click: Option<[f32; 2]>,
    #[serde(default)]
    png: bool,
}
fn evaluate(input: &str) -> Result<Value, String> {
    if input.len() > 1024 * 1024 {
        return Err("request exceeds 1 MiB".into());
    }
    let r: Request = serde_json::from_str(input).map_err(|e| e.to_string())?;
    if r.width.min(r.height) == 0
        || r.width.max(r.height) > 8192
        || u64::from(r.width) * u64::from(r.height) > 16_777_216
    {
        return Err("invalid viewport".into());
    }
    let doc = roxmltree::Document::parse(&r.ui).map_err(|e| e.to_string())?;
    if doc.descendants().count() > 8192 || doc.descendants().any(|n| n.ancestors().count() > 64) {
        return Err("view too large".into());
    }
    let mut ui = Ui::parse(&r.ui, &r.css)?;
    ui.try_layout(r.width as f32, r.height as f32)?;
    let action = if let Some([x, y]) = r.click {
        ui.pointer(x, y, Pointer::Down);
        match ui.pointer(x, y, Pointer::Up) {
            Some(Action::Click(id)) => json!({"click":id}),
            Some(Action::Slide(id, v)) => json!({"slide":id,"value":v}),
            None => Value::Null,
        }
    } else {
        Value::Null
    };
    let png = if r.png {
        Some(STANDARD.encode(ui.software_png(
            r.width,
            r.height,
            1.,
            Duration::from_millis(r.elapsed_ms),
        )?))
    } else {
        None
    };
    let nodes: Vec<_> = ui
        .elements()
        .iter()
        .map(|e| {
            let b = e.bounds;
            json!({"tag":e.tag,"id":e.id,"bounds":[b.x,b.y,b.w,b.h]})
        })
        .collect();
    Ok(json!({"nodes":nodes,"action":action,"png":png}))
}
pub fn request(input: &str) -> String {
    match catch_unwind(|| evaluate(input)) {
        Ok(Ok(data)) => data,
        Ok(Err(message)) => json!({"error":message}),
        Err(_) => json!({"error":"render failed"}),
    }
    .to_string()
}
/// # Safety
/// Pass a valid immutable NUL-terminated UTF-8 request for the duration of this call.
/// Free the returned string exactly once with canto_free_v1.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn canto_request_v1(input: *const c_char) -> *mut c_char {
    if input.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: the caller supplies a valid C string as required above.
    let Ok(input) = unsafe { CStr::from_ptr(input) }.to_str() else {
        return std::ptr::null_mut();
    };
    CString::new(request(input)).map_or(std::ptr::null_mut(), CString::into_raw)
}
/// # Safety
/// Pass null or an unmodified live pointer returned by canto_request_v1.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn canto_free_v1(output: *mut c_char) {
    if !output.is_null() {
        // SAFETY: ownership of an allocation made by CString::into_raw is returned.
        drop(unsafe { CString::from_raw(output) })
    }
}
#[test]
fn layout_click_and_errors() {
    let data: Value = serde_json::from_str(&request(include_str!("../sample.json"))).unwrap();
    assert_eq!(data["action"]["click"], "start");
    assert!(data["png"].as_str().unwrap().starts_with("iVBOR"));
    assert!(request("{}").contains("error"));
}
