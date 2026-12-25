//! Small editable, isometric scene. Geometry is built directly from world
//! coordinates and depth-sorted before painting. No background or prop images.
use canto_canvas::paint::*;
use std::f32::consts::TAU;

pub const PALETTE: [&str; 5] = ["ff8c66", "f3bd6a", "55d9af", "79cdff", "bc93ff"];
pub const KINDS: [&str; 4] = ["Signal tower", "Fir tree", "Crystal", "Cargo"];

#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub kind: usize,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub scale: f32,
    pub tint: usize,
    pub visible: bool,
}
impl Entity {
    pub fn new(kind: usize, x: i32, y: i32) -> Self {
        Self {
            kind,
            x,
            y,
            z: 0,
            scale: 0.5,
            tint: [0, 2, 4, 1][kind],
            visible: true,
        }
    }
    pub fn factor(&self) -> f32 {
        0.5 + self.scale
    }
    pub fn base(&self, camera: Camera) -> (f32, f32) {
        camera.project(self.x as f32, self.y as f32, self.z as f32 * 0.25)
    }
    fn height(&self) -> f32 {
        self.factor() * [3.35, 2.15, 1.42, 0.83][self.kind]
    }
    pub fn depth(&self) -> i32 {
        self.x + self.y
    }
    pub fn pick(&self, camera: Camera, pos: (f32, f32)) -> bool {
        let (x, y) = self.base(camera);
        let (u, v) = ((pos.0 - x) / camera.size, (y - pos.1) / camera.size);
        self.visible
            && u.abs() <= self.factor() * 0.74
            && v >= -self.factor() * 0.36
            && v <= self.height()
    }
}

#[derive(Clone, Copy)]
pub struct Camera {
    pub center: (f32, f32),
    pub size: f32,
}
impl Camera {
    pub fn new(view: Rect, zoom: f32, pan: (f32, f32)) -> Self {
        let (x, y) = view.center();
        Self {
            center: (x + pan.0, y + pan.1 + view.h * 0.035),
            size: zoom * (view.w / 19.5).min(view.h / 13.).max(4.),
        }
    }
    pub fn project(self, x: f32, y: f32, z: f32) -> (f32, f32) {
        (
            self.center.0 + (x - y) * self.size,
            self.center.1 + ((x + y) * 0.5 - z) * self.size,
        )
    }
    pub fn unproject(self, x: f32, y: f32, z: f32) -> (f32, f32) {
        let a = (x - self.center.0) / (2. * self.size);
        let b = (y - self.center.1) / self.size + z;
        (a + b, b - a)
    }
}
fn shade(c: Color, gain: f32) -> Color {
    Color::rgbf(
        (c.r * gain).min(1.),
        (c.g * gain).min(1.),
        (c.b * gain).min(1.),
    )
}
fn line(c: &mut Canvas, points: &[(f32, f32)], color: Color, width: f32) {
    let mut path = Path::new();
    path.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        path.line_to(x, y)
    }
    let mut p = Paint::color(color);
    p.set_line_width(width);
    c.vg.stroke_path(&path, &p)
}
fn poly(c: &mut Canvas, p: &[(f32, f32)], ink: Color) {
    let mut path = Path::new();
    path.move_to(p[0].0, p[0].1);
    for &(x, y) in &p[1..] {
        path.line_to(x, y)
    }
    path.close();
    c.vg.fill_path(&path, &Paint::color(ink));
}
fn ellipse(c: &mut Canvas, x: f32, y: f32, width: f32, height: f32, ink: Color) {
    let mut p = Path::new();
    p.ellipse(x, y, width, height);
    c.vg.fill_path(&p, &Paint::color(ink))
}
fn glow(c: &mut Canvas, x: f32, y: f32, r: f32, ink: Color) {
    c.rect(
        Rect::new(x - r, y - r, 2. * r, 2. * r),
        0.,
        &Paint::radial_gradient(x, y, 0., r, ink, Color { a: 0., ..ink }),
    )
}
fn block(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, color: Color) {
    let d = w * 0.5;
    poly(
        c,
        &[(x - w, y), (x, y + d), (x, y + d + h), (x - w, y + h)],
        shade(color, 0.69),
    );
    poly(
        c,
        &[(x, y + d), (x + w, y), (x + w, y + h), (x, y + d + h)],
        shade(color, 0.48),
    );
    poly(c, &[(x, y - d), (x + w, y), (x, y + d), (x - w, y)], color);
}

fn prism(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, ink: Color) {
    poly(
        c,
        &[(x - w, y), (x, y + w * 0.48), (x, y - h)],
        shade(ink, 0.86),
    );
    poly(
        c,
        &[(x, y + w * 0.48), (x + w, y), (x, y - h)],
        shade(ink, 0.56),
    );
    poly(
        c,
        &[(x - w, y), (x - w * 0.47, y + w * 0.23), (x, y - h)],
        shade(ink, 1.2),
    );
}

fn soil(c: &mut Canvas, cam: Camera, grid: bool, t: f32) {
    let w = cam.size;
    for depth in -8..=8 {
        for x in -4..=4 {
            let y: i32 = depth - x;
            if !(-4..=4).contains(&y) {
                continue;
            }
            let (u, v) = cam.project(x as f32, y as f32, 0.);
            let river = x == 2 && y >= -1 || x >= 2 && y == -1;
            let path = y == 0 && x < 2 || x == 0 && y.abs() < 3;
            let hash = ((x + 4) * 19 + (y + 4) * 31) % 7;
            let tint = if river {
                Color::hex("358cb5")
            } else if path {
                Color::hex("91a3b2")
            } else {
                Color::hex("4a9991")
            };
            let rock = Color::hex(if hash % 2 == 0 { "343c66" } else { "3c476f" });
            let height = if river { 0.13 } else { 0.32 };
            block(
                c,
                u,
                v + w * 0.32,
                w + 0.25,
                w * (1.05 + 0.11 * hash as f32),
                rock,
            );
            block(
                c,
                u,
                v + w * (0.32 - height),
                w + 0.12,
                w * height,
                shade(tint, 0.86 + hash as f32 * 0.038),
            );
            if river {
                let phase = t * 1.6 + u * 0.3;
                let g = u + w * 0.24 * phase.sin();
                line(
                    c,
                    &[(g - w * 0.19, v + w * 0.23), (g + w * 0.19, v + w * 0.04)],
                    Color::hex("93deef"),
                    1.4,
                );
            } else if grid {
                line(
                    c,
                    &[(u - w, v), (u, v + w * 0.5), (u + w, v)],
                    Color::hex("14334778"),
                    0.8,
                );
            }
            if !river && !path && hash < 3 {
                for i in 0..3 {
                    let at = u + (i as f32 - 1.) * w * 0.12;
                    line(
                        c,
                        &[(at, v), (at + 0.03 * w, v - w * (0.08 + 0.035 * i as f32))],
                        Color::hex("b8ecb17d"),
                        1.1,
                    )
                }
            }
        }
    }
}

fn tower(c: &mut Canvas, x: f32, y: f32, w: f32, color: Color, t: f32) {
    let white = Color::hex("f1f4ed");
    let dark = Color::hex("384565");
    block(c, x, y - w * 0.2, w * 1.02, w * 0.2, dark);
    block(c, x, y - w * 0.43, w * 0.86, w * 0.23, white);
    block(c, x, y - w * 1.66, w * 0.67, w * 1.23, shade(white, 0.91));
    block(c, x, y - w * 1.21, w * 0.68, w * 0.26, color);
    block(c, x, y - w * 1.76, w * 0.79, w * 0.13, dark);
    block(c, x, y - w * 1.88, w * 0.74, w * 0.12, color);
    block(c, x, y - w * 2.39, w * 0.48, w * 0.52, Color::hex("9bf7ff"));
    for s in [-1., 1.] {
        line(
            c,
            &[
                (x + w * 0.45 * s, y - w * 1.86),
                (x + w * 0.45 * s, y - w * 2.39),
            ],
            dark,
            w * 0.073,
        );
    }
    line(c, &[(x, y - w * 1.6), (x, y - w * 2.2)], dark, w * 0.084);
    prism(c, x, y - w * 2.41, w * 0.74, w * 0.66, color);
    line(c, &[(x, y - w * 3.0), (x, y - w * 3.42)], white, w * 0.048);
    let pulse = (t * 3.).sin() * 0.3 + 0.68;
    glow(c, x, y - w * 3.42, w * 0.85, Color { a: pulse, ..color });
    c.dot(x, y - w * 3.42, w * 0.085, Color::white());
    for j in 0..2 {
        let mut ring = Path::new();
        let layer = (t * 0.54 + j as f32 * 0.5).fract();
        let r = (0.3 + layer * 1.35) * w;
        ring.ellipse(x, y - w * 3.42, r, r * 0.35);
        let mut stroke = Paint::color(Color {
            a: (1. - layer) * 0.8,
            ..color
        });
        stroke.set_line_width(1.4);
        c.vg.stroke_path(&ring, &stroke);
    }
    let i = (t * 0.7).rem_euclid(TAU);
    let (u, v) = (x + 1.25 * w * i.cos(), y - w * 2.1 + w * 0.4 * i.sin());
    c.dot(u, v, 0.065 * w, white);
}
pub fn viewport(
    c: &mut Canvas,
    r: Rect,
    cam: Camera,
    objects: &[Entity],
    selected: usize,
    grid: bool,
    t: f32,
) {
    c.vg.save();
    c.vg.intersect_scissor(r.x, r.y, r.w, r.h);
    c.rect(
        r,
        0.,
        &Paint::linear_gradient(
            r.x,
            r.y,
            r.x,
            r.y + r.h,
            Color::hex("282a48"),
            Color::hex("121522"),
        ),
    );
    let s = cam.size;
    let (cx, cy) = cam.center;
    for i in -15..=15 {
        let start = i as f32 * s;
        line(
            c,
            &[
                (cx - 16. * s, cy + start - 8. * s),
                (cx + 16. * s, cy + start + 8. * s),
            ],
            Color::hex("b7b8ff15"),
            0.8,
        );
        line(
            c,
            &[
                (cx - 16. * s, cy + start + 8. * s),
                (cx + 16. * s, cy + start - 8. * s),
            ],
            Color::hex("b7b8ff15"),
            0.8,
        );
    }
    for i in 0..55 {
        let x = r.x + r.w * ((i * 199 % 389) as f32 / 389.);
        let y = r.y + r.h * ((i * 181 % 283) as f32 / 283.);
        c.dot(
            x,
            y,
            if i % 5 == 0 { 1.4 } else { 0.7 },
            Color::hex("c3cfff7f"),
        )
    }
    glow(c, cx, cy, s * 9., Color::hex("8980ff30"));
    soil(c, cam, grid, t);
    let mut order: Vec<_> = (0..objects.len()).collect();
    order.sort_by_key(|&i| objects[i].depth());
    for i in order {
        let o = &objects[i];
        if !o.visible {
            continue;
        }
        let (x, y) = o.base(cam);
        let w = o.factor() * s;
        let color = Color::hex(PALETTE[o.tint]);
        ellipse(
            c,
            x + w * 0.08,
            y + o.z as f32 * s * 0.25,
            w * 0.76,
            w * 0.35,
            Color::hex("131d3960"),
        );
        if i == selected {
            let mut p = Path::new();
            p.ellipse(x, y, w * 1.25, w * 0.59);
            let mut ink = Paint::color(Color::hex("f8e18a"));
            ink.set_line_width(2.);
            c.vg.stroke_path(&p, &ink)
        }
        match o.kind {
            0 => tower(c, x, y, w, color, t),
            1 => {
                block(c, x, y - w * 0.48, w * 0.16, w * 0.48, Color::hex("9c6e55"));
                for layer in 0..3 {
                    let l = layer as f32;
                    prism(
                        c,
                        x,
                        y - w * (0.42 + 0.44 * l),
                        w * (0.72 - l * 0.11),
                        w * (1.0 - l * 0.11),
                        shade(color, 0.65 + 0.15 * l),
                    );
                }
            }
            2 => {
                let y = y - w * (0.45 + 0.14 * (t * 1.5 + i as f32).sin());
                glow(c, x, y, w * 1.2, Color { a: 0.4, ..color });
                prism(c, x, y, w * 0.41, w * 0.92, color);
                poly(
                    c,
                    &[(x - w * 0.41, y), (x, y + w * 0.63), (x, y + w * 0.19)],
                    shade(color, 0.74),
                );
                poly(
                    c,
                    &[(x + w * 0.41, y), (x, y + w * 0.63), (x, y + w * 0.19)],
                    shade(color, 0.48),
                );
            }
            _ => {
                block(c, x, y - w * 0.63, w * 0.62, w * 0.63, color);
                line(
                    c,
                    &[
                        (x - w * 0.31, y + w * 0.15),
                        (x - w * 0.31, y - w * 0.48),
                        (x + w * 0.31, y - w * 0.78),
                    ],
                    Color::hex("664458"),
                    w * 0.1,
                );
            }
        }
    }
    c.vg.restore();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projected_grid_and_picking() {
        let camera = Camera::new(Rect::new(12., 25., 480., 400.), 1.4, (31., -25.));
        let o = Entity::new(1, -2, 4);
        let (x, y) = o.base(camera);
        assert!(o.pick(camera, (x, y - 0.7 * camera.size)));
        assert!(!o.pick(camera, (x + 100., y)));
        let (a, b) = camera.unproject(x, y, 0.);
        assert!((a + 2.).abs() < 0.001 && (b - 4.).abs() < 0.001);
    }
}
