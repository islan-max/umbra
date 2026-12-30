//! The devices, on a thread of their own: the screen never waits for them.
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread::spawn;
use std::time::Duration;

use serde_json::{Value, json};
use umbra_core::Module;

use crate::Event;
use crate::controller;
use crate::files;
use crate::headphones;
use crate::keyboard::link;
use crate::mouse::settings::Settings;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Light {
    #[default]
    Off,
    Idle,
    On,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub light: Light,
    pub text: &'static str,
    pub battery: Option<u8>,
}

/// One for each of `ui::DEVICES`, in the same order.
pub type Statuses = [Status; 5];

/// What is saved about the mouse.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mouse {
    pub black: bool,
    pub profiles: Vec<String>,
    pub active: usize,
    /// The profile in use, and what the mouse confirmed.
    pub saved: Option<Settings>,
    pub applied: Option<Settings>,
    /// The program of the manufacturer is on this computer.
    pub original: bool,
}

#[derive(Clone, Default, PartialEq)]
pub struct News {
    pub statuses: Statuses,
    pub mouse: Mouse,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Device {
    Mouse,
    Keyboard,
    Controller,
    Headphones,
}

/// Something to do away from the screen, in the words of `Module::handle`.
#[derive(Debug, PartialEq)]
pub struct Order {
    pub to: Device,
    pub path: &'static str,
    pub body: Value,
}

pub struct Answer {
    pub order: Order,
    pub result: Result<Value, String>,
}

/// These two ask for a file first. The answer is `null` if the person gives up.
pub const EXPORT: &str = "export";
pub const IMPORT: &str = "import";

enum Mail {
    Look,
    Do(Order),
    Done(Answer),
}

/// How long the mouse stays awake without saying anything.
const SLEEPS_AFTER: Duration = Duration::from_secs(8);

fn setup(state: &Value) -> Mouse {
    let names = state["profiles"].as_array().into_iter().flatten();
    Mouse {
        black: state["color"] == "black",
        profiles: names.map(|name| name.as_str().unwrap_or_default().into()).collect(),
        active: state["active"].as_u64().unwrap_or(0) as usize,
        saved: Settings::read(&state["settings"]),
        applied: Settings::read(&state["applied"]),
        original: state["original"] == true,
    }
}

fn mouse(state: &Value) -> Status {
    let is = |name: &str| state[name] == true;
    let (light, text) = match (is("plugged"), is("awake")) {
        (true, true) => (Light::On, "Conectado"),
        (true, false) => (Light::Idle, "Mouse dormindo"),
        (false, _) => (Light::Off, "Receptor desconectado"),
    };
    let battery = state["battery"].as_u64().map(|level| level as u8);
    Status { light, text, battery }
}

/// For the devices that only say whether they are there.
fn present(plugged: bool) -> Status {
    let (light, text) = if plugged {
        (Light::On, "Conectado")
    } else {
        (Light::Off, "Desconectado")
    };
    Status {
        light,
        text,
        battery: None,
    }
}

fn ears(state: umbra_earbuds::State) -> Status {
    Status {
        battery: state.battery,
        ..present(state.connected)
    }
}

fn post(panel: &dyn Module, path: &str, body: &Value) -> Result<Value, String> {
    let reply = panel.handle("POST", path, body.to_string().as_bytes());
    match reply.status {
        200 => Ok(reply.body),
        _ => Err(reply.body["error"].as_str().unwrap_or("erro").into()),
    }
}

/// `{name, settings}` in a file of its own.
fn export(profile: &Value) -> Result<Value, String> {
    let name = profile["name"].as_str().unwrap_or_default();
    let safe: String = name.chars().filter(|c| c.is_alphanumeric() || " _-".contains(*c)).collect();
    let safe = if safe.trim().is_empty() { "perfil" } else { safe.trim() };
    let Some(path) = files::choose(Some(safe)) else {
        return Ok(Value::Null);
    };
    let text = serde_json::to_vec_pretty(profile).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    Ok(json!({}))
}

fn import(panel: &dyn Module) -> Result<Value, String> {
    let Some(path) = files::choose(None) else {
        return Ok(Value::Null);
    };
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let file: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    if Settings::read(&file["settings"]).is_none() {
        return Err("esse arquivo não é um perfil do Umbra".into());
    }
    let body = json!({ "op": "create", "name": file["name"], "settings": file["settings"] });
    post(panel, "api/profile", &body)
}

/// `tell` gets what is known once, and again whenever something is different, and what came out of each
/// order, after the news it caused. Orders go through what this returns.
pub fn start(tell: impl Fn(Event) + Clone + Send + 'static) -> impl Fn(Order) + 'static {
    let (post_box, inbox) = channel();
    let orders = post_box.clone();
    let (keyboard_box, keyboard_orders) = channel();
    let keyboard_tell = tell.clone();
    spawn(move || link::serve(keyboard_orders, keyboard_tell));
    let (controller_box, controller_orders) = channel();
    let controller_tell = tell.clone();
    spawn(move || controller::link::serve(controller_orders, controller_tell));
    let (headphones_box, headphones_orders) = channel();
    let headphones_tell = tell.clone();
    spawn(move || headphones::link::serve(headphones_orders, headphones_tell));
    spawn(move || {
        let panel = Arc::new(umbra_mouse::Panel::new());
        let (bell, watcher) = (post_box.clone(), post_box.clone());
        let (radio, pods) = (post_box.clone(), post_box.clone());
        panel.on_change(Box::new(move || {
            let _ = bell.send(Mail::Look);
        }));
        let _watch = umbra_hid::watch(Box::new(move || {
            let _ = watcher.send(Mail::Look);
        }));
        let mut bluetooth = umbra_headphones::radio::Watch::new(Box::new(move || {
            let _ = radio.send(Mail::Look);
        }));
        let earbuds = umbra_earbuds::Panel::new();
        earbuds.on_change(Box::new(move || {
            let _ = pods.send(Mail::Look);
        }));
        // Writing to the mouse takes seconds, and the battery still has to be shown: the orders have a thread
        // of their own, and are done in the order they came.
        let (work, orders) = channel::<Order>();
        let worker = panel.clone();
        spawn(move || {
            for order in orders {
                let result = match order.path {
                    EXPORT => export(&order.body),
                    IMPORT => import(&*worker),
                    path => post(&*worker, path, &order.body),
                };
                let _ = post_box.send(Mail::Done(Answer { order, result }));
            }
        });
        let mut shown = None;
        let mut answers = Vec::new();
        loop {
            let state = panel.handle("GET", "api/state", &[]).body;
            let now = News {
                statuses: [
                    mouse(&state),
                    present(umbra_keyboard::device::plugged()),
                    present(umbra_controller::plugged()),
                    present(bluetooth.plugged()),
                    ears(earbuds.state()),
                ],
                mouse: setup(&state),
            };
            let awake = now.statuses[0].light == Light::On;
            if shown.as_ref() != Some(&now) {
                tell(Event::Devices(Box::new(now.clone())));
                shown = Some(now);
            }
            answers.drain(..).for_each(|answer| tell(Event::Answer(Box::new(answer))));
            // The mouse says when it wakes up, but not when it falls asleep.
            let first = if awake {
                inbox.recv_timeout(SLEEPS_AFTER).ok()
            } else {
                inbox.recv().ok()
            };
            for mail in first.into_iter().chain(inbox.try_iter()) {
                match mail {
                    Mail::Look => {}
                    Mail::Done(done) => answers.push(done),
                    Mail::Do(order) => {
                        let _ = work.send(order);
                    }
                }
            }
        }
    });
    move |order| match order.to {
        Device::Mouse => {
            let _ = orders.send(Mail::Do(order));
        }
        Device::Keyboard => {
            let _ = keyboard_box.send(order);
        }
        Device::Controller => {
            let _ = controller_box.send(order);
        }
        Device::Headphones => {
            let _ = headphones_box.send(order);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_setup_reaches_the_screen() {
        let mut settings = umbra_mouse::store::defaults();
        settings["polling"] = json!(500);
        let state = json!({ "settings": settings, "applied": null, "color": "black", "original": true,
            "profiles": ["Meu perfil", "Jogo"], "active": 1 });
        let setup = setup(&state);
        assert!(setup.black && setup.original && setup.applied.is_none());
        assert_eq!((setup.profiles.len(), setup.active), (2, 1));
        assert_eq!(setup.saved.unwrap().polling, 500);
    }

    #[test]
    fn earbuds_bring_their_battery() {
        let state = |connected, battery| ears(umbra_earbuds::State { connected, battery });
        let on = state(true, Some(60));
        assert_eq!((on.light, on.text, on.battery), (Light::On, "Conectado", Some(60)));
        let away = state(false, None);
        assert_eq!((away.light, away.text, away.battery), (Light::Off, "Desconectado", None));
    }

    #[test]
    fn mouse_status_follows_the_receiver() {
        let on = mouse(&json!({ "plugged": true, "awake": true, "battery": 75 }));
        assert_eq!((on.light, on.battery), (Light::On, Some(75)));
        let asleep = mouse(&json!({ "plugged": true, "awake": false, "battery": null }));
        assert_eq!((asleep.light, asleep.battery), (Light::Idle, None));
        assert_eq!(
            mouse(&json!({ "plugged": false, "awake": false, "battery": null })).light,
            Light::Off
        );
    }
}
