use crate::{paint::Canvas, window::Gpu};
#[test]
#[ignore = "requires a GPU"]
fn css_motion_samples_time_direction_and_alpha_on_device() {
    use crate::{snapshot::read_rgba, ui::Ui};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut canvas, "motion", 160, 64).unwrap();
    let mut ui=Ui::parse("<Window><Box/></Window>","Box{width:20px;height:20px;background:red;animation:slide 1s ease-in-out 2 alternate forwards}
        @keyframes slide{from{transform:translateX(0px);opacity:1;background:red}
        to{transform:translateX(40px);opacity:0.5;background:blue}}").unwrap();
    ui.try_layout(80., 32.).unwrap();
    let layer = ui.gpu_keyframes(&gpu, target.format()).unwrap();
    for (t, x, want) in [
        (0., 20, [255, 0, 0, 255]),
        (0.5, 60, [96, 0, 96, 191]),
        (1., 100, [0, 0, 128, 128]),
        (1.5, 60, [96, 0, 96, 191]),
        (3., 20, [255, 0, 0, 255]),
    ] {
        layer.render(&gpu, &target, t, 2.).unwrap();
        let pixels = read_rgba(&gpu, &target).unwrap();
        let start = (20 * 160 + x) * 4;
        assert!(
            pixels[start..start + 4]
                .iter()
                .zip(want)
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "time {t}: {:?}",
            &pixels[start..start + 4]
        );
        assert_eq!(pixels[(160 * 21 - 2) * 4 + 3], 0);
    }
    ui.set_reduced_motion(true);
    assert!(ui.gpu_keyframes(&gpu, target.format()).is_err());
    assert!(ui.drain_animation_events().next().is_none());
}

#[test]
#[ignore = "requires a GPU"]
fn instanced_steps_preserve_per_box_timing_and_gaps() {
    use crate::{snapshot::read_rgba, ui::Ui};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut canvas, "steps", 80, 24).unwrap();
    let mut ui = Ui::parse(
        "<Window><A/><B/><C/><D/></Window>",
        "
        Window{flex-direction:row;gap:4px}
        A,B,C,D{width:16px;height:16px;background:white;animation:fade 1s steps(2,end) forwards}
        B{animation-timing-function:steps(2,start)}
        C{animation-timing-function:steps(2,jump-both)}
        D{animation-timing-function:steps(2,jump-none)}
        @keyframes fade{from{opacity:0}to{opacity:1}}",
    )
    .unwrap();
    ui.try_layout(80., 24.).unwrap();
    let layer = ui.gpu_keyframes(&gpu, target.format()).unwrap();
    for (t, expected) in [
        (0., [0, 128, 85, 0]),
        (0.5, [128, 255, 170, 255]),
        (1., [255; 4]),
    ] {
        layer.render(&gpu, &target, t, 1.).unwrap();
        let pixels = read_rgba(&gpu, &target).unwrap();
        for (i, a) in expected.into_iter().enumerate() {
            let alpha = |x: usize| pixels[(8 * 80 + i * 20 + x) * 4 + 3];
            assert!(alpha(8).abs_diff(a) <= 1, "box {i} at {t}: {}", alpha(8));
            assert_eq!(alpha(18), 0);
        }
    }
}

#[test]
#[ignore = "requires a GPU"]
fn local_endpoint_steps_match_cpu_and_reject_different_curves() {
    use crate::{snapshot::read_rgba, ui::Ui};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut c, "endpoint", 32, 32).unwrap();
    let scene = |extra: &str| {
        let mut ui=Ui::parse("<Box/>",&format!("Box{{background:white;animation:fade 1s linear forwards}}@keyframes fade{{from{{opacity:0;animation-timing-function:steps(2,end)}}to{{opacity:1;{extra}}}}}")).unwrap();
        ui.try_layout(32., 32.).unwrap();
        ui
    };
    let mut ui = scene("");
    let layer = ui.gpu_keyframes(&gpu, target.format()).unwrap();
    for t in [0.25, 0.75, 1.] {
        layer.render(&gpu, &target, t, 1.).unwrap();
        let pixel = read_rgba(&gpu, &target).unwrap()[(16 * 32 + 16) * 4 + 3];
        ui.advance_animations(std::time::Duration::from_secs_f32(t));
        let expected = if t < 0.5 {
            0
        } else if t < 1. {
            128
        } else {
            255
        };
        assert!(pixel.abs_diff(expected) <= 1);
        assert!(
            ui.motion_info(0)
                .contains(&format!("Opacity {:.2}", expected as f32 / 255.))
        );
    }
    assert!(
        scene("background:blue")
            .gpu_keyframes(&gpu, target.format())
            .is_err()
    );
}
