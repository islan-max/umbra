//! Umbra: one window for every device. The interface is embedded in the executable and
//! talks to the device modules through a private `umbra` protocol, with no network involved.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};
use std::thread::{sleep, spawn};
use std::time::Duration;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use umbra_core::{Module, Reply, data_dir};
use wry::http::{Method, Request, Response, header::CONTENT_TYPE};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

mod guard;
#[cfg(test)]
mod version;

mod assets {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}

const HOME: &str = "http://umbra.localhost/";

#[derive(Default)]
struct App {
    mouse: OnceLock<umbra_mouse::Panel>,
    keyboard: OnceLock<umbra_keyboard::Panel>,
}

impl App {
    /// A module is only started when its page is first used.
    fn module(&self, name: &str) -> Option<&dyn Module> {
        match name {
            "mouse" => Some(self.mouse.get_or_init(umbra_mouse::Panel::new)),
            "keyboard" => Some(self.keyboard.get_or_init(umbra_keyboard::Panel::new)),
            _ => None,
        }
    }

    fn started(&self) -> Vec<&dyn Module> {
        let mouse = self.mouse.get().map(|m| m as &dyn Module);
        let keyboard = self.keyboard.get().map(|k| k as &dyn Module);
        mouse.into_iter().chain(keyboard).collect()
    }
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("glb") => "model/gltf-binary",
        _ => "application/octet-stream",
    }
}

fn answer(status: u16, kind: &'static str, body: impl Into<Cow<'static, [u8]>>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, kind)
        .header("Cache-Control", "no-store")
        .body(body.into())
        .expect("valid response")
}

fn page(path: &str) -> Response<Cow<'static, [u8]>> {
    let path = if path.ends_with('/') {
        format!("{path}index.html")
    } else {
        path.to_string()
    };
    match assets::FILES.iter().find(|(name, _)| *name == path) {
        Some((name, bytes)) => answer(200, mime(name), *bytes),
        None => answer(404, "text/plain", &b"not found"[..]),
    }
}

fn api(app: &App, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path().trim_start_matches('/');
    let Some((name, rest)) = path.split_once('/') else {
        return page("/");
    };
    let reply = match app.module(name) {
        Some(module) => module.handle(request.method().as_str(), rest, request.body()),
        None => Reply::not_found(),
    };
    answer(reply.status, "application/json", reply.body.to_string().into_bytes())
}

fn alert(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(message).as_ptr(), wide("Umbra").as_ptr(), MB_ICONERROR) };
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let app = Arc::new(App::default());
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Umbra")
        .with_inner_size(LogicalSize::new(1320.0, 880.0))
        .with_min_inner_size(LogicalSize::new(900.0, 600.0))
        .build(&event_loop)?;

    let mut context = WebContext::new(Some(data_dir().join("webview")));
    let handler = app.clone();
    let _webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_background_color((0, 0, 0, 255))
        .with_devtools(cfg!(debug_assertions))
        .with_navigation_handler(|url| url.starts_with(HOME))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_asynchronous_custom_protocol("umbra".into(), move |_, request, responder| {
            // Device calls can take seconds, so they never run on the interface thread.
            let app = handler.clone();
            let is_api = request.uri().path().contains("/api/");
            if is_api || request.method() != Method::GET {
                spawn(move || responder.respond(api(&app, &request)));
            } else {
                responder.respond(page(request.uri().path()));
            }
        })
        .with_url(HOME)
        .build(&window)?;

    let ticker = app.clone();
    spawn(move || {
        loop {
            sleep(Duration::from_secs(1));
            ticker.started().iter().for_each(|module| module.tick());
        }
    });

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            app.started().iter().for_each(|module| module.stop());
            *flow = ControlFlow::Exit;
        }
    })
}

fn main() {
    if std::env::args().any(|arg| arg == "--guarda") {
        return guard::run();
    }
    if let Err(error) = run() {
        alert(&format!(
            "Não foi possível abrir o Umbra.\n\n{error}\n\nO Umbra precisa do Microsoft Edge WebView2, que já vem no Windows 10 e 11."
        ));
    }
}
