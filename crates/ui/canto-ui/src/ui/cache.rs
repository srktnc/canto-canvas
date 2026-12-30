//! An offscreen target retained across frames. Never rely on the contents of a swapchain image.
use super::*;
use crate::window::Gpu;

#[derive(Debug, Default, PartialEq, Clone, Copy)]
pub enum Damage {
    #[default]
    Clean,
    Full,
    Region {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    },
}

fn bounds(el: &Element, matrix: Transform2D) -> Rect {
    let r = el.bounds;
    let (x, y) = r.center();
    let (x, y) = matrix.transform_point(x, y);
    let [a, b, c, d, _, _] = matrix.0;
    let w = a.abs() * r.w + c.abs() * r.h + 4.;
    let h = b.abs() * r.w + d.abs() * r.h + 4.;
    Rect::new(x - w / 2., y - h / 2., w, h)
}
impl Damage {
    fn include(self, r: Rect) -> Self {
        match self {
            Self::Full => self,
            Self::Clean => Self::Region {
                x: r.x,
                y: r.y,
                width: r.w,
                height: r.h,
            },
            Self::Region {
                x,
                y,
                width,
                height,
            } => {
                let (left, top) = (x.min(r.x), y.min(r.y));
                Self::Region {
                    x: left,
                    y: top,
                    width: (x + width).max(r.x + r.w) - left,
                    height: (y + height).max(r.y + r.h) - top,
                }
            }
        }
    }
}

/// Retains a single GPU texture and dirty bounds for simple CSS animations.
/// Create one per logical surface. Filters and dynamic image resources require a
/// full redraw. Use Canvas::frame for custom draw callbacks.
#[derive(Default)]
pub struct SurfaceCache {
    target: Option<wgpu::Texture>,
    revision: u64,
    scale: f32,
    previous: Vec<(Visual, Transform2D)>,
    dynamic_content: bool,
    full_on_change: bool,
}
impl SurfaceCache {
    pub fn texture(&self) -> Option<&wgpu::Texture> {
        self.target.as_ref()
    }
    pub fn invalidate(&mut self) {
        self.revision = 0;
    }
    /// Size in physical pixels. Frame time is absolute, as for Ui::draw_at.
    pub fn render(
        &mut self,
        gpu: &Gpu,
        c: &mut Canvas,
        ui: &mut Ui,
        size: [u32; 2],
        scale: f32,
        elapsed: Duration,
    ) -> Result<Damage, String> {
        let [w, h] = size;
        let limit = gpu.device.limits().max_texture_dimension_2d;
        if w.min(h) == 0 || w.max(h) > limit || !scale.is_finite() || scale <= 0. {
            return Err("invalid surface size or scale".into());
        }
        if ui.revision != self.revision && ui.elements.iter().any(|e| e.tag == "Canvas") {
            return Err("Use Canvas::frame for custom drawing".into());
        }
        ui.try_layout(w as f32 / scale, h as f32 / scale)?;
        if self
            .target
            .as_ref()
            .is_none_or(|t| t.width() != w || t.height() != h)
        {
            self.target = Some(gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Canto cached view"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }));
            self.invalidate()
        }
        ui.update(elapsed.as_secs_f64());
        let mut damage = Damage::Clean;
        if ui.revision != self.revision || scale != self.scale {
            // Filters and clips expand dirty regions, but a static effect
            // has no reason to submit another identical GPU frame.
            self.full_on_change = ui.elements.iter().any(|e| e.style.decoration.isolates());
            self.dynamic_content = ui.paragraphs.values().any(|p| p.has_images())
                || ui.elements.iter().any(|el| {
                    el.style.decoration.samples_images()
                        || matches!(el.tag.as_str(), "Image" | "Viewport3D" | "Slider")
                });
            self.revision = ui.revision;
            self.scale = scale;
            self.previous.clear();
            damage = Damage::Full;
        }
        if self.dynamic_content || ui.scrolling.is_some() {
            damage = Damage::Full
        }
        for (at, &i) in ui.active.iter().enumerate() {
            let e = &ui.elements[i];
            if e.motion.as_ref().is_some_and(Motion::changed_paint) {
                damage = Damage::Full;
            }
            let next = (e.visual, ui.world(i));
            if let Some(prev) = self.previous.get_mut(at) {
                if *prev != next {
                    if !self.full_on_change && e.batch_box().is_some() && prev.0.opacity == 1. {
                        damage = damage.include(bounds(e, prev.1)).include(bounds(e, next.1))
                    } else {
                        damage = Damage::Full
                    }
                    *prev = next;
                }
            } else {
                self.previous.push(next)
            }
        }
        let target = self.target.as_ref().unwrap();
        let draw = |canvas: &mut Canvas, _: Rect| {
            ui.draw_node(0, canvas, &mut |_, _| {}, canvas.can_batch())
        };
        match damage {
            Damage::Full => c.frame(gpu, target, scale, draw),
            Damage::Region {
                x,
                y,
                width,
                height,
            } => c.frame_region(gpu, target, scale, Rect::new(x, y, width, height), draw),
            Damage::Clean => (),
        }
        Ok(damage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a GPU"]
    fn old_and_new_bounds_are_redrawn() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let mut canvas = Canvas::new(&gpu);
        let mut cache = SurfaceCache::default();
        let mut ui=Ui::parse("<Window><Box/></Window>","Window{background:#000000}Box{width:20px;height:20px;background:red;animation:move 1s linear forwards}@keyframes move{to{transform:translateX(60px)}}").unwrap();
        for time in [0, 500, 1000, 1500] {
            let elapsed = Duration::from_millis(time);
            let damage = cache
                .render(&gpu, &mut canvas, &mut ui, [200, 100], 1., elapsed)
                .unwrap();
            if time == 0 {
                assert_eq!(damage, Damage::Full)
            } else if time == 1500 {
                assert_eq!(damage, Damage::Clean)
            } else {
                assert!(matches!(damage, Damage::Region { .. }))
            }
            let px = crate::snapshot::read_rgba(&gpu, cache.texture().unwrap()).unwrap();
            let x = time.min(1000) as usize * 60 / 1000;
            assert_eq!(px[(2000 + x + 10) * 4], 255);
            if x > 0 {
                assert_eq!(px[(2000 + x - 20) * 4], 0)
            }
        }
    }
}

/// Measure independent responsive previews on up to four workers. Each tree
/// stays on its own thread. Layout snapshots follow the input size order.
pub fn layout_previews(
    xml: &str,
    css: &str,
    sizes: &[(f32, f32)],
) -> Result<Vec<Vec<Rect>>, String> {
    if sizes.is_empty() {
        return Ok(Vec::new());
    }
    if sizes
        .iter()
        .any(|&(w, h)| !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0.)
    {
        return Err("invalid preview size".into());
    }
    let n = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    std::thread::scope(|scope| {
        let jobs: Vec<_> = sizes
            .chunks(sizes.len().div_ceil(n))
            .map(|chunk| {
                scope.spawn(move || {
                    let mut ui = Ui::parse(xml, css)?;
                    chunk
                        .iter()
                        .map(|&(w, h)| {
                            ui.try_layout(w, h)?;
                            Ok(ui.elements.iter().map(|el| el.bounds).collect())
                        })
                        .collect::<Result<Vec<Vec<_>>, String>>()
                })
            })
            .collect();
        let mut out = vec![];
        for task in jobs {
            out.extend(task.join().map_err(|_| "layout worker failed")??)
        }
        Ok(out)
    })
}
#[test]
fn parallel_previews_keep_order() {
    let out = layout_previews(
        "<Window><Box/></Window>",
        "Box{width:50%}",
        &[(320., 480.), (1600., 900.), (800., 700.)],
    )
    .unwrap();
    assert_eq!(
        out.iter().map(|v| v[1].w).collect::<Vec<_>>(),
        vec![160., 800., 400.]
    );
}

/// Bounded reuse for hosts with several temporary previews on a single device.
/// Return a cache only after all consumers have stopped sampling its texture.
pub struct SurfacePool {
    idle: std::collections::VecDeque<SurfaceCache>,
    bytes: u64,
    budget: u64,
}
impl SurfacePool {
    pub fn new(budget_bytes: u64) -> Self {
        Self {
            idle: Default::default(),
            bytes: 0,
            budget: budget_bytes,
        }
    }
    /// Apply memory-pressure changes immediately while keeping the newest targets.
    pub fn set_budget(&mut self, bytes: u64) {
        self.budget = bytes;
        while self.bytes > bytes {
            self.bytes -= self.idle.pop_front().unwrap().bytes();
        }
    }
    pub fn resident_bytes(&self) -> u64 {
        self.bytes
    }
    pub fn take(&mut self, size: [u32; 2]) -> SurfaceCache {
        let Some(index) = self
            .idle
            .iter()
            .position(|s| s.texture().is_some_and(|t| [t.width(), t.height()] == size))
        else {
            return SurfaceCache::default();
        };
        let found = self.idle.remove(index).unwrap();
        self.bytes -= found.bytes();
        found
    }
    pub fn recycle(&mut self, mut cache: SurfaceCache) {
        let bytes = cache.bytes();
        if bytes == 0 || bytes > self.budget {
            return;
        }
        while self.idle.len() >= 32 || self.bytes > self.budget - bytes {
            self.bytes -= self.idle.pop_front().unwrap().bytes()
        }
        cache.invalidate();
        cache.previous = Vec::new();
        self.bytes += bytes;
        self.idle.push_back(cache);
    }
}
impl SurfaceCache {
    fn bytes(&self) -> u64 {
        self.texture()
            .map_or(0, |t| u64::from(t.width()) * u64::from(t.height()) * 4)
    }
}
#[test]
#[ignore = "requires a GPU"]
fn recycling_forces_a_fresh_clear_with_bounded_memory() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let mut ui = Ui::parse("<Window/>", "Window{background:red}").unwrap();
    let mut pool = SurfacePool::new(64 * 32 * 4);
    for size in [[64, 32], [16, 32], [32, 16]] {
        let mut cache = pool.take(size);
        assert_eq!(
            cache
                .render(&gpu, &mut c, &mut ui, size, 1., Duration::ZERO)
                .unwrap(),
            Damage::Full
        );
        pool.recycle(cache);
        assert!(pool.resident_bytes() <= 64 * 32 * 4);
    }
    pool.set_budget(32 * 16 * 4);
    assert_eq!(pool.resident_bytes(), 32 * 16 * 4);
    assert!(pool.take([64, 32]).texture().is_none());
    let mut cache = pool.take([32, 16]);
    assert!(cache.texture().is_some());
    assert_eq!(
        cache
            .render(&gpu, &mut c, &mut ui, [32, 16], 1., Duration::ZERO)
            .unwrap(),
        Damage::Full
    );
}

#[test]
#[ignore = "requires GPU"]
fn cached_effects_skip_identical_frames_but_keep_external_images_live() {
    use crate::snapshot::read_rgba;
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&g);
    let mut cache = SurfaceCache::default();
    for (css, expected) in [
        ("Box{filter:blur(1px);background:red}", Damage::Clean),
        (
            "Box{background-image:linear-gradient(90deg,red,blue)}",
            Damage::Clean,
        ),
        ("Box{background:paint(moving)}", Damage::Full),
        ("Box{mask-image:url(mask)}", Damage::Full),
    ] {
        let mut ui = Ui::parse(
            "<Window><Box id='b'/></Window>",
            &format!("Box{{width:40px;height:40px}}{css}"),
        )
        .unwrap();
        let mut render = |ui: &mut Ui| {
            cache
                .render(&g, &mut c, ui, [64, 64], 1., Duration::ZERO)
                .unwrap()
        };
        assert_eq!(render(&mut ui), Damage::Full);
        assert_eq!(render(&mut ui), expected, "{css}");
        ui.set_property("b", "background", "green").unwrap();
        assert_eq!(render(&mut ui), Damage::Full);
    }
    let mut ui=Ui::parse("<Root><Box/></Root>","Root{filter:blur(1px)}Box{width:16px;height:16px;background:red;animation:shift 1s linear forwards}@keyframes shift{to{transform:translateX(32px)}}").unwrap();
    for t in [0, 1000] {
        assert_eq!(
            cache
                .render(&g, &mut c, &mut ui, [64, 64], 1., Duration::from_millis(t))
                .unwrap(),
            Damage::Full
        );
        let pixels = read_rgba(&g, cache.texture().unwrap()).unwrap();
        assert!(pixels[(8 * 64 + if t == 0 { 8 } else { 40 }) * 4] > 200);
    }
}

/// Prepare independent UI documents in parallel. Each job owns its Taffy
/// tree and sends only geometry to the caller. A single tree stays serial.
pub fn layout_documents(jobs: &[(&str, &str, [f32; 2])]) -> Result<Vec<Vec<Rect>>, String> {
    let perform = |chunk: &[(&str, &str, [f32; 2])]| {
        chunk
            .iter()
            .map(|&(xml, css, [w, h])| {
                if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. {
                    return Err("invalid document size".to_owned());
                }
                let mut ui = Ui::parse(xml, css)?;
                ui.try_layout(w, h)?;
                Ok(ui.elements.iter().map(|e| e.bounds).collect())
            })
            .collect::<Result<Vec<Vec<Rect>>, String>>()
    };
    if cfg!(target_arch = "wasm32") || jobs.len() < 2 {
        return perform(jobs);
    }
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    std::thread::scope(|scope| {
        let workers: Vec<_> = jobs
            .chunks(jobs.len().div_ceil(workers))
            .map(|chunk| scope.spawn(move || perform(chunk)))
            .collect();
        let mut output = Vec::with_capacity(jobs.len());
        for worker in workers {
            output.extend(worker.join().map_err(|_| "layout worker failed")??);
        }
        Ok(output)
    })
}
#[test]
fn independent_documents_keep_input_order() {
    let jobs = [
        ("<A/>", "", [10., 20.]),
        ("<B><C/></B>", "C{width:32px}", [90., 50.]),
    ];
    let out = layout_documents(&jobs).unwrap();
    assert_eq!((out[0][0].w, out[1][1].w), (10., 32.));
    assert!(layout_documents(&[jobs[0], ("<Broken>", "", [10., 20.])]).is_err());
}
