//! Build this cdylib with the Android NDK for a NativeActivity host.
#[cfg(target_os = "android")]
#[path = "main.rs"]
mod orbit;
