use super::Ui;
use crate::shader::Camera;

impl Ui {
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
