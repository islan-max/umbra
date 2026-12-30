//! With replies recorded from the real headphones, and headphones made of a local socket.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use umbra_core::{Module, hex, unhex};
use umbra_headphones::protocol::{Change, DEVICE, Equalizer, Inbox, LIMIT, Message, OWN, SOUND, Settings};
use umbra_headphones::{Panel, auth, protocol};

static GOLDEN: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../../tests/golden/headphones.json")).unwrap());

fn golden(value: &Value) -> Vec<u8> {
    unhex(value.as_str().unwrap()).unwrap()
}

fn recorded() -> Settings {
    Settings::read(&golden(&GOLDEN["sound"]), &golden(&GOLDEN["device"])).unwrap()
}

#[test]
fn each_side_knows_the_key() {
    for pair in GOLDEN["auth"].as_array().unwrap() {
        let question = golden(&pair[0]).try_into().unwrap();
        assert_eq!(auth::answer(&question).to_vec(), golden(&pair[1]));
    }
}

#[test]
fn the_recorded_replies_are_understood() {
    let settings = recorded();
    assert_eq!(settings.name, "HAVIT LIFE NC02H");
    assert!(settings.noise && !settings.game);
    assert_eq!(settings.presses, [5, 13]);
    assert_eq!(settings.bands, [20, 58, 155, 245, 790, 1582, 2190, 3184, 5100, 7000]);
    let normal = [1, 2, -2, -3, 2, 1, 1, 1, -1, 1];
    assert_eq!(settings.equalizer, Equalizer { preset: 0, gains: normal });
    assert_eq!(settings.presets.len(), 7);
    assert_eq!(settings.presets[2].gains, [1, 1, 0, -1, 0, 0, -2, 0, 1, 0]);
    assert_eq!((settings.presets[6].preset, settings.tone), (OWN, [0, 0]));
    assert_eq!(protocol::battery(&golden(&GOLDEN["device"])), Some(40));
}

#[test]
fn a_reply_cut_short_is_never_taken_for_settings() {
    let (sound, device) = (golden(&GOLDEN["sound"]), golden(&GOLDEN["device"]));
    for end in 0..sound.len() {
        let _ = Settings::read(&sound[..end], &device); // whatever comes out, it does not break
    }
    assert!(Settings::read(&sound[..40], &device).is_none());
    assert!(Settings::read(&sound, &[]).is_none() && Settings::read(&[], &device).is_none());
}

#[test]
fn every_change_has_the_known_bytes() {
    let now = recorded();
    for pair in GOLDEN["changes"].as_array().unwrap() {
        let change: Change = serde_json::from_value(pair[0].clone()).unwrap();
        let (command, data) = change.order(&now).unwrap();
        assert_eq!(hex(&protocol::write(command, 1, &data)), pair[1], "{change:?}");
        assert!(protocol::allowed(command, &data));
    }
    for (subject, wanted) in [SOUND, DEVICE].into_iter().zip(GOLDEN["questions"].as_array().unwrap()) {
        assert_eq!(hex(&protocol::write(subject, 1, &protocol::question(subject))), *wanted);
    }
}

#[test]
fn values_out_of_the_limits_never_become_an_order() {
    let now = recorded();
    let equalizer = |preset, gain| {
        let mut gains = [0; 10];
        gains[4] = gain;
        Change::Equalizer(Equalizer { preset, gains })
    };
    let wrong = [
        equalizer(OWN, LIMIT + 1),
        equalizer(OWN, i8::MIN),
        equalizer(OWN + 1, 0),
        Change::Tone([0, -LIMIT - 1]),
        Change::Name("  ".into()),
        Change::Name("a\nb".into()),
        Change::Name("é".repeat(15)),
        Change::Press(3, 5),
        Change::Press(1, 8), // calls the last number again
    ];
    for change in wrong {
        assert!(change.order(&now).is_err(), "{change:?}");
    }
}

#[test]
fn only_known_commands_leave() {
    // The commands that replace the program of the headphones, and others of the same chip.
    for command in (0..=255).filter(|c| ![0x07, 0x08, 0xC0, 0xC1].contains(c)) {
        assert!(!protocol::allowed(command, &[0xFF; 5]) && !protocol::allowed(command, &[0xFF, 2, 0x0D, 0]));
    }
    // Known commands with an item nobody asked for, two items or a wrong length.
    assert!(!protocol::allowed(0x08, &[0xFF, 2, 0x01, 9]) && !protocol::allowed(0x08, &[0xFF, 3, 0x0D, 0]));
    assert!(!protocol::allowed(0xC0, &[2, 0x0A, 3]) && !protocol::allowed(0xC0, &[2, 5, 1, 2, 5, 1]));
    assert!(!protocol::allowed(0xC0, &[]) && !protocol::allowed(0x08, &[0xFF]));
    assert!(!protocol::allowed(0x07, &[0xFF; 4]));
}

#[test]
fn messages_come_out_whole_however_they_arrive() {
    let alive = golden(&GOLDEN["alive"]);
    let reply = [&[0xFE, 0xDC, 0xBA, 0, 7, 0, 3, 0, 9, 1, 0xEF][..], &alive].concat();
    let wanted = [
        Message::Reply {
            command: 7,
            good: true,
            number: 9,
            data: vec![1],
        },
        Message::Battery(40),
    ];
    for size in 1..=reply.len() {
        let mut inbox = Inbox::default();
        let noise = [0xFE, 0xDC, 0xBA, 0, 7, 0xFF, 0xFF, 5];
        let got: Vec<_> = [&noise, &reply[..]]
            .concat()
            .chunks(size)
            .flat_map(|part| inbox.feed(part))
            .collect();
        assert_eq!(got, wanted, "{size}");
    }
}

#[test]
fn a_press_that_changes_the_game_mode_is_understood() {
    let now = recorded();
    for (on, message) in [false, true].into_iter().zip(GOLDEN["game"].as_array().unwrap()) {
        let got = Inbox::default().feed(&golden(message));
        assert_eq!(got, [Message::Game(on)]);
        let after = got[0].apply(&now).map_or(now.game, |after| after.game);
        assert_eq!(after, on);
    }
    // Other news of the brand is not about it.
    for data in [[2, 1], [1, 0], [1, 3]] {
        let message = [&[0xFE, 0xDC, 0xBA, 0xC0, 0xFF, 0, 3, 7][..], &data, &[0xEF]].concat();
        assert_eq!(Inbox::default().feed(&message), []);
    }
}

/// How the made-up headphones behave.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Good,
    /// Someone turns the game mode on with the button.
    Pressed,
    /// Says yes, and changes nothing.
    Deaf,
    Refuses,
    /// Does not know the key.
    Stranger,
    Silent,
    /// Drops the connection after the first question.
    Leaves,
}

#[derive(Default)]
struct Seen {
    /// Everything that was changed.
    orders: Mutex<Vec<(u8, Vec<u8>)>>,
    calls: AtomicUsize,
}

/// Replaces an item among others.
fn put(items: &mut Vec<u8>, start: usize, item: &[u8]) {
    let mut at = start;
    while at < items.len() {
        let end = at + 1 + items[at] as usize;
        if items[at + 1] == item[1] {
            items.splice(at..end, item.iter().copied());
            return;
        }
        at = end;
    }
}

fn headphones(mut stream: TcpStream, kind: Kind, seen: &Seen) -> std::io::Result<()> {
    if kind == Kind::Silent {
        return stream.read_to_end(&mut Vec::new()).map(|_| ());
    }
    let mut hello = [0; 17];
    stream.read_exact(&mut hello)?;
    let mut answer = auth::answer(hello[1..].try_into().unwrap());
    answer[0] ^= (kind == Kind::Stranger) as u8;
    stream.write_all(&[&[1], &answer[..]].concat())?;
    let mut pass = [0; 5];
    stream.read_exact(&mut pass)?;
    assert_eq!(&pass, b"\x02pass");
    let question = [7; 16];
    stream.write_all(&[&[0], &question[..]].concat())?;
    stream.read_exact(&mut hello)?;
    assert_eq!(hello[1..], auth::answer(&question));
    stream.write_all(b"\x02pass")?;

    let (mut sound, mut device) = (golden(&GOLDEN["sound"]), golden(&GOLDEN["device"]));
    loop {
        let mut head = [0; 7];
        stream.read_exact(&mut head)?;
        let mut data = vec![0; head[6] as usize + 1];
        stream.read_exact(&mut data)?;
        let (command, number) = (head[4], data[0]);
        let body = &data[1..data.len() - 1];
        let mut status = 0;
        if [0x08, 0xC0].contains(&command) {
            seen.orders.lock().unwrap().push((command, body.to_vec()));
            match (kind, command) {
                (Kind::Refuses, _) => status = 1,
                (Kind::Deaf, _) => {}
                (_, 0x08) => put(&mut sound, 1, &body[1..]),
                _ => put(&mut device, 0, body),
            }
        }
        let answer = match command {
            0x07 => &sound[..],
            0xC1 => &device[..],
            _ => &[],
        };
        // It never stops saying that it is there, also in the middle of an answer.
        stream.write_all(&golden(&GOLDEN["alive"]))?;
        let length = (answer.len() as u16 + 2).to_be_bytes();
        let reply = [&[0xFE, 0xDC, 0xBA, 0, command], &length[..], &[status, number], answer, &[0xEF]].concat();
        let (first, last) = reply.split_at(reply.len() / 2);
        stream.write_all(first)?;
        stream.write_all(last)?;
        if kind == Kind::Leaves && command == 0xC1 {
            return Ok(());
        }
        if kind == Kind::Pressed && command == 0xC1 {
            stream.write_all(&golden(&GOLDEN["game"][1]))?;
        }
        if kind == Kind::Good && command == 0xC1 {
            // Someone moves the bass on the phone.
            let news = [0xFE, 0xDC, 0xBA, 0x80, 0x09, 0, 12, 1, 0xFF, 9, 0x0B, 0, 0, 0, 3, 0, 0, 0, 0, 0xEF];
            stream.write_all(&news[..])?;
        }
    }
}

struct Bench {
    panel: Panel,
    seen: Arc<Seen>,
    folder: std::path::PathBuf,
}

impl Bench {
    fn new(kind: Kind) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("umbra-headphones-{}-{number}", std::process::id()));
        let seen = Arc::new(Seen::default());
        let calls = seen.clone();
        let connect = move || {
            calls.calls.fetch_add(1, Ordering::Relaxed);
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let place = listener.local_addr().unwrap();
            let seen = calls.clone();
            spawn(move || headphones(listener.accept().unwrap().0, kind, &seen));
            TcpStream::connect(place).map_err(|e| e.to_string())
        };
        let panel = Panel::over(Box::new(connect), folder.join("original.json"));
        Self { panel, seen, folder }
    }

    fn post(&self, path: &str, body: Value) -> Result<Value, String> {
        let reply = self.panel.handle("POST", path, body.to_string().as_bytes());
        match reply.status {
            200 => Ok(reply.body),
            _ => Err(reply.body["error"].as_str().unwrap().into()),
        }
    }

    fn wait(&self, wanted: impl Fn(&umbra_headphones::State) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !wanted(&self.panel.state()) {
            assert!(Instant::now() < end, "{:?}", self.panel.state());
            sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn every_change_is_made_and_seen_again() {
    let bench = Bench::new(Kind::Good);
    let state = bench.post("api/open", Value::Null).unwrap();
    assert_eq!((&state["connected"], &state["battery"]), (&json!(true), &json!(40)));
    for pair in GOLDEN["changes"].as_array().unwrap() {
        let change: Change = serde_json::from_value(pair[0].clone()).unwrap();
        bench.post("api/change", pair[0].clone()).unwrap();
        // The bass moves by itself in these headphones, as if by the phone.
        let mut now = bench.panel.state().settings.unwrap();
        if let Change::Tone(tone) = change {
            now.tone = tone;
        }
        assert!(change.done(&now), "{change:?}");
    }
    let changes = GOLDEN["changes"].as_array().unwrap().len();
    assert_eq!(bench.seen.orders.lock().unwrap().len(), changes);
}

#[test]
fn what_changes_on_the_headphones_is_told() {
    let bench = Bench::new(Kind::Good);
    let rang = Arc::new(AtomicUsize::new(0));
    let bell = rang.clone();
    bench.panel.on_change(Box::new(move || _ = bell.fetch_add(1, Ordering::Relaxed)));
    bench.post("api/open", Value::Null).unwrap();
    bench.wait(|state| state.settings.as_ref().unwrap().tone == [3, 0]);
    assert!(rang.load(Ordering::Relaxed) > 0);

    let bench = Bench::new(Kind::Pressed);
    bench.post("api/open", Value::Null).unwrap();
    bench.wait(|state| state.settings.as_ref().unwrap().game);
}

#[test]
fn the_first_state_is_kept_before_anything_changes() {
    let bench = Bench::new(Kind::Good);
    let file = bench.folder.join("original.json");
    bench.post("api/open", Value::Null).unwrap();
    assert!(!file.exists()); // looking changes nothing
    bench.post("api/change", json!({ "game": true })).unwrap();
    bench.post("api/change", json!({ "noise": false })).unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!((&saved["sound"], &saved["device"]), (&GOLDEN["sound"], &GOLDEN["device"]));
}

#[test]
fn a_change_without_proof_is_a_failure() {
    let deaf = Bench::new(Kind::Deaf);
    deaf.post("api/open", Value::Null).unwrap();
    let error = deaf.post("api/change", json!({ "noise": false })).unwrap_err();
    assert_eq!(error, "o fone não confirmou a mudança");
    assert!(deaf.panel.state().settings.unwrap().noise); // the screen shows what the headphones say

    let refuses = Bench::new(Kind::Refuses);
    refuses.post("api/open", Value::Null).unwrap();
    let error = refuses.post("api/change", json!({ "game": true })).unwrap_err();
    assert_eq!(error, "o fone recusou a mudança");
}

#[test]
fn who_does_not_answer_is_let_go() {
    let silent = Bench::new(Kind::Silent);
    assert_eq!(silent.post("api/open", Value::Null).unwrap_err(), "o fone não respondeu");
    let stranger = Bench::new(Kind::Stranger);
    assert_eq!(stranger.post("api/open", Value::Null).unwrap_err(), "esse fone não é compatível");
    assert!(!silent.panel.state().connected && !stranger.panel.state().connected);
}

#[test]
fn closing_and_opening_again_is_a_new_conversation() {
    let bench = Bench::new(Kind::Good);
    assert_eq!(bench.post("api/change", json!({ "game": true })).unwrap_err(), "fone desconectado");
    bench.post("api/open", Value::Null).unwrap();
    bench.post("api/open", Value::Null).unwrap();
    assert_eq!(bench.seen.calls.load(Ordering::Relaxed), 1);
    bench.post("api/close", Value::Null).unwrap();
    assert!(!bench.panel.state().connected);
    bench.post("api/open", Value::Null).unwrap();
    assert!(bench.panel.state().connected);
    assert_eq!(bench.seen.calls.load(Ordering::Relaxed), 2);
}

#[test]
fn losing_the_headphones_is_noticed() {
    let bench = Bench::new(Kind::Leaves);
    let _ = bench.post("api/open", Value::Null);
    bench.wait(|state| !state.connected);
    assert!(bench.post("api/change", json!({ "game": true })).is_err());
}
