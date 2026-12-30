//! Shared presentation and input for the single-window examples.
use canto_canvas::ui::events::{Events, Key, ModifiersState};
pub use canto_canvas::{
    paint,
    ui::{Pointer, events::NamedKey},
};
use canto_canvas::{
    paint::Canvas,
    ui::{Action, Ui},
};
use std::{error::Error, time::Instant};
use wgpu::{CurrentSurfaceTexture as Frame, *};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub struct Host<'w> {
    surface: Surface<'w>,
    config: SurfaceConfiguration,
    device: Device,
    queue: Queue,
    canvas: Canvas,
    hud: Ui,
    events: Events,
    start: Instant,
    playing: bool,
    scale: f32,
    conversion: (f32, f32),
    visible: bool,
}

impl<'w> Host<'w> {
    pub fn new(window: impl Into<SurfaceTarget<'w>>) -> Result<Self> {
        let instance = Instance::default();
        let surface = instance.create_surface(window)?;
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .ok_or("unsupported surface")?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| matches!(f, TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm))
            .ok_or("surface requires a linear RGBA8 or BGRA8 format")?;
        let canvas = Canvas::from_wgpu(&device, &queue);
        let hud = Ui::parse(
            include_str!("../../../examples/host/hud.ui"),
            &canto_canvas::shadcn::DARK.application(include_str!("../../../examples/host/hud.css")),
        )?;
        Ok(Self {
            surface,
            config,
            device,
            queue,
            canvas,
            hud,
            events: Events::default(),
            start: Instant::now(),
            playing: false,
            scale: 1.,
            conversion: (1., 1.),
            visible: false,
        })
    }

    /// Input units can differ from both physical pixels and CSS pixels.
    pub fn viewport(&mut self, pixels: (u32, u32), input: (f32, f32), scale: f32) -> Result<()> {
        let (width, height) = pixels;
        if width == 0
            || height == 0
            || !input.0.is_finite()
            || !input.1.is_finite()
            || input.0 <= 0.
            || input.1 <= 0.
            || scale <= 0.
            || !scale.is_finite()
        {
            self.cancel();
            self.visible = false;
            return Ok(());
        }
        let resized = !self.visible || pixels != (self.config.width, self.config.height);
        let relayout = resized || self.scale != scale;
        if resized {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
        self.visible = true;
        self.scale = scale;
        self.conversion = (
            width as f32 / input.0 / scale,
            height as f32 / input.1 / scale,
        );
        if relayout {
            self.layout()?;
        }
        Ok(())
    }

    fn layout(&mut self) -> Result<()> {
        self.hud.try_layout(
            self.config.width as f32 / self.scale,
            self.config.height as f32 / self.scale,
        )?;
        Ok(())
    }

    pub fn pointer(&mut self, x: f32, y: f32, event: Pointer) -> Result<()> {
        if !self.visible || !x.is_finite() || !y.is_finite() {
            self.cancel();
            return Ok(());
        }
        let action = self.events.pointer(
            &mut self.hud,
            x * self.conversion.0,
            y * self.conversion.1,
            event,
        );
        self.handle(action)
    }
    /// Host sends one key-down per activation, suppressing keyboard repeat.
    pub fn key(&mut self, key: NamedKey) -> Result<()> {
        if !self.visible {
            return Ok(());
        }
        let action = self.events.key(
            &mut self.hud,
            Key::Named(key),
            ModifiersState::empty(),
            true,
        );
        self.handle(action)
    }
    fn handle(&mut self, action: Option<Action>) -> Result<()> {
        if let Some(Action::Click(id)) = action
            && id == "mode"
        {
            self.playing = !self.playing;
            self.hud
                .set_text("mode", if self.playing { "Pause" } else { "Play" });
            self.layout()?;
        }
        Ok(())
    }

    pub fn over_button(&self, x: f32, y: f32) -> bool {
        let (x, y) = (x * self.conversion.0, y * self.conversion.1);
        self.hud.elements().iter().any(|element| {
            let b = element.bounds;
            element.id == "mode" && (b.x..b.x + b.w).contains(&x) && (b.y..b.y + b.h).contains(&y)
        })
    }

    pub fn cancel(&mut self) {
        self.events.cancel(&mut self.hud);
    }

    pub fn playing(&self) -> bool {
        self.playing
    }
    pub fn device(&self) -> &Device {
        &self.device
    }
    pub fn queue(&self) -> &Queue {
        &self.queue
    }
    pub fn format(&self) -> TextureFormat {
        self.config.format
    }

    /// Logical HUD coordinates and extent, with the same DPI conversion as pointer().
    pub fn logical(&self, cursor: (f64, f64)) -> ([f32; 2], [f32; 2]) {
        (
            [
                cursor.0 as f32 * self.conversion.0,
                cursor.1 as f32 * self.conversion.1,
            ],
            [
                self.config.width as f32 / self.scale,
                self.config.height as f32 / self.scale,
            ],
        )
    }

    pub fn render(&mut self) -> Result<()> {
        self.render_with(|_, _, _, _, _| {})
    }

    pub fn render_with(
        &mut self,
        draw: impl FnOnce(&Device, &Queue, &mut CommandEncoder, &Texture, bool),
    ) -> Result<()> {
        self.render_layers(|d, q, e, t, play| {
            draw(d, q, e, t, play);
            |_: &mut Canvas, _: paint::Rect| {}
        })
    }

    /// Draw the scene, then its logical controls beneath the shared HUD.
    pub fn render_layers<F: FnOnce(&mut Canvas, paint::Rect)>(
        &mut self,
        draw: impl FnOnce(&Device, &Queue, &mut CommandEncoder, &Texture, bool) -> F,
    ) -> Result<()> {
        if !self.visible {
            return Ok(());
        }
        let smoke = std::env::var_os("CANTO_SMOKE").is_some();
        if smoke {
            let (x, y) = (40. / self.conversion.0, 32. / self.conversion.1);
            let before = self.playing;
            self.pointer(x, y, Pointer::Down)?;
            self.cancel();
            self.pointer(x, y, Pointer::Up)?;
            assert_eq!(self.playing, before);
            self.pointer(x, y, Pointer::Down)?;
            self.pointer(x, y, Pointer::Up)?;
            assert_ne!(self.playing, before);
            self.key(NamedKey::Tab)?;
            assert_eq!(self.hud.focused_id(), Some("mode"));
            self.key(NamedKey::Enter)?;
            assert_eq!(self.playing, before);
            self.key(NamedKey::Space)?;
            assert_ne!(self.playing, before);
        }
        let frame = match self.surface.get_current_texture() {
            Frame::Success(f) | Frame::Suboptimal(f) => f,
            _ if smoke => return Err("could not acquire smoke frame".into()),
            Frame::Outdated => {
                self.visible = false;
                return Ok(());
            }
            Frame::Occluded | Frame::Timeout => return Ok(()),
            Frame::Lost => return Err("surface lost".into()),
            Frame::Validation => return Err("surface validation failed".into()),
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let phase = self.start.elapsed().as_secs_f64();
        let color = if self.playing {
            Color {
                r: 0.12,
                g: 0.38,
                b: 0.6 + 0.25 * phase.sin(),
                a: 1.,
            }
        } else {
            Color {
                r: 0.04,
                g: 0.08,
                b: 0.14,
                a: 1.,
            }
        };
        encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &frame.texture.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(color),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let overlay = draw(
            &self.device,
            &self.queue,
            &mut encoder,
            &frame.texture,
            self.playing,
        );
        self.queue.submit([encoder.finish()]);
        self.canvas.overlay(&frame.texture, self.scale, |c, rect| {
            overlay(c, rect);
            self.hud.draw_at(c, self.start.elapsed(), |_, _| {});
        })?;
        self.queue.present(frame);
        if smoke {
            self.device.poll(PollType::wait_indefinitely())?;
        }
        Ok(())
    }
}
