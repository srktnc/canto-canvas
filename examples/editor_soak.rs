//! Repeatedly create, scroll, edit and drop multiple editors on a single canvas.
//! Use --features profiling for backend resource counts. Durations are not benchmark data.
use canto_canvas::{
    editor::Editor,
    paint::{Canvas, Rect},
    window::Gpu,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Count;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
#[global_allocator]
static ALLOCATOR: Count = Count;
// SAFETY: Each request is forwarded to System unmodified. The counters
// neither allocate nor access the returned memory.
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: The caller provides a valid allocation layout.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            LIVE.fetch_add(layout.size(), Relaxed);
            ALLOCATIONS.fetch_add(1, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        // SAFETY: This allocator only returns allocations from System.
        unsafe { System.dealloc(p, layout) }
    }
}
fn main() {
    let cycles = std::env::args()
        .nth(1)
        .map(|v| v.parse::<usize>().unwrap())
        .unwrap_or(10);
    assert!((1..=1000).contains(&cycles));
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let t = canto_canvas::shader::viewport(&gpu, &mut c, "soak", 1280, 768).unwrap();
    let text = "let title = 123; // document\n".repeat(10000);
    println!(
        "cycle,editors,live_rust_bytes,rust_allocations,known_surface_bytes,backend_buffers,backend_textures"
    );
    let mut last = ALLOCATIONS.load(Relaxed);
    for cycle in 0..cycles {
        let mut editors: Vec<_> = (0..4).map(|_| Editor::new(&text, true)).collect();
        for frame in 0..=121 {
            if frame == 120 {
                editors.clear();
            }
            c.frame(&gpu, &t, 1., |c, _| {
                for (i, editor) in editors.iter_mut().enumerate() {
                    if frame % 2 == 0 {
                        editor.document.insert("ü")
                    } else {
                        editor.document.delete(false)
                    }
                    editor.scroll_to_y((frame * 24) as f32);
                    editor.line_numbers = true;
                    editor.draw(
                        c,
                        Rect::new((i % 2 * 640) as f32, (i / 2 * 384) as f32, 640., 384.),
                    );
                    if frame > 1 {
                        assert_eq!(editor.painted_rows(), 1);
                    }
                }
            });
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            if matches!(frame, 119 | 121) {
                #[cfg(feature = "profiling")]
                let counts = {
                    let h = gpu.device.get_internal_counters().hal;
                    (h.buffers.read(), h.textures.read())
                };
                #[cfg(not(feature = "profiling"))]
                let counts = (-1, -1);
                let now = ALLOCATIONS.load(Relaxed);
                println!(
                    "{cycle},{},{},{},{},{},{}",
                    editors.len(),
                    LIVE.load(Relaxed),
                    now - last,
                    editors.len() * 640 * 384 * 4,
                    counts.0,
                    counts.1
                );
                last = now;
            }
        }
    }
}
