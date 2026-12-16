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
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::render::{self, Camera, Corner, Paint};
use crate::trace::{self, Scene as TraceScene, Settings as TraceSettings};
use crate::tint::Tint;

/// Opens a window showing this mesh, and keeps it open until it is closed.
/// One part of what the window draws: its mesh, how it is painted, and — when it is a tinted
/// garment — the mask and palette behind that paint.
pub struct Part {
    pub corners: Vec<Corner>,
    pub paint: Paint,
    pub tint: Option<Tint>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragMode { Orbit, Pan, Dolly }

#[derive(Clone, Copy, Debug)]
pub struct WindowSettings {
    pub raytrace: bool,
    pub bounces: u32,
    pub shadows: bool,
    pub spp: u32,
    pub fps_cap: u32,
}
impl Default for WindowSettings {
    fn default() -> Self { WindowSettings { raytrace: true, bounces: 1, shadows: true, spp: 1, fps_cap: 0 } }
}

pub fn show_parts(parts: Vec<Part>, camera: Camera, title: &str) -> Result<(), String> {
    show_parts_scene(parts, camera, title, None, WindowSettings::default())
}

/// As [`show_parts`], and `s` writes every part's tint palette/rows back into the scene TSV it came from.
pub fn show_parts_scene(parts: Vec<Part>, camera: Camera, title: &str, scene: Option<String>, settings: WindowSettings) -> Result<(), String> {
    let draw_parts: Vec<(Vec<Corner>, Paint)> = parts.iter().map(|p| (p.corners.clone(), p.paint.clone())).collect();
    let trace_scene = if settings.raytrace { TraceScene::build(&draw_parts) } else { None };
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = App {
        parts,
        camera,
        title: title.to_string(),
        scene,
        note: None,
        window: None,
        surface: None,
        dragging: None,
        drag_mode: DragMode::Orbit,
        drag_button: None,
        shift: false,
        control: false,
        home_camera: camera,
        size: (1280, 800),
        dirty: true,
        last_frame: None,
        render_ms: 0.0,
        frames_per_second: 0.0,
        show_stats: true,
        raytrace: settings.raytrace,
        trace_settings: TraceSettings { bounces: settings.bounces, shadows: settings.shadows, spp: settings.spp },
        trace_scene,
        rays: 0,
        fps_cap: settings.fps_cap,
        monitor_hz: 60,
        epoch: std::time::Instant::now(),
        log_path: std::env::var("RAGE_WINDOW_LOG").ok().filter(|v| !v.is_empty()),
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}

struct App {
    parts: Vec<Part>,
    camera: Camera,
    title: String,
    /// The scene TSV this window was opened from; `s` writes the tint choices back into it.
    scene: Option<String>,
    /// One-line note shown after a key action (saved / failed).
    note: Option<String>,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    /// Where the mouse was when a drag started.
    dragging: Option<(f64, f64)>,
    drag_mode: DragMode,
    drag_button: Option<MouseButton>,
    shift: bool,
    control: bool,
    home_camera: Camera,
    size: (u32, u32),
    dirty: bool,
    /// Frame timing: always measured, always available. A creator tool says what it costs the
    /// moment you ask, and F1 is the asking — it is not a setting, it is the honest half of the
    /// picture.
    last_frame: Option<std::time::Instant>,
    render_ms: f32,
    frames_per_second: f32,
    show_stats: bool,
    raytrace: bool,
    trace_settings: TraceSettings,
    trace_scene: Option<TraceScene>,
    rays: u64,
    fps_cap: u32,
    monitor_hz: u32,
    epoch: std::time::Instant,
    log_path: Option<String>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let hint = " · drag orbit · Shift/right-drag pan · wheel zoom · Home reset · 1-3 layer · [ ] row · P palette · s save · T tracer · B bounces · H shadows · G spp · F cap · F1 stats";
        let attributes = Window::default_attributes()
            .with_title(format!("{}{hint}", self.title))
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
        self.monitor_hz = window.current_monitor().and_then(|m| m.refresh_rate_millihertz()).map(|m| (m / 1000).max(24) as u32).unwrap_or(60);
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
                        Key::Named(NamedKey::Home) => {
                            self.camera = self.home_camera;
                            self.dirty = true;
                        }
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
                                let layer = c.as_str().parse::<usize>().unwrap_or(1) - 1;
                                for part in self.parts.iter_mut() {
                                    if let Some(tint) = part.tint.as_mut() {
                                        tint.layer = layer;
                                    }
                                }
                                self.dirty = true;
                            }
                            "]" | "+" | "=" => self.step_tint(1),
                            "[" | "-" | "_" => self.step_tint(-1),
                            "}" => self.step_tint(16),
                            "{" => self.step_tint(-16),
                            "T" => { self.raytrace = !self.raytrace; self.dirty = true; }
                            "B" => { self.trace_settings.bounces = (self.trace_settings.bounces + 1) % 4; self.dirty = true; }
                            "H" => { self.trace_settings.shadows = !self.trace_settings.shadows; self.dirty = true; }
                            "G" => { self.trace_settings.spp = if self.trace_settings.spp >= 2 { 1 } else { 2 }; self.dirty = true; }
                            "F" => {
                                let caps = [self.monitor_hz, 30, 60, 120, 144, 0];
                                let next = caps.iter().skip_while(|&&c| c != self.fps_cap).nth(1).copied().unwrap_or(caps[0]);
                                self.fps_cap = next;
                                self.dirty = true;
                            }
                            // F1 quiets the readout, it does not turn the measuring off.
                            "f1" | "F1" => {
                                self.show_stats = !self.show_stats;
                                self.dirty = true;
                            }
                            // The palette itself: walk the catalog beside the one in use.
                            "p" => self.step_palette(1),
                            "P" => self.step_palette(-1),
                            "s" => self.save_scene(),
                            "r" | "R" => {
                                for part in self.parts.iter_mut() {
                                    if let Some(tint) = part.tint.as_mut() {
                                        tint.rows = [255, 255, 255];
                                    }
                                }
                                self.rebake();
                                self.dirty = true;
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.shift = modifiers.state().shift_key();
                self.control = modifiers.state().control_key() || modifiers.state().super_key();
            }
            WindowEvent::MouseInput { state, button, .. } => match state {
                ElementState::Pressed => {
                    if matches!(button, MouseButton::Left | MouseButton::Middle | MouseButton::Right) {
                        self.drag_button = Some(button);
                        self.drag_mode = if self.control {
                            DragMode::Dolly
                        } else if self.shift || button == MouseButton::Right {
                            DragMode::Pan
                        } else {
                            DragMode::Orbit
                        };
                        self.dragging = Some((0.0, 0.0));
                    }
                }
                ElementState::Released => {
                    if self.drag_button == Some(button) {
                        self.drag_button = None;
                        self.dragging = None;
                    }
                }
                _ => {}
            },
            WindowEvent::CursorMoved { position, .. } => {
                if let Some((last_x, last_y)) = self.dragging {
                    let (x, y) = (position.x, position.y);
                    if last_x != 0.0 || last_y != 0.0 {
                        let dx = (x - last_x) as f32;
                        let dy = (y - last_y) as f32;
                        match self.drag_mode {
                            DragMode::Orbit => {
                                // Blender / OrbitControls direction: drag right orbits right, drag down raises the camera.
                                self.camera.yaw -= dx * 0.01;
                                self.camera.pitch = (self.camera.pitch + dy * 0.01).clamp(-1.5, 1.5);
                            }
                            DragMode::Pan => self.pan_camera(dx, dy),
                            DragMode::Dolly => {
                                self.camera.distance = (self.camera.distance * (dy * 0.012).exp()).max(0.05);
                            }
                        }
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
                self.camera.distance = (self.camera.distance * (-steps as f32 * 0.12).exp()).max(0.05);
                self.dirty = true;
            }
            WindowEvent::Resized(size) => {
                self.size = (size.width.max(1), size.height.max(1));
                self.dirty = true;
            }
            WindowEvent::RedrawRequested => self.redraw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // Continuous presentation paced in `redraw` by sleeping before present until the previous
        // present is at least 1/cap old. Input only marks the scene dirty, so queued drags and key
        // repeats coalesce into the next frame; a sleep before present blocks the loop for the
        // remaining slice of the budget, never presenting faster than the cap.
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

impl App {
    /// Pans the target in the camera plane: dragging right moves the scene right, dragging down moves it down.
    fn pan_camera(&mut self, dx: f32, dy: f32) {
        let (sy, cy) = self.camera.yaw.sin_cos();
        let (sp, cp) = self.camera.pitch.sin_cos();
        let forward = [-cp * cy, -cp * sy, -sp];
        let mut right = [forward[1], -forward[0], 0.0];
        let rlen = (right[0] * right[0] + right[1] * right[1]).sqrt().max(1e-5);
        right = [right[0] / rlen, right[1] / rlen, 0.0];
        let up = [
            right[1] * forward[2] - right[2] * forward[1],
            right[2] * forward[0] - right[0] * forward[2],
            right[0] * forward[1] - right[1] * forward[0],
        ];
        let scale = 2.0 * self.camera.distance * (self.camera.fov * 0.5).tan() / self.size.1.max(1) as f32;
        for k in 0..3 {
            self.camera.target[k] += -right[k] * dx * scale + up[k] * dy * scale;
        }
    }

    /// Walks the edited layer's row on every tinted part, wrapping through the palette.
    fn step_tint(&mut self, delta: i32) {
        let mut changed = false;
        for part in self.parts.iter_mut() {
            let Some(tint) = part.tint.as_mut() else {
                continue;
            };
            let layer = tint.layer.min(2);
            let row = i32::from(tint.rows[layer]) + delta;
            tint.rows[layer] = row.rem_euclid(256) as u8;
            changed = true;
        }
        if changed {
            self.rebake();
            self.dirty = true;
        }
    }

    /// Walks the palette catalog on every tinted part, keeping the rows.
    fn step_palette(&mut self, delta: i32) {
        let mut changed = false;
        for part in self.parts.iter_mut() {
            if let Some(tint) = part.tint.as_mut() {
                tint.step_palette(delta);
                changed = true;
            }
        }
        if changed {
            self.rebake();
            self.dirty = true;
        }
    }

    /// Writes the parts' current tint palette names and rows back into the scene TSV (columns 3/4),
    /// leaving everything else on each line as it was.
    fn save_scene(&mut self) {
        let Some(path) = self.scene.clone() else {
            self.note = Some("no scene file to save".into());
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            self.note = Some(format!("cannot read {path}"));
            return;
        };
        let mut out = String::new();
        let mut part = 0usize;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                out.push_str(line);
                out.push('\n');
                continue;
            }
            if let Some(tint) = self.parts.get(part).and_then(|p| p.tint.as_ref()) {
                let mut fields: Vec<String> = line.split('\t').map(str::to_string).collect();
                while fields.len() < 6 {
                    fields.push(String::new());
                }
                if fields[3].starts_with('#') {
                    // flat colour column: leave the line's own colour alone
                } else {
                    fields[3] = tint.palette_name.clone();
                    fields[4] = format!("{},{},{}", tint.rows[0], tint.rows[1], tint.rows[2]);
                }
                out.push_str(&fields.join("\t"));
            } else {
                out.push_str(line);
            }
            out.push('\n');
            part += 1;
        }
        match std::fs::write(&path, out) {
            Ok(()) => self.note = Some(format!("saved {path}")),
            Err(error) => self.note = Some(format!("cannot write {path}: {error}")),
        }
        println!("rage-view: {}", self.note.as_deref().unwrap_or(""));
    }

    /// Re-bakes every tinted part's texture from its own mask and palette.
    fn rebake(&mut self) {
        for part in self.parts.iter_mut() {
            if let Some(tint) = part.tint.as_ref() {
                part.paint.texture = Some(tint.baked());
            }
        }
    }

    fn redraw(&mut self) {
        let (Some(window), Some(surface)) = (self.window.as_ref(), self.surface.as_mut()) else {
            return;
        };
        let size = window.inner_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        let started = std::time::Instant::now();
        let parts: Vec<(Vec<Corner>, Paint)> = self.parts.iter().map(|part| (part.corners.clone(), part.paint.clone())).collect();
        let frame = if self.raytrace {
            if let Some(scene) = self.trace_scene.as_ref() {
                let t = scene.trace(&parts, self.camera, width, height, self.trace_settings);
                self.rays = t.rays + t.shadow_rays;
                let _ = (t.primary_covered, t.bounces, t.ms);
                // keep the same Frame shape for the presentation path: trace returns depth + image only
                render::Frame { image: t.image, triangles_drawn: parts.iter().map(|p| p.0.len()/3).sum(), pixels_covered: t.primary_covered, normal_mapped: 0, depth: t.depth }
            } else { render::render_many(&parts, self.camera, width, height, 1) }
        } else { render::render_many(&parts, self.camera, width, height, 1) };
        let rendered = started.elapsed().as_secs_f32() * 1000.0;
        // Smoothed, because a single frame's time is noise; the number shown is what the next frame
        // will probably cost, not what the last one happened to cost.
        self.render_ms = if self.render_ms == 0.0 { rendered } else { self.render_ms * 0.8 + rendered * 0.2 };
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
        let cap = if self.fps_cap > 0 { self.fps_cap } else { self.monitor_hz };
        let interval = std::time::Duration::from_secs_f64(1.0 / cap.max(1) as f64);
        // Hold the present until at least 1/cap after the previous one: render time costs the
        // schedule first, then the remaining slice is idle wait, so presented fps can never exceed
        // the cap while a slow frame simply presents as fast as it finishes (below the cap).
        if let Some(previous) = self.last_frame {
            let target = previous + interval;
            let now = std::time::Instant::now();
            if now < target {
                std::thread::sleep(target - now);
            }
        }
        let _ = buffer.present();
        let presented = std::time::Instant::now();
        let presented_fps = if let Some(previous) = self.last_frame {
            let seconds = presented.duration_since(previous).as_secs_f32().max(1e-4);
            let instantaneous = 1.0 / seconds;
            if self.frames_per_second == 0.0 {
                instantaneous
            } else {
                self.frames_per_second * 0.8 + instantaneous * 0.2
            }
        } else {
            0.0
        };
        self.last_frame = Some(presented);
        self.frames_per_second = presented_fps;
        if let Some(path) = &self.log_path {
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                use std::io::Write;
                let _ = writeln!(file, "{:.6},{:.3},{:.3},{:.3},{:.3}", presented.duration_since(self.epoch).as_secs_f64() * 1000.0, rendered, self.render_ms, presented_fps, cap as f32);
            }
        }
        let (triangles, pixels_covered) = (frame.triangles_drawn, frame.pixels_covered);
        let active = self.parts.iter().find_map(|part| part.tint.as_ref());
        let tint_note = match active {
            Some(tint) => {
                let swatch = tint.swatch(tint.layer);
                format!(
                    "  |  {} rows {}  layer {}  #{:02x}{:02x}{:02x}   [1-3 layer, [ ] row, {{ }} ±16, P palette, R reset]",
                    tint.palette_name,
                    tint.rows_text(),
                    tint.layer + 1,
                    swatch[0],
                    swatch[1],
                    swatch[2]
                )
            }
            None => String::new(),
        };
        if self.show_stats {
            window.set_title(&format!(
                "{} — {} · {} tri, {} parts, {:.1} ms, {:.0} fps, cap {}{}",
                self.title,
                if self.raytrace { format!("ray b{} s{} g{}", self.trace_settings.bounces, if self.trace_settings.shadows { 1 } else { 0 }, self.trace_settings.spp) } else { "raster".into() },
                triangles,
                self.parts.len(),
                self.render_ms,
                self.frames_per_second,
                if self.fps_cap > 0 { self.fps_cap } else { self.monitor_hz },
                tint_note
            ));
        } else {
            window.set_title(&self.title);
        }
        let _ = pixels_covered;
        self.dirty = false;
    }
}
