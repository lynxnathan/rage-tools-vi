//! A window for the rasterizer: the same pixels as the PNG path, orbitable.
//!
//! No renderer and no shader of its own — `render()` already produces an RGBA frame, and this puts it
//! on screen through a CPU surface. That keeps one drawing path for both the files this project writes
//! and the window a person looks at, which is the point: a picture that lies in a window and a picture
//! that lies in a PNG cannot disagree.

use std::num::NonZeroU32;
use std::rc::Rc;

use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

use crate::render::{self, Camera, Corner, Paint};
use crate::tint::Tint;

/// Opens a window showing this mesh, and keeps it open until it is closed.
pub fn show(corners: Vec<Corner>, paint: Paint, camera: Camera, title: &str, tint: Option<Tint>) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = App {
        corners,
        paint,
        camera,
        title: title.to_string(),
        window: None,
        surface: None,
        dragging: None,
        size: (1280, 800),
        dirty: true,
        tint,
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}

struct App {
    corners: Vec<Corner>,
    paint: Paint,
    camera: Camera,
    title: String,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    /// Where the mouse was when a drag started.
    dragging: Option<(f64, f64)>,
    size: (u32, u32),
    dirty: bool,
    tint: Option<Tint>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attributes = Window::default_attributes()
            .with_title(&self.title)
            .with_inner_size(winit::dpi::LogicalSize::new(self.size.0, self.size.1));
        let Ok(window) = event_loop.create_window(attributes) else {
            event_loop.exit();
            return;
        };
        let window = Rc::new(window);
        let context = match softbuffer::Context::new(window.clone()) {
            Ok(context) => context,
            Err(error) => {
                eprintln!("rage-view: no window surface: {error}");
                event_loop.exit();
                return;
            }
        };
        match softbuffer::Surface::new(&context, window.clone()) {
            Ok(surface) => self.surface = Some(surface),
            Err(error) => {
                eprintln!("rage-view: no window surface: {error}");
                event_loop.exit();
                return;
            }
        }
        self.window = Some(window);
        self.dirty = true;
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } => {
                use winit::keyboard::{Key, NamedKey};
                if event.state == ElementState::Pressed {
                    match event.logical_key {
                        Key::Named(NamedKey::Escape) | Key::Named(NamedKey::Space) => event_loop.exit(),
                        Key::Named(NamedKey::ArrowLeft) => {
                            self.camera.yaw -= 0.1;
                            self.dirty = true;
                        }
                        Key::Named(NamedKey::ArrowRight) => {
                            self.camera.yaw += 0.1;
                            self.dirty = true;
                        }
                        Key::Named(NamedKey::ArrowUp) => {
                            self.camera.pitch = (self.camera.pitch + 0.1).min(1.5);
                            self.dirty = true;
                        }
                        Key::Named(NamedKey::ArrowDown) => {
                            self.camera.pitch = (self.camera.pitch - 0.1).max(-1.5);
                            self.dirty = true;
                        }
                        // The modifier: pick a layer, then walk the palette rows.
                        Key::Character(c) => match c.as_str() {
                            "1" | "2" | "3" => {
                                if let Some(tint) = self.tint.as_mut() {
                                    tint.layer = c.as_str().parse::<usize>().unwrap_or(1) - 1;
                                    self.dirty = true;
                                }
                            }
                            "]" | "+" | "=" => self.step_tint(1),
                            "[" | "-" | "_" => self.step_tint(-1),
                            "}" => self.step_tint(16),
                            "{" => self.step_tint(-16),
                            "r" | "R" => {
                                if let Some(tint) = self.tint.as_mut() {
                                    tint.rows = [255, 255, 255];
                                    self.dirty = true;
                                    self.rebake();
                                }
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                self.dragging = match state {
                    ElementState::Pressed => self.dragging.or(Some((0.0, 0.0))),
                    ElementState::Released => None,
                };
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some((last_x, last_y)) = self.dragging {
                    let (x, y) = (position.x, position.y);
                    if last_x != 0.0 || last_y != 0.0 {
                        self.camera.yaw += (x - last_x) as f32 * 0.01;
                        self.camera.pitch = (self.camera.pitch - (y - last_y) as f32 * 0.01).clamp(-1.5, 1.5);
                        self.dirty = true;
                    }
                    self.dragging = Some((x, y));
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 50.0,
                };
                self.camera.distance *= 1.0 - steps as f32 * 0.1;
                self.camera.distance = self.camera.distance.max(0.05);
                self.dirty = true;
            }
            WindowEvent::Resized(size) => {
                self.size = (size.width.max(1), size.height.max(1));
                self.dirty = true;
            }
            WindowEvent::RedrawRequested => self.redraw(),
            _ => {}
        }
        if self.dirty {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            self.dirty = false;
        }
    }
}

impl App {
    /// Walks the edited layer's row, wrapping through the palette.
    fn step_tint(&mut self, delta: i32) {
        let Some(tint) = self.tint.as_mut() else {
            return;
        };
        let layer = tint.layer.min(2);
        let row = i32::from(tint.rows[layer]) + delta;
        tint.rows[layer] = row.rem_euclid(256) as u8;
        self.rebake();
        self.dirty = true;
    }

    /// The texture the mesh is drawn with, re-baked when the tint changes.
    fn rebake(&mut self) {
        if let Some(tint) = self.tint.as_ref() {
            self.paint.texture = Some(tint.baked());
        }
    }

    fn redraw(&mut self) {
        let (Some(window), Some(surface)) = (self.window.as_ref(), self.surface.as_mut()) else {
            return;
        };
        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        let frame = render::render(&self.corners, &self.paint, self.camera, width, height, 1);
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return;
        };
        if surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };
        let pixels = frame.image.rgba.chunks_exact(4);
        for (target, source) in buffer.iter_mut().zip(pixels) {
            // softbuffer's word is 0x00RRGGBB.
            *target = (u32::from(source[0]) << 16) | (u32::from(source[1]) << 8) | u32::from(source[2]);
        }
        let _ = buffer.present();
        let (triangles, pixels_covered) = (frame.triangles_drawn, frame.pixels_covered);
        let tint_note = match &self.tint {
            Some(tint) => {
                let swatch = tint.swatch(tint.layer);
                format!(
                    "  |  rows {}  layer {}  #{:02x}{:02x}{:02x}   [1-3 layer, [ ] row, {{ }} ±16, R reset]",
                    tint.rows_text(),
                    tint.layer + 1,
                    swatch[0],
                    swatch[1],
                    swatch[2]
                )
            }
            None => String::new(),
        };
        window.set_title(&format!(
            "{} — {triangles} triangles, yaw {:.0}°, pitch {:.0}°{}",
            self.title,
            self.camera.yaw.to_degrees(),
            self.camera.pitch.to_degrees(),
            tint_note
        ));
        let _ = pixels_covered;
        self.dirty = false;
    }
}
