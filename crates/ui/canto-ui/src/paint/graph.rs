//! Retained composition specialized to Canto UI views.
use crate::{paint::Canvas, ui::Ui};
#[cfg(test)]
use crate::{
    paint::{DisplayList, Rect},
    window::Gpu,
};
pub use canto_compositor::{GraphStats, Layer};
use std::time::Duration;
pub type Pass = canto_compositor::Pass<Ui>;
pub type RenderGraph = canto_compositor::RenderGraph<Ui>;

impl canto_compositor::GraphView for Ui {
    fn try_layout(&mut self, width: f32, height: f32) -> Result<(), String> {
        Ui::try_layout(self, width, height)
    }
    fn draw_view(&mut self, canvas: &mut Canvas, time: Duration) {
        self.draw_at(canvas, time, |_, _| {})
    }
    fn animating(&self) -> bool {
        Ui::animating(self)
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
    assert_eq!(g.schedule(), vec![base, output]);
    assert_eq!(g.render(output, 2., Duration::ZERO).unwrap().drawn, 2);
    g.clear();
    assert!(g.schedule().is_empty());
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
    assert_eq!(g.schedule(), vec![output]);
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
        let scissor = g.pending_scissor(output).unwrap();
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

#[test]
#[ignore = "requires GPU"]
fn multiple_outputs_share_one_schedule() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut g = RenderGraph::new(&gpu, 65536);
    let a = g.add([8, 8], Pass::List(DisplayList::default())).unwrap();
    let layer = Layer {
        source: a,
        bounds: Rect::new(0., 0., 8., 8.),
        opacity: 1.,
    };
    let b = g.add([8, 8], Pass::Composite(vec![layer])).unwrap();
    let c = g.add([8, 8], Pass::Composite(vec![layer])).unwrap();
    assert!(g.render_many(&[], 1., Duration::ZERO).is_err());
    assert!(g.render_many(&[b, 99], 1., Duration::ZERO).is_err());
    assert_eq!(
        g.render_many(&[c, b, b], 1., Duration::ZERO).unwrap().drawn,
        3
    );
    assert_eq!(g.schedule(), &[a, b, c]);
    assert_eq!(
        g.render_many(&[c, b], 1., Duration::ZERO).unwrap().reused,
        3
    );
}

#[test]
#[ignore = "requires GPU"]
fn distant_moves_restore_both_regions() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut g = RenderGraph::new(&gpu, 65536);
    let mut list = DisplayList::default();
    list.fill(Rect::new(0., 0., 8., 8.), 0., super::Color::white());
    let source = g.add([8, 8], Pass::List(list)).unwrap();
    let layer = |x| Layer {
        source,
        bounds: Rect::new(x, 0., 8., 8.),
        opacity: 1.,
    };
    let out = g
        .add([128, 8], Pass::Composite(vec![layer(0.), layer(60.)]))
        .unwrap();
    g.render(out, 1., Duration::ZERO).unwrap();
    g.set_layer(out, 0, layer(120.)).unwrap();
    assert_eq!(g.pending_regions(out).unwrap().len(), 2);
    g.render(out, 1., Duration::ZERO).unwrap();
    let px = crate::snapshot::read_rgba(&gpu, g.texture(out).unwrap()).unwrap();
    let alpha = |x: usize| px[4 * (4 * 128 + x) + 3];
    assert_eq!((alpha(4), alpha(64), alpha(124)), (0, 255, 255));
}
