use super::{View, data::*};
use canto_canvas::{
    design::{Icon, Palette},
    paint::*,
};
use std::f32::consts::TAU;

fn text(c: &mut Canvas, xy: (f32, f32), s: &str, size: f32, weight: f32, ink: Color, align: Align) {
    c.text(
        Rect::new(xy.0, xy.1 - 13., 0., 26.),
        s,
        c.font(ink, size, weight, false),
        align,
    )
}
fn left(c: &mut Canvas, x: f32, y: f32, s: &str, size: f32, weight: f32, ink: Color) {
    text(c, (x, y), s, size, weight, ink, Align::Left)
}
fn stroke(c: &mut Canvas, p: &Path, ink: Color, width: f32) {
    let mut paint = Paint::color(ink);
    paint.set_line_width(width);
    paint.set_line_cap(femtovg::LineCap::Round);
    paint.set_line_join(femtovg::LineJoin::Round);
    c.vg.stroke_path(p, &paint)
}
fn alpha(mut color: Color, a: f32) -> Color {
    color.a = a;
    color
}
fn curve(c: &mut Canvas, r: Rect, points: &[f32], bounds: (f32, f32), ink: Color, previous: bool) {
    let (min, max) = bounds;
    let mut p = Path::new();
    let mut prev = (0., 0.);
    for (i, &value) in points.iter().enumerate() {
        let x = r.x + r.w * i as f32 / (points.len() - 1) as f32;
        let y = r.y + r.h * (1. - (value - min) / (max - min).max(1.));
        if i == 0 {
            p.move_to(x, y)
        } else {
            let d = (x - prev.0) * 0.38;
            p.bezier_to(prev.0 + d, prev.1, x - d, y, x, y)
        }
        prev = (x, y);
    }
    if previous {
        let mut pen = Paint::color(alpha(ink, 0.72));
        pen.set_line_width(1.6);
        pen.set_line_dash(&[5., 5.]);
        c.vg.stroke_path(&p, &pen);
    } else {
        let small = r.h < 70.;
        stroke(c, &p, ink, if small { 1.7 } else { 2.8 });
        p.line_to(r.x + r.w, r.y + r.h);
        p.line_to(r.x, r.y + r.h);
        p.close();
        c.vg.fill_path(
            &p,
            &Paint::linear_gradient(r.x, r.y, r.x, r.y + r.h, alpha(ink, 0.28), alpha(ink, 0.01)),
        );
    }
}
fn series_color(p: Palette, m: usize) -> Color {
    [p.accent, p.positive, p.secondary, Color::hex("ef7891")][m]
}
fn metric(c: &mut Canvas, r: Rect, v: &View, m: usize) {
    let p = v.theme.palette();
    let ink = series_color(p, m);
    let value = v.data.value(m, v.channel, TOTAL, v.days());
    let prior = v.data.value(m, v.channel, TOTAL - v.days(), v.days());
    let rate = (value / prior - 1.) * 100.;
    let up = rate >= 0.;
    let tint = if up { p.positive } else { p.negative };
    let x = r.x + 18.;
    let (y, bottom) = (r.y + 24., r.y + r.h - 21.);
    let icon = [Icon::Chart, Icon::Cart, Icon::Receipt][m];
    icon.draw(c, Rect::new(x, y - 9., 18., 18.), ink);
    left(c, x + 25., y, TITLES[m], 13., 560., p.muted);
    let compact = r.w < 300.;
    left(
        c,
        x,
        r.y + r.h * 0.51,
        &formatted(m, value),
        if compact { 26. } else { 32. },
        650.,
        p.ink,
    );
    let arrow = if up { Icon::ArrowUp } else { Icon::ArrowDown };
    arrow.draw(c, Rect::new(x, bottom - 7., 14., 14.), tint);
    left(
        c,
        x + 17.,
        bottom,
        &format!("{:.1}%", rate.abs()),
        12.,
        640.,
        tint,
    );
    if !compact {
        left(c, x + 66., bottom, "vs prior", 12., 470., p.muted)
    }
    let values = v.data.series(m, v.channel, v.days(), false);
    let lo = values.iter().copied().reduce(f32::min).unwrap();
    let hi = values.iter().copied().reduce(f32::max).unwrap();
    let w = r.w * 0.33;
    curve(
        c,
        Rect::new(r.x + r.w - w - 18., r.y + r.h * 0.4, w, r.h * 0.38),
        &values,
        (lo, hi),
        ink,
        false,
    );
    if m == v.metric {
        let mut path = Path::new();
        path.rounded_rect(
            r.x + 0.6,
            r.y + 0.6,
            r.w - 1.2,
            r.h - 1.2,
            if v.theme == canto_canvas::design::Theme::Minimal {
                3.
            } else {
                16.
            },
        );
        stroke(c, &path, alpha(ink, 0.82), 1.25)
    }
}
pub fn plot(r: Rect) -> Rect {
    Rect::new(r.x + 75., r.y + 80., r.w - 105., r.h - 126.)
}
fn line_chart(c: &mut Canvas, r: Rect, v: &View) {
    let p = v.theme.palette();
    let m = v.metric;
    let channel = v.channel.map(|j| CHANNELS[j]).unwrap_or("All channels");
    left(c, r.x + 22., r.y + 30., TITLES[m], 18., 650., p.ink);
    left(c, r.x + 22., r.y + 53., channel, 12., 500., p.muted);
    let ink = series_color(p, m);
    let x = r.x + r.w - 202.;
    c.dot(x, r.y + 32., 4., ink);
    left(c, x + 10., r.y + 32., "Current", 12., 510., p.muted);
    c.dot(x + 86., r.y + 32., 4., p.muted);
    left(c, x + 96., r.y + 32., "Prior period", 12., 510., p.muted);
    let q = plot(r);
    let n = v.days();
    let cur = v.data.series(m, v.channel, n, false);
    let prev = v.data.series(m, v.channel, n, true);
    let mut max = cur.iter().chain(&prev).copied().reduce(f32::max).unwrap();
    let goal = v.goal.filter(|_| m == 0 && v.channel.is_none());
    if let Some(goal) = goal {
        max = max.max(goal)
    }
    let step = 10f32.powf((max / 4.).log10().floor());
    let top = (max / 4. / step).ceil() * step * 4.;
    for i in 0..5 {
        let y = q.y + i as f32 * q.h / 4.;
        c.rect(
            Rect::new(q.x, y, q.w, 1.),
            0.,
            &Paint::color(alpha(p.muted, 0.18)),
        );
        let val = top * (1. - i as f32 * 0.25);
        let label = if m == 1 {
            format!("{val:.0}")
        } else if val >= 1000. {
            format!("${:.1}k", val / 1000.)
        } else {
            format!("${val:.0}")
        };
        text(c, (q.x - 15., y), &label, 11., 480., p.muted, Align::Right);
    }
    for i in 0..=5 {
        let day = (((n - 1) * i + 2) / 5).min(n - 1);
        let x = q.x + q.w * day as f32 / (n - 1) as f32;
        text(
            c,
            (x, q.y + q.h + 22.),
            &date(TOTAL - n + day),
            11.,
            490.,
            p.muted,
            Align::Center,
        );
    }
    curve(c, q, &prev, (0., top), p.muted, true);
    curve(c, q, &cur, (0., top), ink, false);
    if let Some(goal) = goal {
        let y = q.y + q.h * (1. - goal / top);
        c.rect(Rect::new(q.x, y, q.w, 1.), 0., &Paint::color(p.positive));
        left(
            c,
            q.x + 6.,
            y - 10.,
            &format!("Goal {}", formatted(0, goal)),
            12.,
            600.,
            p.positive,
        )
    }
    if let Some(i) = v.pin.or(v.hover) {
        let x = q.x + q.w * i as f32 / (n - 1) as f32;
        let y = q.y + q.h * (1. - cur[i] / top);
        c.rect(
            Rect::new(x, q.y, 1., q.h),
            0.,
            &Paint::color(alpha(ink, 0.7)),
        );
        c.dot(x, y, 6., p.ink);
        c.dot(x, y, 4., ink);
        let u = if x > q.x + q.w - 150. {
            x - 145.
        } else {
            x + 14.
        };
        let b = (y - 72.).max(q.y);
        c.rect(Rect::new(u, b, 130., 64.), 10., &Paint::color(p.raised));
        left(
            c,
            u + 12.,
            b + 19.,
            &date(TOTAL - n + i),
            12.,
            530.,
            p.muted,
        );
        left(c, u + 12., b + 42., &formatted(m, cur[i]), 17., 660., p.ink);
    }
}
fn donut(c: &mut Canvas, r: Rect, v: &View) {
    let p = v.theme.palette();
    let (x, y) = r.center();
    let radius = r.h.min(r.w) * 0.37;
    let mut angle = -TAU * 0.25;
    for (i, part) in v.data.shares(v.days()).iter().enumerate() {
        let end = angle + part * TAU;
        let mut path = Path::new();
        let active = v.channel.is_none_or(|ch| ch == i);
        path.arc(
            x,
            y,
            radius,
            angle + 0.026,
            end - 0.026,
            femtovg::Solidity::Hole,
        );
        let mut arc = Paint::color(alpha(series_color(p, i), if active { 1. } else { 0.25 }));
        arc.set_line_width(radius * 0.22);
        c.vg.stroke_path(&path, &arc);
        angle = end;
    }
    let amount = v.data.value(0, v.channel, TOTAL, v.days());
    text(
        c,
        (x, y - 7.),
        &format!("${:.1}k", amount / 1000.),
        if radius < 60. { 16. } else { 21. },
        680.,
        p.ink,
        Align::Center,
    );
    text(
        c,
        (x, y + 13.),
        "Revenue",
        11.,
        500.,
        p.muted,
        Align::Center,
    );
}
pub fn paint(c: &mut Canvas, r: Rect, id: &str, v: &View) {
    let p = v.theme.palette();
    let (cx, cy) = r.center();
    match id {
        "logo" => {
            for i in 0..10 {
                c.vg.save();
                c.vg.translate(cx, cy);
                c.vg.rotate(i as f32 * TAU / 10.);
                c.rect(
                    Rect::new(-1.6, -15., 3.2, 10.),
                    1.6,
                    &Paint::color(p.accent),
                );
                c.vg.restore();
            }
        }
        "theme-icon" | "goal-icon" => {
            let (label, icon) = if id == "theme-icon" {
                (v.theme.name(), Icon::Theme)
            } else {
                (
                    if v.goal.is_some() {
                        "Edit goal"
                    } else {
                        "Set goal"
                    },
                    Icon::Target,
                )
            };
            icon.draw(c, Rect::new(r.x + 17., cy - 9., 18., 18.), p.ink);
            left(c, r.x + 45., cy, label, 13., 560., p.ink);
        }
        "date" => {
            Icon::Calendar.draw(c, Rect::new(r.x + 6., cy - 8., 16., 16.), p.muted);
            left(
                c,
                r.x + 32.,
                cy,
                &format!("{} – Jun 30, 2026", date(TOTAL - v.days())),
                13.,
                480.,
                p.muted,
            );
        }
        "revenue-plot" => metric(c, r, v, 0),
        "orders-plot" => metric(c, r, v, 1),
        "average-plot" => metric(c, r, v, 2),
        "line-plot" => line_chart(c, r, v),
        "donut" => donut(c, r, v),
        "web-row" | "social-row" | "stores-row" | "partners-row" => {
            let j = match id {
                "web-row" => 0,
                "social-row" => 1,
                "stores-row" => 2,
                _ => 3,
            };
            c.dot(r.x + 9., cy, 4., series_color(p, j));
            left(c, r.x + 21., cy, CHANNELS[j], 13., 530., p.ink);
            text(
                c,
                (r.x + r.w - 6., cy),
                &format!("{:.1}%", v.data.shares(v.days())[j] * 100.),
                13.,
                590.,
                p.muted,
                Align::Right,
            );
        }
        _ => (),
    }
}
pub fn dialog(c: &mut Canvas, r: Rect, v: &View) {
    let p = v.theme.palette();
    c.rect(r, 0., &Paint::color(Color::rgba(0, 0, 0, 146)));
    let (x, y) = r.center();
    let b = Rect::new(x - 201., y - 112., 402., 224.);
    c.rect(b, 17., &Paint::color(p.ground));
    left(
        c,
        b.x + 24.,
        b.y + 32.,
        "Daily revenue goal",
        20.,
        660.,
        p.ink,
    );
    left(
        c,
        b.x + 24.,
        b.y + 59.,
        "Across all channels, in US dollars",
        13.,
        440.,
        p.muted,
    );
    c.rect(
        Rect::new(b.x + 24., b.y + 82., 354., 46.),
        9.,
        &Paint::color(p.raised),
    );
    left(
        c,
        b.x + 39.,
        b.y + 105.,
        &format!("$ {}│", v.draft),
        18.,
        560.,
        p.ink,
    );
    if let Some(s) = &v.error {
        left(c, b.x + 24., b.y + 147., s, 12., 530., p.negative)
    }
    left(
        c,
        b.x + 24.,
        b.y + 188.,
        "Enter to save   ·   Escape to cancel   ·   Delete to clear",
        13.,
        490.,
        p.muted,
    )
}
