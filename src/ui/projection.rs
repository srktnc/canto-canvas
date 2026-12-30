use super::{Element, Transform2D, Ui};
use crate::shader::Camera;

impl Element {
    // Flatten each nested plane at its origin. The same affine matrix feeds
    // painting and inverse hit testing. The root GPU pass remains projective.
    pub(super) fn project_child(&self, child: &Element, matrix: Transform2D) -> Transform2D {
        let Some([x, y, z, local]) = child.visual.transform.projection() else {
            return matrix;
        };
        let (sx, cx) = x.sin_cos();
        let (sy, cy) = y.sin_cos();
        let (ax, ay) = child.visual.origin.point(child.bounds);
        let (ox, oy) = self.style.perspective_origin.point(self.bounds);
        let w = 1. - z * (local + self.style.inverse_perspective);
        if w <= 0.0001 || (child.style.hide_back && cx * cy <= 0.) {
            return Transform2D::scaling(0., 0.);
        }
        let k = 1. / w;
        let shift = z * self.style.inverse_perspective * k;
        matrix
            * Transform2D::translation(-ax, -ay)
            * Transform2D::new(cy * k, 0., sx * sy * k, cx * k, 0., 0.)
            * Transform2D::translation(ax + (ax - ox) * shift, ay + (ay - oy) * shift)
    }
}

impl Ui {
    /// Animate matched view rectangles from a previous layout. Only destination
    /// elements with a layout-transition duration participate. Pass a class to
    /// include just the named group. Both trees must have completed layout.
    pub fn transition_from(&mut self, previous: &Ui, class: Option<&str>) -> Result<usize, String> {
        if previous.size.is_none() || self.size.is_none() {
            return Err("lay out both views before starting a transition".into());
        }
        fn named(ui: &Ui) -> Result<std::collections::HashMap<String, usize>, String> {
            let mut names = std::collections::HashMap::new();
            for (i, el) in ui.elements.iter().enumerate() {
                if let Some(name) = el.style.computed.get("view-transition-name")
                    && name != "none"
                    && names.insert(name.clone(), i).is_some()
                {
                    return Err(format!("duplicate view transition name {name}"));
                }
            }
            Ok(names)
        }
        let from = named(previous)?;
        let mut count = 0;
        for (name, index) in named(self)? {
            let Some(&source) = from.get(&name) else {
                continue;
            };
            let el = &mut self.elements[index];
            if el.style.layout_transition.seconds == 0.
                || class.is_some_and(|group| {
                    !el.style
                        .computed
                        .get("view-transition-class")
                        .is_some_and(|v| v.split_whitespace().any(|s| s == group && s != "none"))
                })
            {
                continue;
            }
            let r = previous.elements[source].bounds;
            if r.w <= 0. || r.h <= 0. || el.bounds.w <= 0. || el.bounds.h <= 0. {
                continue;
            }
            el.layout_motion = crate::motion::LayoutMotion::from_rect(r);
            el.dirty = true;
            count += 1;
        }
        self.running |= count > 0;
        Ok(count)
    }

    pub(super) fn sort_depth(
        &mut self,
        range: std::ops::Range<usize>,
        sorted_parent: Option<usize>,
    ) {
        if !self.sheet.depth_order || range.is_empty() {
            return;
        }
        let parent = self.elements[range.start]
            .parent
            .filter(|&i| Some(i) != sorted_parent);
        for i in parent.into_iter().chain(range) {
            let el = &self.elements[i];
            if !el.style.preserve_depth || el.children.len() < 2 {
                continue;
            }
            let (head, tail) = self.elements.split_at_mut(i + 1);
            let depth = |j: usize| {
                let child = &tail[j - i - 1];
                let z = child.visual.transform.projection().map_or(0., |v| v[2]);
                (child.style.z, z, child.style.order, j)
            };
            head[i].children.sort_unstable_by(|&a, &b| {
                let a = depth(a);
                let b = depth(b);
                a.0.cmp(&b.0)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then(a.2.cmp(&b.2))
                    .then(a.3.cmp(&b.3))
            });
        }
    }
    /// Sample the latest root CSS transform for a host using a ProjectedPlane.
    /// Call after drawing into the plane's source. The second pass maps the
    /// whole UI around its center. Distances convert CSS pixels to device pixels.
    /// Ordinary flat roots return None and need no projection pass.
    pub fn projection(&self, scale: f32) -> Option<Camera> {
        let [x, y, z, inverse_focal] = self.elements[0].visual.transform.projection()?;
        Some(Camera {
            rotation: [x, y],
            depth: z * scale,
            focal: if inverse_focal == 0. {
                f32::MAX
            } else {
                scale / inverse_focal
            },
            scale: 1.,
            clear: wgpu::Color::TRANSPARENT,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_requires_a_projected_root() {
        let css = "Box{ transform: perspective(900px) rotateY(-15deg); }";
        assert!(Ui::parse("<Box/>", css).is_err());
        assert!(Ui::parse("<ProjectedScene><Box/></ProjectedScene>", css).is_err());
        let css = "Box { animation: tilt 2s ease; } @keyframes tilt {to{transform:rotateX(25deg)}}";
        assert!(Ui::parse("<Box/>", css).is_err());
        assert!(Ui::parse("<ProjectedScene><Box/></ProjectedScene>", css).is_err());
        let flat = Ui::parse("<Box/>", "Box{transform:rotate(10deg)}").unwrap();
        assert!(flat.projection(1.).is_none());
    }
    #[test]
    fn child_depth_controls_hits_scale_and_culling() {
        let mut ui = Ui::parse(
            "<Box><Near/><Far/><Back/></Box>",
            "Box { perspective: 200px; perspective-origin: left top; transform-style: preserve-3d }
             Near,Far,Back {position:absolute;left:10px;top:10px;width:30px;height:30px}
             Near {transform: translate3d(0px,0px,100px)}
             Far {transform: translateZ(-20px)}
             Back {transform: translateZ(150px) rotateY(180deg);backface-visibility:hidden}",
        )
        .unwrap();
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(ui.inspect_at(25., 25.), Some(1));
        assert_eq!(ui.inspect_at(75., 75.), Some(1));
        assert_eq!(ui.inspect_at(12., 12.), Some(2));
        assert_eq!(ui.world(1).transform_point(10., 10.), (20., 20.));
    }
    #[test]
    fn animated_siblings_cross_static_depth_and_restore_source_order() {
        let mut ui = Ui::parse(
            "<Root><A/><Still/><B/></Root>",
            "Root {transform-style:preserve-3d}
             A,Still,B {position:absolute;left:0px;top:0px;width:100px;height:100px}
             A,B {animation:swap 1s linear infinite alternate}
             B {animation-direction:alternate-reverse}
             @keyframes swap {from{transform:translateZ(-20px)}to{transform:translateZ(20px)}}",
        )
        .unwrap();
        ui.layout(100., 100.);
        for (ms, order) in [
            (0, [1, 2, 3]),
            (750, [3, 2, 1]),
            (1500, [1, 2, 3]),
            (1750, [1, 2, 3]),
        ] {
            ui.advance_animations(std::time::Duration::from_millis(ms));
            assert_eq!(ui.elements[0].children, order);
            assert_eq!(ui.inspect_at(50., 50.), Some(order[2]));
        }
    }
    #[test]
    fn named_view_transitions_interpolate_and_filter_by_class() {
        let mut old = Ui::parse(
            "<Root><A/></Root>",
            "A{height:60px;width:60px;view-transition-name:hero}",
        )
        .unwrap();
        let mut new = Ui::parse("<Root><B/></Root>", "B{height:60px;width:120px;margin-left:100px;view-transition-name:hero;view-transition-class:big card;layout-transition:1s linear}").unwrap();
        assert!(new.transition_from(&old, None).is_err());
        old.layout(300., 100.);
        new.layout(300., 100.);
        assert_eq!(new.transition_from(&old, Some("label")).unwrap(), 0);
        assert_eq!(new.transition_from(&old, Some("card")).unwrap(), 1);
        new.update(0.);
        assert_eq!(new.world(1).transform_point(100., 0.), (0., 0.));
        new.update(0.5);
        assert_eq!(new.world(1).transform_point(220., 0.), (140., 0.));
        new.update(1.);
        assert_eq!(new.world(1).transform_point(100., 0.), (100., 0.));
    }
    #[test]
    fn offset_anchor_positions_center_on_path() {
        let mut ui = Ui::parse("<Box><Card/></Box>", "Card{width:40px;height:20px;offset-anchor:center;offset-path:path('M0 0 L100 0');offset-distance:50%}").unwrap();
        ui.layout(250., 200.);
        ui.update(0.);
        assert_eq!(ui.world(1).transform_point(20., 10.), (50., 0.));
    }
    #[test]
    fn css_camera_tracks_elapsed_time_and_dpi() {
        let mut ui=Ui::parse("<ProjectedScene/>","
            ProjectedScene { animation: angle 2s linear forwards; }
            @keyframes angle{
                from{ transform: perspective(1000px) translateZ(-100px) rotateY(5deg) rotateX(10deg) }
                to{ transform: perspective(1000px) translateZ(100px) rotateY(25deg) rotateX(30deg) }
            }
        ").unwrap();
        ui.layout(800., 600.);
        ui.update(0.5);
        let camera = ui.projection(2.).unwrap();
        assert!((camera.focal - 2000.).abs() < 0.01);
        assert_eq!(camera.depth, -100.);
        assert!((camera.rotation[0].to_degrees() - 15.).abs() < 0.001);
        assert!((camera.rotation[1].to_degrees() - 10.).abs() < 0.001);
    }
}

impl Ui {
    /// Project a host-rendered element texture through its current ancestor
    /// transforms. The result maps normalized texture coordinates to viewport
    /// fractions. Use MappedPlane to draw and PlaneMap::unproject to pick.
    /// This opt-in pass excludes fixed/sticky positioning and ancestor clips.
    pub fn plane_map(&self, index: usize) -> Option<crate::shader::PlaneMap> {
        let (width, height) = self.size?;
        let leaf = self.elements.get(index)?;
        let r = leaf.bounds;
        if width <= 0. || height <= 0. || r.w <= 0. || r.h <= 0. {
            return None;
        }
        let mut basis = [
            [r.x, r.y, 0., 1.],
            [r.x + r.w, r.y, 0., 1.],
            [r.x, r.y + r.h, 0., 1.],
        ];
        let mut next = Some(index);
        while let Some(i) = next {
            let el = &self.elements[i];
            if el.style.hidden
                || el.style.layout.display == taffy::Display::None
                || matches!(
                    el.style.layout.position,
                    taffy::Position::Sticky | taffy::Position::Fixed
                )
            {
                return None;
            }
            let [a, b, c, d, e, f] = el.visual.matrix(el.bounds).0;
            let (ox, oy) = el.visual.origin.point(el.bounds);
            let [rx, ry, depth, focal] = el.visual.transform.projection().unwrap_or_default();
            let (sx, cx) = rx.sin_cos();
            let (sy, cy) = ry.sin_cos();
            next = el.parent;
            for p in &mut basis {
                let [x, y, z, w] = *p;
                let (x, y) = (x * a + y * c + (e - ox) * w, x * b + y * d + (f - oy) * w);
                let (y, z) = (y * cx - z * sx, y * sx + z * cx);
                let (x, mut z) = (x * cy + z * sy, z * cy - x * sy + depth * w);
                let mut w = w - z * focal;
                let (mut x, mut y) = (x + ox * w, y + oy * w);
                if let Some(j) = next {
                    let parent = &self.elements[j];
                    let (px, py) = parent.style.perspective_origin.point(parent.bounds);
                    let delta = z * parent.style.inverse_perspective;
                    x -= px * delta + parent.scroll.0 * w;
                    y -= py * delta + parent.scroll.1 * w;
                    w -= delta;
                    if !parent.style.preserve_depth {
                        z = 0.;
                    }
                }
                *p = [x, y, z, w];
            }
        }
        crate::shader::PlaneMap::from_basis(
            basis.map(|[x, y, _, w]| [x / width, y / height, w]),
            leaf.style.hide_back,
        )
    }
}

#[test]
fn nested_rotations_compose_and_reject_backfaces() {
    let mut ui=Ui::parse("<Root><Mid><Leaf id='leaf'/></Mid></Root>","Root{perspective:400px} Mid{height:120px;transform-style:preserve-3d;transform:rotateY(35deg)}Leaf{height:120px;transform:rotateY(-35deg);backface-visibility:hidden}").unwrap();
    ui.try_layout(240., 120.).unwrap();
    let map = ui.plane_map(2).unwrap();
    let [u, v] = map.unproject([0.2, 0.75]).unwrap();
    assert!((u - 0.2).abs() < 1e-5 && (v - 0.75).abs() < 1e-5);
    ui.set_property("leaf", "transform", "rotateY(100deg)")
        .unwrap();
    ui.try_layout(240., 120.).unwrap();
    ui.update(0.);
    assert!(ui.plane_map(2).is_none());
}

#[test]
#[ignore = "requires a GPU"]
fn nested_plane_readback_matches_inverse_hit_coordinates() {
    use crate::{
        paint::Canvas,
        shader::{MappedPlane, Shader, ShaderParams, viewport},
        window::Gpu,
    };
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut c, "output", 240, 160).unwrap();
    let source = viewport(&gpu, &mut c, "card", 180, 128).unwrap();
    let shader = Shader::new(
        &gpu,
        "fn shade(uv:vec2f)->vec4f{return vec4f(uv,0.,1.);}",
        source.format(),
    )
    .unwrap();
    shader
        .render(&gpu, &source, ShaderParams::default())
        .unwrap();
    let pass = MappedPlane::new(&gpu, target.format(), &source).unwrap();
    let mut ui=Ui::parse("<Root><Mid><Leaf/></Mid></Root>","Root{perspective:300px;padding:16px 30px}Mid{transform-style:preserve-3d;transform:rotateY(-30deg)} Leaf{height:128px;transform:translateZ(12px) rotateX(20deg)}").unwrap();
    ui.try_layout(240., 160.).unwrap();
    let map = ui.plane_map(2).unwrap();
    pass.render(&gpu, &target, map).unwrap();
    let pixels = crate::snapshot::read_rgba(&gpu, &target).unwrap();
    for (x, y) in [(64, 54), (120, 80), (164, 88), (1, 1)] {
        let i = (y * 240 + x) * 4;
        let uv = map.unproject([(x as f32 + 0.5) / 240., (y as f32 + 0.5) / 160.]);
        if x == 1 {
            assert!(uv.is_none());
            assert_eq!(pixels[i + 3], 0);
            continue;
        }
        for (actual, expected) in pixels[i..i + 2].iter().zip(uv.unwrap()) {
            assert!((*actual as f32 / 255. - expected).abs() < 0.01);
        }
    }
}
