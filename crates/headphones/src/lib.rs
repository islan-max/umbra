//! Havit headphones with a Jieli chip, over Bluetooth. Only opened while someone is looking at them.
pub mod auth;
pub mod protocol;
pub mod radio;

use std::hash::{BuildHasher, RandomState};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::json;
use umbra_core::{Module, Notify, Reply, Result, data_dir, hex};

use protocol::{Change, DEVICE, Inbox, Message, SOUND, Settings};

/// The headphones answer in less than a tenth of this.
const PATIENCE: Duration = Duration::from_secs(2);
/// A change may come up a little after the reply to it.
const APPLY: Duration = Duration::from_millis(150);
const LOOKS: usize = 5;

const SILENT: &str = "o fone não respondeu";
const AWAY: &str = "fone desconectado";

/// What can be shown about the headphones.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct State {
    pub connected: bool,
    pub battery: Option<u8>,
    pub settings: Option<Settings>,
}

/// Only who listens writes here, so what the headphones say stays in the order they said it.
#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// The last replies about the sound and about the headphones.
    known: Mutex<[Vec<u8>; 2]>,
    notify: OnceLock<Notify>,
}

impl Shared {
    /// Tells only when something is different.
    fn update(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state.lock().unwrap();
        let before = state.clone();
        change(&mut state);
        let news = *state != before;
        drop(state);
        if news {
            self.notify.get().iter().for_each(|notify| notify());
        }
    }
}

impl Shared {
    fn learn(&self, subject: u8, data: &[u8]) {
        // Both answers are needed to understand either of them.
        let settings = {
            let mut known = self.known.lock().unwrap();
            known[(subject == DEVICE) as usize] = data.to_vec();
            Settings::read(&known[0], &known[1])
        };
        self.update(|state| {
            state.settings = settings;
            if subject == DEVICE {
                state.battery = protocol::battery(data);
            }
        });
    }
}

/// One open conversation.
struct Line {
    stream: Arc<TcpStream>,
    listener: JoinHandle<()>,
    replies: Receiver<Message>,
    number: u8,
    shared: Arc<Shared>,
}

type Connect = Box<dyn Fn() -> Result<TcpStream> + Send + Sync>;

pub struct Panel {
    connect: Connect,
    line: Mutex<Option<Line>>,
    shared: Arc<Shared>,
    original: PathBuf,
}

/// Each side answers to 16 random bytes of the other one. Nothing else is heard before that.
fn greet(mut stream: &TcpStream) -> std::io::Result<bool> {
    let seed = || RandomState::new().hash_one(0).to_le_bytes();
    let mut ours = [0; 16];
    ours[..8].copy_from_slice(&seed());
    ours[8..].copy_from_slice(&seed());
    stream.write_all(&[&[0], &ours[..]].concat())?;
    let mut theirs = [0; 17];
    stream.read_exact(&mut theirs)?;
    if theirs != *[&[1], &auth::answer(&ours)[..]].concat() {
        return Ok(false);
    }
    stream.write_all(b"\x02pass")?;
    stream.read_exact(&mut theirs)?;
    let [0, question @ ..] = theirs else { return Ok(false) };
    stream.write_all(&[&[1], &auth::answer(&question)[..]].concat())?;
    let mut last = [0; 5];
    stream.read_exact(&mut last)?;
    Ok(last == *b"\x02pass")
}

fn listen(mut stream: &TcpStream, shared: &Shared, replies: &Sender<Message>) {
    let (mut inbox, mut buffer) = (Inbox::default(), [0; 512]);
    while let Ok(count @ 1..) = stream.read(&mut buffer) {
        for message in inbox.feed(&buffer[..count]) {
            match message {
                Message::Reply {
                    command, good, ref data, ..
                } => {
                    if good && [SOUND, DEVICE].contains(&command) {
                        shared.learn(command, data);
                    }
                    let _ = replies.send(message);
                }
                Message::Battery(level) => shared.update(|state| state.battery = Some(level)),
                Message::Changed(_) | Message::Game(_) => shared.update(|state| {
                    if let Some(after) = state.settings.as_ref().and_then(|now| message.apply(now)) {
                        state.settings = Some(after);
                    }
                }),
            }
        }
    }
    shared.update(|state| state.connected = false);
}

impl Line {
    fn new(stream: TcpStream, shared: &Arc<Shared>) -> Result<Self> {
        let ready = |time| {
            stream.set_read_timeout(time)?;
            stream.set_write_timeout(Some(PATIENCE))
        };
        ready(Some(PATIENCE)).map_err(|e| e.to_string())?;
        if !greet(&stream).map_err(|_| SILENT)? {
            return Err("esse fone não é compatível".into());
        }
        // From here on there is always someone listening, for as long as it takes.
        ready(None).map_err(|e| e.to_string())?;
        let stream = Arc::new(stream);
        let (tell, replies) = channel();
        *shared.known.lock().unwrap() = Default::default();
        shared.update(|state| {
            *state = State {
                connected: true,
                ..Default::default()
            }
        });
        let (ear, heard) = (stream.clone(), shared.clone());
        Ok(Self {
            stream,
            listener: spawn(move || listen(&ear, &heard, &tell)),
            replies,
            number: 0,
            shared: shared.clone(),
        })
    }

    fn ask(&mut self, command: u8, data: &[u8]) -> Result<()> {
        if !protocol::allowed(command, data) {
            return Err("comando não permitido".into());
        }
        self.number = self.number.wrapping_add(1);
        let message = protocol::write(command, self.number, data);
        (&*self.stream).write_all(&message).map_err(|_| AWAY)?;
        let end = Instant::now() + PATIENCE;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let Ok(Message::Reply {
                command: to, good, number, ..
            }) = self.replies.recv_timeout(left)
            else {
                return Err(SILENT.into());
            };
            if (to, number) == (command, self.number) {
                return good.then_some(()).ok_or("o fone recusou a mudança".into());
            }
        }
    }

    fn read(&mut self, subject: u8) -> Result<()> {
        self.ask(subject, &protocol::question(subject))
    }

    fn settings(&self) -> Result<Settings> {
        let settings = self.shared.state.lock().unwrap().settings.clone();
        settings.ok_or("não entendi a resposta do fone".into())
    }

    fn hang_up(self) {
        let _ = self.stream.shutdown(Shutdown::Both);
        let _ = self.listener.join();
    }
}

impl Panel {
    pub fn new() -> Self {
        Self::over(Box::new(radio::connect), data_dir().join("headphones-original.json"))
    }

    /// `connect` opens the serial line, and `original` keeps what the headphones had before the first change.
    pub fn over(connect: Connect, original: PathBuf) -> Self {
        Self {
            connect,
            line: Mutex::new(None),
            shared: Arc::default(),
            original,
        }
    }

    pub fn state(&self) -> State {
        self.shared.state.lock().unwrap().clone()
    }

    fn open(&self) -> Result<()> {
        let mut slot = self.line.lock().unwrap();
        if self.state().connected {
            return Ok(());
        }
        slot.take().into_iter().for_each(Line::hang_up);
        let mut line = Line::new((self.connect)()?, &self.shared)?;
        let read = line.read(SOUND).and_then(|()| line.read(DEVICE)).and_then(|()| line.settings());
        if let Err(error) = read {
            line.hang_up();
            return Err(error);
        }
        *slot = Some(line);
        Ok(())
    }

    fn close(&self) {
        self.line.lock().unwrap().take().into_iter().for_each(Line::hang_up);
    }

    /// Only once: what is saved is how the headphones were before this program.
    fn keep(&self) -> Result<()> {
        if self.original.exists() {
            return Ok(());
        }
        let folder = self.original.parent().unwrap_or(&self.original);
        let [sound, device] = &*self.shared.known.lock().unwrap();
        let text = json!({ "sound": hex(sound), "device": hex(device) }).to_string();
        std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(&self.original, text))
            .map_err(|e| format!("não consegui salvar o backup: {e}"))
    }

    fn change(&self, change: &Change) -> Result<()> {
        let mut slot = self.line.lock().unwrap();
        let line = slot.as_mut().ok_or(AWAY)?;
        let (command, data) = change.order(&line.settings()?)?;
        self.keep()?;
        line.ask(command, &data)?;
        for look in 0..LOOKS {
            if look > 0 {
                sleep(APPLY);
            }
            line.read(change.subject())?;
            if change.done(&line.settings()?) {
                return Ok(());
            }
        }
        Err("o fone não confirmou a mudança".into())
    }

    fn act(&self, path: &str, body: &[u8]) -> Result<()> {
        match path {
            "api/open" => self.open(),
            "api/close" => {
                self.close();
                Ok(())
            }
            "api/change" => self.change(&serde_json::from_slice(body).map_err(|e| e.to_string())?),
            _ => Err("not found".into()),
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
        let _ = self.shared.notify.set(notify);
    }
}
