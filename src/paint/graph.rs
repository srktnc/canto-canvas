//! Ordered, offscreen RGBA8 and half-float passes. A pass can depend only on earlier passes.
//! Each dependency is drawn at most once per frame, even if shared.
use super::{Canvas, DisplayList, Gpu, Rect, display::blit};
use crate::ui::Ui;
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
pub enum Pass {
    List(DisplayList),
    View(Box<Ui>),
    Composite(Vec<Layer>),
    Keyframes(Box<crate::shader::KeyframeLayer>),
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
}
impl Damage {
    fn include(&mut self, r: Rect, scale: f32) {
        let edges = [
            (r.x * scale - 2.).floor() as u32,
            (r.y * scale - 2.).floor() as u32,
            ((r.x + r.w) * scale + 2.).ceil() as u32,
            ((r.y + r.h) * scale + 2.).ceil() as u32,
        ];
        *self = match *self {
            Self::Clean => Self::Area(edges),
            Self::Full => Self::Full,
            Self::Area([x, y, right, bottom]) => Self::Area([
                x.min(edges[0]),
                y.min(edges[1]),
                right.max(edges[2]),
                bottom.max(edges[3]),
            ]),
        }
    }
    fn scissor(self, target: &wgpu::Texture) -> [u32; 4] {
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
struct Node {
    pass: Pass,
    target: wgpu::Texture,
    image: ImageId,
    damage: Damage,
    needed: bool,
    visible_slots: Vec<usize>,
    revision: u64,
}
pub struct RenderGraph {
    canvas: Canvas,
    gpu: Gpu,
    nodes: Vec<Node>,
    schedule: Vec<usize>,
    scheduled_output: Option<usize>,
    revision: u64,
    format: wgpu::TextureFormat,
    bytes: u64,
    budget: u64,
    scale: f32,
}
impl RenderGraph {
    pub fn new(gpu: &Gpu, budget: u64) -> Self {
        Self {
            canvas: Canvas::new(gpu),
            gpu: Gpu {
                device: gpu.device.clone(),
                queue: gpu.queue.clone(),
            },
            nodes: vec![],
            schedule: vec![],
            scheduled_output: None,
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
    fn check(&self, pass: &Pass, index: usize) -> Result<(), String> {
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
    pub fn add(&mut self, [w, h]: [u32; 2], pass: Pass) -> Result<usize, String> {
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
    pub fn replace(&mut self, id: usize, pass: Pass) -> Result<(), String> {
        self.check(&pass, id)?;
        let node = self.nodes.get_mut(id).ok_or("unknown render pass")?;
        self.scheduled_output = None;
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
                self.scheduled_output = None;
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
    pub fn view_mut(&mut self, id: usize) -> Option<&mut Ui> {
        let node = self.nodes.get_mut(id)?;
        if let Pass::View(view) = &mut node.pass {
            node.damage = Damage::Full;
            Some(view)
        } else {
            None
        }
    }
    pub fn load_image(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        super::assets::DecodedImage::decode(data)?.install(&mut self.canvas, name)?;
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
        self.scheduled_output = None;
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
        if output >= self.nodes.len() || !scale.is_finite() || scale <= 0. {
            return Err("invalid output or scale".into());
        }
        if self.scale != scale {
            for node in &mut self.nodes {
                node.damage = Damage::Full;
            }
            self.scale = scale;
            self.scheduled_output = None;
        }
        if self.scheduled_output != Some(output) {
            // The graph is topologically ordered. Collect reachable nodes once,
            // clearing the marks as we visit them so no full reset is needed.
            self.schedule.clear();
            self.nodes[output].needed = true;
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
            self.scheduled_output = Some(output);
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
                self.canvas.render_region(
                    &n.target,
                    scale,
                    n.damage.scissor(&n.target),
                    Some(super::Color::rgba(0, 0, 0, 0)),
                    |c, _| match &mut n.pass {
                        Pass::Keyframes(_) => unreachable!(),
                        Pass::List(list) => list.paint(c),
                        Pass::View(ui) => ui.draw_at(c, time, |_, _| {}),
                        Pass::Composite(layers) => {
                            for &slot in &n.visible_slots {
                                let layer = layers[slot];
                                if n.damage.intersects(layer.bounds, scale) {
                                    blit(c, inputs[layer.source].image, layer.bounds, layer.opacity)
                                }
                            }
                        }
                    },
                );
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
#[test]
#[ignore = "requires GPU"]
fn cached_layers_repaint_only_dependent_outputs() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let size = [32, 32];
    let r = Rect::new(0., 0., 32., 32.);
    let mut g = RenderGraph::new(&gpu, 4 * 4096);
    let list = |color| {
        let mut list = DisplayList::default();
        list.fill(r, 0., color);
        Pass::List(list)
    };
    let base = g.add(size, list(super::Color::rgb(255, 0, 0))).unwrap();
    let top = g
        .add(
            size,
            Pass::View(Box::new(
                Ui::parse("<Box/>", "Box{background:#0000ff}").unwrap(),
            )),
        )
        .unwrap();
    let layer = |source, opacity| Layer {
        source,
        bounds: r,
        opacity,
    };
    let output = g
        .add(
            size,
            Pass::Composite(vec![layer(base, 1.), layer(top, 0.5)]),
        )
        .unwrap();
    let other = g.add(size, Pass::Composite(vec![layer(base, 1.)])).unwrap();
    assert!(
        g.replace(base, Pass::Composite(vec![layer(output, 1.)]))
            .is_err()
    );
    assert!(g.add(size, Pass::Composite(vec![])).is_err());
    let render = |g: &mut RenderGraph, id| g.render(id, 1., Duration::ZERO).unwrap();
    assert_eq!(render(&mut g, output).drawn, 3);
    let color = |g: &RenderGraph, id| {
        crate::snapshot::read_rgba(&gpu, g.texture(id).unwrap()).unwrap()[..4].to_vec()
    };
    // The 50% midpoint rounds to either adjacent byte across GPUs.
    let pixel = color(&g, output);
    assert!(
        matches!(pixel.as_slice(), [127..=128, 0, 127..=128, 255]),
        "{pixel:?}"
    );
    assert_eq!(render(&mut g, output).reused, 3);
    assert_eq!(render(&mut g, other).drawn, 1);
    g.replace(base, list(super::Color::rgb(0, 255, 0))).unwrap();
    assert_eq!(render(&mut g, output).drawn, 2);
    assert_eq!(render(&mut g, other).drawn, 1);
    assert_eq!(color(&g, other), [0, 255, 0, 255]);
    assert_eq!(render(&mut g, output).drawn, 0);
    g.set_layer(output, 1, layer(top, 0.25)).unwrap();
    let update = render(&mut g, output);
    assert_eq!((update.drawn, update.reused), (1, 2));
    g.set_layer(output, 1, layer(top, 0.25)).unwrap();
    assert_eq!(render(&mut g, output).drawn, 0);
    assert!(g.set_layer(output, 1, layer(output, 1.)).is_err());
    g.set_layer(output, 1, layer(top, 0.)).unwrap();
    assert_eq!(render(&mut g, output).reused, 1);
    g.set_layer(output, 1, layer(top, 1.)).unwrap();
    assert_eq!(render(&mut g, output).reused, 2);
    g.set_layer(output, 1, layer(base, 1.)).unwrap();
    assert_eq!(render(&mut g, output).reused, 1);
    assert_eq!(g.schedule, vec![base, output]);
    assert_eq!(g.render(output, 2., Duration::ZERO).unwrap().drawn, 2);
    g.clear();
    assert!(g.schedule.is_empty());
    assert!(g.texture(base).is_none());
}

#[test]
#[ignore = "requires GPU"]
fn hdr_layers_preserve_superwhite_and_animate_without_cpu_sampling() {
    use crate::{
        paint::{Canvas, Color},
        shader::{Shader, ShaderParams, viewport},
        snapshot::read_rgba,
    };
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut graph = RenderGraph::half_float(&gpu, 3 * 32 * 32 * 8);
    let mut list = DisplayList::default();
    let bounds = Rect::new(0., 0., 32., 32.);
    list.fill(bounds, 0., Color::rgbaf(2., 0., 0., 1.));
    let base = graph.add([32, 32], Pass::List(list)).unwrap();
    let mut ui=Ui::parse("<Box/>","Box{background:blue;animation:appear 1s linear forwards}@keyframes appear{from{opacity:0}to{opacity:1}}").unwrap();
    ui.try_layout(32., 32.).unwrap();
    let layer = ui.gpu_keyframes(&gpu, graph.format()).unwrap();
    let motion = graph
        .add([32, 32], Pass::Keyframes(Box::new(layer)))
        .unwrap();
    let output = graph
        .add(
            [32, 32],
            Pass::Composite(
                [base, motion]
                    .map(|source| Layer {
                        source,
                        bounds,
                        opacity: 1.,
                    })
                    .into(),
            ),
        )
        .unwrap();
    let sample=Shader::sampled(&gpu,"fn shade(uv:vec2f)->vec4f{let pixel=sample_source(uv);return vec4f(pixel.r*0.25,0.,pixel.b,1.);}",wgpu::TextureFormat::Rgba8Unorm,graph.texture(output).unwrap()).unwrap();
    let mut canvas = Canvas::new(&gpu);
    let dst = viewport(&gpu, &mut canvas, "probe", 32, 32).unwrap();
    for (ms, r, b) in [(0, 128, 0), (500, 64, 128), (1000, 0, 255), (1200, 0, 255)] {
        let stats = graph.render(output, 1., Duration::from_millis(ms)).unwrap();
        assert_eq!(stats.texture_bytes, 3 * 32 * 32 * 8);
        assert_eq!(stats.animating, ms < 1000);
        assert_eq!(
            stats.drawn,
            match ms {
                0 => 3,
                1200 => 0,
                _ => 2,
            }
        );
        sample.render(&gpu, &dst, ShaderParams::default()).unwrap();
        let px = read_rgba(&gpu, &dst).unwrap();
        let i = 16 * 33 * 4;
        assert!(
            px[i].abs_diff(r) <= 1 && px[i + 2].abs_diff(b) <= 1,
            "{ms} {:?}",
            &px[i..i + 4]
        );
    }
}

#[test]
#[ignore = "requires GPU"]
fn visibility_changes_rebuild_schedule() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut g = RenderGraph::new(&gpu, 8192);
    let source = g.add([32, 32], Pass::List(DisplayList::default())).unwrap();
    let tile = |x| Layer {
        source,
        bounds: Rect::new(x, 0., 10., 10.),
        opacity: 1.,
    };
    let output = g.add([32, 32], Pass::Composite(vec![tile(64.)])).unwrap();
    assert_eq!(g.render(output, 1., Duration::ZERO).unwrap().drawn, 1);
    g.set_layer(output, 0, tile(48.)).unwrap();
    assert_eq!(g.render(output, 1., Duration::ZERO).unwrap().drawn, 0);
    assert_eq!(g.render(output, 0.5, Duration::ZERO).unwrap().drawn, 2);
    g.set_layer(output, 0, tile(-20.)).unwrap();
    assert_eq!(g.render(output, 0.5, Duration::ZERO).unwrap().drawn, 1);
    assert_eq!(g.schedule, vec![output]);
    g.set_layer(output, 0, tile(-2.)).unwrap();
    assert_eq!(g.render(output, 0.5, Duration::ZERO).unwrap().reused, 1);
}

#[test]
#[ignore = "requires GPU"]
fn retained_damage_matches_full_rgba_repaint() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut g = RenderGraph::new(&gpu, 128 * 64 * 4 * 4);
    let list = |color| {
        let mut l = DisplayList::default();
        l.fill(Rect::new(0., 0., 16., 16.), 0., color);
        Pass::List(l)
    };
    let a = g.add([32, 32], list(super::Color::white())).unwrap();
    let b = g.add([32, 32], list(super::Color::rgb(0, 0, 255))).unwrap();
    let tile = |source, x, opacity| Layer {
        source,
        bounds: Rect::new(x, 2.25, 16., 16.),
        opacity,
    };
    let mut layers = vec![tile(a, 1., 1.), tile(b, 8., 0.5), tile(b, 46., 1.)];
    let output = g.add([128, 64], Pass::Composite(layers.clone())).unwrap();
    let reference = g.add([128, 64], Pass::Composite(layers.clone())).unwrap();
    let render = |g: &mut RenderGraph, id| {
        g.render(id, 2., Duration::ZERO).unwrap();
        crate::snapshot::read_rgba(&gpu, g.texture(id).unwrap()).unwrap()
    };
    render(&mut g, output);
    for layer in [
        tile(a, 2.5, 0.75),
        tile(a, 24., 1.),
        tile(a, 24., 0.),
        tile(a, 0., 1.),
    ] {
        layers[0] = layer;
        g.set_layer(output, 0, layer).unwrap();
        let scissor = g.nodes[output].damage.scissor(g.texture(output).unwrap());
        assert!(scissor[2] < 128 && scissor[3] < 64);
        g.replace(reference, Pass::Composite(layers.clone()))
            .unwrap();
        let actual = render(&mut g, output);
        let expected = render(&mut g, reference);
        assert_eq!(actual.iter().zip(&expected).position(|(a, b)| a != b), None);
    }
    g.replace(a, list(super::Color::rgb(255, 0, 0))).unwrap();
    g.replace(reference, Pass::Composite(layers)).unwrap();
    let actual = render(&mut g, output);
    let expected = render(&mut g, reference);
    assert_eq!(actual.iter().zip(&expected).position(|(a, b)| a != b), None);
}
