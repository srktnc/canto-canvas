//! glTF import, animation and drawing independent of a windowing toolkit.
//! Load a model with [`model::load`], construct a [`viewer::Viewer`] with the
//! host device, and draw into the host's render target.
pub mod gizmo;
pub mod material;
pub mod model;
pub mod rig;
pub mod viewer;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cfg(test)]
fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../integrations/glfw")
        .join(name)
}
