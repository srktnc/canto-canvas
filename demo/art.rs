use canto_canvas::paint::*;
use std::f32::consts::{PI, TAU};

pub const PALETTES: [[&str; 5]; 4] = [
    ["ff9638", "ffbd84", "ff628c", "bc85ff", "507fff"],
    ["00a692", "68ffe0", "58d7ff", "497dff", "7245ff"],
    ["d7ff42", "f7ffb4", "8aff95", "18d99b", "04a373"],
    ["5a6788", "a1afd0", "ffffff", "bccdea", "8696bb"],
];
#[derive(Default, Clone, Copy, PartialEq)]
pub enum Form {
    #[default]
    Wave,
    Orbit,
    Bloom,
}

pub struct Art {
    pub form: Form,
    pub time: f32,
    pub speed: f32,
    pub amplitude: f32,
    pub lines: usize,
    pub palette: usize,
}
impl Default for Art {
    fn default() -> Self {
        Self {
            form: Form::Wave,
            time: 2.4,
            speed: 1.,
            amplitude: 0.65,
            lines: 64,
            palette: 0,
        }
    }
}
impl Art {
    pub fn advance(&mut self, seconds: f32) {
        self.time = (self.time + seconds * self.speed) % 12.;
    }
    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        c.vg.save();
        c.vg.scissor(r.x, r.y, r.w, r.h);
        c.vg.translate(r.x, r.y);
        let (w, h) = (r.w, r.h);
        let area = Rect::new(0., 0., w, h);
        let cols = PALETTES[self.palette].map(Color::hex);
        let phase = TAU * self.time / 12.;
        c.rect(area, 0., &Paint::color(Color::hex("0b0b12")));
        for (u, v, i) in [(0.22, 0.54, 0), (0.53, 0.55, 2), (0.82, 0.47, 4)] {
            let mut a = cols[i];
            a.a = 0.105;
            let mut b = a;
            b.a = 0.;
            c.rect(
                area,
                0.,
                &Paint::radial_gradient(w * u, h * v, 0., w * 0.42, a, b),
            );
        }
        let mut grid = Path::new();
        for x in (16..w as usize).step_by(28) {
            for y in (16..h as usize).step_by(28) {
                grid.rect(x as f32, y as f32, 1.2, 1.2);
            }
        }
        c.vg.fill_path(&grid, &Paint::color(Color::rgba(227, 224, 255, 32)));
        let mut ink = Paint::linear_gradient_stops(
            0.,
            h * 0.66,
            w,
            h * 0.35,
            cols.into_iter()
                .enumerate()
                .map(|(i, color)| (i as f32 * 0.25, color)),
        );
        ink.set_line_width(1.15);
        let amp = 0.3 + self.amplitude;
        for j in 0..self.lines {
            let f = j as f32 / (self.lines - 1) as f32;
            let k = f - 0.5;
            let mut path = Path::new();
            let n = 360;
            for i in 0..=n {
                let u = i as f32 / n as f32;
                let a = u * TAU;
                let (x, y) = match self.form {
                    Form::Wave => {
                        let p = a * 1.36 - 0.43 + 0.45 * phase.sin();
                        let bend = 0.105 * (a * 2.1 + phase + k * 3.1).sin();
                        let ridge = 0.21 * (p - k * 2.2 + 0.4 * (a + phase).cos()).sin();
                        let warp = 0.08 * (a * 1.25 - phase + k * 4.).cos();
                        (u * w, h * (0.53 + amp * (ridge + bend + warp)))
                    }
                    Form::Orbit => {
                        let theta = phase + f * PI;
                        let x = 0.39 * a.cos();
                        let y = (0.08 + amp * 0.12) * (a + 0.3 * phase.sin()).sin();
                        (
                            w * 0.5 + h * (x * theta.cos() - y * theta.sin()),
                            h * 0.52 + h * (x * theta.sin() + y * theta.cos()),
                        )
                    }
                    Form::Bloom => {
                        let rad = 0.22 + 0.11 * f + amp * 0.085 * (a * 6. + k * 4. + phase).cos();
                        let t = a + phase * 0.5 + f * 0.3;
                        (w * 0.5 + h * rad * t.cos(), h * 0.52 + h * rad * t.sin())
                    }
                };
                if i == 0 {
                    path.move_to(x, y)
                } else {
                    path.line_to(x, y)
                }
            }
            if self.form != Form::Wave {
                path.close();
            }
            c.vg.set_global_alpha(0.54 + 0.38 * (f * PI).sin());
            c.vg.stroke_path(&path, &ink);
        }
        c.vg.restore();
    }
}
