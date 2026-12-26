//! DualShock 4 and compatible controllers, over Bluetooth. Only opened while someone is looking at it.
pub mod check;
pub mod protocol;
mod radio;
pub mod show;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{JoinHandle, spawn};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use umbra_core::{Module, Notify, Reply, Result, data_dir};
use umbra_hid::{Access, Handle, Interface, describe, get_feature, open, serial};

use check::Check;
use protocol::{Input, Output};
use show::{Light, Show};

/// Two messages to the controller are at least this far apart, so they do not pile up in the radio.
const PACE: Duration = Duration::from_millis(20);

/// Everything one connection knows and wants. The thread that listens is also the one that talks.
#[derive(Default)]
struct Session {
    input: Input,
    show: Show,
    check: Option<Check>,
    /// Messages in the last whole second.
    rate: u32,
    counting: Option<(Instant, u32)>,
    sent: Option<(Output, Instant)>,
    connected: bool,
    leaving: bool,
}

impl Session {
    /// Takes one message in. Says whether there is something new to see, and what has to go out.
    fn feed(&mut self, input: Input, now: Instant) -> (bool, Option<Output>) {
        let (since, count) = self.counting.get_or_insert((now, 0));
        *count += 1;
        let mut news = input != self.input;
        if now.duration_since(*since) >= Duration::from_secs(1) {
            news |= self.rate != *count;
            self.rate = *count;
            self.counting = Some((now, 0));
        }
        self.input = input;
        if let Some(check) = &mut self.check {
            check.feed(&input);
        }
        let mut output = self.show.output(&input, now);
        if self.leaving {
            output.motors = [0; 2];
        }
        let due = self
            .sent
            .is_none_or(|(last, at)| last != output && (self.leaving || now.duration_since(at) >= PACE));
        if due {
            self.sent = Some((output, now));
        }
        (news || due, due.then_some(output))
    }
}

fn interface() -> Option<Interface> {
    // On the USB the reports are others, and this program does not speak them.
    let bluetooth = |i: &Interface| i.input_len >= protocol::SIZE;
    describe(protocol::VID, protocol::PID).into_iter().find(bluetooth)
}

/// The controller is on. Nothing is sent to it.
pub fn plugged() -> bool {
    interface().is_some()
}

/// What can be shown about the controller.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct State {
    pub connected: bool,
    pub input: Input,
    /// Messages in a second.
    pub rate: u32,
    pub light: Light,
    /// What the controller was last told to do.
    pub shown: Output,
    pub react: bool,
    pub check: Option<Check>,
    /// What did not answer yet in the test.
    pub missing: Vec<&'static str>,
}

pub struct Panel {
    session: Arc<Mutex<Session>>,
    listener: Mutex<Option<JoinHandle<()>>>,
    notify: Arc<OnceLock<Notify>>,
    file: PathBuf,
}

#[derive(Deserialize)]
struct Shake {
    heavy: u8,
    light: u8,
    /// In milliseconds.
    time: u64,
}

fn parse<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|e| e.to_string())
}

fn listen(session: &Mutex<Session>, notify: &OnceLock<Notify>, reader: &Handle, writer: &Handle, length: usize) {
    let tell = || notify.get().iter().for_each(|notify| notify());
    while let Some(report) = umbra_hid::read(reader, length) {
        let Some(input) = protocol::read(&report) else { continue };
        let (news, output, leaving) = {
            let mut session = session.lock().unwrap();
            let (news, output) = session.feed(input, Instant::now());
            (news, output, session.leaving)
        };
        // The lock is free while the radio works.
        if output.is_some_and(|output| !umbra_hid::write(writer, &protocol::write(&output))) || leaving {
            break;
        }
        if news {
            tell();
        }
    }
    session.lock().unwrap().connected = false;
    tell();
}

impl Panel {
    pub fn new() -> Self {
        Self::saved_in(data_dir().join("controller.json"))
    }

    fn saved_in(file: PathBuf) -> Self {
        let light: Light = std::fs::read(&file)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        let mut session = Session::default();
        session.show.light = light;
        Self {
            session: Arc::new(Mutex::new(session)),
            listener: Mutex::new(None),
            notify: Arc::new(OnceLock::new()),
            file,
        }
    }

    fn open(&self) -> Result<()> {
        let mut listener = self.listener.lock().unwrap();
        if self.session.lock().unwrap().connected {
            return Ok(());
        }
        let found = interface().ok_or("controle não encontrado")?;
        // Separate handles: a pending synchronous read would block writes.
        let (Some(reader), Some(writer)) = (open(&found.path, Access::Read), open(&found.path, Access::ReadWrite)) else {
            return Err("não consegui abrir o controle".into());
        };
        let mut calibration = [0; protocol::CALIBRATION_SIZE];
        calibration[0] = protocol::CALIBRATION;
        get_feature(&writer, &mut calibration);
        {
            let mut session = self.session.lock().unwrap();
            let light = session.show.light;
            *session = Session {
                connected: true,
                ..Default::default()
            };
            session.show.light = light;
        }
        let (session, notify) = (self.session.clone(), self.notify.clone());
        *listener = Some(spawn(move || listen(&session, &notify, &reader, &writer, found.input_len)));
        Ok(())
    }

    /// Stops the vibration and lets go of the controller.
    fn close(&self) {
        let mut listener = self.listener.lock().unwrap();
        self.session.lock().unwrap().leaving = true;
        if let Some(listener) = listener.take() {
            let _ = listener.join();
        }
        self.session.lock().unwrap().leaving = false;
    }

    fn turn_off(&self) -> Result<()> {
        let found = interface().ok_or("controle não encontrado")?;
        let handle = open(&found.path, Access::Query);
        let address = handle.as_ref().and_then(serial).and_then(|text| radio::address(&text));
        let address = address.ok_or("não achei o endereço do controle")?;
        self.close();
        radio::disconnect(address)
            .then_some(())
            .ok_or("o Windows não desligou o controle".into())
    }

    fn act(&self, path: &str, body: &[u8]) -> Result<()> {
        let session = || {
            let session = self.session.lock().unwrap();
            if session.connected {
                Ok(session)
            } else {
                Err("controle desconectado")
            }
        };
        match path {
            "api/open" => self.open()?,
            "api/close" => self.close(),
            "api/off" => self.turn_off()?,
            // While the color is being chosen, it is not saved.
            "api/try" => self.session.lock().unwrap().show.light = parse(body)?,
            "api/light" => {
                let light: Light = parse(body)?;
                self.session.lock().unwrap().show.light = light;
                let folder = self.file.parent().unwrap_or(&self.file);
                std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
                std::fs::write(&self.file, json!(light).to_string()).map_err(|e| e.to_string())?;
            }
            "api/shake" => {
                let Shake { heavy, light, time } = parse(body)?;
                session()?.show.shake([heavy, light], Duration::from_millis(time), Instant::now());
            }
            "api/react" => session()?.show.react = parse::<Value>(body)?["on"] == true,
            // Starting again forgets what was already tested.
            "api/check" => session()?.check = (parse::<Value>(body)?["on"] == true).then(Check::default),
            _ => return Err("not found".into()),
        }
        Ok(())
    }

    pub fn state(&self) -> State {
        let session = self.session.lock().unwrap();
        State {
            connected: session.connected,
            input: session.input,
            rate: session.rate,
            light: session.show.light,
            shown: session.sent.map(|(output, _)| output).unwrap_or_default(),
            react: session.show.react,
            check: session.check.clone(),
            missing: session.check.as_ref().map(Check::missing).unwrap_or_default(),
        }
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.close();
    }
}

impl Module for Panel {
    fn handle(&self, method: &str, path: &str, body: &[u8]) -> Reply {
        match method {
            "GET" if path == "api/state" => Reply::ok(json!(self.state())),
            "POST" => Reply::from(self.act(path, body).map(|()| json!(self.state()))),
            _ => Reply::not_found(),
        }
    }

    fn on_change(&self, notify: Notify) {
        let _ = self.notify.set(notify);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{BUTTONS, CROSS};

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn it_only_speaks_when_something_changes_and_never_too_often() {
        let (start, mut session) = (Instant::now(), Session::default());
        let quiet = Input::default();
        assert!(session.feed(quiet, start).1.is_some());
        assert_eq!(session.feed(quiet, at(start, 50)).1, None);
        session.show.react = true;
        let pressed = Input { buttons: CROSS, ..quiet };
        assert!(session.feed(pressed, at(start, 60)).1.is_some());
        assert_eq!(session.feed(quiet, at(start, 65)).1, None);
        assert!(session.feed(quiet, at(start, 85)).1.is_some()); // the last change is never lost
    }

    #[test]
    fn leaving_stops_the_motors_at_once() {
        let (start, mut session) = (Instant::now(), Session::default());
        session.show.shake([200, 100], Duration::from_secs(3), start);
        assert_eq!(session.feed(Input::default(), start).1.unwrap().motors, [200, 100]);
        session.leaving = true;
        assert_eq!(session.feed(Input::default(), at(start, 1)).1.unwrap().motors, [0, 0]);
    }

    #[test]
    fn messages_are_counted_by_the_second() {
        let (start, mut session) = (Instant::now(), Session::default());
        (0..=200).for_each(|i| _ = session.feed(Input::default(), at(start, i * 5)));
        assert_eq!(session.rate, 201);
    }

    #[test]
    fn the_light_is_kept_and_the_rest_needs_the_controller() {
        let folder = std::env::temp_dir().join(format!("umbra-controller-{}", std::process::id()));
        let file = folder.join("controller.json");
        let panel = Panel::saved_in(file.clone());
        let reply = panel.handle("POST", "api/light", br#"{"color":[1,2,3],"brightness":50,"blink":true}"#);
        assert_eq!(reply.status, 200);
        assert_eq!(panel.handle("POST", "api/try", br#"{"color":[9,9,9]}"#).status, 200); // seen, not kept
        let light = Panel::saved_in(file).state().light;
        assert_eq!((light.color, light.brightness, light.blink), ([1, 2, 3], 50, true));
        std::fs::remove_dir_all(folder).unwrap();
        let shake = panel.handle("POST", "api/shake", br#"{"heavy":255,"light":0,"time":100}"#);
        assert_eq!((shake.status, shake.body["error"].as_str()), (400, Some("controle desconectado")));
        assert_eq!(panel.state().input.buttons, 0);
        assert_eq!(BUTTONS.len(), 18);
    }
}
