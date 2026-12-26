//! Ordered, offscreen RGBA8 passes. A pass can depend only on earlier passes.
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
pub enum Pass {
    List(DisplayList),
    View(Box<Ui>),
    Composite(Vec<Layer>),
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct GraphStats {
    pub drawn: usize,
    pub reused: usize,
    pub texture_bytes: u64,
    pub animating: bool,
}

struct Node {
    pass: Pass,
    target: wgpu::Texture,
    image: ImageId,
    dirty: bool,
    needed: bool,
    changed: bool,
}
pub struct RenderGraph {
    canvas: Canvas,
    gpu: Gpu,
    nodes: Vec<Node>,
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
            bytes: 0,
            budget,
            scale: 0.,
        }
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
    fn check(pass: &Pass, index: usize) -> Result<(), String> {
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
        Self::check(&pass, id)?;
        if w.min(h) == 0 || w.max(h) > self.gpu.device.limits().max_texture_dimension_2d {
            return Err("invalid render pass dimensions".into());
        }
        let bytes = u64::from(w) * u64::from(h) * 4;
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
            format: wgpu::TextureFormat::Rgba8Unorm,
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
            dirty: true,
            needed: false,
            changed: false,
        });
        self.bytes += bytes;
        Ok(id)
    }
    pub fn replace(&mut self, id: usize, pass: Pass) -> Result<(), String> {
        Self::check(&pass, id)?;
        let node = self.nodes.get_mut(id).ok_or("unknown render pass")?;
        node.pass = pass;
        node.dirty = true;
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
            *previous = layer;
            node.dirty = true;
        }
        Ok(())
    }
    pub fn view_mut(&mut self, id: usize) -> Option<&mut Ui> {
        let node = self.nodes.get_mut(id)?;
        if let Pass::View(view) = &mut node.pass {
            node.dirty = true;
            Some(view)
        } else {
            None
        }
    }
    pub fn load_image(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        super::assets::DecodedImage::decode(data)?.install(&mut self.canvas, name)?;
        for node in &mut self.nodes {
            node.dirty = true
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
        for node in &mut self.nodes {
            node.needed = false;
            node.changed = false;
            node.dirty |= self.scale != scale;
        }
        self.scale = scale;
        self.nodes[output].needed = true;
        for i in (0..=output).rev() {
            let (inputs, tail) = self.nodes.split_at_mut(i);
            if tail[0].needed
                && let Pass::Composite(layers) = &tail[0].pass
            {
                for layer in layers {
                    if layer.opacity > 0. {
                        inputs[layer.source].needed = true
                    }
                }
            }
        }
        // Validate every fallible pass before writing any output. Otherwise
        // a bad sibling could leave a clean parent with an obsolete texture.
        for n in self.nodes.iter_mut().filter(|n| n.needed && n.dirty) {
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
        for i in 0..self.nodes.len() {
            let (inputs, tail) = self.nodes.split_at_mut(i);
            let n = &mut tail[0];
            if let Pass::Composite(layers) = &n.pass {
                n.dirty |= layers.iter().any(|l| inputs[l.source].changed);
            }
            if !n.needed {
                continue;
            }
            if !n.dirty {
                stats.reused += 1;
                continue;
            }
            self.canvas
                .transparent_frame(&self.gpu, &n.target, scale, |c, _| match &mut n.pass {
                    Pass::List(list) => list.paint(c),
                    Pass::View(ui) => ui.draw_at(c, time, |_, _| {}),
                    Pass::Composite(layers) => {
                        for layer in layers {
                            blit(c, inputs[layer.source].image, layer.bounds, layer.opacity)
                        }
                    }
                });
            n.dirty = matches!(&n.pass,Pass::View(view) if view.animating());
            stats.animating |= n.dirty;
            n.changed = true;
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
    g.clear();
    assert!(g.texture(base).is_none());
}
