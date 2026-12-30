//! RCSP, the language of the Jieli chips, as the headphones speak it over Bluetooth.
//!
//! A message is `FE DC BA`, a flag, a command, the length, the data and `EF`. The data of an order starts
//! with a number that comes back in its reply, after a byte that is zero when all went well. What is read
//! and changed comes in items: the length, the kind and the value.
use serde::{Deserialize, Serialize};
use umbra_core::Result;

const START: [u8; 3] = [0xFE, 0xDC, 0xBA];
const END: u8 = 0xEF;
/// The flag of an order that wants a reply, and the one of the replies.
const ORDER: u8 = 0xC0;
const REPLY: u8 = 0;
/// Nothing this long is ever sent, so it is noise.
const LONGEST: usize = 2048;

/// The two questions: about the sound, and about the headphones themselves.
pub const SOUND: u8 = 0x07;
pub const DEVICE: u8 = 0xC1;
const SET_SOUND: u8 = 0x08;
const SET_DEVICE: u8 = 0xC0;
/// What the headphones tell without being asked: a change in the sound, and that they are still there.
const CHANGED: u8 = 0x09;
const ALIVE: u8 = 0xC2;
/// What the brand added: here, one and the new work mode, when a press changes it.
const BRAND: u8 = 0xFF;

/// Everything about the subject.
const ALL: [u8; 4] = [0xFF; 4];
/// The part of the sound that is not of one source only, such as the radio.
const COMMON: u8 = 0xFF;

// Items of the sound.
const EQUALIZER: u8 = 0x04;
const TONE: u8 = 0x0B;
const PRESETS: u8 = 0x0C;
const NOISE: u8 = 0x0D;
const NOISES: u8 = 0x0E;
// Items of the headphones.
const BATTERY: u8 = 0x00;
const NAME: u8 = 0x01;
const PRESSES: u8 = 0x02;
const MODE: u8 = 0x05;

/// The only things that are ever changed. Other commands of this chip replace its program.
const CHANGES: [(u8, &[u8]); 2] = [(SET_SOUND, &[EQUALIZER, TONE, NOISE]), (SET_DEVICE, &[NAME, PRESSES, MODE])];

/// The preset that keeps what the person made.
pub const OWN: u8 = 6;
/// The furthest the equalizer and the tone go, in decibels: what the program of the brand allows.
pub const LIMIT: i8 = 6;
pub const NAME_LIMIT: usize = 28;
/// What a press can do: play, next, previous, louder, quieter, assistant, noise and game mode.
/// Eight is left out: it calls the last number again.
pub const DOES: [u8; 8] = [5, 4, 3, 9, 10, 12, 255, 13];

pub type Gains = [i8; 10];

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Equalizer {
    pub preset: u8,
    pub gains: Gains,
}

/// Everything the headphones keep.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Settings {
    pub name: String,
    pub noise: bool,
    pub game: bool,
    pub equalizer: Equalizer,
    /// The middle of each band, in hertz.
    pub bands: [u16; 10],
    pub presets: Vec<Equalizer>,
    /// Bass and treble.
    pub tone: [i8; 2],
    /// What one press and two do.
    pub presses: [u8; 2],
    /// The headphones say how each kind of noise is written, off and on.
    #[serde(skip)]
    noises: [[u8; 9]; 2],
    /// The side, how many times and what it does.
    #[serde(skip)]
    keys: Vec<[u8; 3]>,
}

/// Something to change.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Noise(bool),
    Game(bool),
    Equalizer(Equalizer),
    Tone([i8; 2]),
    Name(String),
    /// How many times, and what it does.
    Press(u8, u8),
}

fn items(data: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let (&length, after) = rest.split_first()?;
        let (item, after) = after.split_at_checked(length as usize)?;
        rest = after;
        let (&kind, value) = item.split_first()?;
        Some((kind, value))
    })
}

fn item(kind: u8, value: &[u8]) -> Vec<u8> {
    [&[value.len() as u8 + 1, kind], value].concat()
}

fn gains(value: &[u8]) -> Option<Gains> {
    Some(<[u8; 10]>::try_from(value).ok()?.map(|gain| gain as i8))
}

fn equalizer(value: &[u8]) -> Option<Equalizer> {
    let (&preset, value) = value.split_first()?;
    let gains = gains(value)?;
    Some(Equalizer { preset, gains })
}

impl Settings {
    /// Takes in what is known among some items of the sound.
    fn hear(&mut self, data: &[u8]) -> Option<()> {
        for (kind, value) in items(data) {
            match kind {
                EQUALIZER => self.equalizer = equalizer(value)?,
                TONE => {
                    let (low, high) = value.split_first_chunk::<4>()?;
                    self.tone = [*low, high.try_into().ok()?].map(|part| i32::from_be_bytes(part) as i8);
                }
                NOISE => self.noise = *value.first()? == 1,
                _ => {}
            }
        }
        Some(())
    }

    /// From the replies to both questions. `None` for headphones that are not like these.
    pub fn read(sound: &[u8], device: &[u8]) -> Option<Self> {
        let mut settings = Self::default();
        let sound = sound.strip_prefix(&[COMMON])?;
        settings.hear(sound)?;
        for (kind, value) in items(sound) {
            match kind {
                PRESETS => {
                    let (bands, presets) = value.strip_prefix(&[10])?.split_at_checked(20)?;
                    // The highest bit is not part of the frequency.
                    settings.bands = std::array::from_fn(|i| u16::from_be_bytes([bands[2 * i], bands[2 * i + 1]]) & 0x7FFF);
                    settings.presets = presets.as_chunks::<11>().0.iter().filter_map(|preset| equalizer(preset)).collect();
                }
                NOISES => {
                    for noise in value.get(1..)?.as_chunks::<9>().0 {
                        if let Some(known) = settings.noises.get_mut(noise[0] as usize) {
                            *known = *noise;
                        }
                    }
                }
                _ => {}
            }
        }
        for (kind, value) in items(device) {
            match kind {
                NAME => settings.name = String::from_utf8_lossy(value).into_owned(),
                PRESSES => {
                    let keys = value.as_chunks().0.iter().copied();
                    settings.keys = keys.filter(|key: &[u8; 3]| key[1] != 0).collect();
                    for [_, times, does] in settings.keys.iter().rev() {
                        if let Some(press) = settings.presses.get_mut(*times as usize - 1) {
                            *press = *does;
                        }
                    }
                }
                MODE => settings.game = *value.first()? == 2,
                _ => {}
            }
        }
        // Without all of these it is only half of an answer.
        let whole = settings.bands[0] > 0 && settings.noises[1][0] == 1 && !settings.name.is_empty();
        whole.then_some(settings)
    }
}

impl Change {
    /// Why it can not go to the headphones, if that is so.
    fn check(&self) -> Result<()> {
        let small = |values: &[i8]| values.iter().all(|value| (-LIMIT..=LIMIT).contains(value));
        let fine = match self {
            Self::Noise(_) | Self::Game(_) => true,
            Self::Equalizer(equalizer) => equalizer.preset <= OWN && small(&equalizer.gains),
            Self::Tone(tone) => small(tone),
            Self::Name(name) => !name.trim().is_empty() && name.len() <= NAME_LIMIT && !name.contains(char::is_control),
            Self::Press(times, does) => [1, 2].contains(times) && DOES.contains(does),
        };
        fine.then_some(()).ok_or("o fone não aceita esse valor".into())
    }

    /// The question that shows whether it worked.
    pub fn subject(&self) -> u8 {
        match self {
            Self::Noise(_) | Self::Equalizer(_) | Self::Tone(_) => SOUND,
            Self::Game(_) | Self::Name(_) | Self::Press(..) => DEVICE,
        }
    }

    pub fn put(&self, settings: &mut Settings) {
        match self {
            Self::Noise(on) => settings.noise = *on,
            Self::Game(on) => settings.game = *on,
            Self::Equalizer(equalizer) => settings.equalizer = *equalizer,
            Self::Tone(tone) => settings.tone = *tone,
            Self::Name(name) => settings.name.clone_from(name),
            Self::Press(times, does) => {
                settings.presses[*times as usize - 1] = *does;
                settings
                    .keys
                    .iter_mut()
                    .filter(|key| key[1] == *times)
                    .for_each(|key| key[2] = *does);
            }
        }
    }

    /// The headphones already are like this.
    pub fn done(&self, settings: &Settings) -> bool {
        let mut wanted = settings.clone();
        self.put(&mut wanted);
        wanted == *settings
    }

    /// The command and its data. What this change does not touch goes as it is now.
    pub fn order(&self, now: &Settings) -> Result<(u8, Vec<u8>)> {
        self.check()?;
        let sound = |kind, value: &[u8]| (SET_SOUND, [vec![COMMON], item(kind, value)].concat());
        let bytes = |gains: &[i8]| gains.iter().map(|gain| *gain as u8).collect::<Vec<_>>();
        Ok(match self {
            Self::Noise(on) => sound(NOISE, &now.noises[*on as usize]),
            Self::Equalizer(equalizer) => sound(EQUALIZER, &[vec![equalizer.preset], bytes(&equalizer.gains)].concat()),
            Self::Tone(tone) => sound(TONE, &tone.map(|part| i32::from(part).to_be_bytes()).concat()),
            Self::Game(on) => (SET_DEVICE, item(MODE, &[*on as u8 + 1])),
            Self::Name(name) => (SET_DEVICE, item(NAME, name.as_bytes())),
            Self::Press(..) => {
                let mut after = now.clone();
                self.put(&mut after);
                (SET_DEVICE, item(PRESSES, &after.keys.concat()))
            }
        })
    }
}

/// The question about everything in `subject`, that is `SOUND` or `DEVICE`.
pub fn question(subject: u8) -> Vec<u8> {
    let common = if subject == SOUND { &[COMMON][..] } else { &[] };
    [common, &ALL].concat()
}

/// Only the two questions, or a single item that can be changed.
pub fn allowed(command: u8, data: &[u8]) -> bool {
    if [SOUND, DEVICE].contains(&command) {
        return data == question(command);
    }
    let common = if command == SET_SOUND { &[COMMON][..] } else { &[] };
    let Some((&length, item)) = data.strip_prefix(common).and_then(<[u8]>::split_first) else {
        return false;
    };
    let known = |(changer, kinds): &(u8, &[u8])| *changer == command && item.first().is_some_and(|kind| kinds.contains(kind));
    item.len() == length as usize && CHANGES.iter().any(known)
}

pub fn write(command: u8, number: u8, data: &[u8]) -> Vec<u8> {
    let length = (data.len() as u16 + 1).to_be_bytes();
    [&START[..], &[ORDER, command], &length, &[number], data, &[END]].concat()
}

#[derive(Debug, PartialEq)]
pub enum Message {
    Reply {
        command: u8,
        good: bool,
        number: u8,
        data: Vec<u8>,
    },
    /// Items of the sound that changed.
    Changed(Vec<u8>),
    /// A press turned the game mode on or off.
    Game(bool),
    /// In percent.
    Battery(u8),
}

impl Message {
    fn read(flag: u8, command: u8, data: &[u8]) -> Option<Self> {
        match (flag, command) {
            (REPLY, _) => {
                let [status, number, data @ ..] = data else { return None };
                Some(Self::Reply {
                    command,
                    good: *status == 0,
                    number: *number,
                    data: data.to_vec(),
                })
            }
            (_, CHANGED) => Some(Self::Changed(data.strip_prefix(&[*data.first()?, COMMON])?.to_vec())),
            (_, BRAND) => match data {
                [_, 1, mode @ 1..=2] => Some(Self::Game(*mode == 2)),
                _ => None,
            },
            // A number, who they are, the address and whether there is a sound come first.
            (_, ALIVE) => Some(Self::Battery(level(*data.get(15)?))),
            _ => None,
        }
    }

    /// The new settings, when this is news about them.
    pub fn apply(&self, settings: &Settings) -> Option<Settings> {
        let mut after = settings.clone();
        match self {
            Self::Changed(data) => after.hear(data)?,
            Self::Game(on) => after.game = *on,
            _ => return None,
        }
        (after != *settings).then_some(after)
    }
}

/// The highest bit says that it is charging.
fn level(value: u8) -> u8 {
    value & 0x7F
}

/// From the reply about the headphones.
pub fn battery(device: &[u8]) -> Option<u8> {
    let (_, value) = items(device).find(|(kind, _)| *kind == BATTERY)?;
    value.first().map(|value| level(*value))
}

/// Puts the messages together again: Bluetooth cuts and joins them as it likes.
#[derive(Default)]
pub struct Inbox(Vec<u8>);

impl Inbox {
    pub fn feed(&mut self, data: &[u8]) -> Vec<Message> {
        self.0.extend(data);
        let mut messages = Vec::new();
        loop {
            // The start may still be arriving, so its first two bytes are kept.
            let start = self.0.windows(3).position(|three| three == START);
            self.0.drain(..start.unwrap_or(self.0.len().saturating_sub(2)));
            let Some(&[_, _, _, flag, command, high, low]) = self.0.first_chunk() else {
                break;
            };
            let end = 7 + u16::from_be_bytes([high, low]) as usize;
            if end > LONGEST {
                self.0.drain(..3);
                continue;
            }
            let Some(&last) = self.0.get(end) else { break };
            if last != END {
                self.0.drain(..3);
                continue;
            }
            messages.extend(Message::read(flag, command, &self.0[7..end]));
            self.0.drain(..=end);
        }
        messages
    }
}
