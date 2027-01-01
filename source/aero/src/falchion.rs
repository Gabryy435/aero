//! Original ROG Falchion Ace (0B05:1A64), dual USB-C.
//! Protocol reference: G-Helper, Peripherals/Keyboard/{Models/Falchion,AsusKeyboard}.cs.
//! Only the vendor interface is opened. Lighting changes are volatile (no profile save).

use crate::hid::{self, Caps, instances, node, parent_of};
use crate::keyboard::Frame;
use std::fs::File;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const USB_PREFIX: &str = r"USB\VID_0B05&PID_1A64\";
const HID_PREFIX: &str = r"HID\VID_0B05&PID_1A64&MI_01\";
const REPORT_SIZE: usize = 65;
const TIMEOUT: Duration = Duration::from_millis(650);
const VERSION: [u8; 3] = [0, 0x12, 0x00];
const LIGHTING: [u8; 3] = [0, 0x51, 0x2c];
const PROFILE: [u8; 3] = [0, 0x51, 0x00];
const SAVE: [u8; 3] = [0, 0x50, 0x55];
/// Gives a key another job: source code, then target code, low byte first. Same command as in G-Helper.
const REMAP: [u8; 3] = [0, 0x51, 0x20];
/// The five points of the touch bar, in the keyboard's own key codes.
const TOUCH_BAR: [u8; 5] = [0xc1, 0xc2, 0xc3, 0xc4, 0xc5];
/// In the order of the controller's own mode numbers.
pub const EFFECTS: [&str; 10] = ["static", "breathing", "cycle", "reactive", "wave", "ripple", "starryNight", "quicksand", "current", "rainDrop"];
/// Armoury Crate's default rainbow, evenly spaced.
pub const RAINBOW: [[u8; 3]; 7] = [[245, 0, 255], [0, 6, 255], [0, 250, 255], [1, 255, 0], [255, 246, 0], [255, 120, 7], [255, 0, 13]];
/// A stop of a gradient: where, in percent, and its color.
pub type Stop = (f32, [u8; 3]);
/// The seven gradients ready in Armoury Crate, with its own positions and colors.
pub const PATTERNS: [&[Stop]; 7] = [
    &[(0., [255, 0, 41]), (100., [255, 0, 41])],
    &[(0., [0, 24, 240]), (100., [255, 0, 49])],
    &[(0., [254, 190, 63]), (50., [254, 63, 125]), (100., [249, 29, 29])],
    &[(0., [209, 254, 63]), (36., [0, 220, 255]), (67., [0, 220, 255]), (100., [209, 254, 63])],
    &[(0., [241, 255, 0]), (25., [255, 0, 237]), (50., [241, 255, 0]), (75., [255, 0, 237]), (100., [241, 255, 0])],
    &[(0., [255, 0, 145]), (20., [140, 0, 255]), (40., [75, 0, 217]), (60., [75, 0, 217]), (80., [140, 0, 255]), (100., [255, 0, 145])],
    &[(0., [245, 0, 255]), (50., [1, 255, 0]), (100., [255, 0, 13])],
];
/// The gradient of a pattern: 1 to 7 are the ready ones, anything else is the full rainbow.
pub fn pattern(n: u8) -> Vec<Stop> {
    match PATTERNS.get(usize::from(n).wrapping_sub(1)) {
        Some(v) => v.to_vec(),
        None => evenly(&RAINBOW),
    }
}
/// Colors at the same distance from the first to the last, as Armoury Crate places the ones it adds.
pub fn evenly(colors: &[[u8; 3]]) -> Vec<Stop> {
    let last = (colors.len().max(2) - 1) as f32;
    colors.iter().enumerate().map(|(i, c)| (100. * i as f32 / last, *c)).collect()
}
/// The delay byte of each effect at Armoury Crate's fast, normal and slow: the table in ASUS's own program for this keyboard.
/// A static color has none.
fn delays(effect: &str) -> Option<[f32; 3]> {
    Some(match effect {
        "breathing" => [15., 30., 42.],
        "cycle" => [18., 31., 62.],
        "wave" => [35., 62., 85.],
        "ripple" => [80., 100., 120.],
        "reactive" => [8., 15., 22.],
        "starryNight" => [10., 15., 25.],
        "quicksand" => [12., 15., 20.],
        "current" => [7., 10., 12.],
        "rainDrop" => [14., 20., 27.],
        _ => return None,
    })
}
/// Where Armoury Crate's slow, normal and fast are on Aero's scale from 0 to 100. Beyond them it goes on slower and faster.
pub const PACES: [u8; 3] = [15, 40, 65];
/// The delay for a pace: larger is slower.
fn delay(effect: &str, pace: u8) -> Option<f32> {
    let [fast, normal, slow] = delays(effect)?;
    let p = f32::from(pace.min(100));
    let between = |a: f32, b: f32, t: f32| a * (b / a).powf(t);
    Some(match p {
        p if p < 15. => between(slow, slow * 2.5, (15. - p) / 15.),
        p if p < 40. => between(slow, normal, (p - 15.) / 25.),
        p if p < 65. => between(normal, fast, (p - 40.) / 25.),
        p => between(fast, fast * 0.5, (p - 65.) / 35.),
    }.clamp(1., 254.))
}
/// How many times faster than normal an effect runs at this pace.
pub fn rate(effect: &str, pace: u8) -> f32 {
    delay(effect, 40).zip(delay(effect, pace)).map_or(1., |(n, d)| n / d)
}
static ACTIVE_PROFILE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The onboard profile named by the last 12 00 reply, 1 to 6.
pub fn profile() -> Option<u8> {
    Some(ACTIVE_PROFILE.load(std::sync::atomic::Ordering::Relaxed)).filter(|p| (1..=6).contains(p))
}
type Report = [u8; REPORT_SIZE];
static EXCHANGE: Mutex<()> = Mutex::new(());

/// The only lighting state the controller reports about itself: the running effect.
/// Color and brightness are not part of any known reply, so they are never "read".
pub type Reading = Option<&'static str>;

// Byte 10 of the 12 00 reply, per the G-Helper reference. Checked on the 1A64 by
// writing each supported effect and reading it back (see live_write_and_read_back).
fn reading(reply: &Report) -> Reading {
    Some(match reply[10] {
        0 => "static",
        1 => "breathing",
        2 => "cycle",
        3 => "reactive",
        4 => "wave",
        5 => "ripple",
        6 => "starryNight",
        7 => "quicksand",
        8 => "current",
        9 => "rainDrop",
        15 | 0xf1 => "direct",
        _ => return None,
    })
}

/// Passive discovery. The dual-port keyboard exposes exactly one composite USB parent.
pub fn connected_ids() -> Result<Vec<String>, String> {
    instances("USB", USB_PREFIX)
}

fn control_path(id: &str) -> Result<String, String> {
    if !connected_ids()?
        .iter()
        .any(|name| name.eq_ignore_ascii_case(id))
    {
        return Err("disconnected".into());
    }
    let parent = node(id)?;
    let mut candidates = Vec::new();
    for hid in instances("HID", HID_PREFIX)? {
        // HID collection -> interface MI_01 -> physical USB device. This also handles
        // two identical keyboards without sending to whichever one Windows lists first.
        if node(&hid).ok().and_then(parent_of).and_then(parent_of) != Some(parent) {
            continue;
        }
        candidates.extend(hid::interface_paths(&hid)?);
    }
    match candidates.len() {
        0 => Err("notExposed".into()),
        1 => Ok(candidates.remove(0)),
        _ => Err("ambiguous".into()),
    }
}

fn open_vendor(id: &str) -> Result<File, String> {
    let path = control_path(id)?;
    let file = hid::open(&path)?;
    let expected = Caps {
        usage: 1,
        page: 0xff00,
        input: REPORT_SIZE,
        output: REPORT_SIZE,
    };
    if hid::caps(&file) != Some(expected) {
        return Err("notExposed".into());
    }
    Ok(file)
}

/// Fn in that map, then A, S, D, F, G and H: profiles 1 to 5 and the default one.
const FN: (usize, u8) = (1, 0x80);
const LETTERS: [(usize, u8); 6] = [(5, 0x10), (6, 0x20), (7, 0x40), (8, 0x80), (10, 0x01), (11, 0x02)];

/// Up, down, left and right in the same map.
const ARROWS: [(usize, u8); 4] = [(20, 0x04), (20, 0x08), (19, 0x04), (20, 0x10)];

/// What Fn and another key ask for. Everything here used to be done by Armoury Crate: the keyboard only reports the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Profile(u8),
    /// One step brighter or dimmer.
    Brightness(i8),
    /// The next effect, or the one before.
    Effect(i8),
}

/// The shortcut in this state of the keys: Fn and exactly one of the ten keys that go with it. The others are not looked at.
fn asked(report: &[u8]) -> Option<Shortcut> {
    let down = |(byte, mask): (usize, u8)| report.get(byte).is_some_and(|b| b & mask != 0);
    if !down(FN) {
        return None;
    }
    let letters = LETTERS.iter().enumerate().map(|(i, k)| (*k, Shortcut::Profile(i as u8 + 1)));
    let arrows = ARROWS.into_iter().zip([Shortcut::Brightness(1), Shortcut::Brightness(-1), Shortcut::Effect(-1), Shortcut::Effect(1)]);
    let mut held = letters.chain(arrows).filter(|(k, _)| down(*k));
    let one = held.next()?.1;
    held.next().is_none().then_some(one)
}

/// Waits for Fn and another key for as long as `go` says so, and reports each press once. Nothing of what is typed is kept.
pub fn listen_for_shortcuts(go: impl Fn() -> bool, mut pressed: impl FnMut(Shortcut)) {
    while go() {
        let keys = connected_ids().ok().filter(|ids| ids.len() == 1).and_then(|ids| open_keys(&ids[0]).ok());
        let Some((file, size)) = keys else {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        let (mut before, mut report) = (None, vec![0u8; size]);
        while go() {
            match hid::transfer(&file, &mut report, false, Instant::now() + Duration::from_secs(1)) {
                Ok(_) => {
                    let now = asked(&report);
                    report.fill(0);
                    if now != before && let Some(p) = now {
                        pressed(p);
                    }
                    before = now;
                }
                // Nobody pressed anything.
                Err(e) if e == "noAck" => {}
                Err(_) => break,
            }
        }
    }
}

/// The channel that carries the state of every key, Fn included, as a bitmap. Windows never sees Fn, and this keyboard leaves
/// the profile letters to the software on the PC.
fn open_keys(id: &str) -> Result<(File, usize), String> {
    let parent = node(id)?;
    for name in instances("HID", r"HID\VID_0B05&PID_1A64&MI_02")? {
        if node(&name).ok().and_then(parent_of).and_then(parent_of) != Some(parent) {
            continue;
        }
        for path in hid::interface_paths(&name)? {
            let Ok(file) = hid::open(&path) else { continue };
            if let Some(c) = hid::caps(&file).filter(|c| c.page == 0xffc0 && c.input >= 12) {
                return Ok((file, c.input));
            }
        }
    }
    Err("notExposed".into())
}

fn transfer(
    file: &File,
    report: &mut Report,
    write: bool,
    deadline: Instant,
) -> Result<(), String> {
    match hid::transfer(file, report, write, deadline)? {
        REPORT_SIZE => Ok(()),
        _ => Err("noAck".into()),
    }
}

fn reply_matches(reply: &Report, expected: &[u8]) -> Result<bool, String> {
    if reply[0..3] == [0, 0xff, 0xaa] {
        return Err("rejected".into());
    }
    if !reply.starts_with(expected) {
        return Ok(false);
    }
    if reply[5] == 0xfa || (expected == VERSION && reply[3..].iter().all(|&b| b == 0)) {
        return Err("rejected".into());
    }
    Ok(true)
}

fn exchange(file: &File, mut request: Report) -> Result<Report, String> {
    let deadline = Instant::now() + TIMEOUT;
    // Flush this handle's input queue only, so stale ACKs can't confirm a new write.
    hid::flush(file)?;
    transfer(file, &mut request, true, deadline)?;
    loop {
        let mut reply = [0; REPORT_SIZE];
        transfer(file, &mut reply, false, deadline)?;
        if reply_matches(&reply, &request[..3])? {
            return Ok(reply);
        }
    }
}

fn query_version(file: &File) -> Result<Reading, String> {
    let mut request = [0; REPORT_SIZE];
    request[..3].copy_from_slice(&VERSION);
    exchange(file, request).map(|reply| {
        ACTIVE_PROFILE.store(reply[11], std::sync::atomic::Ordering::Relaxed);
        reading(&reply)
    })
}

fn verified_interface(id: &str) -> Result<(File, Reading), String> {
    let file = open_vendor(id)?;
    let effect = query_version(&file)?;
    Ok((file, effect))
}

/// Query controller version and running effect. No lighting or profile side effects.
pub fn probe(id: &str) -> Result<Reading, String> {
    let _guard = EXCHANGE.lock().map_err(|_| "error")?;
    verified_interface(id).map(|(_, effect)| effect)
}

fn rgb(color: &str) -> Result<[u8; 3], String> {
    let hex = color.strip_prefix('#').ok_or("invalidValues")?;
    if hex.len() != 6 || !hex.bytes().all(|v| v.is_ascii_hexdigit()) {
        return Err("invalidValues".into());
    }
    let v = u32::from_str_radix(hex, 16).map_err(|_| "invalidValues")?.to_be_bytes();
    Ok([v[1], v[2], v[3]])
}

/// LEDs wash colors out: the weaker channels look stronger than on a screen, so a pink turns
/// whitish. The strongest channel is sent untouched, so a key shines as much as before, and
/// only the others are pulled down. 1.6 is a compromise between screen-accurate (2.2, visibly
/// dimmer keys) and raw (1.0, pale colors); it has not been measured on this keyboard.
pub fn led(c: [u8; 3]) -> [u8; 3] {
    let top = f32::from(c[0].max(c[1]).max(c[2]));
    // A color that is dim but not off must stay on.
    c.map(|v| if v == 0 { 0 } else { ((top * (f32::from(v) / top).powf(1.6)).round() as u8).max(1) })
}

fn lighting_report(f: &Frame) -> Result<Report, String> {
    let mode = EFFECTS.iter().position(|e| *e == f.effect).ok_or("invalidValues")?;
    let first = led(rgb(&f.color)?);
    let second = f.color2.as_deref().map(rgb).transpose()?.map(led);
    let third = f.color3.as_deref().map(rgb).transpose()?.map(led);
    if f.brightness > 100 || f.speed > 4 {
        return Err("invalidValues".into());
    }
    let mut frame = [0; REPORT_SIZE];
    frame[..3].copy_from_slice(&LIGHTING);
    // The layout ASUS's own program uses: mode, delay, brightness, colors, direction, width; 255 where there is nothing to say.
    let pace = f.pace.unwrap_or(crate::tastiera_vista::PASSI[usize::from(f.speed.min(4))]);
    frame[5] = delay(&f.effect, pace).map_or(0xff, |d| d.round() as u8);
    (frame[8], frame[9]) = (0xff, 0xff);
    // At zero brightness select black/static even when the previous effect was cycling.
    if f.brightness == 0 {
        frame[5] = 0xff;
        return Ok(frame);
    }
    frame[3] = mode as u8;
    frame[6] = f.brightness;
    let mut colors = vec![first];
    colors.extend(second);
    for c in f.more.iter().take(4) {
        colors.push(led(rgb(c)?));
    }
    match f.effect.as_str() {
        "static" => frame[10..13].copy_from_slice(&first),
        // It picks its own colors.
        "cycle" => {}
        "wave" | "ripple" => {
            if f.effect == "wave" {
                // Armoury's own codes, clockwise from the right; 8 runs from the middle to both sides.
                frame[8] = match f.direction.as_str() { "downRight" => 1, "down" => 2, "downLeft" => 3, "left" => 4, "upLeft" => 5, "up" => 6, "upRight" => 7, "both" => 8, _ => 0 };
            }
            frame[9] = f.width.unwrap_or(2).min(2);
            let stops = if f.effect == "wave" && f.random {
                pattern(f.pattern.unwrap_or(0))
            } else {
                frame[7] = u8::from(f.random);
                // One color would stand still: a wave runs from it to dark instead.
                if colors.len() == 1 {
                    colors.push(if f.effect == "wave" { [0; 3] } else { first });
                }
                evenly(&colors)
            };
            frame[10] = stops.len() as u8;
            for (i, (place, color)) in stops.iter().enumerate() {
                // Armoury squeezes 0..100 into 14..100 and rounds up: the first stretch joins the last color to the first.
                frame[11 + 4 * i] = (14. + 0.86 * place - 0.001).ceil() as u8;
                frame[12 + 4 * i..15 + 4 * i].copy_from_slice(color);
            }
        }
        "quicksand" => {
            frame[8] = if f.direction == "up" { 6 } else { 2 };
            frame[7] = u8::from(f.random);
            for i in 0..6 {
                frame[10 + 3 * i..13 + 3 * i].copy_from_slice(&colors[i % colors.len()]);
            }
        }
        effect => {
            frame[7] = if f.random { 1 } else if second.is_some_and(|c| c != [0; 3]) { 16 } else { 0 };
            frame[10..13].copy_from_slice(&first);
            if let Some(c) = second {
                frame[13..16].copy_from_slice(&c);
            }
            if let Some(c) = third.filter(|_| matches!(effect, "starryNight" | "current" | "rainDrop")) {
                frame[16..19].copy_from_slice(&c);
            }
        }
    }
    Ok(frame)
}

/// An ACK confirms command acceptance, not independent optical readback. The effect
/// is then queried again; a failed query never turns an accepted write into an error.
pub fn apply(id: &str, frame: &Frame) -> Result<Reading, String> {
    send(id, lighting_report(frame)?)
}

fn send(id: &str, request: Report) -> Result<Reading, String> {
    let _guard = EXCHANGE.lock().map_err(|_| "error")?;
    let (file, _) = verified_interface(id)?;
    exchange(&file, request)?;
    Ok(query_version(&file).unwrap_or(None))
}

/// LED ids of the ISO board: every key in reading order, row by row, then the ISO Enter.
/// An id is column * 8 + row of ASUS's own grid (Aura Creator's ROG FALCHION ACE_EU.csv);
/// G-Helper's FalchionISO map lists the same 69 values.
pub fn led_ids() -> Vec<u8> {
    let row = |r: u8, n: u8| (0..n).map(move |j| j * 8 + r);
    row(0, 15).chain(row(1, 13)).chain([0x71]).chain(row(2, 13)).chain([0x72]).chain(row(3, 15))
        .chain([0x04, 0x0c, 0x14, 0x34, 0x4c, 0x54, 0x5c, 0x64, 0x6c, 0x74]).chain([0x6a]).collect()
}

/// The handle kept open while Aero paints the keys itself, so a frame costs five reports and nothing else.
static STREAM: Mutex<Option<(String, File)>> = Mutex::new(None);

/// One frame of per-key colors, straight to the LEDs: C0 81 count 00, then (led, R, G, B)
/// for up to fifteen keys per report. Volatile: nothing is stored, and the next 51 2C gives
/// the lighting back to the keyboard's own effect.
pub fn direct(id: &str, leds: &[[u8; 4]]) -> Result<(), String> {
    let _guard = EXCHANGE.lock().map_err(|_| "error")?;
    let mut slot = STREAM.lock().map_err(|_| "error")?;
    if slot.as_ref().is_none_or(|(open, _)| open != id) {
        *slot = Some((id.into(), verified_interface(id)?.0));
    }
    let file = &slot.as_ref().unwrap().1;
    let sent = hid::flush(file).and_then(|()| {
        leds.chunks(15).try_for_each(|chunk| {
            let mut request = [0; REPORT_SIZE];
            (request[1], request[2], request[3]) = (0xc0, 0x81, chunk.len() as u8);
            for (j, led) in chunk.iter().enumerate() {
                request[5 + 4 * j..9 + 4 * j].copy_from_slice(led);
            }
            // The keyboard confirms each report with C0 82 and the count (seen on a 1A64, 31 December 2026).
            let deadline = Instant::now() + Duration::from_millis(150);
            transfer(file, &mut request, true, deadline)?;
            loop {
                let mut reply = [0; REPORT_SIZE];
                transfer(file, &mut reply, false, deadline)?;
                if reply[..3] == [0, 0xc0, 0x82] {
                    return Ok(());
                }
                if reply[..3] == [0, 0xff, 0xaa] {
                    return Err("rejected".into());
                }
            }
        })
    });
    if sent.is_err() {
        *slot = None;
    }
    sent
}

/// Closes the streaming handle. The keys keep their last colors until the next command.
pub fn end_direct() {
    if let Ok(mut slot) = STREAM.lock() {
        *slot = None;
    }
}

/// Writes the running lighting into the keyboard's active profile. Only on request.
pub fn save(id: &str) -> Result<(), String> {
    let mut request = [0; REPORT_SIZE];
    request[..3].copy_from_slice(&SAVE);
    send(id, request).map(|_| ())
}

/// The jobs of the touch bar: two for sliding up and down, three for touching the top, the middle and the bottom.
pub type Bar = [u8; 5];
const VOLUME: [u8; 2] = [0xbb, 0xbc];
/// Previous track, play and pause, next track.
const TRACKS: [u8; 3] = [0xb4, 0xb7, 0xb5];
/// The media jobs, in the order Armoury Crate numbers them.
pub const MEDIA: [u8; 7] = [0xb7, 0xb6, 0xb5, 0xb4, 0xb8, 0xbc, 0xbb];

/// What the bar should do. `only_fn`: nothing by itself, and the volume while Fn is held, which the keyboard does on its own.
/// Nobody chose yet: sliding changes the volume, as from the factory, and the touches are left alone unless they are known.
pub fn bar(only_fn: Option<bool>, touches: Option<[u8; 3]>) -> Bar {
    if only_fn == Some(true) {
        return TOUCH_BAR;
    }
    let [a, b, c] = touches.unwrap_or(if only_fn.is_some() { TRACKS } else { [0; 3] });
    [VOLUME[0], VOLUME[1], a, b, c]
}

/// Gives the five points of the touch bar a job each, in the profile in use: `jobs` holds the keyboard's own key codes, zero
/// leaves that point as it is.
/// Nothing is saved in the keyboard.
pub fn assign_touch_bar(id: &str, jobs: Bar) -> Result<(), String> {
    let _guard = EXCHANGE.lock().map_err(|_| "error")?;
    let (file, _) = verified_interface(id)?;
    for (code, job) in TOUCH_BAR.into_iter().zip(jobs).filter(|(_, job)| *job != 0) {
        let mut request = [0; REPORT_SIZE];
        request[..3].copy_from_slice(&REMAP);
        (request[3], request[5]) = (code, job);
        exchange(&file, request)?;
    }
    Ok(())
}

/// Profiles are 1 to 6 for people; the sixth is number zero for the controller.
/// The number sits in byte 5, as in G-Helper and SignalRGB.
pub fn set_profile(id: &str, profile: u8) -> Result<Reading, String> {
    let mut request = [0; REPORT_SIZE];
    request[..3].copy_from_slice(&PROFILE);
    request[5] = profile % 6;
    send(id, request)
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Read-only, on the vendor channel alone (never the keys typed): what the keyboard says by itself, and when its profile
    /// changes. Meant to run while someone presses Fn and a letter.
    #[test]
    #[ignore]
    fn live_listen_to_profile_changes() {
        let seconds = std::env::var("AERO_SECONDI").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
        let id = connected_ids().unwrap().remove(0);
        let start = Instant::now();
        let listener = std::thread::spawn({
            let id = id.clone();
            move || {
                let file = open_vendor(&id).unwrap();
                let mut kinds: std::collections::BTreeMap<[u8; 3], (usize, Report)> = Default::default();
                while start.elapsed().as_secs() < seconds {
                    let mut r = [0; REPORT_SIZE];
                    if transfer(&file, &mut r, false, Instant::now() + Duration::from_millis(300)).is_err() {
                        continue;
                    }
                    let k = [r[0], r[1], r[2]];
                    let known = matches!(k, [0, 0xc0, _] | [0, 0x12, 0]);
                    let e = kinds.entry(k).or_insert((0, r));
                    if !known || e.0 == 0 {
                        println!("{:6.2}s report {:02X?}", start.elapsed().as_secs_f32(), &r[..16]);
                    }
                    e.0 += 1;
                }
                for (k, (n, _)) in kinds { println!("{k:02X?}: {n}"); }
            }
        });
        let mut last = None;
        let mut errors = 0;
        while start.elapsed().as_secs() < seconds {
            match probe(&id) {
                Ok(e) => if last != Some((profile(), e)) {
                    last = Some((profile(), e));
                    println!("{:6.2}s profile {:?} effect {e:?}", start.elapsed().as_secs_f32(), profile());
                },
                Err(_) => errors += 1,
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        listener.join().unwrap();
        println!("errors {errors}");
    }

    #[test]
    fn the_bar_does_what_was_chosen() {
        assert_eq!(bar(None, None), [0xbb, 0xbc, 0, 0, 0], "from the factory it is the volume, the rest is not touched");
        assert_eq!(bar(Some(false), None), [0xbb, 0xbc, 0xb4, 0xb7, 0xb5]);
        assert_eq!(bar(Some(false), Some([1, 2, 3])), [0xbb, 0xbc, 1, 2, 3]);
        assert_eq!(bar(Some(true), Some([1, 2, 3])), TOUCH_BAR, "each point on itself does nothing without Fn");
    }
    #[test]
    fn fn_and_a_letter_ask_for_a_profile() {
        let keys = |down: &[(usize, u8)]| { let mut r = [0u8; 22]; r[0] = 3; down.iter().for_each(|(b, m)| r[*b] |= m); asked(&r) };
        for (i, l) in LETTERS.into_iter().enumerate() {
            assert_eq!(keys(&[FN, l]), Some(Shortcut::Profile(i as u8 + 1)));
            assert_eq!(keys(&[l]), None, "typing the letter is only typing");
        }
        assert_eq!((keys(&[FN]), keys(&[]), keys(&[FN, LETTERS[0], LETTERS[1]])), (None, None, None));
        // Another key held by mistake does not matter, and a short report is not read past its end.
        assert_eq!((keys(&[FN, LETTERS[2], (14, 8)]), asked(&[3, 0x80])), (Some(Shortcut::Profile(3)), None));
        assert_eq!(ARROWS.map(|a| keys(&[FN, a])), [Shortcut::Brightness(1), Shortcut::Brightness(-1), Shortcut::Effect(-1), Shortcut::Effect(1)].map(Some));
        assert_eq!((keys(&[ARROWS[0]]), keys(&[FN, ARROWS[0], LETTERS[0]])), (None, None));
    }

    /// Gives the touch bar the jobs in AERO_BARRA (five hex codes) in profile 1 only, without saving, then prints for a while
    /// what reaches the media channel. No key is listened to.
    #[test]
    #[ignore]
    fn live_assign_touch_bar() {
        let id = connected_ids().unwrap().remove(0);
        let jobs: Vec<u8> = std::env::var("AERO_BARRA").unwrap().split(',').map(|c| u8::from_str_radix(c, 16).unwrap()).collect();
        let seconds = std::env::var("AERO_SECONDI").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
        let start = Instant::now();
        while probe(&id).is_err() || profile() != Some(1) {
            assert!(start.elapsed().as_secs() < seconds, "profile {:?}", profile());
            std::thread::sleep(Duration::from_millis(500));
        }
        println!("{:?}", assign_touch_bar(&id, jobs.try_into().unwrap()));
        for name in instances("HID", r"HID\VID_0B05&PID_1A64&MI_02").unwrap() {
            for path in hid::interface_paths(&name).unwrap_or_default() {
                let Ok(file) = hid::open(&path) else { continue };
                let Some(c) = hid::caps(&file).filter(|c| c.page == 0x0c) else { continue };
                while start.elapsed().as_secs() < seconds {
                    let mut r = vec![0u8; c.input];
                    if hid::transfer(&file, &mut r, false, Instant::now() + Duration::from_secs(1)).is_ok() && r[1..].iter().any(|b| *b != 0) {
                        println!("{:6.2}s {:02X?}", start.elapsed().as_secs_f32(), r);
                    }
                }
            }
        }
    }

    /// What the touch bar sends. Run it only while nothing is being typed: at the end it prints which positions of the key map lit
    /// up, sorted, with no times and no order, and what arrived on the media and service channels.
    #[test]
    #[ignore]
    fn live_touch_bar() {
        let seconds = std::env::var("AERO_SECONDI").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
        let start = Instant::now();
        let positions = std::sync::Arc::new(Mutex::new(std::collections::BTreeMap::<(usize, u8), usize>::new()));
        for name in instances("HID", r"HID\VID_0B05&PID_1A64&MI_0").unwrap() {
            for path in hid::interface_paths(&name).unwrap_or_default() {
                let Ok(file) = hid::open(&path) else { continue };
                let Some(c) = hid::caps(&file).filter(|c| c.input > 0) else { continue };
                let positions = positions.clone();
                std::thread::spawn(move || {
                    let mut before = vec![0u8; c.input];
                    loop {
                        let mut r = vec![0u8; c.input];
                        if hid::transfer(&file, &mut r, false, Instant::now() + Duration::from_secs(1)).is_err() { continue; }
                        if c.page == 0xffc0 && r[0] == 3 {
                            let mut p = positions.lock().unwrap();
                            for (b, v) in r.iter().enumerate().skip(1) {
                                for j in (0..8).filter(|j| v & !before[b] & (1 << j) != 0) { *p.entry((b, 1 << j)).or_default() += 1; }
                            }
                            before = r;
                            continue;
                        }
                        let skip = match c.page { 0xff00 => matches!(r[..3], [0, 0xc0, _] | [0, 0x12, 0] | [0, 0x51, _]), 0x0c | 1 => r[1..].iter().all(|b| *b == 0), _ => false };
                        if !skip { println!("page {:04X}: {:02X?}", c.page, &r[..r.len().min(16)]); }
                    }
                });
            }
        }
        while start.elapsed().as_secs() < seconds { std::thread::sleep(Duration::from_millis(100)); }
        for ((b, m), n) in positions.lock().unwrap().iter() { println!("byte {b} mask {m:#04x}: {n}"); }
    }

    /// Which keys go with Fn, and whether the keyboard answers by itself with a media key. Anything pressed without Fn is skipped
    /// before it is looked at.
    #[test]
    #[ignore]
    fn live_fn_combinations() {
        let seconds = std::env::var("AERO_SECONDI").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
        let id = connected_ids().unwrap().remove(0);
        let start = Instant::now();
        for name in instances("HID", r"HID\VID_0B05&PID_1A64&MI_02").unwrap() {
            for path in hid::interface_paths(&name).unwrap_or_default() {
                let Ok(file) = hid::open(&path) else { continue };
                let Some(c) = hid::caps(&file).filter(|c| c.page == 0x0c || (c.page, c.usage) == (1, 0x80)) else { continue };
                std::thread::spawn(move || loop {
                    let mut r = vec![0u8; c.input];
                    if hid::transfer(&file, &mut r, false, Instant::now() + Duration::from_secs(1)).is_ok() && r[1..].iter().any(|b| *b != 0) {
                        println!("{:6.2}s media page {:02X}: {:02X?}", start.elapsed().as_secs_f32(), c.page, r);
                    }
                });
            }
        }
        let (file, size) = open_keys(&id).unwrap();
        let mut before = vec![0u8; size];
        while start.elapsed().as_secs() < seconds {
            let mut r = vec![0u8; size];
            if hid::transfer(&file, &mut r, false, Instant::now() + Duration::from_millis(500)).is_err() { continue; }
            if r[FN.0] & FN.1 == 0 { before.fill(0); continue; }
            for (b, v) in r.iter().enumerate().skip(1) {
                for j in (0..8).filter(|j| v >> j & 1 == 1 && before[b] >> j & 1 == 0 && (b, 1u8 << j) != FN) {
                    println!("{:6.2}s Fn + byte {b} mask {:#04x}", start.elapsed().as_secs_f32(), 1u8 << j);
                }
            }
            before = r;
        }
    }

    /// What Aero would do: prints only the profile asked for with Fn and a letter. Nothing is sent to the keyboard.
    #[test]
    #[ignore]
    fn live_fn_letters() {
        let seconds = std::env::var("AERO_SECONDI").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
        let start = Instant::now();
        listen_for_shortcuts(|| start.elapsed().as_secs() < seconds, |p| println!("{p:?}"));
    }

    /// Where the six profile letters sit in the key map, learned while someone types normally. It prints each position once and
    /// keeps nothing else: that channel carries every key, so no other key is looked at, printed or stored.
    #[test]
    #[ignore]
    fn live_learn_letter_positions() {
        #[link(name = "user32")]
        unsafe extern "system" { fn GetAsyncKeyState(k: i32) -> i16; }
        let seconds = std::env::var("AERO_SECONDI").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
        let (file, size) = open_keys(&connected_ids().unwrap().remove(0)).unwrap();
        let (start, mut known) = (Instant::now(), [false; 6]);
        while start.elapsed().as_secs() < seconds && known.contains(&false) {
            let mut r = vec![0u8; size];
            if hid::transfer(&file, &mut r, false, Instant::now() + Duration::from_millis(500)).is_err() { continue; }
            std::thread::sleep(Duration::from_millis(12));
            let down: Vec<usize> = (0..6).filter(|&i| unsafe { GetAsyncKeyState(i32::from(b"ASDFGH"[i])) } < 0).collect();
            let bits: Vec<(usize, u8)> = r.iter().enumerate().skip(1).flat_map(|(b, v)| (0..8).filter(move |j| v >> j & 1 == 1).map(move |j| (b, 1 << j))).collect();
            if let ([i], [(b, m)]) = (&down[..], &bits[..]) && !std::mem::replace(&mut known[*i], true) {
                println!("{}: byte {b} mask {m:#04x}", char::from(b"ASDFGH"[*i]));
            }
        }
    }

    /// Read-only: how long it takes to ask which profile is in use, and what it says.
    #[test]
    #[ignore]
    fn live_profile_query_cost() {
        let id = connected_ids().unwrap().remove(0);
        let mut ms = vec![];
        for _ in 0..30 {
            let t = Instant::now();
            let r = probe(&id);
            ms.push(t.elapsed().as_secs_f64() * 1000.);
            if r.is_err() { println!("{r:?}"); }
            std::thread::sleep(Duration::from_millis(20));
        }
        ms.sort_by(f64::total_cmp);
        println!("profile {:?}, median {:.1} ms, worst {:.1} ms", profile(), ms[15], ms[29]);
    }

    fn frame(color: &str, brightness: u8, effect: &str) -> Frame {
        Frame { color: color.into(), brightness, effect: effect.into(), color2: None, color3: None, more: vec![], random: false, speed: 2, pace: None, direction: "right".into(), width: None, pattern: None }
    }

    #[test]
    fn only_valid_lighting_commands_and_off() {
        let red = lighting_report(&frame("#c3001F", 95, "breathing")).unwrap();
        assert_eq!(&red[..13], &[0, 0x51, 0x2c, 1, 0, 30, 95, 0, 255, 255, 195, 0, 10]);
        let off = lighting_report(&frame("#ffffff", 0, "cycle")).unwrap();
        assert_eq!((off[3], off[6], &off[10..13]), (0, 0, &[0u8, 0, 0][..]));
        assert!(lighting_report(&frame("#000000", 101, "static")).is_err());
        assert!(lighting_report(&frame("#FF0000", 44, "save")).is_err());
        assert!(lighting_report(&frame("#00a0+2", 44, "static")).is_err());
        assert!(lighting_report(&Frame { speed: 5, ..frame("#FF0000", 44, "wave") }).is_err());
    }

    #[test]
    fn colors_are_sent_as_the_leds_need_them() {
        // Black, white and grays are untouched: there is nothing to wash out.
        assert_eq!((led([0, 0, 0]), led([255, 255, 255]), led([128, 128, 128])), ([0, 0, 0], [255, 255, 255], [128, 128, 128]));
        // The preset pink: red stays full, green and blue come down so it does not look white.
        assert_eq!(led([0xf6, 0x91, 0xcf]), [246, 106, 187]);
        assert_eq!(led([255, 1, 0]), [255, 1, 0]);
    }

    #[test]
    fn every_effect_carries_its_own_options() {
        let (a, b, c) = ([0x30u8, 0x80, 0xf0], [0xf0u8, 0x40, 0x10], [0x20u8, 0x20, 0x90]);
        let (la, lb, lc) = (led(a), led(b), led(c));
        let two = |e| Frame { color2: Some("#F04010".into()), color3: Some("#202090".into()), speed: 4, ..frame("#3080F0", 50, e) };
        // Mode numbers follow the controller's order.
        for (i, e) in EFFECTS.iter().enumerate() {
            let r = lighting_report(&two(e)).unwrap();
            let wide = if matches!(*e, "wave" | "ripple") { 2 } else { 255 };
            assert_eq!((r[3] as usize, r[6], r[9], r[5] == 255), (i, 50, wide, i == 0), "{e}");
            // Armoury's slow, normal and fast are its own numbers, byte for byte.
            let at = |pace: u8| f32::from(lighting_report(&Frame { pace: Some(pace), ..two(e) }).unwrap()[5]);
            if let Some([fast, normal, slow]) = delays(e) {
                assert_eq!(PACES.map(at), [slow, normal, fast], "{e}");
            }
        }
        // Two colors, three where the effect has a background.
        assert_eq!(&lighting_report(&two("reactive")).unwrap()[7..19], &[&[16, 255, 255][..], &la, &lb, &[0, 0, 0]].concat()[..]);
        assert_eq!(&lighting_report(&two("rainDrop")).unwrap()[7..19], &[&[16, 255, 255][..], &la, &lb, &lc].concat()[..]);
        // Chosen colors go from the first stop to the last; one color fades to dark.
        let more = vec!["#00FF00".to_string(), "#0000FF".into(), "#FFFF00".into(), "#00FFFF".into()];
        let six = lighting_report(&Frame { more: more.clone(), ..two("wave") }).unwrap();
        assert_eq!((six[10], &six[11..15], six[31], &six[32..35]), (6, &[&[14][..], &la].concat()[..], 100, &[0, 255, 255][..]));
        assert_eq!(&lighting_report(&frame("#3080F0", 50, "wave")).unwrap()[10..23], &[&[2, 14][..], &la, &[100, 0, 0, 0, 0, 0, 0, 0]].concat()[..]);
        assert_eq!(&lighting_report(&Frame { more, ..two("quicksand") }).unwrap()[10..28], &[&la[..], &lb, &[0, 255, 0], &[0, 0, 255], &[255, 255, 0], &[0, 255, 255]].concat()[..]);
        // Rainbow is byte for byte the packet of ASUS's software, at its normal speed for this keyboard.
        let asus = lighting_report(&Frame { random: true, color2: None, ..frame("#000000", 100, "wave") }).unwrap();
        assert_eq!(&asus[..39], b"\x00\x51\x2C\x04\x00\x3E\x64\x00\x00\x02\x07\x0E\xF5\x00\xFF\x1D\x00\x06\xFF\x2B\x00\xFA\xFF\x39\x01\xFF\x00\x48\xFF\xF6\x00\x56\xFF\x78\x07\x64\xFF\x00\x0D");
        let rainbow = lighting_report(&Frame { random: true, direction: "left".into(), ..two("wave") }).unwrap();
        assert_eq!(&rainbow[7..11], &[0, 4, 2, 7]);
        assert_eq!(&lighting_report(&two("wave")).unwrap()[7..23], &[&[0, 0, 2, 2, 14][..], &la, &[100], &lb, &[0, 0, 0, 0]].concat()[..]);
        // A ready gradient travels with its own places; the width is the one chosen.
        let ready = lighting_report(&Frame { random: true, pattern: Some(4), width: Some(0), ..frame("#000000", 100, "wave") }).unwrap();
        assert_eq!((&ready[9..12], ready[15], ready[19], ready[23], &ready[24..27]), (&[0, 4, 14][..], 45, 72, 100, &[209, 254, 63][..]));
        let sand = lighting_report(&Frame { direction: "up".into(), ..two("quicksand") }).unwrap();
        assert_eq!((sand[8], &sand[10..16], &sand[25..28]), (6, &[la, lb].concat()[..], &lb[..]));
    }


    #[test]
    fn unrelated_packets_and_naks_do_not_confirm_writes() {
        let mut reply = [0; REPORT_SIZE];
        reply[..3].copy_from_slice(&VERSION);
        assert!(!reply_matches(&reply, &LIGHTING).unwrap());
        assert!(reply_matches(&reply, &VERSION).is_err());
        reply[..3].copy_from_slice(&LIGHTING);
        assert!(reply_matches(&reply, &LIGHTING).unwrap());
        reply[5] = 0xfa;
        assert!(reply_matches(&reply, &LIGHTING).is_err());
        reply[..3].copy_from_slice(&[0, 0xff, 0xaa]);
        assert!(reply_matches(&reply, &LIGHTING).is_err());
    }

    #[test]
    fn running_effect_is_read_and_unknown_values_are_not_guessed() {
        let mut reply = [0; REPORT_SIZE];
        // Reply captured from a physical 1A64 on 29 December 2026, before any write.
        reply[..14].copy_from_slice(&[0, 0x12, 0, 0, 0, 5, 0, 1, 0, 6, 7, 3, 0, 2]);
        assert!(reply_matches(&reply, &VERSION).unwrap());
        assert_eq!(reading(&reply), Some("quicksand"));
        reply[10] = 0xf1;
        assert_eq!(reading(&reply), Some("direct"));
        reply[10] = 0x5a;
        assert_eq!(reading(&reply), None);
    }

    #[test]
    fn every_key_has_its_own_led() {
        let mut ids = led_ids();
        assert_eq!((ids.len(), ids[0], ids[14], ids[28], ids[29], ids[42], ids[43], ids[57], ids[61], ids[68]), (69, 0x00, 0x70, 0x71, 0x02, 0x72, 0x03, 0x73, 0x34, 0x6a));
        // The same set, read off the Aura Creator device file column by column.
        let mut grid: Vec<u8> = [(0u8, 0x1f), (1, 0x1f), (2, 0x1f), (3, 0x0f), (4, 0x0f), (5, 0x0f), (6, 0x1f), (7, 0x0f), (8, 0x0f), (9, 0x1f), (10, 0x1f), (11, 0x1f), (12, 0x1f), (13, 0x1d), (14, 0x1f)]
            .iter().flat_map(|&(column, rows)| (0..5u8).filter(move |r| rows >> r & 1 == 1).map(move |r| column * 8 + r)).collect();
        ids.sort_unstable();
        grid.sort_unstable();
        assert_eq!(ids, grid);
    }

    /// Diagnostic: what the keyboard answers, if anything, to per-key packets. Volatile.
    #[test]
    #[ignore = "WRITES to the connected ROG Falchion Ace"]
    fn live_direct_replies() {
        let ids = connected_ids().expect("Windows PnP inventory");
        assert_eq!(ids.len(), 1);
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(std::env::var("LOCALAPPDATA").unwrap() + "/AeroHub/falchion-lighting.json").unwrap()).unwrap();
        let saved: Frame = serde_json::from_value(saved["frame"].clone()).unwrap();
        let (file, before) = verified_interface(&ids[0]).unwrap();
        println!("before {before:?}");
        let leds = led_ids();
        let listen = |ms: u64| {
            let end = Instant::now() + Duration::from_millis(ms);
            let mut n = 0;
            loop {
                let mut reply = [0; REPORT_SIZE];
                if transfer(&file, &mut reply, false, end).is_err() {
                    break;
                }
                n += 1;
                if n <= 6 {
                    println!("  reply {:02x?}", &reply[..12]);
                }
            }
            println!("  {n} replies in {ms} ms");
        };
        hid::flush(&file).unwrap();
        for (i, chunk) in leds.chunks(15).enumerate() {
            let mut request = [0; REPORT_SIZE];
            (request[1], request[2], request[3]) = (0xc0, 0x81, chunk.len() as u8);
            for (j, id) in chunk.iter().enumerate() {
                request[5 + 4 * j..9 + 4 * j].copy_from_slice(&[*id, 0, 60, 90]);
            }
            let sent = Instant::now();
            let r = transfer(&file, &mut request, true, Instant::now() + TIMEOUT);
            println!("packet {i}: write {r:?} in {:?}", sent.elapsed());
            listen(if i == 0 { 200 } else { 40 });
        }
        let mut request = [0; REPORT_SIZE];
        request[..3].copy_from_slice(&VERSION);
        println!("version after: {:02x?}", exchange(&file, request).map(|r| r[..14].to_vec()));
        drop(file);
        println!("given back: {:?}", apply(&ids[0], &saved));
    }

    /// Volatile writes only: two seconds of a dim sweep painted key by key, then the saved lighting again.
    #[test]
    #[ignore = "WRITES to the connected ROG Falchion Ace"]
    fn live_direct_frames() {
        let ids = connected_ids().expect("Windows PnP inventory");
        assert_eq!(ids.len(), 1, "Connect exactly one Falchion Ace");
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(std::env::var("LOCALAPPDATA").unwrap() + "/AeroHub/falchion-lighting.json").unwrap()).unwrap();
        let saved: Frame = serde_json::from_value(saved["frame"].clone()).unwrap();
        println!("before: {:?}", probe(&ids[0]));
        let leds = led_ids();
        let (start, mut worst, mut total) = (Instant::now(), Duration::ZERO, Duration::ZERO);
        let mut outcome = Ok(());
        for n in 0..60u32 {
            let frame: Vec<[u8; 4]> = leds.iter().map(|&id| {
                let wave = (f32::from(id / 8) / 15. - n as f32 / 30.).rem_euclid(1.);
                let v = (40. + 90. * (1. - (wave * 2. - 1.).abs())) as u8;
                [id, 0, v, v]
            }).collect();
            let sent = Instant::now();
            outcome = direct(&ids[0], &frame);
            if outcome.is_err() {
                break;
            }
            worst = worst.max(sent.elapsed());
            total += sent.elapsed();
            std::thread::sleep((Duration::from_millis(33) * (n + 1)).saturating_sub(start.elapsed()));
        }
        println!("frames: {outcome:?}, 60 in {:?}, mean {:?}, worst {:?}", start.elapsed(), total / 60, worst);
        println!("while painting: {:?}", probe(&ids[0]));
        end_direct();
        println!("given back: {:?} -> {:?}", saved.effect, apply(&ids[0], &saved));
    }

    /// Every effect, width and ready gradient as Armoury Crate sends them, then the lighting Aero saved for the profile in use
    /// goes back. Volatile commands only: nothing is stored in the keyboard.
    #[test]
    #[ignore = "WRITES to the connected ROG Falchion Ace"]
    fn live_write_and_read_back() {
        let ids = connected_ids().expect("Windows PnP inventory");
        assert_eq!(ids.len(), 1, "Connect exactly one Falchion Ace");
        let file = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("AeroHub/falchion-lighting.json");
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        println!("before: {:?}, profile {:?}", probe(&ids[0]), profile());
        let mine = profile().and_then(|p| serde_json::from_value::<Frame>(saved["profiles"][p.to_string()].clone()).ok());
        let back = mine.unwrap_or_else(|| serde_json::from_value(saved["frame"].clone()).unwrap());
        let mut all: Vec<Frame> = EFFECTS.iter().map(|e| Frame { random: *e == "wave", ..frame("#A879FF", 60, e) }).collect();
        all.extend((0..3).map(|w| Frame { random: true, width: Some(w), ..frame("#A879FF", 60, "wave") }));
        all.extend((1..8).map(|p| Frame { random: true, pattern: Some(p), ..frame("#A879FF", 60, "wave") }));
        let read: Vec<_> = all.iter().map(|f| {
            let r = apply(&ids[0], f);
            std::thread::sleep(Duration::from_millis(250));
            (f.effect.clone(), r)
        }).collect();
        println!("back to {}: {:?}", back.effect, apply(&ids[0], &back));
        for (e, r) in read {
            println!("{e} {r:?}");
            assert_eq!(r.map(|r| r.map(String::from)), Ok(Some(e)));
        }
    }

    /// Gives back what the keyboard itself holds for the profile in use, dropping every volatile lighting.
    #[test]
    #[ignore = "WRITES to the connected ROG Falchion Ace"]
    fn live_reload_profile() {
        let id = connected_ids().unwrap().remove(0);
        println!("{:?} {:?}", probe(&id), profile());
        let p = profile().unwrap();
        println!("{:?} {:?} {:?}", set_profile(&id, p), probe(&id), profile());
    }

    /// The nine directions of ASUS's rainbow, then the lighting saved on this PC goes back.
    /// Volatile commands only: nothing is stored in the keyboard.
    #[test]
    #[ignore = "WRITES to the connected ROG Falchion Ace"]
    fn live_rainbow_in_every_direction_then_the_saved_choice() {
        let ids = connected_ids().expect("Windows PnP inventory");
        assert_eq!(ids.len(), 1, "Connect exactly one Falchion Ace");
        let file = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("AeroHub/falchion-lighting.json");
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert!(saved["instance"] == ids[0].as_str() && saved["provider"] == "hid");
        let saved: Frame = serde_json::from_value(saved["frame"].clone()).unwrap();
        let read: Vec<_> = crate::keyboard::DIRECTIONS.iter().map(|d| {
            let r = apply(&ids[0], &Frame { random: true, direction: (*d).into(), ..frame("#A879FF", 60, "wave") });
            std::thread::sleep(Duration::from_millis(700));
            (*d, r)
        }).collect();
        let back = apply(&ids[0], &saved);
        println!("{read:?}\nback to {}: {back:?}", saved.effect);
        assert!(read.iter().all(|(_, r)| *r == Ok(Some("wave"))));
        assert_eq!(back, Ok(EFFECTS.iter().find(|e| **e == saved.effect).copied()));
    }

    /// Read-only queries: 12 00 (version, effect, profile) and 12 12 (factory layout).
    #[test]
    #[ignore = "requires a connected ROG Falchion Ace"]
    fn live_dump_read_only_replies() {
        for id in connected_ids().expect("Windows PnP inventory") {
            for query in [[0, 0x12, 0x00], [0, 0x12, 0x12]] {
                let mut request = [0; REPORT_SIZE];
                request[..3].copy_from_slice(&query);
                let reply = open_vendor(&id).and_then(|file| exchange(&file, request));
                assert!(reply.is_ok(), "{query:02x?}: {reply:?}");
                println!("{query:02x?} -> {:02x?}", reply.map(|r| r[..24].to_vec()));
            }
        }
    }

    #[test]
    #[ignore = "requires a connected ROG Falchion Ace"]
    fn live_version_query() {
        let ids = connected_ids().expect("Windows PnP inventory");
        assert!(!ids.is_empty(), "No Falchion Ace present");
        for id in ids {
            let effect = probe(&id).expect("vendor controller version query");
            println!("running effect: {effect:?}");
        }
    }
}
