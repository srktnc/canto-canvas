//! Decode and upload up to 120 frames of the local video supplied on the command line.
use canto_canvas::{
    paint::Canvas,
    shader::{Video, viewport},
    window::Gpu,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::args_os()
        .nth(1)
        .ok_or("pass a local video path")?;
    let mut video = Video::open(std::path::Path::new(&file), [640, 360])?;
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut canvas, "clip", 640, 360)?;
    let mut n = 0;
    while n < 120 && video.upload_next(&gpu, &target)? {
        gpu.queue.submit([]);
        n += 1;
    }
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    println!("Uploaded {n} frames");
    Ok(())
}
