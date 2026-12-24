//! The devices, on a thread of their own: the screen never waits for them.
use std::sync::mpsc::channel;
use std::thread::spawn;
use std::time::Duration;

use serde_json::Value;
use umbra_core::Module;

use crate::names;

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
pub type Statuses = [Status; 3];

/// How the mouse is set up in the current profile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mouse {
    pub black: bool,
    /// What each button does, in the order of `mouse::BUTTONS`.
    pub actions: [String; 6],
}

#[derive(Clone, Default, PartialEq)]
pub struct News {
    pub statuses: Statuses,
    pub mouse: Mouse,
}

/// How long the mouse stays awake without saying anything.
const SLEEPS_AFTER: Duration = Duration::from_secs(8);

fn setup(state: &Value) -> Mouse {
    let settings = &state["settings"];
    Mouse {
        black: state["color"] == "black",
        actions: std::array::from_fn(|i| names::action(&settings["buttons"][i], &settings["macros"])),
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

fn keyboard(plugged: bool) -> Status {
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

fn controller() -> Status {
    Status {
        text: "Ainda sem suporte",
        ..Default::default()
    }
}

/// `send` gets the news once, and again whenever something is different.
pub fn start(send: impl Fn(News) + Send + 'static) {
    spawn(move || {
        let (wake, inbox) = channel();
        let panel = umbra_mouse::Panel::new();
        let bell = wake.clone();
        panel.on_change(Box::new(move || {
            let _ = bell.send(());
        }));
        let _watch = umbra_hid::watch(Box::new(move || {
            let _ = wake.send(());
        }));
        let mut shown = None;
        loop {
            while inbox.try_recv().is_ok() {}
            let state = panel.handle("GET", "api/state", &[]).body;
            let now = News {
                statuses: [mouse(&state), keyboard(umbra_keyboard::device::plugged()), controller()],
                mouse: setup(&state),
            };
            let awake = now.statuses[0].light == Light::On;
            if shown.as_ref() != Some(&now) {
                send(now.clone());
                shown = Some(now);
            }
            // The mouse says when it wakes up, but not when it falls asleep.
            let _ = if awake {
                inbox.recv_timeout(SLEEPS_AFTER).ok()
            } else {
                inbox.recv().ok()
            };
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mouse_setup_has_the_names_of_the_actions() {
        let mut settings = umbra_mouse::store::defaults();
        settings["buttons"][3] = json!({ "action": "key", "mods": 5, "key": 0x28 });
        let setup = setup(&json!({ "settings": settings, "color": "black" }));
        assert!(setup.black);
        let names = [
            "Clique esquerdo",
            "Clique direito",
            "Clique do meio",
            "Ctrl + Alt + Enter",
            "Voltar",
            "Alternar DPI",
        ];
        assert_eq!(setup.actions, names);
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
