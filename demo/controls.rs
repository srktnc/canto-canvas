use crate::art::{Art, PALETTES};
use canto_canvas::{paint::*, ui::Element};
use std::f32::consts::TAU;

fn line(c: &mut Canvas, p: &Path, color: Color, width: f32) {
    let mut paint = Paint::color(color);
    paint.set_line_width(width);
    c.vg.stroke_path(p, &paint);
}
fn label(c: &mut Canvas, r: Rect, s: &str, size: f32, color: Color) {
    c.text(r, s, c.font(color, size, 540., false), Align::Center);
}
pub fn draw(
    c: &mut Canvas,
    el: &Element,
    art: &Art,
    playing: bool,
    repeat: bool,
    dark_theme: bool,
) {
    let r = el.bounds;
    let (x, y) = r.center();
    let mut p = Path::new();
    let dark = Color::hex("191526");
    let light = Color::hex(if dark_theme { "b8b8c9" } else { "565572" });
    let selected = Color::hex(if dark_theme { "ccbbff" } else { "6334b5" });
    let names = ["waveIcon", "orbitIcon", "bloomIcon"];
    let current = art.form as usize;
    match el.id.as_str() {
        "art" => {
            art.draw(c, r);
            let shade = Paint::radial_gradient(
                r.x + 100.,
                r.y + 60.,
                50.,
                204.,
                Color::hex("0b0b12d0"),
                Color::hex("0b0b1200"),
            );
            c.rect(r, 0., &shade);
            let mut tag = c.font(Color::hex("a5a3b6"), 11., 650., false);
            tag.set_letter_spacing(1.8);
            c.text(
                Rect::new(r.x + 34., r.y + 30., 160., 16.),
                &format!("STUDY  0{}", current + 1),
                tag,
                Align::Left,
            );
            c.text(
                Rect::new(r.x + 32., r.y + 48., 290., 52.),
                ["Silk Wave", "Solar Orbit", "Wild Bloom"][current],
                c.font(Color::hex("f8f5ff"), 40., 400., true),
                Align::Left,
            );
        }
        "logo" => {
            for j in 0..6 {
                let f = j as f32 / 5.;
                let mut a = Path::new();
                a.move_to(x - 16., y + 6. - f * 13.);
                a.bezier_to(
                    x - 4.,
                    y - 26. + f * 13.,
                    x + 3.,
                    y + 29. - f * 13.,
                    x + 16.,
                    y - 6. + f * 13.,
                );
                line(
                    c,
                    &a,
                    Color::rgbf(1. - 0.33 * f, 0.7 - 0.2 * f, 0.33 + 0.67 * f),
                    1.65,
                );
            }
        }
        "status" => {
            let tint = if playing { Color::hex("75e1b2") } else { light };
            c.dot(x - 25., y, 3.5, tint);
            label(
                c,
                Rect::new(x - 20., r.y, 60., r.h),
                if playing { "Live" } else { "Paused" },
                13.,
                light,
            );
        }
        "dice" => {
            for (ox, oy, size) in [(-32., 1., 8.), (-24., -6., 3.5)] {
                let mut a = Path::new();
                for i in 0..8 {
                    let t = TAU * i as f32 / 8.;
                    let d = if i % 2 == 0 { size } else { size * 0.32 };
                    let (u, v) = (x + ox + d * t.cos(), y + oy + d * t.sin());
                    if i == 0 {
                        a.move_to(u, v)
                    } else {
                        a.line_to(u, v)
                    }
                }
                a.close();
                c.vg.fill_path(&a, &Paint::color(dark));
            }
            label(c, Rect::new(r.x + 29., r.y, 78., r.h), "Shuffle", 14., dark);
        }
        "resetIcon" => {
            let x = x - 23.;
            p.move_to(x - 6., y - 6.);
            p.line_to(x - 6., y - 1.);
            p.line_to(x - 1., y - 1.);
            p.move_to(x - 6., y - 1.);
            p.bezier_to(x - 3., y - 10., x + 8., y - 6., x + 6., y + 1.);
            p.bezier_to(x + 5., y + 7., x - 3., y + 8., x - 6., y + 3.);
            line(c, &p, light, 1.6);
            label(c, Rect::new(r.x + 24., r.y, 50., r.h), "Reset", 13., light);
        }
        "playIcon" => {
            if playing {
                for dx in [-5., 1.5] {
                    p.rounded_rect(x + dx, y - 7., 3.5, 14., 1.5);
                }
            } else {
                p.move_to(x - 4., y - 8.);
                p.line_to(x + 8., y);
                p.line_to(x - 4., y + 8.);
                p.close();
            }
            c.vg.fill_path(&p, &Paint::color(dark));
        }
        "loopIcon" => {
            for s in [-1., 1.] {
                p.move_to(x - 9. * s, y + s);
                p.bezier_to(
                    x - 9. * s,
                    y - 6. * s,
                    x - 8. * s,
                    y - 6. * s,
                    x - 3. * s,
                    y - 6. * s,
                );
                p.line_to(x + 6. * s, y - 6. * s);
                p.move_to(x + 3. * s, y - 10. * s);
                p.line_to(x + 7. * s, y - 6. * s);
                p.line_to(x + 3. * s, y - 2. * s);
            }
            line(
                c,
                &p,
                if repeat {
                    selected
                } else {
                    Color::hex("646471")
                },
                1.7,
            );
        }
        name if names.contains(&name) => {
            let idx = names.iter().position(|&s| s == name).unwrap();
            let color = if idx == current { selected } else { light };
            if idx == current {
                let mut edge = Path::new();
                edge.rounded_rect(r.x + 0.6, r.y + 0.6, r.w - 1.2, r.h - 1.2, 10.5);
                line(c, &edge, color, 1.2);
            }
            for j in 0..3 {
                let f = j as f32 - 1.;
                for i in 0..=72 {
                    let t = i as f32 / 72.;
                    let a = TAU * t;
                    let (u, v) = match idx {
                        0 => ((t - 0.5) * 36., (a + f * 0.55).sin() * 6. + f * 3.),
                        1 => (a.cos() * 15., a.sin() * 7. + a.cos() * f * 9.),
                        _ => {
                            let rad = 10. + 3.3 * (a * 6. + f * 1.3).cos();
                            (a.cos() * rad, a.sin() * rad)
                        }
                    };
                    if i == 0 {
                        p.move_to(x + u, y - 9. + v)
                    } else {
                        p.line_to(x + u, y - 9. + v)
                    }
                }
            }
            line(c, &p, color, 1.25);
            label(
                c,
                Rect::new(r.x, y + 6., r.w, 22.),
                ["Wave", "Orbit", "Bloom"][idx],
                12.,
                color,
            );
        }
        name if name.starts_with("color") => {
            let idx = name[5..].parse::<usize>().unwrap();
            c.rect(r.inset(1.6), 8.5, &Paint::color(Color::hex("15151c")));
            let stops = PALETTES[idx]
                .iter()
                .enumerate()
                .map(|(i, s)| (i as f32 * 0.25, Color::hex(s)));
            c.rect(
                r.inset(4.),
                6.,
                &Paint::linear_gradient_stops(r.x, y - 7., r.x + r.w, y + 7., stops),
            );
        }
        _ => (),
    }
}
