//! DualShock 4 and compatible controllers, over Bluetooth. Only opened while someone is looking at it, or
//! while its buttons do something in the computer.
pub mod check;
pub mod hands;
pub mod map;
mod pc;
pub mod protocol;
mod radio;
pub mod ready;
pub mod show;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{JoinHandle, spawn};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use umbra_core::{Module, Notify, Reply, Result, data_dir};
use umbra_hid::{Access, Handle, Interface, describe, get_feature, open, serial};

use check::Check;
use hands::{Act, Hands};
use map::Map;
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
    map: Arc<Map>,
    hands: Hands,
    /// Someone is looking at what the hands do. If not, there is no need to tell.
    seen: bool,
    /// The person is choosing the functions, so they do nothing.
    paused: bool,
}

impl Session {
    /// Takes one message in. Says whether there is something new to see, what has to go out, and what the
    /// computer has to do.
    fn feed(&mut self, input: Input, now: Instant) -> (bool, Option<Output>, Vec<Act>) {
        let (since, count) = self.counting.get_or_insert((now, 0));
        *count += 1;
        let mut news = self.seen && input != self.input || input.battery != self.input.battery;
        if now.duration_since(*since) >= Duration::from_secs(1) {
            news |= self.seen && self.rate != *count;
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
        let map = (!self.paused && !self.leaving).then_some(&*self.map);
        let acts = self.hands.step(map, &input, now);
        (news || due && self.seen, due.then_some(output), acts)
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
    map_file: PathBuf,
}

#[derive(Deserialize)]
struct Shake {
    heavy: u8,
    light: u8,
    /// In milliseconds.
    time: u64,
}

const LIGHT: &str = "controller.json";
const MAP: &str = "controller-buttons.json";

/// What the buttons do, without touching the controller.
pub fn saved_map() -> Map {
    saved(&data_dir().join(MAP))
}

/// Who is looking, and whether the window is in front.
#[derive(Deserialize)]
struct Watch {
    seen: bool,
    front: bool,
}

fn save(file: &Path, value: &impl Serialize) -> Result<()> {
    std::fs::create_dir_all(file.parent().unwrap_or(file)).map_err(|e| e.to_string())?;
    let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
    std::fs::write(file, text).map_err(|e| e.to_string())
}

fn saved<T: Default + for<'a> Deserialize<'a>>(file: &Path) -> T {
    let text = std::fs::read(file).ok();
    text.and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
}

fn parse<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|e| e.to_string())
}

fn listen(session: &Mutex<Session>, notify: &OnceLock<Notify>, reader: Handle, writer: Handle, length: usize) {
    let tell = || notify.get().iter().for_each(|notify| notify());
    let mut off = false;
    while let Some(report) = umbra_hid::read(&reader, length) {
        let Some(input) = protocol::read(&report) else { continue };
        let (news, output, acts, leaving) = {
            let mut session = session.lock().unwrap();
            let (news, output, acts) = session.feed(input, Instant::now());
            (news, output, acts, session.leaving)
        };
        // The lock is free while Windows and the radio work.
        off |= pc::perform(&acts);
        if output.is_some_and(|output| !umbra_hid::write(&writer, &protocol::write(&output))) || leaving {
            break;
        }
        if off {
            // One more message, to stop the motors and let the keys go.
            session.lock().unwrap().leaving = true;
        }
        if news {
            tell();
        }
    }
    let acts = {
        let mut session = session.lock().unwrap();
        session.connected = false;
        session.hands.release()
    };
    pc::perform(&acts);
    if off && let Some(address) = serial(&writer).as_deref().and_then(radio::address) {
        drop((reader, writer));
        radio::disconnect(address);
    }
    tell();
}

impl Panel {
    pub fn new() -> Self {
        Self::saved_in(data_dir().join(LIGHT))
    }

    fn saved_in(file: PathBuf) -> Self {
        let map_file = file.with_file_name(MAP);
        let mut session = Session {
            map: Arc::new(saved(&map_file)),
            ..Default::default()
        };
        session.show.light = saved(&file);
        Self {
            session: Arc::new(Mutex::new(session)),
            listener: Mutex::new(None),
            notify: Arc::new(OnceLock::new()),
            file,
            map_file,
        }
    }

    #[cfg(test)]
    fn map(&self) -> Arc<Map> {
        self.session.lock().unwrap().map.clone()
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
                map: session.map.clone(),
                seen: session.seen,
                paused: session.paused,
                ..Default::default()
            };
            session.show.light = light;
        }
        let (session, notify) = (self.session.clone(), self.notify.clone());
        *listener = Some(spawn(move || listen(&session, &notify, reader, writer, found.input_len)));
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
                save(&self.file, &light)?;
            }
            "api/map" => {
                let map: Map = parse(body)?;
                save(&self.map_file, &map)?;
                self.session.lock().unwrap().map = Arc::new(map);
            }
            "api/watch" => {
                let Watch { seen, front } = parse(body)?;
                {
                    let mut session = self.session.lock().unwrap();
                    (session.seen, session.paused) = (seen, seen && front);
                }
                self.notify.get().iter().for_each(|notify| notify());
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
    fn nobody_is_told_about_the_hands_while_nobody_looks() {
        let (start, mut session) = (Instant::now(), Session::default());
        let input = |buttons, level| Input {
            buttons,
            battery: protocol::Battery { level, cable: false },
            ..Default::default()
        };
        assert!(session.feed(input(0, Some(95)), start).0);
        assert!(!session.feed(input(CROSS, Some(95)), at(start, 5)).0);
        assert!(session.feed(input(CROSS, Some(85)), at(start, 10)).0);
        session.seen = true;
        assert!(session.feed(input(0, Some(85)), at(start, 15)).0);
    }

    #[test]
    fn the_functions_stop_while_they_are_chosen_and_when_it_leaves() {
        let (start, mut session) = (Instant::now(), Session::default());
        let action = map::Action::Key { mods: 0, key: 4 };
        let when = map::When::Always;
        let mut map = Map::default();
        map.set(5, Some(map::Spot { when, action }));
        session.map = Arc::new(map);
        let pressed = Input {
            buttons: CROSS,
            ..Default::default()
        };
        let key = |down| vec![Act::Press(hands::Press::Key(4), down)];
        session.feed(Input::default(), start);
        assert_eq!(session.feed(pressed, at(start, 5)).2, key(true));
        session.paused = true;
        assert_eq!(session.feed(pressed, at(start, 10)).2, key(false));
        session.feed(Input::default(), at(start, 15));
        assert!(session.feed(pressed, at(start, 20)).2.is_empty());
        session.paused = false; // it was already down
        assert!(session.feed(pressed, at(start, 25)).2.is_empty());
        session.feed(Input::default(), at(start, 30));
        assert_eq!(session.feed(pressed, at(start, 35)).2, key(true));
        session.leaving = true;
        assert_eq!(session.feed(pressed, at(start, 40)).2, key(false));
    }

    #[test]
    fn the_functions_are_kept() {
        let folder = std::env::temp_dir().join(format!("umbra-map-{}", std::process::id()));
        let file = folder.join("controller.json");
        let panel = Panel::saved_in(file.clone());
        assert!(panel.map().spots.is_empty());
        let body = r#"{"spots":{"share":{"when":"held","action":{"kind":"ready","id":"screenshot"}},
            "touch":{"when":"always","action":{"kind":"pointer","speed":60}}},"macros":[]}"#;
        assert_eq!(panel.handle("POST", "api/map", body.as_bytes()).status, 200);
        assert_eq!(panel.handle("POST", "api/map", b"{\"spots\":3}").status, 400);
        let map = Panel::saved_in(file).map();
        assert_eq!(map.of(map::TOUCH).unwrap().action, map::Action::Pointer { speed: 60 });
        assert_eq!((map.of(12).unwrap().when, map.spots.len()), (map::When::Held, 2));
        std::fs::remove_dir_all(folder).unwrap();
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
