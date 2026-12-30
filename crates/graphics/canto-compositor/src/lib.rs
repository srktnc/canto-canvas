//! Ordered, offscreen RGBA8 and half-float passes. A pass can depend only on earlier passes.
//! Each dependency is drawn at most once per frame, even if shared.
use canto_gpu::Gpu;
use canto_paint::{Canvas, DisplayList, Rect, blit};

/// Application-owned scene type accepted by the view pass.
pub trait GraphView {
    fn try_layout(&mut self, width: f32, height: f32) -> Result<(), String>;
    fn draw_view(&mut self, canvas: &mut Canvas, time: Duration);
    fn animating(&self) -> bool;
}
use femtovg::{ImageFlags, ImageId, ImageInfo, PixelFormat};
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub source: usize,
    pub bounds: Rect,
    pub opacity: f32,
}
impl Layer {
    fn visible(self, target: &wgpu::Texture, scale: f32) -> bool {
        let r = self.bounds;
        self.opacity > 0.
            && r.w > 0.
            && r.h > 0.
            && r.x * scale < target.width() as f32 + 2.
            && r.y * scale < target.height() as f32 + 2.
            && (r.x + r.w) * scale > -2.
            && (r.y + r.h) * scale > -2.
    }
}
pub enum Pass<V> {
    List(DisplayList),
    View(Box<V>),
    Composite(Vec<Layer>),
    Keyframes(Box<canto_shader::KeyframeLayer>),
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct GraphStats {
    pub drawn: usize,
    pub reused: usize,
    pub texture_bytes: u64,
    pub animating: bool,
}

// Physical pixel edges, padded for the antialiased quad fringe.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Damage {
    Clean,
    Full,
    Area([u32; 4]),
    Split([u32; 4], [u32; 4]),
}
impl Damage {
    fn include(&mut self, r: Rect, scale: f32) {
        let edges = [
            (r.x * scale - 2.).floor() as u32,
            (r.y * scale - 2.).floor() as u32,
            ((r.x + r.w) * scale + 2.).ceil() as u32,
            ((r.y + r.h) * scale + 2.).ceil() as u32,
        ];
        fn union(a: [u32; 4], b: [u32; 4]) -> [u32; 4] {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        }
        fn distant(a: [u32; 4], b: [u32; 4]) -> bool {
            (0..2).any(|i| a[i + 2].saturating_add(32) < b[i] || b[i + 2].saturating_add(32) < a[i])
        }
        *self = match *self {
            Self::Clean => Self::Area(edges),
            Self::Full => Self::Full,
            Self::Area(a) if distant(a, edges) => Self::Split(a, edges),
            Self::Area(a) => Self::Area(union(a, edges)),
            Self::Split(a, b) if !distant(a, edges) && distant(union(a, edges), b) => {
                Self::Split(union(a, edges), b)
            }
            Self::Split(a, b) if !distant(b, edges) && distant(union(b, edges), a) => {
                Self::Split(a, union(b, edges))
            }
            Self::Split(a, b) => Self::Area(union(union(a, b), edges)),
        };
    }
    fn regions(self) -> impl Iterator<Item = Self> {
        let (first, second) = match self {
            Self::Split(a, b) => (Self::Area(a), Some(Self::Area(b))),
            _ => (self, None),
        };
        std::iter::once(first).chain(second)
    }
    fn scissor(self, target: &wgpu::Texture) -> [u32; 4] {
        if let Self::Split(a, b) = self {
            return Self::Area([
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ])
            .scissor(target);
        }
        let (w, h) = (target.width(), target.height());
        if let Self::Area([x, y, right, bottom]) = self
            && x < right.min(w)
            && y < bottom.min(h)
        {
            [x, y, right.min(w) - x, bottom.min(h) - y]
        } else {
            [0, 0, w, h]
        }
    }
    fn intersects(self, r: Rect, scale: f32) -> bool {
        let Self::Area([x, y, right, bottom]) = self else {
            return true;
        };
        r.x * scale - 2. < right as f32
            && r.y * scale - 2. < bottom as f32
            && (r.x + r.w) * scale + 2. > x as f32
            && (r.y + r.h) * scale + 2. > y as f32
    }
}
struct Node<V> {
    pass: Pass<V>,
    target: wgpu::Texture,
    image: ImageId,
    damage: Damage,
    needed: bool,
    visible_slots: Vec<usize>,
    revision: u64,
}
pub struct RenderGraph<V> {
    canvas: Canvas,
    gpu: Gpu,
    nodes: Vec<Node<V>>,
    schedule: Vec<usize>,
    scheduled_outputs: Vec<usize>,
    revision: u64,
    format: wgpu::TextureFormat,
    bytes: u64,
    budget: u64,
    scale: f32,
}
impl<V: GraphView> RenderGraph<V> {
    /// Topologically ordered pass IDs from the latest scheduled render.
    pub fn schedule(&self) -> &[usize] {
        &self.schedule
    }
    /// Physical scissor for the currently pending damage of a pass.
    pub fn pending_scissor(&self, id: usize) -> Option<[u32; 4]> {
        self.nodes
            .get(id)
            .map(|node| node.damage.scissor(&node.target))
    }
    /// Physical rectangles for the pending update, before dependency propagation.
    pub fn pending_regions(&self, id: usize) -> Option<Vec<[u32; 4]>> {
        let node = self.nodes.get(id)?;
        Some(
            node.damage
                .regions()
                .filter(|d| *d != Damage::Clean)
                .map(|d| d.scissor(&node.target))
                .collect(),
        )
    }
    pub fn new(gpu: &Gpu, budget: u64) -> Self {
        Self {
            canvas: Canvas::new(gpu),
            gpu: Gpu {
                device: gpu.device.clone(),
                queue: gpu.queue.clone(),
            },
            nodes: vec![],
            schedule: vec![],
            scheduled_outputs: vec![],
            revision: 0,
            format: wgpu::TextureFormat::Rgba8Unorm,
            bytes: 0,
            budget,
            scale: 0.,
        }
    }
    /// Preserve scene values above 1.0 between passes. The host chooses
    /// output primaries, transfer function, tone mapping and presentation.
    pub fn half_float(gpu: &Gpu, budget: u64) -> Self {
        Self {
            format: wgpu::TextureFormat::Rgba16Float,
            ..Self::new(gpu, budget)
        }
    }
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }
    fn check_layer(layer: Layer, index: usize) -> Result<(), String> {
        let Rect { x, y, w, h } = layer.bounds;
        if layer.source >= index
            || !(0. ..=1.).contains(&layer.opacity)
            || ![x, y, w, h].into_iter().all(f32::is_finite)
            || w < 0.
            || h < 0.
        {
            return Err("expected an earlier source and valid bounds and opacity".into());
        }
        Ok(())
    }
    fn check(&self, pass: &Pass<V>, index: usize) -> Result<(), String> {
        if let Pass::Keyframes(track) = pass
            && track.format() != self.format
        {
            return Err("animation and graph formats differ".into());
        }
        if let Pass::Composite(layers) = pass {
            for layer in layers {
                Self::check_layer(*layer, index)?;
            }
        }
        Ok(())
    }
    /// Sizes are physical pixels. The returned index remains valid until clear.
    pub fn add(&mut self, [w, h]: [u32; 2], pass: Pass<V>) -> Result<usize, String> {
        let id = self.nodes.len();
        self.check(&pass, id)?;
        if w.min(h) == 0 || w.max(h) > self.gpu.device.limits().max_texture_dimension_2d {
            return Err("invalid render pass dimensions".into());
        }
        let bytes = u64::from(w)
            * u64::from(h)
            * if self.format == wgpu::TextureFormat::Rgba16Float {
                8
            } else {
                4
            };
        if bytes > self.budget - self.bytes {
            return Err("render graph texture budget exceeded".into());
        }
        let target = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Canto compositing layer"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            format: self.format,
            dimension: wgpu::TextureDimension::D2,
            sample_count: 1,
            mip_level_count: 1,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let info = ImageInfo::new(
            ImageFlags::PREMULTIPLIED,
            w as usize,
            h as usize,
            PixelFormat::Rgba8,
        );
        let image = self
            .canvas
            .vg
            .create_image_from_native_texture(target.clone(), info)
            .map_err(|e| e.to_string())?;
        self.nodes.push(Node {
            pass,
            target,
            image,
            damage: Damage::Full,
            needed: false,
            visible_slots: vec![],
            revision: 0,
        });
        self.bytes += bytes;
        Ok(id)
    }
    pub fn replace(&mut self, id: usize, pass: Pass<V>) -> Result<(), String> {
        self.check(&pass, id)?;
        let node = self.nodes.get_mut(id).ok_or("unknown render pass")?;
        self.scheduled_outputs.clear();
        node.pass = pass;
        node.damage = Damage::Full;
        Ok(())
    }
    /// Animate position, scale or opacity without rebuilding the input texture.
    pub fn set_layer(&mut self, output: usize, slot: usize, layer: Layer) -> Result<(), String> {
        Self::check_layer(layer, output)?;
        let node = self.nodes.get_mut(output).ok_or("unknown output")?;
        let Pass::Composite(inputs) = &mut node.pass else {
            return Err("expected a composite pass".into());
        };
        let previous = inputs.get_mut(slot).ok_or("unknown layer")?;
        let a = previous.bounds;
        let b = layer.bounds;
        if (previous.source, previous.opacity, a.x, a.y, a.w, a.h)
            != (layer.source, layer.opacity, b.x, b.y, b.w, b.h)
        {
            let old_visible = previous.visible(&node.target, self.scale);
            let new_visible = layer.visible(&node.target, self.scale);
            if old_visible != new_visible || (new_visible && previous.source != layer.source) {
                self.scheduled_outputs.clear();
            }
            *previous = layer;
            if old_visible {
                node.damage.include(a, self.scale);
            }
            if new_visible {
                node.damage.include(b, self.scale);
            }
        }
        Ok(())
    }
    pub fn view_mut(&mut self, id: usize) -> Option<&mut V> {
        let node = self.nodes.get_mut(id)?;
        if let Pass::View(view) = &mut node.pass {
            node.damage = Damage::Full;
            Some(view)
        } else {
            None
        }
    }
    pub fn load_image(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        canto_paint::assets::DecodedImage::decode(data)?.install(&mut self.canvas, name)?;
        for node in &mut self.nodes {
            node.damage = Damage::Full
        }
        Ok(())
    }
    pub fn texture(&self, id: usize) -> Option<&wgpu::Texture> {
        self.nodes.get(id).map(|n| &n.target)
    }
    pub fn clear(&mut self) {
        for node in self.nodes.drain(..) {
            self.canvas.vg.delete_image(node.image);
        }
        self.bytes = 0;
        self.schedule.clear();
        self.scheduled_outputs.clear();
        self.revision = 0;
    }
    /// Output time is absolute. Always invalidate dependents, including
    /// branches omitted from this particular output.
    pub fn render(
        &mut self,
        output: usize,
        scale: f32,
        time: Duration,
    ) -> Result<GraphStats, String> {
        self.render_many(&[output], scale, time)
    }

    /// Render the union of reachable passes once, even for shared animated inputs.
    pub fn render_many(
        &mut self,
        outputs: &[usize],
        scale: f32,
        time: Duration,
    ) -> Result<GraphStats, String> {
        let output = *outputs.iter().max().ok_or("no render outputs")?;
        if output >= self.nodes.len() || !scale.is_finite() || scale <= 0. {
            return Err("invalid output or scale".into());
        }
        if self.scale != scale {
            for node in &mut self.nodes {
                node.damage = Damage::Full;
            }
            self.scale = scale;
            self.scheduled_outputs.clear();
        }
        if self.scheduled_outputs != outputs {
            // The graph is topologically ordered. Collect reachable nodes once,
            // clearing the marks as we visit them so no full reset is needed.
            self.schedule.clear();
            for &id in outputs {
                self.nodes[id].needed = true;
            }
            for i in (0..=output).rev() {
                let (inputs, tail) = self.nodes.split_at_mut(i);
                let n = &mut tail[0];
                if !std::mem::take(&mut n.needed) {
                    continue;
                }
                self.schedule.push(i);
                if let Pass::Composite(layers) = &n.pass {
                    n.visible_slots.clear();
                    for (slot, layer) in layers.iter().enumerate() {
                        if layer.visible(&n.target, scale) {
                            n.visible_slots.push(slot);
                            inputs[layer.source].needed = true;
                        }
                    }
                }
            }
            self.schedule.reverse();
            self.scheduled_outputs.clear();
            self.scheduled_outputs.extend_from_slice(outputs);
        }
        // Validate every fallible pass before writing any output. Otherwise
        // a bad sibling could leave a clean parent with an obsolete texture.
        for &i in &self.schedule {
            let n = &mut self.nodes[i];
            if n.damage == Damage::Clean {
                continue;
            }
            match &mut n.pass {
                Pass::List(list) => list.validate(&self.canvas)?,
                Pass::View(view) => view.try_layout(
                    n.target.width() as f32 / scale,
                    n.target.height() as f32 / scale,
                )?,
                _ => (),
            }
        }
        let mut stats = GraphStats {
            texture_bytes: self.bytes,
            ..Default::default()
        };
        for &i in &self.schedule {
            let (inputs, tail) = self.nodes.split_at_mut(i);
            let n = &mut tail[0];
            if let Pass::Composite(layers) = &n.pass {
                // A shared dependency may have changed while another output was active.
                for &slot in &n.visible_slots {
                    let layer = &layers[slot];
                    if inputs[layer.source].revision > n.revision {
                        n.damage.include(layer.bounds, scale);
                    }
                }
            }
            if n.damage == Damage::Clean {
                stats.reused += 1;
                continue;
            }
            let animating = if let Pass::Keyframes(track) = &n.pass {
                track.render(&self.gpu, &n.target, time.as_secs_f32(), scale)?;
                track.animating(time.as_secs_f32())
            } else {
                for region in n.damage.regions() {
                    self.canvas.render_region(
                        &n.target,
                        scale,
                        region.scissor(&n.target),
                        Some(canto_paint::Color::rgba(0, 0, 0, 0)),
                        |c, _| match &mut n.pass {
                            Pass::Keyframes(_) => unreachable!(),
                            Pass::List(list) => list.paint(c),
                            Pass::View(ui) => ui.draw_view(c, time),
                            Pass::Composite(layers) => {
                                for &slot in &n.visible_slots {
                                    let layer = layers[slot];
                                    if region.intersects(layer.bounds, scale) {
                                        blit(
                                            c,
                                            inputs[layer.source].image,
                                            layer.bounds,
                                            layer.opacity,
                                        )
                                    }
                                }
                            }
                        },
                    );
                }
                matches!(&n.pass,Pass::View(view) if view.animating())
            };
            n.damage = if animating {
                Damage::Full
            } else {
                Damage::Clean
            };
            stats.animating |= animating;
            self.revision += 1;
            n.revision = self.revision;
            stats.drawn += 1;
        }
        Ok(stats)
    }
}
