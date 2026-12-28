//! Ordered instances for solid rounded rectangles. A batch never crosses a
//! vector layer, clip, or custom callback.
use super::{Color, Rect};
pub(super) use canto_render::{Boxes, Instance};
use femtovg::Transform2D;
use wgpu::Texture;
#[derive(Clone, Copy)]
pub(crate) struct SolidBox {
    pub rect: Rect,
    pub radius: f32,
    pub fill: Color,
    pub stroke: Color,
    pub width: f32,
}
impl SolidBox {
    #[inline(always)]
    pub fn transformed(mut self, m: Transform2D, scale: f32, target: &Texture) -> Option<Instance> {
        let [a, b, c, d, _, _] = m.0;
        let k = a.hypot(b);
        // SDF distances are isotropic. Skew, reflections and nonuniform
        // scaling stay on the vector path.
        if k < 0.0001 || (a - d).abs() > 0.00001 * k || (b + c).abs() > 0.00001 * k {
            return None;
        }
        let r = self.rect;
        if !(r.w > 0. && r.h > 0.) {
            return None;
        }
        let (x, y) = r.center();
        let (x, y) = m.transform_point(x, y);
        let (sx, sy) = (2. / target.width() as f32, -2. / target.height() as f32);
        let unit = k * scale;
        let limit = 0.5 * r.w.min(r.h);
        self.radius = self.radius.min(limit);
        self.width = self.width.min(limit);
        let f = self.fill;
        let s = self.stroke;
        Some(
            [
                x * scale * sx - 1.,
                y * scale * sy + 1.,
                r.w * unit * 0.5,
                r.h * unit * 0.5,
                sx * a / k,
                sy * b / k,
                sx * c / k,
                sy * d / k,
                self.radius * unit,
                self.width * unit,
                f.r * f.a,
                f.g * f.a,
                f.b * f.a,
                f.a,
                s.r * s.a,
                s.g * s.a,
                s.b * s.a,
                s.a,
            ]
            .map(f32::to_ne_bytes),
        )
    }
}

#[cfg(test)]
mod gpu_tests {
    use super::*;
    use crate::{
        paint::{Canvas, Paint},
        snapshot::read_rgba,
        ui::Ui,
        window::Gpu,
    };
    use std::time::Duration;

    fn surface(gpu: &Gpu) -> Texture {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("UI box regression"),
            size: wgpu::Extent3d {
                width: 512,
                height: 128,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }
    fn pixel(data: &[u8], x: usize, y: usize) -> &[u8] {
        let i = 4 * (512 * y + x);
        &data[i..i + 4]
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn repeated_ui_draws_submit_before_the_same_uniform_is_rewritten() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let mut c = Canvas::new(&gpu);
        let target = surface(&gpu);
        let row = format!("<Row>{}</Row>", "<Box/>".repeat(16));
        let mut ui = Ui::parse(
            &format!("<Window>{row}{row}</Window>"),
            "Row{height:10px;flex-direction:row;animation:step 1s linear forwards}
             Box{width:8px;height:10px;background:red}
             @keyframes step{from{transform:translateX(0)}to{transform:translateX(160px)}}",
        )
        .unwrap();
        ui.layout(512., 128.);
        c.frame(&gpu, &target, 1., |c, _| {
            ui.draw_at(c, Duration::ZERO, |_, _| {})
        });
        c.frame(&gpu, &target, 1., |c, _| {
            ui.draw_at(c, Duration::ZERO, |_, _| {});
            ui.draw_at(c, Duration::from_secs(1), |_, _| {});
        });
        assert_eq!((c.batch_stats().draws, c.box_submissions()), (4, 2));
        let pixels = read_rgba(&gpu, &target).unwrap();
        for y in [5, 15] {
            assert_eq!(pixel(&pixels, 4, y), [255, 0, 0, 255]);
            assert_eq!(pixel(&pixels, 140, y), [0, 0, 0, 255]);
            assert_eq!(pixel(&pixels, 164, y), [255, 0, 0, 255]);
        }
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn small_panel_cache_obeys_count_and_byte_limits() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let mut c = Canvas::new(&gpu);
        let target = surface(&gpu);
        let row = format!("<Row>{}</Row>", "<Box/>".repeat(16));
        let mut ui = Ui::parse(
            &format!("<Window>{}</Window>", row.repeat(33)),
            "Row{height:3px;flex-direction:row} Box{width:8px;height:3px;background:blue}
            Row:nth-child(even) Box{background:red}",
        )
        .unwrap();
        ui.layout(512., 128.);
        for _ in 0..2 {
            c.frame(&gpu, &target, 1., |c, _| {
                ui.draw_at(c, Duration::ZERO, |_, _| {})
            });
            assert_eq!(c.instance_buffer_bytes(), 32 * 16 * 72);
            let pixels = read_rgba(&gpu, &target).unwrap();
            for i in 0..33 {
                let rgba = if i % 2 == 0 {
                    [0, 0, 255, 255]
                } else {
                    [255, 0, 0, 255]
                };
                assert_eq!(pixel(&pixels, 4, 3 * i + 1), rgba);
            }
        }
        c.set_batch_cache_budget(16 * 72);
        assert_eq!(c.instance_buffer_bytes(), 2 * 16 * 72);
        c.set_batch_cache_budget(0);
        assert_eq!(c.instance_buffer_bytes(), 16 * 72);
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn adjacent_panels_preserve_clears_scissors_and_callback_order() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut c = Canvas::new(&gpu);
        let row = format!("<Row>{}</Row>", "<Box/>".repeat(16));
        let css = "Row{height:24px;flex-direction:row}Box{width:16px;height:24px;background:red}Canvas{height:4px}";
        let mut ui = Ui::parse(&format!("<Window>{row}{row}</Window>"), css).unwrap();
        ui.layout(256., 64.);
        let mut draw = |c: &mut Canvas, _| ui.draw_at(c, Duration::ZERO, |_, _| {});
        c.frame(&gpu, &target, 2., &mut draw);
        let full = read_rgba(&gpu, &target).unwrap();
        c.frame(&gpu, &target, 2., &mut draw);
        assert_eq!((c.batch_stats().draws, c.box_submissions()), (2, 1));
        assert!(full == read_rgba(&gpu, &target).unwrap());
        c.transparent_frame(&gpu, &target, 2., &mut draw);
        let pixels = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&pixels, 20, 70), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixels, 20, 110), [0, 0, 0, 0]);
        c.frame(&gpu, &target, 2., |c, r| {
            c.rect(r, 0., &Paint::color(Color::rgb(0, 0, 255)))
        });
        c.frame_region(&gpu, &target, 2., Rect::new(0., 0., 16., 64.), &mut draw);
        let pixels = read_rgba(&gpu, &target).unwrap();
        for y in [10, 70] {
            assert_eq!(pixel(&pixels, 10, y), [255, 0, 0, 255]);
            assert_eq!(pixel(&pixels, 40, y), [0, 0, 255, 255]);
        }
        assert_eq!(pixel(&pixels, 10, 110), [0, 0, 0, 255]);
        let mut mixed =
            Ui::parse(&format!("<Window>{row}{row}<Canvas/>{row}</Window>"), css).unwrap();
        mixed.layout(256., 64.);
        for _ in 0..2 {
            c.frame(&gpu, &target, 2., |c, _| {
                mixed.draw_at(c, Duration::ZERO, |c, _| {
                    c.rect(
                        Rect::new(0., 40., 256., 20.),
                        0.,
                        &Paint::color(Color::rgb(0, 255, 0)),
                    );
                })
            });
        }
        let pixels = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&pixels, 20, 88), [0, 255, 0, 255]);
        assert_eq!(pixel(&pixels, 20, 110), [255, 0, 0, 255]);
        assert_eq!(c.box_submissions(), 2);
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn split_streams_preserve_motion_picking_and_batch_resize() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut canvas = Canvas::new(&gpu);
        // All three counts fit the same allocation. The center stream moves
        // in both directions, while the unchanged paint prefix stays valid.
        for (count, bytes) in [(20, 20 * 72), (16, 16 * 8), (18, 18 * 8 + 2 * 64)] {
            let xml = format!("<Row><Box id='first'/>{}</Row>", "<Box/>".repeat(count - 1));
            let mut ui = Ui::parse(
                &xml,
                "Row{flex-direction:row}
                Box{width:10px;height:10px;background:red;animation:slide 1s linear forwards}
                Box:checked{background:blue}
                @keyframes slide{from{transform:translateY(0px)}to{transform:translateY(20px)}}",
            )
            .unwrap();
            ui.layout(256., 64.);
            let draw = |canvas: &mut Canvas, ui: &mut Ui, ms| {
                canvas.frame(&gpu, &target, 2., |c, _| {
                    ui.draw_at(c, Duration::from_millis(ms), |_, _| {})
                })
            };
            draw(&mut canvas, &mut ui, 0);
            assert_eq!(canvas.instance_upload_bytes(), bytes);
            let x = count * 20 - 10;
            assert_eq!(
                pixel(&read_rgba(&gpu, &target).unwrap(), x, 10),
                [255, 0, 0, 255]
            );
            draw(&mut canvas, &mut ui, 500);
            assert_eq!(canvas.instance_upload_bytes(), count as u64 * 8);
            assert_eq!(ui.inspect_at(x as f32 / 2., 15.), Some(count));
            assert_ne!(ui.inspect_at(x as f32 / 2., 5.), Some(count));
            ui.get_mut("first").unwrap().checked = true;
            draw(&mut canvas, &mut ui, 1000);
            assert_eq!(canvas.instance_upload_bytes(), count as u64 * 8 + 64);
            assert_eq!(canvas.batch_stats().uploaded_instances, count);
            let pixels = read_rgba(&gpu, &target).unwrap();
            assert_eq!(pixel(&pixels, 10, 50), [0, 0, 255, 255]);
            assert_eq!(pixel(&pixels, x, 50), [255, 0, 0, 255]);
            assert_eq!(pixel(&pixels, x, 10), [0, 0, 0, 255]);
            ui.get_mut("first").unwrap().checked = false;
            draw(&mut canvas, &mut ui, 1000);
            assert_eq!(canvas.instance_upload_bytes(), 64);
        }
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn reuse_uploads_and_limit_damage_on_a_persistent_target() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut canvas = Canvas::new(&gpu);
        let xml = format!("<Strip><Box id='a'/>{}</Strip>", "<Box/>".repeat(15));
        let mut ui=Ui::parse(&xml,"Strip{flex-direction:row} Box{width:16px;height:16px;background:#ff0000;border:2px solid #0000ff;border-radius:5px} Box:checked{background:#00ff00}").unwrap();
        ui.layout(256., 64.);
        let draw = |c: &mut Canvas, ui: &mut Ui| ui.draw_at(c, Duration::ZERO, |_, _| {});
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().instances, 16);
        assert_eq!(canvas.batch_stats().uploaded_instances, 16);
        let first = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&first, 16, 16), [255, 0, 0, 255]);
        assert_eq!(pixel(&first, 1, 16), [0, 0, 255, 255]);
        assert_eq!(pixel(&first, 0, 0), [0, 0, 0, 255]);
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().uploaded_instances, 0);
        ui.get_mut("a").unwrap().checked = true;
        canvas.frame_region(&gpu, &target, 2., Rect::new(0., 0., 8., 16.), |c, _| {
            draw(c, &mut ui)
        });
        assert_eq!(canvas.batch_stats().uploaded_instances, 1);
        let partial = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&partial, 12, 16), [0, 255, 0, 255]);
        assert_eq!(pixel(&partial, 18, 16), [255, 0, 0, 255]);
        assert_eq!(pixel(&partial, 48, 16), [255, 0, 0, 255]);
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        let full = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&full, 18, 16), [0, 255, 0, 255]);
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn retained_parent_moves_without_rebuilding_children() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut canvas = Canvas::new(&gpu);
        let mut ui = Ui::parse(
            &format!("<Window><Row>{}</Row></Window>", "<Box/>".repeat(16)),
            "Row{height:16px;flex-direction:row;animation:slide 1s linear forwards}
             Box{width:16px;height:16px;background:red}
             @keyframes slide{from{transform:none} to{transform:translateY(30px)}}",
        )
        .unwrap();
        ui.layout(256., 64.);
        for i in 0..2 {
            canvas.frame(&gpu, &target, 2., |c, _| {
                ui.draw_at(c, Duration::from_secs(i), |_, _| {})
            });
        }
        assert_eq!(canvas.batch_stats().reused, 16);
        assert_eq!(canvas.batch_stats().uploaded_instances, 0);
        assert_eq!(ui.scene_stats().sampled, 1);
        assert_eq!(ui.scene_stats().transforms, 1);
        assert_eq!(ui.inspect_at(4., 36.), Some(2));
        let moved = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&moved, 8, 72), [255, 0, 0, 255]);
        assert_eq!(pixel(&moved, 8, 12), [0, 0, 0, 255]);
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn static_and_dynamic_runs_reuse_separate_buffers() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut canvas = Canvas::new(&gpu);
        let row = "<Box/>".repeat(16);
        let mut ui=Ui::parse(&format!("<Window><Strip>{row}</Strip><Strip class='dynamic'>{row}</Strip></Window>"),
            "Strip{flex-direction:row;height:16px} Box{width:16px;height:16px;background:red} .dynamic Box{background:blue} .dynamic Box:hover{background:white}").unwrap();
        ui.layout(256., 64.);
        for _ in 0..2 {
            canvas.frame(&gpu, &target, 2., |c, _| {
                ui.draw_at(c, Duration::ZERO, |_, _| {})
            });
        }
        let stats = canvas.batch_stats();
        assert_eq!(
            (stats.draws, stats.reused, stats.uploaded_instances),
            (2, 16, 0)
        );
        let pixels = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&pixels, 8, 12), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixels, 8, 48), [0, 0, 255, 255]);
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn mixed_order_transform_and_vector_fallback() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut canvas = Canvas::new(&gpu);
        let xml = format!(
            "<Window><Strip>{}</Strip><Canvas/><Strip class='overlay'>{}</Strip></Window>",
            "<Box/>".repeat(16),
            "<Box/>".repeat(16)
        );
        let css="Strip{flex-direction:row;height:16px} Box{width:16px;height:16px;background:#ff0000}
            Canvas{height:8px} .overlay{transform:translateY(-12px)} .overlay Box{background:#0000ff80}";
        let mut ui = Ui::parse(&xml, css).unwrap();
        ui.layout(256., 64.);
        let draw = |c: &mut Canvas, ui: &mut Ui| {
            ui.draw_at(c, Duration::ZERO, |c, _| {
                c.rect(
                    Rect::new(0., 8., 256., 12.),
                    0.,
                    &Paint::color(Color::hex("00ff00")),
                );
            })
        };
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().draws, 2);
        let batched = read_rgba(&gpu, &target).unwrap();
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().reused, 32);
        assert_eq!(canvas.batch_stats().uploaded_instances, 0);
        assert_eq!(read_rgba(&gpu, &target).unwrap(), batched);
        let bytes = canvas.instance_buffer_bytes();
        canvas.set_batch_cache_budget(0);
        assert!(canvas.instance_buffer_bytes() < bytes);
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().reused, 0);
        assert_eq!(read_rgba(&gpu, &target).unwrap(), batched);
        assert_eq!(pixel(&batched, 10, 10), [255, 0, 0, 255]);
        assert_eq!(pixel(&batched, 10, 20), [0, 255, 0, 255]);
        assert_eq!(pixel(&batched, 10, 30), [0, 127, 128, 255]);
        assert_eq!(pixel(&batched, 10, 46), [0, 0, 128, 255]);
        canvas.set_batching(false);
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().instances, 0);
        let reference = read_rgba(&gpu, &target).unwrap();
        for y in [10, 20, 30, 46] {
            assert_eq!(pixel(&batched, 10, y), pixel(&reference, 10, y));
        }
        canvas.set_batching(true);
        for style in [
            "Window{overflow:hidden}",
            "Window{opacity:0.6}",
            "Box{border:1px dashed #000000}",
            "Box{transform:scaleX(0.8)}",
        ] {
            let mut fallback = Ui::parse(&xml, &format!("{css} {style}")).unwrap();
            fallback.layout(256., 64.);
            canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut fallback));
            assert_eq!(canvas.batch_stats().instances, 0, "{style}");
        }
    }
}

#[test]
#[ignore = "requires a GPU"]
fn overlay_preserves_host_pixels_and_handles_scaled_input() {
    use crate::{
        paint::{Canvas, Color, Paint, Rect},
        snapshot::read_rgba,
        ui::{Action, Pointer, Ui},
        window::Gpu,
    };
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("host scene"),
        size: wgpu::Extent3d {
            width: 128,
            height: 64,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut canvas = Canvas::from_wgpu(&gpu.device, &gpu.queue);
    let mut ui = Ui::parse(
        &format!("<Hud><Button id='fire'/>{}</Hud>", "<Box/>".repeat(15)),
        "Hud{flex-direction:row} Button,Box{width:3px;height:12px;background:red}",
    )
    .unwrap();
    ui.try_layout(64., 32.).unwrap();
    ui.pointer(1., 4., Pointer::Down);
    assert_eq!(
        ui.pointer(1., 4., Pointer::Up),
        Some(Action::Click("fire".into()))
    );
    for scale in [0., -1., f32::NAN, f32::INFINITY] {
        assert!(canvas.overlay(&target, scale, |_, _| panic!()).is_err());
    }
    for batch in [true, false] {
        canvas.set_batching(batch);
        canvas.frame(&gpu, &target, 1., |c, r| {
            c.rect(r, 0., &Paint::color(Color::rgb(12, 34, 56)))
        });
        canvas
            .overlay(&target, 2., |c, r| {
                assert_eq!([r.w, r.h], [64., 32.]);
                ui.draw_at(c, std::time::Duration::ZERO, |_, _| {});
                c.rect(
                    Rect::new(4., 16., 6., 6.),
                    0.,
                    &Paint::color(Color::rgb(0, 255, 0)),
                );
            })
            .unwrap();
        assert_eq!(canvas.batch_stats().instances > 0, batch);
        let pixels = read_rgba(&gpu, &target).unwrap();
        let pixel = |x: usize, y: usize| {
            let i = (y * 128 + x) * 4;
            &pixels[i..i + 4]
        };
        assert_eq!(pixel(2, 8), [255, 0, 0, 255]);
        assert_eq!(pixel(12, 38), [0, 255, 0, 255]);
        assert_eq!(pixel(112, 40), [12, 34, 56, 255]);
    }
}

#[test]
#[ignore = "requires a GPU"]
fn thin_and_thick_sdf_borders_preserve_fill() {
    use crate::{paint::Canvas, snapshot::read_rgba, ui::Ui, window::Gpu};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut c, "sdf", 512, 32).unwrap();
    for (radius, width) in [(0, 3), (8, 4), (4, 8), (6, 6)] {
        let mut ui=Ui::parse(&format!("<Row>{}</Row>","<Box/>".repeat(16)), &format!("Row{{flex-direction:row}}Box{{width:32px;height:32px;background:red;border:{width}px solid blue;border-radius:{radius}px}}")).unwrap();
        ui.layout(512., 32.);
        c.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
        assert_eq!(c.batch_stats().instances, 16);
        let data = read_rgba(&gpu, &target).unwrap();
        for (x, col) in [(1, [0, 0, 255]), (16, [255, 0, 0])] {
            let pos = (16 * 512 + x) * 4;
            assert_eq!(data[pos..pos + 3], col);
        }
    }
}

#[test]
#[ignore = "requires a GPU"]
fn vector_primitive_batch_respects_geometry_and_fallback() {
    use crate::{paint::Canvas, snapshot::read_rgba, ui::Ui, window::Gpu};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut c, "vectors", 320, 20).unwrap();
    for (tag, shape, count) in [
        ("Circle", "cx:50%;cy:50%;r:8px", 16),
        ("Rect", "rx:5px;ry:5px", 16),
        ("Ellipse", "cx:50%;cy:50%;rx:8px;ry:6px", 0),
        ("Circle", "cx:50%;cy:50%;r:8px;stroke:blue", 0),
    ] {
        let mut ui = Ui::parse(
            &format!("<Row>{}</Row>", format!("<{tag}/>").repeat(16)),
            &format!("Row{{flex-direction:row}}{tag}{{width:20px;height:20px;fill:red;{shape}}}"),
        )
        .unwrap();
        ui.layout(320., 20.);
        c.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
        assert_eq!(c.batch_stats().instances, count);
        let pixels = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixels[(320 * 10 + 10) * 4], 255);
        assert_eq!(pixels[0], 0);
    }
}

#[test]
#[ignore = "requires a GPU"]
fn immutable_runs_share_staging_across_eviction_and_transient_uploads() {
    use crate::{paint::Canvas, shader::viewport, snapshot::read_rgba, ui::Ui, window::Gpu};
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let target = viewport(&g, &mut canvas, "staging", 256, 128).unwrap();
    let rows = format!("<Row>{}</Row>", "<Box/>".repeat(16)).repeat(8);
    let mut ui = Ui::parse(
        &format!("<Window>{rows}</Window>"),
        "Row{flex-direction:row;height:16px}Box{width:16px;height:16px;background:red}",
    )
    .unwrap();
    ui.layout(256., 128.);
    for frame in 0..2 {
        canvas.frame(&g, &target, 1., |c, _| ui.draw(c, |_, _| {}));
        let stats = canvas.batch_stats();
        assert_eq!(stats.instances, 128);
        assert_eq!(stats.reused, 128 * frame);
        assert!(canvas.host_instance_bytes() < canvas.instance_buffer_bytes());
    }
    canvas.set_batch_cache_budget(0);
    let mut dynamic=Ui::parse(&format!("<Row>{}</Row>","<Box/>".repeat(16)),"Row{flex-direction:row}Box{width:16px;height:16px;background:blue;animation:p 1s infinite}@keyframes p{from{background:blue}to{background:green}}").unwrap();
    dynamic.layout(256., 128.);
    canvas.frame(&g, &target, 1., |c, _| dynamic.draw(c, |_, _| {}));
    assert_eq!(&read_rgba(&g, &target).unwrap()[..4], &[0, 0, 255, 255]);
    canvas.frame(&g, &target, 1., |c, _| ui.draw(c, |_, _| {}));
    assert_eq!(&read_rgba(&g, &target).unwrap()[..4], &[255, 0, 0, 255]);
}
