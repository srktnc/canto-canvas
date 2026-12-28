//! Local axes projected into the same logical coordinate system as the HUD.
use canto_host::paint::{Align, Canvas, Color, Paint, Path, Rect};
use glam::{Mat4, Quat, Vec2, Vec3};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}
impl Default for Pose {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}
impl Pose {
    pub fn matrix(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position)
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Mode {
    #[default]
    Move,
    Rotate,
    Scale,
}
const TOOLS: [(Mode, &str); 3] = [
    (Mode::Move, "W   Move"),
    (Mode::Rotate, "E   Rotate"),
    (Mode::Scale, "R   Scale"),
];
const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

#[derive(Clone, Copy)]
struct Handle {
    origin: Vec2,
    dir: Vec2,
    pixels: f32,
    perspective: f32,
}
impl Handle {
    fn project(camera: Mat4, pose: Pose, i: usize, size: Vec2) -> Option<Self> {
        let p = camera * pose.position.extend(1.);
        let d = camera * (pose.rotation * AXES[i]).extend(0.);
        if p.w <= 0. || p.z < 0. || p.z > p.w {
            return None;
        }
        let ndc = p.truncate().truncate() / p.w;
        let half = size * Vec2::new(0.5, -0.5);
        let tangent = (d.truncate().truncate() - ndc * d.w) * half / p.w;
        let pixels = tangent.length();
        if !pixels.is_finite() || pixels < 1. {
            return None;
        }
        Some(Self {
            origin: size * 0.5 + ndc * half,
            dir: tangent / pixels,
            pixels,
            perspective: d.w / p.w,
        })
    }
    fn tip(self) -> Vec2 {
        self.origin + self.dir * 86.
    }
}
#[derive(Clone, Copy)]
struct Drag {
    axis: usize,
    start: Vec2,
    handle: Handle,
    before: Pose,
}
#[derive(Default)]
pub struct Gizmo {
    pub pose: Pose,
    pub(crate) mode: Mode,
    drag: Option<Drag>,
    undo: Vec<Pose>,
    redo: Vec<Pose>,
}
fn tab(size: Vec2, index: usize) -> Rect {
    Rect::new(
        (size.x - 296.).max(124.) + index as f32 * 92.,
        16.,
        88.,
        36.,
    )
}
impl Gizmo {
    pub fn active(&self) -> bool {
        self.drag.is_some()
    }
    pub fn mode(&mut self, mode: Mode) {
        self.cancel();
        self.mode = mode
    }
    pub fn cancel(&mut self) {
        if let Some(d) = self.drag.take() {
            self.pose = d.before
        }
    }
    fn record(&mut self, old: Pose) {
        if old != self.pose {
            if self.undo.len() == 100 {
                self.undo.remove(0);
            }
            self.undo.push(old);
            self.redo.clear();
        }
    }
    pub fn release(&mut self) {
        if let Some(d) = self.drag.take() {
            self.record(d.before)
        }
    }
    pub fn reset(&mut self) {
        self.cancel();
        let old = std::mem::take(&mut self.pose);
        self.record(old)
    }
    pub fn history(&mut self, redo: bool) {
        self.cancel();
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(p) = from.pop() {
            to.push(std::mem::replace(&mut self.pose, p));
        }
    }
    pub fn press(&mut self, p: Vec2, size: Vec2, camera: Mat4, selected: bool) -> bool {
        for (i, (mode, _)) in TOOLS.into_iter().enumerate() {
            let r = tab(size, i);
            if (r.x..r.x + r.w).contains(&p.x) && (r.y..r.y + r.h).contains(&p.y) {
                self.mode(mode);
                return true;
            }
        }
        if !selected {
            return false;
        }
        let mut closest = 15.;
        for i in 0..3 {
            if let Some(handle) = Handle::project(camera, self.pose, i, size) {
                let distance = p.distance(handle.tip());
                if distance < closest {
                    closest = distance;
                    self.drag = Some(Drag {
                        axis: i,
                        start: p,
                        handle,
                        before: self.pose,
                    });
                }
            }
        }
        self.active()
    }
    pub fn motion(&mut self, p: Vec2) {
        let Some(d) = self.drag else { return };
        if !p.is_finite() {
            return;
        }
        let axis = AXES[d.axis];
        let delta = p - d.start;
        let along = delta.dot(d.handle.dir);
        let mut pose = d.before;
        match self.mode {
            Mode::Move => {
                // Invert the perspective divide along this particular axis.
                let denom = d.handle.pixels - along * d.handle.perspective;
                if denom <= 0. {
                    return;
                }
                let distance = along / denom;
                if distance.abs() > 20. || 1. + distance * d.handle.perspective < 0.1 {
                    return;
                }
                pose.position += pose.rotation * axis * distance;
            }
            Mode::Rotate => {
                let angle = d.handle.dir.perp_dot(delta) / 86.;
                pose.rotation = (pose.rotation * Quat::from_axis_angle(axis, angle)).normalize();
            }
            Mode::Scale => {
                pose.scale[d.axis] = (pose.scale[d.axis] * (along / 86.).exp()).clamp(0.05, 20.)
            }
        }
        self.pose = pose;
    }
    pub fn paint(&self, c: &mut Canvas, rect: Rect, camera: Mat4, selected: bool) {
        let size = Vec2::new(rect.w, rect.h);
        let text = |c: &mut Canvas, r, s: &str, col| {
            c.text(
                r,
                s,
                c.font(Color::hex(col), 13., 550., false),
                Align::Center,
            );
        };
        if selected {
            if rect.w >= 790. {
                let values = match self.mode {
                    Mode::Move => self.pose.position,
                    Mode::Rotate => {
                        let (x, y, z) = self.pose.rotation.to_euler(glam::EulerRot::XYZ);
                        Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees())
                    }
                    Mode::Scale => self.pose.scale,
                };
                let suffix = if self.mode == Mode::Rotate { "°" } else { "" };
                let start = (rect.w - 160.) * 0.5 - 153.;
                c.rect(
                    Rect::new(start, 16., 306., 36.),
                    8.,
                    &Paint::color(Color::hex("101b2ee0")),
                );
                for (i, (axis, hex)) in [("X", "ff8790"), ("Y", "64edb5"), ("Z", "91c6ff")]
                    .into_iter()
                    .enumerate()
                {
                    text(
                        c,
                        Rect::new(start + 102. * i as f32, 16., 102., 36.),
                        &format!("{axis}  {:.2}{suffix}", values[i]),
                        hex,
                    );
                }
            }
            for (i, (label, hex)) in [("X", "ff6977"), ("Y", "64edb5"), ("Z", "7ebaff")]
                .into_iter()
                .enumerate()
            {
                let Some(h) = Handle::project(camera, self.pose, i, size) else {
                    continue;
                };
                let tip = h.tip();
                let active = self.drag.is_some_and(|d| d.axis == i);
                let mut paint = Paint::color(Color::hex(hex));
                paint.set_line_width(if active { 4. } else { 2.5 });
                let mut line = Path::new();
                line.move_to(h.origin.x, h.origin.y);
                line.line_to(tip.x, tip.y);
                c.vg.stroke_path(&line, &paint);
                c.dot(
                    tip.x,
                    tip.y,
                    if active { 15. } else { 12. },
                    Color::hex(hex),
                );
                text(
                    c,
                    Rect::new(tip.x - 12., tip.y - 12., 24., 24.),
                    label,
                    "101c2b",
                );
                c.dot(h.origin.x, h.origin.y, 4., Color::white());
            }
        }
        for (i, (mode, label)) in TOOLS.into_iter().enumerate() {
            let r = tab(size, i);
            c.rect(
                r,
                8.,
                &Paint::color(Color::hex(if mode == self.mode {
                    "5551bc"
                } else {
                    "26344a"
                })),
            );
            text(c, r, label, "ffffff");
        }
        let hint = if !selected {
            "Click a face to select a node"
        } else {
            match self.mode {
                Mode::Move => "Drag an axis handle to move",
                Mode::Rotate => "Drag across an axis to rotate",
                Mode::Scale => "Drag an axis handle to scale",
            }
        };
        let r = Rect::new((rect.w - 490.) * 0.5, rect.h - 52., 490., 36.);
        c.rect(r, 10., &Paint::color(Color::hex("101b2ee0")));
        text(
            c,
            r,
            &format!("{hint}    ·    Z / Y undo / redo    ·    F reset"),
            "dce5ff",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::pick;
    fn setup() -> (Gizmo, Mat4, Vec2) {
        let view = glam::camera::rh::view::look_at_mat4(Vec3::new(1., 1., 3.), Vec3::ZERO, Vec3::Y);
        let camera = glam::camera::rh::proj::directx::perspective(0.8, 2., 0.05, 40.) * view;
        (Gizmo::default(), camera, Vec2::new(1000., 500.))
    }
    #[test]
    fn moving_projects_to_cursor_and_updates_face_picking() {
        let (mut g, camera, size) = setup();
        let h = Handle::project(camera, g.pose, 0, size).unwrap();
        assert!(g.press(h.tip(), size, camera, true));
        for distance in [8., 32., 95.] {
            g.motion(h.tip() + h.dir * distance);
        }
        g.release();
        let next = Handle::project(camera, g.pose, 0, size).unwrap();
        assert!(next.origin.distance(h.origin + h.dir * 95.) < 0.001);
        let vp = camera * g.pose.matrix();
        let triangle = [
            Vec3::new(-0.1, -0.1, 0.),
            Vec3::new(0.1, -0.1, 0.),
            Vec3::new(0., 0.1, 0.),
        ];
        assert_eq!(pick(&[triangle], vp, Vec2::ZERO), None);
        assert_eq!(
            pick(&[triangle], vp, vp.project_point3(Vec3::ZERO).truncate()),
            Some(0)
        );
        let moved = g.pose;
        g.history(false);
        assert_eq!(g.pose, Pose::default());
        g.history(true);
        assert_eq!(g.pose, moved);
        g.reset();
        assert_eq!(g.pose, Pose::default());
        g.history(false);
        assert_eq!(g.pose, moved);
    }
    #[test]
    fn rotate_scale_cancel_and_undo_branch() {
        let (mut g, camera, size) = setup();
        let h = Handle::project(camera, g.pose, 2, size).unwrap();
        g.mode(Mode::Rotate);
        assert!(!g.press(h.tip(), size, camera, false));
        assert!(g.press(h.tip(), size, camera, true));
        g.motion(h.tip() + Vec2::new(-h.dir.y, h.dir.x) * 86.);
        assert!((g.pose.rotation.dot(Quat::from_rotation_z(1.)) - 1.).abs() < 0.0001);
        g.release();
        g.history(false);
        g.mode(Mode::Scale);
        g.press(h.tip(), size, camera, true);
        g.motion(h.tip() - h.dir * 999.);
        assert_eq!(g.pose.scale, Vec3::new(1., 1., 0.05));
        g.cancel();
        assert_eq!(g.pose, Pose::default());
        g.press(h.tip(), size, camera, true);
        g.motion(h.tip() + h.dir * 999.);
        g.release();
        g.history(true);
        assert_eq!(g.pose.scale, Vec3::new(1., 1., 20.));
        assert_eq!(g.pose.rotation, Quat::IDENTITY);
    }
    #[test]
    fn collapsed_axes_and_hidden_pivots_do_not_capture() {
        assert!(Handle::project(Mat4::IDENTITY, Pose::default(), 2, Vec2::splat(500.)).is_none());
        let (mut g, camera, size) = setup();
        g.pose.position = Vec3::new(2., 2., 6.);
        assert!(Handle::project(camera, g.pose, 0, size).is_none());
    }
}
