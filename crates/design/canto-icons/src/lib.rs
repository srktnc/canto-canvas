use canto_paint::{Canvas, Color, Paint, Path, Rect};
#[derive(Clone, Copy, Debug)]
pub enum Icon {
    Chart,
    ArrowUp,
    ArrowDown,
    Target,
    Check,
    Close,
    Add,
    Calendar,
    Theme,
    Cart,
    Receipt,
    User,
}
impl Icon {
    pub fn draw(self, c: &mut Canvas, r: Rect, ink: Color) {
        let n = r.w.min(r.h);
        if n <= 0. {
            return;
        }
        let (x, y) = r.center();
        c.vg.save();
        c.vg.translate(x - n * 0.5, y - n * 0.5);
        c.vg.scale(n / 24., n / 24.);
        let mut p = Path::new();
        let line = |p: &mut Path, pts: &[(f32, f32)]| {
            p.move_to(pts[0].0, pts[0].1);
            for &(x, y) in &pts[1..] {
                p.line_to(x, y)
            }
        };
        match self {
            Self::Chart => {
                line(&mut p, &[(3., 4.), (3., 21.), (21., 21.)]);
                line(&mut p, &[(6., 15.), (11., 9.), (15., 12.), (21., 4.)])
            }
            Self::ArrowUp | Self::ArrowDown => {
                if matches!(self, Self::ArrowDown) {
                    c.vg.translate(0., 24.);
                    c.vg.scale(1., -1.)
                }
                line(&mut p, &[(5., 19.), (19., 5.)]);
                line(&mut p, &[(7., 5.), (19., 5.), (19., 17.)]);
            }
            Self::Target => {
                p.circle(12., 12., 9.);
                p.circle(12., 12., 5.);
                p.circle(12., 12., 1.);
            }
            Self::Check => line(&mut p, &[(4., 12.), (9., 17.), (20., 6.)]),
            Self::Close => {
                line(&mut p, &[(5., 5.), (19., 19.)]);
                line(&mut p, &[(19., 5.), (5., 19.)]);
            }
            Self::Add => {
                line(&mut p, &[(12., 4.), (12., 20.)]);
                line(&mut p, &[(4., 12.), (20., 12.)]);
            }
            Self::Calendar => {
                p.rounded_rect(3., 5., 18., 16., 3.);
                line(&mut p, &[(3., 10.), (21., 10.)]);
                for x in [8., 16.] {
                    line(&mut p, &[(x, 3.), (x, 7.)]);
                }
            }
            Self::Theme => {
                p.circle(12., 12., 9.);
                line(&mut p, &[(12., 3.), (12., 21.)]);
                for y in [8., 12., 16.] {
                    line(&mut p, &[(12., y), (19., y)]);
                }
            }
            Self::Cart => {
                line(
                    &mut p,
                    &[
                        (2., 4.),
                        (5., 4.),
                        (8., 16.),
                        (18., 16.),
                        (21., 7.),
                        (6., 7.),
                    ],
                );
                p.circle(9., 20., 1.);
                p.circle(17., 20., 1.);
            }
            Self::Receipt => {
                line(
                    &mut p,
                    &[
                        (5., 21.),
                        (5., 3.),
                        (19., 3.),
                        (19., 21.),
                        (15., 18.),
                        (12., 21.),
                        (9., 18.),
                        (5., 21.),
                    ],
                );
                for y in [8., 12.] {
                    line(&mut p, &[(9., y), (15., y)]);
                }
            }
            Self::User => {
                p.circle(12., 8., 4.);
                p.move_to(4., 21.);
                p.bezier_to(4., 13., 20., 13., 20., 21.);
            }
        }
        let mut paint = Paint::color(ink);
        paint.set_line_width(1.8);
        paint.set_line_cap(femtovg::LineCap::Round);
        paint.set_line_join(femtovg::LineJoin::Round);
        c.vg.stroke_path(&p, &paint);
        c.vg.restore();
    }
}
