//! Umbra: one window for every device, drawn with Direct3D 11, and only when something changes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controller;
mod devices;
mod dialog;
mod earbuds;
mod files;
mod frame;
mod gpu;
mod headphones;
mod home;
mod keyboard;
mod mouse;
mod names;
mod portraits;
mod shadow;
mod stage;
mod steps;
mod studio;
mod theme;
mod ui;
#[cfg(test)]
mod version;
mod widgets;

use std::error::Error;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use egui::ViewportId;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
use windows::core::{HSTRING, w};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, DeviceEvents, EventLoop, EventLoopProxy};
use winit::keyboard::PhysicalKey;
use winit::platform::windows::{CornerPreference, DeviceIdExtWindows, IconExtWindows, WindowAttributesExtWindows, WindowExtWindows};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Icon, Window, WindowId};

use gpu::Gpu;
use shadow::Shadow;
use ui::After;

/// What reaches the screen from outside.
pub enum Event {
    Devices(Box<devices::News>),
    Answer(Box<devices::Answer>),
    Keyboard(Box<keyboard::link::Answer>),
    /// How deep the keys are, while that is being tested.
    Depth(Box<keyboard::link::Live>),
    Controller(controller::link::Said),
    Headphones(headphones::link::Said),
    Colors,
}

/// The receiver of the mouse, among everything that moves the pointer.
const RECEIVER: &str = "VID_1D57&PID_FA60";
/// The shadow comes once Windows finished its animation of the window.
const SHADOW_WAIT: Duration = Duration::from_millis(220);

/// The icon from `build.rs`, in the exact sizes of this screen, so Windows does not stretch it.
fn set_icon(window: &Window, scale: f64) {
    let icon = |size: f64| {
        let side = (size * scale).round() as u32;
        Icon::from_resource(1, Some(PhysicalSize::new(side, side))).ok()
    };
    window.set_window_icon(icon(16.0));
    window.set_taskbar_icon(icon(32.0));
}

/// Everything that lives on the graphics card, made again if it starts over.
struct Screen {
    egui: egui::Context,
    input: egui_winit::State,
    gpu: Gpu,
    shadow: Shadow,
    shaded: bool,
}

struct Umbra {
    window: Window,
    handle: HWND,
    screen: Option<Screen>,
    state: ui::State,
    shade_at: Option<Instant>,
    draw_at: Option<Instant>,
    /// The person closed it while a device was busy.
    leaving: bool,
}

impl Screen {
    fn new(window: &Window, handle: HWND, accent: egui::Color32) -> Result<Self, Box<dyn Error>> {
        let egui = egui::Context::default();
        theme::fonts(&egui)?;
        theme::style(&egui, accent);
        let size = window.inner_size();
        let gpu = Gpu::new(handle, size.width, size.height)?;
        Ok(Self {
            input: egui_winit::State::new(egui.clone(), ViewportId::ROOT, window, None, None, None),
            shadow: Shadow::new(&gpu, window.scale_factor() as f32)?,
            egui,
            gpu,
            shaded: false,
        })
    }
}

impl Umbra {
    fn new(el: &ActiveEventLoop, proxy: EventLoopProxy<Event>) -> Result<Self, Box<dyn Error>> {
        let window = el.create_window(
            Window::default_attributes()
                .with_title("Umbra")
                .with_inner_size(LogicalSize::new(1180.0, 740.0))
                .with_min_inner_size(LogicalSize::new(900.0, 600.0))
                .with_decorations(false)
                .with_transparent(true)
                .with_no_redirection_bitmap(true)
                .with_corner_preference(CornerPreference::DoNotRound),
        )?;
        set_icon(&window, window.scale_factor());
        if let Some(monitor) = window.current_monitor() {
            let (at, all, own) = (monitor.position(), monitor.size(), window.outer_size());
            window.set_outer_position(PhysicalPosition::new(
                at.x + (all.width as i32 - own.width as i32) / 2,
                at.y + (all.height as i32 - own.height as i32) / 2,
            ));
        }
        let RawWindowHandle::Win32(raw) = window.window_handle()?.as_raw() else {
            return Err("janela sem identificador".into());
        };
        let handle = HWND(raw.hwnd.get() as _);
        frame::attach(handle, proxy);
        files::OWNER.store(raw.hwnd.get(), Ordering::Relaxed);
        let state = ui::State::new();
        let mut umbra = Self {
            screen: Some(Screen::new(&window, handle, state.accent)?),
            window,
            handle,
            state,
            shade_at: None,
            draw_at: None,
            leaving: false,
        };
        umbra.shade();
        Ok(umbra)
    }

    /// Keeps the shadow behind the window, or takes it away.
    fn shade(&mut self) {
        let Some(screen) = &mut self.screen else { return };
        if self.leaving || self.window.is_minimized() == Some(true) || self.window.is_maximized() {
            self.shade_at = None;
            if std::mem::take(&mut screen.shaded) {
                screen.shadow.hide();
            }
        } else if screen.shaded || self.shade_at.is_some_and(|at| at <= Instant::now()) {
            self.shade_at = None;
            screen.shaded = screen.shadow.follow(self.handle).is_ok();
        } else if self.shade_at.is_none() {
            self.shade_at = Some(Instant::now() + SHADOW_WAIT);
        }
    }

    /// Goes away from the screen, but ends only after the device answers.
    fn leave(&mut self) {
        self.leaving = true;
        self.window.set_visible(false);
        if let Some(screen) = &mut self.screen {
            screen.shadow.hide();
        }
    }

    fn draw(&mut self) -> Result<After, Box<dyn Error>> {
        let Some(screen) = &mut self.screen else {
            return Ok(After::Nothing);
        };
        let maximized = self.window.is_maximized();
        let input = screen.input.take_egui_input(&self.window);
        let mut after = After::Nothing;
        let output = screen.egui.run_ui(input, |root| after = ui::draw(root, &mut self.state, maximized));
        let (picture, platform, viewports) = egui_directx11::split_output(output);
        screen.input.handle_platform_output(&self.window, platform);
        screen.gpu.show(&screen.egui, picture, self.state.picture.take())?;
        // Animations ask for the next picture; without one, nothing is drawn.
        let wait = viewports.get(&ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        self.draw_at = Instant::now().checked_add(wait);
        if wait.is_zero() {
            self.draw_at = None;
            self.window.request_redraw();
        }
        Ok(after)
    }

    /// Draws; if the graphics card started over (driver update, reset), so does the screen.
    fn refresh(&mut self) -> Result<After, Box<dyn Error>> {
        let size = self.window.inner_size();
        if size.width == 0 || self.window.is_minimized() == Some(true) {
            return Ok(After::Nothing);
        }
        if let Ok(after) = self.draw() {
            return Ok(after);
        }
        self.screen = None;
        self.screen = Some(Screen::new(&self.window, self.handle, self.state.accent)?);
        self.shade();
        self.draw()
    }

    fn event(&mut self, event: WindowEvent) -> Result<After, Box<dyn Error>> {
        let Some(screen) = &mut self.screen else {
            return Ok(After::Nothing);
        };
        if let WindowEvent::KeyboardInput {
            event: key, is_synthetic, ..
        } = &event
        {
            let number = match key.physical_key {
                PhysicalKey::Code(code) if !key.repeat && !is_synthetic => names::number(code),
                _ => None,
            };
            if self.state.listening() {
                if let Some(number) = number {
                    self.state.hear(number, key.state.is_pressed());
                    self.window.request_redraw();
                }
                return Ok(After::Nothing);
            }
            if number.is_some_and(|number| self.state.typed(number, key.state.is_pressed())) {
                self.window.request_redraw();
            }
        }
        let response = screen.input.on_window_event(&self.window, &event);
        match event {
            WindowEvent::CloseRequested => return Ok(After::Close),
            WindowEvent::RedrawRequested => return self.refresh(),
            WindowEvent::Resized(size) => {
                // A failure here shows up again when drawing, where it is dealt with.
                let _ = screen.gpu.resize(size.width.max(1), size.height.max(1));
                if self.window.is_minimized() == Some(true) {
                    screen.gpu.rest();
                    self.state.leave();
                }
                self.shade();
                return self.refresh();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                set_icon(&self.window, scale_factor);
                screen.shaded = false;
                screen.shadow = Shadow::new(&screen.gpu, scale_factor as f32)?;
                self.shade();
            }
            WindowEvent::Moved(_) | WindowEvent::Focused(true) => self.shade(),
            WindowEvent::Focused(false) => self.state.quiet(),
            _ => {}
        }
        if response.repaint {
            self.window.request_redraw();
        }
        Ok(After::Nothing)
    }
}

struct App {
    proxy: EventLoopProxy<Event>,
    umbra: Option<Umbra>,
    order: Option<Box<dyn Fn(devices::Order)>>,
    /// Hearing every message of the mouse, and whether each device is the one being tested.
    measuring: bool,
    movers: Vec<(DeviceId, bool)>,
    failure: Option<Box<dyn Error>>,
}

impl App {
    fn send(&mut self) {
        if let (Some(umbra), Some(order)) = (&mut self.umbra, &self.order) {
            umbra.state.orders().into_iter().for_each(order);
        }
    }

    fn finish(&mut self, el: &ActiveEventLoop, result: Result<After, Box<dyn Error>>) {
        let Some(umbra) = &mut self.umbra else { return };
        if let Ok(After::Close) = result {
            if !umbra.state.may_close() {
                // The question has to be seen, even if the person closed it from the taskbar.
                umbra.window.set_minimized(false);
                umbra.window.focus_window();
                return umbra.window.request_redraw();
            }
            umbra.state.end();
        }
        self.send();
        let Some(umbra) = &mut self.umbra else { return };
        let measuring = umbra.state.meter().is_some();
        if measuring != self.measuring {
            self.measuring = measuring;
            el.listen_device_events(if measuring {
                DeviceEvents::WhenFocused
            } else {
                DeviceEvents::Never
            });
        }
        match result {
            Ok(After::Nothing) => {}
            Ok(After::Minimize) => umbra.window.set_minimized(true),
            Ok(After::Maximize) => umbra.window.set_maximized(!umbra.window.is_maximized()),
            Ok(After::Close) if umbra.state.busy() => umbra.leave(),
            Ok(After::Close) => el.exit(),
            Err(error) => {
                self.failure = Some(error);
                el.exit();
            }
        }
    }
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        match Umbra::new(el, self.proxy.clone()) {
            Ok(umbra) => {
                umbra.window.request_redraw();
                self.umbra = Some(umbra);
                // Up to a thousand messages a second, that only one test needs.
                el.listen_device_events(DeviceEvents::Never);
                let proxy = self.proxy.clone();
                self.order = Some(Box::new(devices::start(move |event| {
                    let _ = proxy.send_event(event);
                })));
            }
            Err(error) => {
                self.failure = Some(error);
                el.exit();
            }
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        let (StartCause::ResumeTimeReached { .. }, Some(umbra)) = (cause, &mut self.umbra) else {
            return;
        };
        let now = Instant::now();
        if umbra.shade_at.is_some_and(|at| at <= now) {
            umbra.shade();
        }
        if umbra.draw_at.is_some_and(|at| at <= now) {
            umbra.draw_at = None;
            umbra.window.request_redraw();
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: Event) {
        let Some(umbra) = &mut self.umbra else { return };
        match event {
            Event::Devices(news) => umbra.state.learn(*news),
            Event::Answer(answer) => umbra.state.answer(*answer),
            Event::Keyboard(answer) => umbra.state.keyboard.receive(*answer),
            Event::Depth(live) => umbra.state.keyboard.feel(*live),
            Event::Controller(said) => umbra.state.hands(said),
            Event::Headphones(said) => umbra.state.ears(said),
            Event::Colors => {
                let accent = theme::accent();
                if accent == umbra.state.accent {
                    return;
                }
                umbra.state.accent = accent;
                if let Some(screen) = &umbra.screen {
                    theme::style(&screen.egui, accent);
                }
            }
        }
        if umbra.leaving && !umbra.state.busy() {
            return el.exit();
        }
        umbra.window.request_redraw();
        // Minimized, there is no picture to wait for.
        self.send();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(umbra) = &mut self.umbra {
            let result = umbra.event(event);
            self.finish(el, result);
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, device: DeviceId, event: DeviceEvent) {
        let DeviceEvent::MouseMotion { .. } = event else { return };
        let Some(meter) = self.umbra.as_mut().and_then(|umbra| umbra.state.meter()) else {
            return;
        };
        let known = self.movers.iter().find(|(known, _)| *known == device).map(|(_, right)| *right);
        let right = known.unwrap_or_else(|| {
            let name = device.persistent_identifier().unwrap_or_default();
            let right = name.to_uppercase().contains(RECEIVER);
            self.movers.push((device, right));
            right
        });
        if right {
            meter.hear(Instant::now());
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let next = self.umbra.as_ref().and_then(|u| u.shade_at.into_iter().chain(u.draw_at).min());
        el.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let el = EventLoop::<Event>::with_user_event().build()?;
    let mut app = App {
        proxy: el.create_proxy(),
        umbra: None,
        order: None,
        measuring: false,
        movers: Vec::new(),
        failure: None,
    };
    el.run_app(&mut app)?;
    app.failure.map_or(Ok(()), Err)
}

fn main() {
    if files::serve() {
        return;
    }
    if let Err(error) = run() {
        let message = HSTRING::from(format!("Não foi possível abrir o Umbra.\n\n{error}"));
        unsafe { MessageBoxW(None, &message, w!("Umbra"), MB_ICONERROR) };
    }
}
