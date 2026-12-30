//! Pichau VirgoPro (USB 28e9:31cb) protocol.
//!
//! Transport and data layouts follow the official web configurator at
//! <https://pichau.i-game.tech> (command family "GamingKeyboard2").
//!
//! Packet (HID output report 6, 63 bytes):
//! `[0] command  [1..2] offset LE  [3] data length  [4..5] byte sum LE  [6] 0  [7..] data`
//! The keyboard answers on input report 6 with the same command and offset.
//!
//! Firmware update commands (0xB1 to 0xB7) are deliberately not implemented:
//! a wrong one can leave the keyboard stuck in its bootloader.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::spawn;
use std::time::{Duration, Instant};

use umbra_hid::{Access, Handle, describe, open, read, write};

use crate::codec::{Info, TravelDecoder, parse_info};
use crate::{Error, Result};

const VID: u16 = 0x28E9;
const PID: u16 = 0x31CB;
const USAGE_PAGE: u16 = 0xFF87;
const TRAVEL_PAGE: u16 = 0xFF88; // separate channel that streams how deep each key is
const REPORT_ID: u8 = 6;
const PACKET: usize = 63;
const CHUNK: usize = PACKET - 7;

pub const GET_INFO: u8 = 0x12;
pub const GET_SETTINGS: u8 = 0x14;
pub const SET_SETTINGS: u8 = 0x15;
pub const GET_DEFAULT_KEYS: u8 = 0x16;
pub const GET_KEYS: u8 = 0x17;
pub const SET_KEYS: u8 = 0x18;
pub const GET_COLORS: u8 = 0x19;
pub const SET_COLORS: u8 = 0x1A;
pub const GET_MACROS: u8 = 0x1B;
pub const SET_MACROS: u8 = 0x1C;
pub const GET_FN_DEFAULT: u8 = 0x32;
pub const GET_FN: u8 = 0x33;
pub const SET_FN: u8 = 0x34;
pub const TRAVEL_TEST: u8 = 0x36;
pub const CALIBRATION: u8 = 0x37;
pub const GET_TRAVEL: u8 = 0x38;
pub const SET_TRAVEL: u8 = 0x39;
pub const GET_ADVANCED: u8 = 0x3A;
pub const SET_ADVANCED: u8 = 0x3B;

const ALLOWED: [u8; 19] = [
    GET_INFO,
    GET_SETTINGS,
    SET_SETTINGS,
    GET_DEFAULT_KEYS,
    GET_KEYS,
    SET_KEYS,
    GET_COLORS,
    SET_COLORS,
    GET_MACROS,
    SET_MACROS,
    GET_FN_DEFAULT,
    GET_FN,
    SET_FN,
    TRAVEL_TEST,
    CALIBRATION,
    GET_TRAVEL,
    SET_TRAVEL,
    GET_ADVANCED,
    SET_ADVANCED,
];

pub fn build_packet(command: u8, offset: usize, data: &[u8], length: Option<usize>) -> Result<Vec<u8>> {
    if !ALLOWED.contains(&command) {
        return Err(Error::Device(format!("command 0x{command:02x} is not allowed")));
    }
    let length = length.unwrap_or(data.len());
    if data.len() > CHUNK || length > CHUNK {
        return Err(Error::Device("chunk too large".into()));
    }
    let mut packet = vec![0u8; PACKET];
    packet[0] = command;
    packet[1] = offset as u8;
    packet[2] = (offset >> 8) as u8;
    packet[3] = length as u8;
    packet[7..7 + data.len()].copy_from_slice(data);
    let total = packet.iter().map(|&b| b as u32).sum::<u32>() & 0xFFFF;
    packet[4] = total as u8;
    packet[5] = (total >> 8) as u8;
    Ok(packet)
}

/// What the controller needs from a keyboard. Tests use a fake one.
pub trait Link: Send + Sync {
    fn connected(&self) -> bool;
    fn open(&self, travel: Arc<Mutex<TravelDecoder>>) -> Result<()>;
    fn info(&self) -> Option<Info>;
    fn read(&self, command: u8, size: usize) -> Result<Vec<u8>>;
    fn write(&self, command: u8, data: &[u8]) -> Result<()>;
    /// One-shot command such as entering or leaving calibration.
    fn command(&self, command: u8, data: &[u8]) -> Result<()>;
}

struct Shared {
    writer: Mutex<Option<Handle>>,
    generation: AtomicU64,
    travel_open: AtomicBool,
    replies: Sender<Vec<u8>>,
}

pub struct Keyboard {
    shared: Arc<Shared>,
    replies: Mutex<Receiver<Vec<u8>>>,
    info: Mutex<Option<Info>>,
    io: Mutex<()>,
}

impl Keyboard {
    pub fn new() -> Self {
        let (replies, inbox) = channel();
        Self {
            shared: Arc::new(Shared {
                writer: Mutex::new(None),
                generation: AtomicU64::new(0),
                travel_open: AtomicBool::new(false),
                replies,
            }),
            replies: Mutex::new(inbox),
            info: Mutex::new(None),
            io: Mutex::new(()),
        }
    }

    fn send(&self, packet: &[u8]) -> Result<Vec<u8>> {
        let inbox = self.replies.lock().unwrap();
        {
            let mut writer = self.shared.writer.lock().unwrap();
            let handle = writer.as_ref().ok_or_else(|| Error::Device("teclado desconectado".into()))?;
            while inbox.try_recv().is_ok() {}
            let report = [&[REPORT_ID][..], packet].concat();
            if !write(handle, &report) {
                *writer = None;
                return Err(Error::Device("falha ao enviar para o teclado".into()));
            }
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match inbox.recv_timeout(left) {
                Ok(reply) if reply.len() >= 2 && reply[..2] == packet[..2] => return Ok(reply),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        Err(Error::Device(format!("o teclado não respondeu (comando 0x{:02x})", packet[0])))
    }

    fn read_chunks(&self, command: u8, size: usize, full_chunks: bool) -> Result<Vec<u8>> {
        let _one_at_a_time = self.io.lock().unwrap();
        let mut out = Vec::with_capacity(size);
        for offset in (0..size).step_by(CHUNK) {
            let length = if full_chunks { CHUNK } else { CHUNK.min(size - offset) };
            let reply = self.send(&build_packet(command, offset, &[], Some(length))?)?;
            out.extend_from_slice(reply.get(7..(7 + CHUNK).min(reply.len())).unwrap_or(&[]));
        }
        out.truncate(size);
        Ok(out)
    }
}

impl Default for Keyboard {
    fn default() -> Self {
        Self::new()
    }
}

fn listen(shared: Arc<Shared>, handle: Handle, length: usize, generation: u64) {
    while let Some(report) = read(&handle, length) {
        if report.first() == Some(&REPORT_ID) {
            let _ = shared.replies.send(report[1..].to_vec());
        }
    }
    drop(handle);
    if shared.generation.load(SeqCst) == generation {
        *shared.writer.lock().unwrap() = None;
    }
}

fn listen_travel(shared: Arc<Shared>, handle: Handle, length: usize, sink: Arc<Mutex<TravelDecoder>>) {
    while let Some(report) = read(&handle, length) {
        if !report.is_empty() {
            let mut sink = sink.lock().unwrap();
            sink.feed(&report[1..]);
            if let Some(bell) = &sink.bell {
                bell();
            }
        }
    }
    shared.travel_open.store(false, SeqCst);
}

/// The keyboard is on the USB. Nothing is sent to it.
pub fn plugged() -> bool {
    describe(VID, PID).iter().any(|d| d.usage_page == USAGE_PAGE)
}

impl Link for Keyboard {
    fn connected(&self) -> bool {
        self.shared.writer.lock().unwrap().is_some()
    }

    fn open(&self, travel: Arc<Mutex<TravelDecoder>>) -> Result<()> {
        let interfaces = describe(VID, PID);
        let found = interfaces
            .iter()
            .find(|d| d.usage_page == USAGE_PAGE)
            .ok_or_else(|| Error::Device("teclado não encontrado".into()))?;
        // Separate handles: a pending synchronous read would block writes.
        let (Some(reader), Some(writer)) = (open(&found.path, Access::Read), open(&found.path, Access::ReadWrite)) else {
            return Err(Error::Device("não consegui abrir o teclado".into()));
        };
        let generation = self.shared.generation.fetch_add(1, SeqCst) + 1;
        *self.shared.writer.lock().unwrap() = Some(writer);
        let (shared, length) = (self.shared.clone(), found.input_len);
        spawn(move || listen(shared, reader, length, generation));
        let page = interfaces
            .iter()
            .find(|d| d.usage_page == TRAVEL_PAGE)
            .filter(|_| !self.shared.travel_open.load(SeqCst));
        if let Some((page, handle)) = page.and_then(|page| Some((page, open(&page.path, Access::Read)?))) {
            self.shared.travel_open.store(true, SeqCst);
            let (shared, length) = (self.shared.clone(), page.input_len);
            spawn(move || listen_travel(shared, handle, length, travel));
        }
        let raw = self.read_chunks(GET_INFO, 64, true)?;
        *self.info.lock().unwrap() = Some(parse_info(&raw)?);
        Ok(())
    }

    fn info(&self) -> Option<Info> {
        self.info.lock().unwrap().clone()
    }

    fn read(&self, command: u8, size: usize) -> Result<Vec<u8>> {
        self.read_chunks(command, size, false)
    }

    fn write(&self, command: u8, data: &[u8]) -> Result<()> {
        let _one_at_a_time = self.io.lock().unwrap();
        for (n, part) in data.chunks(CHUNK).enumerate() {
            self.send(&build_packet(command, n * CHUNK, part, None)?)?;
        }
        Ok(())
    }

    fn command(&self, command: u8, data: &[u8]) -> Result<()> {
        let _one_at_a_time = self.io.lock().unwrap();
        self.send(&build_packet(command, 0, data, None)?).map(|_| ())
    }
}
