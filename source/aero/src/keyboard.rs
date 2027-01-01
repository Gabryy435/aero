use crate::{
    aura::AuraLighting,
    aura_host::AuraHost,
    aura_protocol::AuraDevice,
    falchion::{self, Reading},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering::SeqCst},
    },
    time::Duration,
};

/// Direct path to the keyboard. Tests replace it with a scripted device.
pub trait Usb {
    fn connected(&self) -> Result<Vec<String>, String>;
    fn probe(&self, id: &str) -> Result<Reading, String>;
    fn apply(&self, id: &str, frame: &Frame) -> Result<Reading, String>;
    /// Stores the running lighting in the keyboard itself.
    fn save(&self, _id: &str) -> Result<(), String> {
        Err("invalidValues".into())
    }
    /// Paints the keys one by one, a color each. Volatile, and only while Aero keeps sending.
    fn direct(&self, _id: &str, _leds: &[[u8; 4]]) -> Result<(), String> {
        Err("unsupported".into())
    }
    fn end_direct(&self) {}
    /// The onboard profile in use, 1 to 6, when the keyboard said it.
    fn active(&self) -> Option<u8> {
        None
    }
    fn profile(&self, _id: &str, _profile: u8) -> Result<Reading, String> {
        Err("invalidValues".into())
    }
    /// The jobs of the touch bar in the profile in use. Volatile.
    fn touch_bar(&self, _id: &str, _jobs: falchion::Bar) -> Result<(), String> {
        Err("unsupported".into())
    }
}

/// System-wide path through the ASUS SDK.
pub trait Aura {
    fn installed(&self) -> bool;
    fn has_control(&self) -> bool;
    fn apply(&mut self, frame: &Frame, wanted: &mut dyn FnMut() -> bool) -> Result<usize, String>;
    fn release(&mut self) -> Result<(), String>;
    /// Whether the next takeover looks for every Aura device or only for keyboards.
    fn reach(&mut self, _all: bool) {}
    fn devices(&self) -> Vec<AuraDevice> {
        Vec::new()
    }
    /// One frame of an effect, a string of hex colors per device.
    fn paint(&mut self, _frame: Vec<String>) -> Result<(), String> {
        Err("unsupported".into())
    }
}

pub struct FalchionUsb;

impl Usb for FalchionUsb {
    fn connected(&self) -> Result<Vec<String>, String> {
        falchion::connected_ids()
    }
    fn probe(&self, id: &str) -> Result<Reading, String> {
        falchion::probe(id)
    }
    fn apply(&self, id: &str, frame: &Frame) -> Result<Reading, String> {
        falchion::apply(id, frame)
    }
    fn save(&self, id: &str) -> Result<(), String> {
        falchion::save(id)
    }
    fn direct(&self, id: &str, leds: &[[u8; 4]]) -> Result<(), String> {
        falchion::direct(id, leds)
    }
    fn end_direct(&self) {
        falchion::end_direct();
    }
    fn active(&self) -> Option<u8> {
        falchion::profile()
    }
    fn profile(&self, id: &str, profile: u8) -> Result<Reading, String> {
        falchion::set_profile(id, profile)
    }
    fn touch_bar(&self, id: &str, jobs: falchion::Bar) -> Result<(), String> {
        falchion::assign_touch_bar(id, jobs)
    }
}

impl Aura for AuraHost {
    fn installed(&self) -> bool {
        AuraLighting::is_installed()
    }
    fn has_control(&self) -> bool {
        AuraHost::has_control(self)
    }
    fn apply(&mut self, frame: &Frame, wanted: &mut dyn FnMut() -> bool) -> Result<usize, String> {
        AuraHost::apply(self, &frame.color, frame.brightness, wanted)
    }
    fn release(&mut self) -> Result<(), String> {
        AuraHost::release(self, Duration::from_secs(5))
    }
    fn reach(&mut self, all: bool) {
        AuraHost::reach(self, all);
    }
    fn devices(&self) -> Vec<AuraDevice> {
        AuraHost::devices(self).to_vec()
    }
    fn paint(&mut self, frame: Vec<String>) -> Result<(), String> {
        AuraHost::paint(self, frame)
    }
}

/// Raised from other threads, ahead of the command queue. Taking control of Aura can
/// last minutes, so sleep, exit and the user's own Cancel cannot wait their turn.
#[derive(Default)]
pub struct Interrupt(AtomicU8);

impl Interrupt {
    const ARMED: u8 = 1;
    const CANCEL: u8 = 2;
    const STOP: u8 = 4;

    /// Called synchronously before the UI exposes Cancel. Arming twice must
    /// preserve a cancellation that arrived while the request was queued.
    pub fn arm(&self) {
        let _ = self.0.compare_exchange(0, Self::ARMED, SeqCst, SeqCst);
    }
    pub fn cancel(&self) {
        let _ = self
            .0
            .compare_exchange(Self::ARMED, Self::CANCEL, SeqCst, SeqCst);
    }
    pub fn stop(&self) {
        self.0.store(Self::STOP, SeqCst);
    }
    fn stopped(&self) -> bool {
        self.0.load(SeqCst) == Self::STOP
    }
    fn raised(&self) -> bool {
        matches!(self.0.load(SeqCst), Self::CANCEL | Self::STOP)
    }
    /// Atomically close the cancellation window and decide whether an SDK
    /// acknowledgement can be committed. A stop survives until suspend.
    fn finish(&self) -> Result<(), String> {
        match self.0.fetch_and(Self::STOP, SeqCst) {
            Self::CANCEL => Err("canceled".into()),
            Self::STOP => Err("disconnected".into()),
            _ => Ok(()),
        }
    }
    fn resume(&self) {
        self.0.store(0, SeqCst);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub command: String,
    #[serde(default)]
    payload: Value,
    data_directory: PathBuf,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Frame {
    pub color: String,
    pub brightness: u8,
    pub effect: String,
    /// Secondo e terzo colore, per gli effetti che li usano.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color3: Option<String>,
    /// Dal terzo colore in poi, per gli effetti che ne mettono in fila di più.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<String>,
    /// La tastiera sceglie i colori da sola.
    #[serde(default)]
    pub random: bool,
    /// Da 0, lenta, a 4, velocissima.
    #[serde(default = "normal_speed")]
    pub speed: u8,
    /// The exact pace, 0 to 100, when Aero lights the keys; `speed` is its nearest step in the keyboard's own scale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<u8>,
    #[serde(default = "default_direction")]
    pub direction: String,
    /// How wide the bands of wave and ripple are, 0 to 2. Wide when it is not said, as in Armoury Crate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u8>,
    /// Which of Armoury Crate's ready gradients a wave with automatic colors uses, 1 to 7; the full rainbow when it is not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<u8>,
}

fn normal_speed() -> u8 {
    2
}
fn default_direction() -> String {
    "right".into()
}
/// The first four are also the ones stored by earlier versions. "both" runs from the middle outwards.
pub const DIRECTIONS: [&str; 9] = ["left", "right", "up", "down", "upLeft", "upRight", "downLeft", "downRight", "both"];

fn is_color(c: &str) -> bool {
    c.strip_prefix('#').is_some_and(|s| s.len() == 6 && s.bytes().all(|v| v.is_ascii_hexdigit()))
}

impl Frame {
    fn validate(&self, provider: &str) -> Result<(), String> {
        let others = [&self.color2, &self.color3];
        if !is_color(&self.color)
            || others.iter().any(|c| c.as_deref().is_some_and(|c| !is_color(c)))
            || self.more.len() > 4
            || self.more.iter().any(|c| !is_color(c))
            || (self.color2.is_none() && !self.more.is_empty())
            || self.speed > 4
            || self.pace.is_some_and(|p| p > 100)
            || self.width.is_some_and(|w| w > 2)
            || self.pattern.is_some_and(|p| !(1..=7).contains(&p))
            || !DIRECTIONS.contains(&self.direction.as_str())
            || !effects(provider).contains(&self.effect.as_str())
            || self.brightness > 100
        {
            return Err("invalidValues".into());
        }
        Ok(())
    }

    /// The keyboard runs its own effects, exactly as with Armoury Crate. Only what it cannot do alone is lit by Aero, key by
    /// key: more than two colors in the effects where it holds two.
    pub fn needs_help(&self) -> bool {
        self.brightness > 0 && !self.random && !self.more.is_empty() && matches!(self.effect.as_str(), "breathing" | "reactive" | "starryNight" | "current" | "rainDrop")
    }

    /// Effects that answer to the keys. Aero lights them too: only then do the keyboard and the preview share one
    /// clock and one list of keys. The keyboard's own versions keep their own pace, and reactive holds two colors.
    pub fn wants_touches(&self) -> bool {
        matches!(self.effect.as_str(), "reactive" | "ripple") && self.brightness > 0
    }

    /// The same lighting where only Aura paints: effects that answer to the keys do not exist there, the color stays.
    fn for_aura(&self) -> Frame {
        let mut f = self.clone();
        if !effects("aura").contains(&f.effect.as_str()) {
            f.effect = "static".into();
        }
        f
    }

    /// What the controller runs for this frame. "Off" is sent as black, static.
    fn running_effect(&self) -> &str {
        if self.brightness == 0 {
            "static"
        } else {
            &self.effect
        }
    }
}

fn effects(provider: &str) -> &'static [&'static str] {
    match provider {
        "hid" => &falchion::EFFECTS,
        // Aero computes these itself. The two that answer to key presses exist only in the keyboard.
        "aura" => &["static", "breathing", "cycle", "wave", "starryNight", "quicksand", "current", "rainDrop"],
        _ => &[],
    }
}

fn usb_provider() -> String {
    "hid".into()
}

/// A frame together with the path that accepted it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Choice {
    #[serde(default = "usb_provider")]
    provider: String,
    #[serde(flatten)]
    frame: Frame,
}

#[derive(Serialize, Deserialize)]
struct Preference {
    instance: String,
    // Absent in files written before 29 December 2026, when only the frame was stored.
    #[serde(default = "usb_provider")]
    provider: String,
    frame: Frame,
    /// The lighting chosen for each onboard profile. The keyboard cannot tell what a profile looks like,
    /// so Aero remembers it and puts it back when that profile returns.
    #[serde(default)]
    profiles: Profiles,
}
type Profiles = std::collections::BTreeMap<u8, Frame>;

const PREFERENCE: &str = "falchion-lighting.json";
/// Exists only while Aero paints the keys, and names the keyboard. Found at the next start, it
/// means Aero was killed halfway: the plain color the keyboard reports is Aero's own.
const PAINTING: &str = "falchion-painting";

fn load(directory: &Path, instance: &str) -> (Option<Choice>, Profiles) {
    let read = || {
        let file = directory.join(PREFERENCE);
        if fs::metadata(&file).ok()?.len() > 16384 {
            return None;
        }
        let mut pref: Preference = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
        pref.frame.validate(&pref.provider).ok()?;
        pref.profiles.retain(|p, f| (1..=6).contains(p) && f.validate("hid").is_ok());
        (pref.instance == instance).then_some((Some(Choice { provider: pref.provider, frame: pref.frame }), pref.profiles))
    };
    read().unwrap_or_default()
}

fn save(directory: &Path, instance: &str, choice: &Choice, profiles: &Profiles) -> std::io::Result<()> {
    fs::create_dir_all(directory)?;
    let pref = Preference {
        instance: instance.to_owned(),
        provider: choice.provider.clone(),
        frame: choice.frame.clone(),
        profiles: profiles.clone(),
    };
    let temp = directory.join(format!("{PREFERENCE}.tmp"));
    fs::write(&temp, serde_json::to_vec_pretty(&pref)?)?;
    fs::rename(temp, directory.join(PREFERENCE))
}

struct Connected {
    // Keep the Windows instance path on the native side. Every new connection
    // receives a fresh token so an old slider event cannot target its replacement.
    instance: String,
    token: String,
    hid_available: bool,
    usb_error: Option<String>,
    sdk_installed: bool,
    status: String,
    provider: &'static str,
    // Three different facts, never merged: the last command a path accepted, the
    // choice stored on this PC, and what the keyboard reported when last asked.
    accepted: Option<Choice>,
    saved: Option<Choice>,
    profiles: Profiles,
    /// The profile `saved` belongs to.
    seen: Option<u8>,
    reported: Reading,
    leds: Option<usize>,
    aura_stopped: bool,
    /// The accepted lighting was also written into the keyboard.
    stored: bool,
    /// Aero is painting the keys itself, so the keyboard reports "direct" on purpose.
    following: bool,
}

impl Connected {
    /// The SDK worker may die while idle, between two user edits. Reap its
    /// handle even if the exit code cannot confirm release. Never reacquire.
    fn detect_lost_control(&mut self, usb: &dyn Usb, aura: &mut dyn Aura) -> bool {
        if self.leds.is_none() || aura.has_control() {
            return false;
        }
        let _ = aura.release();
        self.leds = None;
        self.accepted = None;
        self.aura_stopped = true;
        self.inspect(usb, aura);
        true
    }

    /// Another profile, chosen here or with Fn and a letter, brings its own lighting: what was
    /// accepted before no longer describes the keys.
    fn follow_profile(&mut self, active: Option<u8>) {
        let Some(p) = active.filter(|p| self.seen != Some(*p)) else { return };
        let first = self.seen.replace(p).is_none();
        if first && self.profiles.is_empty() {
            // Files written before profiles were remembered hold one choice: it belongs to this one.
            if let Some(c) = self.saved.as_ref().filter(|c| c.provider == "hid") {
                self.profiles.insert(p, c.frame.clone());
            }
            return;
        }
        if !first && self.accepted.as_ref().is_some_and(|a| a.provider == "hid") {
            self.accepted = None;
        }
        self.saved = self.profiles.get(&p).map(|f| Choice { provider: "hid".into(), frame: f.clone() });
    }

    fn inspect(&mut self, usb: &dyn Usb, aura: &dyn Aura) {
        self.sdk_installed = aura.installed();
        if aura.has_control() {
            return;
        }
        let result = usb.probe(&self.instance).map_err(normalize_error);
        self.hid_available = result.is_ok();
        self.reported = result.as_ref().ok().copied().flatten();
        if self.hid_available {
            self.follow_profile(usb.active());
        }
        self.provider = if self.hid_available || !self.sdk_installed {
            "hid"
        } else {
            "aura"
        };
        if !self.hid_available || self.accepted.as_ref().is_some_and(|a| a.provider != "hid") {
            self.accepted = None;
        }
        self.usb_error = result.err();
        self.status = match &self.usb_error {
            None if self.accepted.is_some() => "controlled".into(),
            Some(code) if !self.sdk_installed => code.clone(),
            _ => "ready".into(),
        };
    }

    /// Puts back the lighting remembered for the profile in use, if there is one.
    fn restore(&mut self, usb: &dyn Usb) -> Result<(), String> {
        let Some(choice) = self.saved.clone().filter(|c| c.provider == "hid") else { return Ok(()) };
        self.reported = usb.apply(&self.instance, &choice.frame).map_err(normalize_error)?;
        self.accepted = Some(choice);
        self.stored = false;
        self.status = "controlled".into();
        Ok(())
    }

    /// The lighting of the profile just chosen. While Aero paints, and for an effect it paints itself, nothing is written: what
    /// comes back is what is owed to the keyboard if the painting does not go on.
    fn bring_back(&mut self, usb: &dyn Usb, painting: bool) -> Result<Option<(String, Frame)>, String> {
        match self.saved.clone().filter(|c| painting && c.provider == "hid" && c.frame.running_effect() != "static") {
            Some(choice) => {
                let owed = (self.instance.clone(), choice.frame.clone());
                self.accepted = Some(choice);
                self.stored = false;
                self.following = true;
                self.status = "controlled".into();
                Ok(Some(owed))
            }
            None => self.restore(usb).map(|()| None),
        }
    }

    /// The keyboard runs a different effect than the one it last accepted from Aero:
    /// Armoury Crate, another program or a key combination changed it afterwards.
    fn overridden(&self) -> bool {
        match (&self.accepted, self.reported) {
            (Some(choice), Some(effect)) => {
                // While Aero paints the keys the keyboard's own effect is parked on purpose.
                choice.provider == "hid" && choice.frame.running_effect() != effect && !self.following
            }
            _ => false,
        }
    }

    fn snapshot(&self, controlling: bool, others: Vec<Value>) -> Value {
        // The worker can exit even between execute() and this snapshot.
        let lost = self.leds.is_some() && !controlling;
        json!({
            "id":self.token, "name":"ROG FALCHION ACE",
            "lighting":{
                "provider":self.provider,
                "status":if lost { "auraStopped" } else { &self.status },
                "auraStopped":self.aura_stopped || lost,
                "hidAvailable":self.hid_available, "usbError":self.usb_error,
                "sdkInstalled":self.sdk_installed, "canRelease":controlling,
                "effects":effects(self.provider), "ledCount":self.leds.filter(|_| controlling),
                "auraDevices":others,
                "accepted":self.accepted.as_ref().filter(|_| !lost), "saved":self.saved, "profiles":self.profiles,
                "reportedEffect":self.reported, "profile":self.seen, "stored":self.stored, "overridden":self.overridden(), "painting":self.following
            }
        })
    }
}

fn normalize_error(code: String) -> String {
    match code.as_str() {
        "busy" => "usbBusy".into(),
        "rejected" => "applyFailed".into(),
        _ => code,
    }
}

pub struct Controller {
    usb: Box<dyn Usb>,
    aura: Box<dyn Aura>,
    device: Option<Connected>,
    generation: u64,
    /// The connection whose effect was sent again.
    renewed: u64,
    read_only: bool,
    interrupt: Arc<Interrupt>,
    /// The keyboard and lighting Aero is animating key by key right now.
    streaming: Option<(String, Frame)>,
    /// The lighting of a profile just chosen while Aero was painting: the next painted frame shows it, and only if none comes
    /// it is written to the keyboard. Writing it anyway would make the keys flash twice at every change.
    owed: Option<(String, Frame)>,
    /// What the touch bar was last told: connection, profile, jobs, and how many times it did not answer. Each profile has its
    /// own, and the keyboard forgets when it is unplugged.
    bar: Option<(u64, u8, falchion::Bar, u8)>,
    /// The colors the keys already show, and when all of them were last sent: only what changed travels.
    shown: (Vec<[u8; 4]>, std::time::Instant),
    /// Where the note about painting lives, known from the first scan.
    note: Option<PathBuf>,
    /// Aura devices the user switched off, by position in the listing, and the last frame sent.
    dark: Vec<usize>,
    last_frame: Vec<String>,
}

impl Controller {
    pub fn new(
        usb: Box<dyn Usb>,
        aura: Box<dyn Aura>,
        read_only: bool,
        interrupt: Arc<Interrupt>,
    ) -> Self {
        Self {
            usb,
            aura,
            device: None,
            generation: 0,
            renewed: 0,
            read_only,
            interrupt,
            streaming: None,
            owed: None,
            bar: None,
            note: None,
            shown: (vec![], std::time::Instant::now()),
            dark: Vec::new(),
            last_frame: Vec::new(),
        }
    }

    /// There is one keyboard, and it can be asked about itself.
    pub fn present(&self) -> bool {
        self.device.as_ref().is_some_and(|k| k.hid_available && k.status != "ambiguous")
    }

    /// Aura is under Aero's control: the effect has to be painted, window open or not.
    pub fn aura_in_control(&self) -> bool {
        self.aura.has_control()
    }

    /// One frame for all the Aura devices together. Only what changed travels.
    /// Returns whether Aura is still under control.
    pub fn stream_aura(&mut self, paint: &mut dyn FnMut(&Frame, &[AuraDevice]) -> Vec<String>) -> bool {
        let Some(frame) = self.device.as_ref().and_then(|d| d.accepted.as_ref()).filter(|c| c.provider == "aura").map(|c| c.frame.clone()) else {
            return false;
        };
        let devices = self.aura.devices();
        let mut colors = paint(&frame, &devices);
        for (i, c) in colors.iter_mut().enumerate() {
            if self.dark.contains(&i) {
                *c = "0".repeat(c.len());
            }
        }
        let news: Vec<String> = colors.iter().enumerate().map(|(i, c)| if self.last_frame.get(i) == Some(c) { String::new() } else { c.clone() }).collect();
        if news.iter().all(String::is_empty) {
            return true;
        }
        if self.aura.paint(news).is_err() {
            // The host already let go of Aura. Taking it again is the user's decision.
            self.last_frame.clear();
            if let Some(k) = &mut self.device {
                k.detect_lost_control(&*self.usb, &mut *self.aura);
            }
            return false;
        }
        self.last_frame = colors;
        true
    }

    /// The lighting Aero may animate itself: what this keyboard last accepted over USB or,
    /// before any command, the choice stored on this PC, as long as the keyboard still runs
    /// that very effect. Anything another program set is left alone.
    fn followed(&self) -> Option<(String, Frame)> {
        let device = self.device.as_ref()?;
        if self.read_only || device.leds.is_some() || !device.hid_available || device.provider != "hid" {
            return None;
        }
        let still_ours = |saved: &&Choice| device.reported.is_some_and(|r| r == saved.frame.running_effect() || r == "direct");
        let choice = device.accepted.as_ref().or_else(|| device.saved.as_ref().filter(still_ours))?;
        (choice.provider == "hid").then(|| (device.instance.clone(), choice.frame.clone()))
    }

    /// Whether the effect in use needs to know which keys are being pressed.
    pub fn wants_touches(&self) -> bool {
        self.followed().is_some_and(|(_, f)| f.wants_touches() && f.needs_help())
    }

    /// The keyboard may still be running an effect sent by an earlier Aero, in an older way: once per connection, before any
    /// other command, it gets the same choice again. Nothing is sent when another program took over.
    pub fn renew(&mut self) {
        if self.renewed == self.generation || self.device.is_none() {
            return;
        }
        self.renewed = self.generation;
        if self.device.as_ref().is_some_and(|d| d.accepted.is_some()) {
            return;
        }
        if let Some((id, f)) = self.followed().filter(|(_, f)| f.running_effect() != "static" && !f.needs_help()) {
            let _ = self.usb.apply(&id, &f);
        }
    }

    /// One frame of Aero's own animation, so the keys show exactly what the previews show.
    /// `paint` gives a color per LED, or nothing when the keyboard's own effect needs no help.
    /// Returns whether Aero is painting.
    pub fn stream(&mut self, paint: &mut dyn FnMut(&Frame) -> Vec<[u8; 4]>) -> bool {
        let Some((instance, frame)) = self.followed() else {
            self.stop_stream();
            return false;
        };
        let leds = paint(&frame);
        if leds.is_empty() {
            self.stop_stream();
            return false;
        }
        // Park the keyboard's own effect on a plain color first, so nothing animates underneath
        // and fights the frames. One command, only when painting starts.
        if self.streaming.as_ref().is_none_or(|(i, f)| *i != instance || *f != frame) {
            self.streaming = None;
            self.shown.0.clear();
            // Parked on the average of the frame that follows: dark effects stay dark and bright ones stay bright, so the change
            // does not flash.
            let mean = |c: usize| (leds.iter().map(|l| u32::from(l[c])).sum::<u32>() / leds.len() as u32) as u8;
            let color = if frame.wants_touches() { "#000000".into() } else { format!("#{:02X}{:02X}{:02X}", mean(1), mean(2), mean(3)) };
            let parked = Frame { color, effect: "static".into(), random: false, ..frame.clone() };
            // Written before touching the keyboard, so there is no moment without it.
            if let Some(note) = &self.note {
                let _ = note.parent().map(fs::create_dir_all);
                let _ = fs::write(note, &instance);
            }
            if self.usb.apply(&instance, &parked).is_err() {
                return false;
            }
        }
        // A lost report would leave a key wrong for good: once a second they all go out again.
        let all = self.shown.0.len() != leds.len() || self.shown.1.elapsed() > Duration::from_secs(1);
        let changed: Vec<[u8; 4]> = if all { leds.clone() } else { leds.iter().zip(&self.shown.0).filter(|(a, b)| a != b).map(|(a, _)| *a).collect() };
        let sent = changed.is_empty() || self.usb.direct(&instance, &changed).is_ok();
        if all && sent {
            self.shown.1 = std::time::Instant::now();
        }
        self.shown.0 = if sent { leds } else { vec![] };
        if sent {
            self.owed = None;
            self.streaming = Some((instance, frame));
        } else {
            // Unplugged or busy: let go without writing anything else.
            self.streaming = None;
            self.usb.end_direct();
        }
        if let Some(device) = &mut self.device {
            device.following = sent;
        }
        sent
    }

    /// Keeps the touch bar doing what was chosen, `jobs` by profile. Called now and then: it speaks to the keyboard only when the
    /// connection, the profile or the choice changed.
    pub fn keep_touch_bar(&mut self, jobs: &[falchion::Bar; 6]) {
        if self.read_only || !self.present() {
            return;
        }
        let Some((k, p)) = self.device.as_ref().and_then(|k| Some((k, k.seen?))) else { return };
        let wanted = jobs[usize::from(p.clamp(1, 6)) - 1];
        let now = (self.generation, p, wanted);
        let failed = match self.bar {
            Some((g, q, j, failed)) if (g, q, j) == now => failed,
            _ => 255,
        };
        // Done, or tried three times in vain: another keyboard of this family may not have the bar.
        if failed == 0 || failed == 3 || wanted == [0; 5] {
            return;
        }
        let failures = match self.usb.touch_bar(&k.instance, wanted) {
            Ok(()) => 0,
            Err(_) => failed.wrapping_add(1).max(1),
        };
        self.bar = Some((now.0, now.1, now.2, failures));
    }

    /// Fn and a letter on the keyboard change its profile, and it does not tell anyone: Aero asks now and then. The lighting
    /// remembered for the new one comes back by itself, painted by Aero or by Aura, window open or not.
    /// Returns whether something changed.
    pub fn follow_keyboard(&mut self) -> bool {
        let Some(k) = self.device.as_mut().filter(|k| k.hid_available && k.status != "ambiguous") else { return false };
        let Ok(reading) = self.usb.probe(&k.instance) else { return false };
        let Some(now) = self.usb.active().filter(|p| k.seen.is_some_and(|s| s != *p)) else {
            k.seen = k.seen.or(self.usb.active());
            return false;
        };
        if self.aura.has_control() {
            // The frame Aura paints is this one: changing it is enough, nothing is asked of the ASUS side.
            k.seen = Some(now);
            if let Some(f) = k.profiles.get(&now) {
                k.accepted = Some(Choice { provider: "aura".into(), frame: f.for_aura() });
                k.saved = k.accepted.clone();
                self.last_frame.clear();
            }
            return true;
        }
        // What was being painted belongs to the profile just left: let go without writing it back.
        let painting = self.streaming.take().is_some() || self.owed.take().is_some();
        if painting {
            self.usb.end_direct();
        }
        self.shown.0.clear();
        k.following = false;
        k.reported = reading;
        k.accepted = None;
        k.stored = false;
        k.status = "ready".into();
        k.follow_profile(Some(now));
        if self.read_only {
            return true;
        }
        if let Ok(owed) = k.bring_back(&*self.usb, painting) {
            self.owed = owed;
            if self.owed.is_none() {
                self.forget_painting();
            }
        }
        true
    }

    /// Hands the animation back to the keyboard's own effect.
    pub fn stop_stream(&mut self) {
        if let Some((instance, frame)) = self.streaming.take().or(self.owed.take()) {
            self.usb.end_direct();
            if self.usb.apply(&instance, &frame).is_ok() {
                self.forget_painting();
            }
        }
        if let Some(device) = &mut self.device {
            device.following = false;
        }
    }

    fn forget_painting(&self) {
        if let Some(note) = &self.note {
            let _ = fs::remove_file(note);
        }
    }

    pub fn snapshot(&self) -> Value {
        self.device
            .as_ref()
            .map_or(Value::Null, |k| {
                let on = |i| !self.dark.contains(&i);
                let others = self.aura.devices().iter().enumerate().map(|(i, d)| json!({"name": d.name, "kind": d.kind, "lights": if d.keys.is_empty() { d.lights } else { d.keys.len() }, "on": on(i)})).collect();
                k.snapshot(self.aura.has_control(), others)
            })
    }

    fn scan(&mut self, directory: &Path) -> Result<(), String> {
        let ids = self.usb.connected()?;
        let Some(instance) = ids.first().cloned() else {
            self.device = None;
            return self.aura.release();
        };
        let ambiguous = ids.len() != 1;
        if let Some(k) = &mut self.device
            && k.instance == instance
            && (k.status == "ambiguous") == ambiguous
        {
            if k.detect_lost_control(&*self.usb, &mut *self.aura) {
                return Ok(());
            }
            if !ambiguous
                && !self.aura.has_control()
                && (!k.hid_available || k.sdk_installed != self.aura.installed())
            {
                k.inspect(&*self.usb, &*self.aura);
            }
            return Ok(());
        }
        self.device = None;
        // A failed release is reported, but must not hide a connected keyboard.
        let released = self.aura.release();
        self.generation += 1;
        let (saved, profiles) = load(directory, &instance);
        let mut device = Connected {
            saved,
            profiles,
            seen: None,
            instance,
            token: format!("falchion-{}", self.generation),
            hid_available: false,
            usb_error: None,
            sdk_installed: false,
            status: "ambiguous".into(),
            provider: "hid",
            accepted: None,
            reported: None,
            leds: None,
            aura_stopped: false,
            stored: false,
            following: false,
        };
        if !ambiguous {
            device.inspect(&*self.usb, &*self.aura);
        }
        self.note = (!self.read_only).then(|| directory.join(PAINTING));
        if device.hid_available
            && self.note.as_ref().and_then(|n| fs::read_to_string(n).ok()).is_some_and(|i| i == device.instance)
        {
            // Killed while painting: the keys are frozen on the last frame. Any other effect was
            // chosen by someone else in the meantime, and stays.
            if !matches!(device.reported, Some("static" | "direct")) || device.restore(&*self.usb).is_ok() {
                self.forget_painting();
            }
        }
        self.device = Some(device);
        released
    }

    pub fn execute(&mut self, request: Request) -> Result<(), String> {
        let takeover =
            request.command == "setKeyboardLighting" && request.payload["takeover"] == true;
        if takeover {
            self.interrupt.arm();
        }
        let mut painting = false;
        match request.command.as_str() {
            "scan" | "getKeyboardLighting" => {}
            // The new lighting replaces whatever was being painted: no need to restore the old one first.
            "setKeyboardLighting" => {
                self.owed = None;
                if self.streaming.take().is_some() {
                    self.usb.end_direct();
                }
            }
            // The lighting of the profile being left is not written back: it would show for a moment on the new one.
            "setKeyboardProfile" => {
                painting = self.streaming.take().is_some() || self.owed.take().is_some();
                if painting {
                    self.usb.end_direct();
                }
            }
            // Saving, switching profile, releasing and sleeping all need the keyboard's own effect running.
            _ => self.stop_stream(),
        }
        let lights = request.command == "setKeyboardLighting";
        let result = self.execute_inner(request, painting);
        if lights && result.is_ok() {
            self.forget_painting();
        }
        if takeover {
            // Also disarm after an early validation or connection failure.
            let _ = self.interrupt.finish();
        }
        result
    }

    fn execute_inner(&mut self, request: Request, painting: bool) -> Result<(), String> {
        let command = request.command.as_str();
        if command == "suspend" {
            self.device = None;
            let released = self.aura.release();
            self.interrupt.resume();
            return released;
        }
        // Sleep or exit has priority over whatever was still queued.
        if self.interrupt.stopped() {
            return Err("disconnected".into());
        }
        if command == "scan" {
            return self.scan(&request.data_directory);
        }
        if self.read_only && command != "getKeyboardLighting" {
            return Err("readOnly".into());
        }
        let payload = request.payload;
        let k = self.device.as_mut().ok_or("disconnected")?;
        if payload["keyboardId"].as_str() != Some(&k.token) {
            return Err("disconnected".into());
        }
        let lost = k.detect_lost_control(&*self.usb, &mut *self.aura);
        if lost && (command == "releaseKeyboardLighting" || payload["provider"] == "aura") {
            return Err("auraStopped".into());
        }
        if command == "releaseKeyboardLighting" {
            self.last_frame.clear();
            self.dark.clear();
            if !self.aura.has_control() {
                return Err("notExposed".into());
            }
            let result = self.aura.release();
            k.accepted = None;
            k.leds = None;
            k.inspect(&*self.usb, &*self.aura);
            return result;
        }
        if command == "setAuraDevice" {
            let index = payload["index"].as_u64().map(|i| i as usize).filter(|i| *i < self.aura.devices().len()).ok_or("invalidValues")?;
            self.dark.retain(|i| *i != index);
            if payload["on"] != true {
                self.dark.push(index);
            }
            return Ok(());
        }
        let present = self.usb.connected()?;
        if present.len() != 1 || present[0] != k.instance {
            self.scan(&request.data_directory)?;
            return Err(if present.len() > 1 {
                "ambiguous"
            } else {
                "disconnected"
            }
            .into());
        }
        if command == "getKeyboardLighting" {
            if !lost {
                k.inspect(&*self.usb, &*self.aura);
            }
            return Ok(());
        }
        if matches!(command, "saveKeyboardLighting" | "setKeyboardProfile") {
            if !k.hid_available || k.status == "ambiguous" || (self.aura.has_control() && command == "saveKeyboardLighting") {
                return Err("usbBusy".into());
            }
            if command == "saveKeyboardLighting" {
                self.usb.save(&k.instance).map_err(normalize_error)?;
                k.stored = true;
                return Ok(());
            }
            let profile = payload["profile"].as_u64().filter(|p| (1..=6).contains(p)).ok_or("invalidValues")?;
            if self.aura.has_control() {
                k.seen = k.seen.or(self.usb.active());
                self.usb.profile(&k.instance, profile as u8).map_err(normalize_error)?;
                self.follow_keyboard();
                return Ok(());
            }
            k.follow_profile(self.usb.active());
            k.reported = self.usb.profile(&k.instance, profile as u8).map_err(normalize_error)?;
            // The profile brings its own lighting: the last command no longer describes it.
            k.accepted = None;
            k.stored = false;
            k.status = "ready".into();
            k.follow_profile(Some(profile as u8));
            self.owed = k.bring_back(&*self.usb, painting)?;
            return Ok(());
        }
        if command == "importKeyboardLighting" {
            if self.aura.has_control() || !k.hid_available || k.status == "ambiguous" {
                return Err("usbBusy".into());
            }
            let frames: Profiles = serde_json::from_value(payload["profiles"].clone()).map_err(|_| "invalidValues")?;
            if frames.is_empty() || frames.iter().any(|(p, f)| !(1..=6).contains(p) || f.validate("hid").is_err()) {
                return Err("invalidValues".into());
            }
            k.follow_profile(self.usb.active());
            let now = k.seen.unwrap_or(1);
            let choice = frames.get(&now).map(|f| Choice { provider: "hid".into(), frame: f.clone() });
            k.profiles.extend(frames);
            if choice.is_some() {
                k.saved = choice;
                k.restore(&*self.usb)?;
            }
            let Some(main) = k.saved.clone().or_else(|| k.profiles.values().next().map(|f| Choice { provider: "hid".into(), frame: f.clone() })) else { return Ok(()) };
            return save(&request.data_directory, &k.instance, &main, &k.profiles).map_err(|_| "saveFailed".into());
        }
        if command != "setKeyboardLighting" || k.status == "ambiguous" {
            return Err("invalidValues".into());
        }
        let provider = match payload["provider"].as_str() {
            Some("hid") if !self.aura.has_control() && k.hid_available => "hid",
            Some("hid") => return Err("usbBusy".into()),
            Some("aura") if self.aura.has_control() || payload["takeover"] == true => "aura",
            Some("aura") => return Err("otherDevices".into()),
            _ => return Err("invalidValues".into()),
        };
        if provider == "aura" && !self.aura.has_control() {
            // A new takeover lists the devices again: old positions mean nothing.
            self.aura.reach(payload["all"] == true);
            self.dark.clear();
        }
        self.last_frame.clear();
        let taking = payload["takeover"] == true;
        let frame: Frame = serde_json::from_value(payload).map_err(|_| "invalidValues")?;
        frame.validate(provider)?;
        if provider == "hid" {
            match self.usb.apply(&k.instance, &frame) {
                Ok(effect) => {
                    k.reported = effect;
                    k.leds = None;
                }
                Err(code) => {
                    // The write may or may not have reached the LEDs. Ask the keyboard
                    // instead of assuming either outcome.
                    k.inspect(&*self.usb, &*self.aura);
                    return Err(normalize_error(code));
                }
            }
        } else {
            let (interrupt, usb, instance) = (&self.interrupt, &self.usb, &k.instance);
            if interrupt.raised() {
                return interrupt.finish();
            }
            let present = || usb.connected().is_ok_and(|ids| ids == [instance.as_str()]);
            let mut result = self
                .aura
                .apply(&frame, &mut || !interrupt.raised() && present());
            if result.is_ok() {
                if !self.aura.has_control() {
                    result = Err("auraStopped".into());
                } else if !present() {
                    result = Err("disconnected".into());
                }
            }
            // Cancel or suspend can race the worker's final reply, after its
            // last wanted() call. Never save the frame in that case.
            if let Err(code) = interrupt.finish() {
                result = Err(code);
            }
            match result {
                Ok(leds) => {
                    k.leds = Some(leds);
                    k.reported = None;
                }
                Err(code) => {
                    let release = self.aura.release();
                    k.leds = None;
                    k.accepted = None;
                    if interrupt.stopped() {
                        self.device = None;
                    } else {
                        k.inspect(&*self.usb, &*self.aura);
                    }
                    release?;
                    return Err(code);
                }
            }
        }
        k.provider = provider;
        k.aura_stopped = false;
        k.status = "controlled".into();
        let choice = Choice {
            provider: provider.into(),
            frame,
        };
        k.accepted = Some(choice.clone());
        k.stored = false;
        // Persist only after the hardware path accepted the command. A storage
        // error must not roll back an already acknowledged LED state in the UI.
        if k.seen.is_none() {
            k.seen = self.usb.active();
        }
        // Chosen with Aura in control it still belongs to this profile: coming back to it must not lose it. Taking control is not
        // a choice of lighting, and there an effect that answers to the keys has already become a plain color.
        if let Some(p) = k.seen.filter(|_| !taking) {
            k.profiles.insert(p, choice.frame.clone());
        }
        save(&request.data_directory, &k.instance, &choice, &k.profiles).map_err(|_| "saveFailed")?;
        k.saved = Some(choice);
        Ok(())
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.stop_stream();
        let _ = self.aura.release();
    }
}

#[cfg(test)]
mod tests {
    //! Logic only: scripted back ends stand in for the keyboard and the ASUS SDK.
    //! None of these tests says anything about the physical LEDs.
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    struct World {
        ids: Vec<String>,
        effect: Reading,
        usb_error: Option<&'static str>,
        controlled: bool,
        profile: Option<u8>,
        aura_error: Option<&'static str>,
        release_error: bool,
        during_takeover: Option<fn(&Bench)>,
        on_ack: Option<fn(&Bench)>,
        log: Vec<String>,
    }

    #[derive(Clone)]
    struct Bench {
        world: Arc<Mutex<World>>,
        interrupt: Arc<Interrupt>,
    }

    impl Bench {
        fn world(&self) -> MutexGuard<'_, World> {
            self.world.lock().unwrap()
        }
    }

    impl Usb for Bench {
        fn connected(&self) -> Result<Vec<String>, String> {
            Ok(self.world().ids.clone())
        }
        fn probe(&self, _: &str) -> Result<Reading, String> {
            let world = self.world();
            world.usb_error.map_or(Ok(world.effect), |e| Err(e.into()))
        }
        fn apply(&self, _: &str, frame: &Frame) -> Result<Reading, String> {
            let mut world = self.world();
            if let Some(code) = world.usb_error {
                return Err(code.into());
            }
            world.effect = falchion::EFFECTS.iter().find(|e| **e == frame.running_effect()).copied();
            let line = format!("usb {} {} {}", frame.color, frame.brightness, frame.effect);
            world.log.push(line);
            Ok(world.effect)
        }
        fn direct(&self, _: &str, leds: &[[u8; 4]]) -> Result<(), String> {
            let mut world = self.world();
            if let Some(code) = world.usb_error {
                return Err(code.into());
            }
            world.effect = Some("direct");
            world.log.push(format!("direct {}", leds.len()));
            Ok(())
        }
        fn active(&self) -> Option<u8> {
            self.world().profile
        }
        fn touch_bar(&self, _: &str, jobs: falchion::Bar) -> Result<(), String> {
            let mut world = self.world();
            world.log.push(format!("bar {jobs:02X?}"));
            world.usb_error.map_or(Ok(()), |e| Err(e.into()))
        }
        fn profile(&self, _: &str, profile: u8) -> Result<Reading, String> {
            let mut world = self.world();
            (world.profile, world.effect) = (Some(profile), Some("static"));
            world.log.push(format!("profile {profile}"));
            Ok(world.effect)
        }
        fn save(&self, _: &str) -> Result<(), String> {
            self.world().log.push("save".into());
            Ok(())
        }
    }

    impl Aura for Bench {
        fn installed(&self) -> bool {
            true
        }
        fn has_control(&self) -> bool {
            self.world().controlled
        }
        fn apply(
            &mut self,
            frame: &Frame,
            wanted: &mut dyn FnMut() -> bool,
        ) -> Result<usize, String> {
            let hook = self.world().during_takeover;
            if let Some(hook) = hook {
                hook(self);
            }
            if !wanted() {
                self.world().controlled = false;
                return Err("disconnected".into());
            }
            let mut world = self.world();
            if let Some(code) = world.aura_error {
                world.controlled = false;
                return Err(code.into());
            }
            world.controlled = true;
            world.log.push(format!("aura {}", frame.color));
            let on_ack = world.on_ack;
            drop(world);
            if let Some(hook) = on_ack {
                hook(self);
            }
            Ok(87)
        }
        fn devices(&self) -> Vec<AuraDevice> {
            let one = |name: &str, lights| AuraDevice { name: name.into(), lights, ..Default::default() };
            if self.world().controlled { vec![one("M602", 2), one("RAM", 1)] } else { vec![] }
        }
        fn paint(&mut self, frame: Vec<String>) -> Result<(), String> {
            let mut world = self.world();
            if let Some(code) = world.aura_error {
                world.controlled = false;
                return Err(code.into());
            }
            world.log.push(format!("paint {}", frame.join(",")));
            Ok(())
        }
        fn release(&mut self) -> Result<(), String> {
            let mut world = self.world();
            if !std::mem::take(&mut world.controlled) {
                return Ok(());
            }
            world.log.push("release".into());
            if world.release_error {
                Err("releaseFailed".into())
            } else {
                Ok(())
            }
        }
    }

    struct Desk {
        bench: Bench,
        controller: Option<Controller>,
        directory: PathBuf,
    }

    impl Desk {
        fn new(name: &str) -> Self {
            let bench = Bench {
                world: Arc::new(Mutex::new(World {
                    ids: vec!["USB-A".into()],
                    effect: Some("quicksand"),
                    usb_error: None,
                    controlled: false,
                    profile: None,
                    aura_error: None,
                    release_error: false,
                    during_takeover: None,
                    on_ack: None,
                    log: Vec::new(),
                })),
                interrupt: Arc::default(),
            };
            let directory =
                std::env::temp_dir().join(format!("aero-lighting-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&directory);
            let mut desk = Self {
                controller: None,
                bench,
                directory,
            };
            desk.restart();
            desk
        }

        fn restart(&mut self) {
            self.controller = None;
            let bench = &self.bench;
            self.controller = Some(Controller::new(
                Box::new(bench.clone()),
                Box::new(bench.clone()),
                false,
                bench.interrupt.clone(),
            ));
            self.send("scan", json!(null)).unwrap();
        }

        fn send(&mut self, command: &str, payload: Value) -> Result<(), String> {
            self.controller.as_mut().unwrap().execute(Request {
                command: command.into(),
                payload,
                data_directory: self.directory.clone(),
            })
        }

        fn keyboard(&self) -> Value {
            self.controller.as_ref().unwrap().snapshot()
        }

        fn light(&self) -> Value {
            self.keyboard()["lighting"].clone()
        }

        fn frame(&self, provider: &str, effect: &str) -> Value {
            json!({"keyboardId":self.keyboard()["id"], "provider":provider, "effect":effect,
                "takeover":provider == "aura", "color":"#A879FF", "brightness":60})
        }

        fn set(&mut self, provider: &str, effect: &str) -> Result<(), String> {
            let payload = self.frame(provider, effect);
            self.send("setKeyboardLighting", payload)
        }

        fn log(&self) -> Vec<String> {
            self.bench.world().log.clone()
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            self.controller = None;
            let _ = fs::remove_dir_all(&self.directory);
        }
    }

    fn choice(effect: &str) -> Choice {
        Choice {
            provider: "hid".into(),
            frame: Frame {
                color: "#123456".into(),
                brightness: 67,
                effect: effect.into(),
                color2: None,
                color3: None,
                more: vec![],
                random: false,
                speed: 2, pace: None,
                direction: "right".into(),
                width: None,
                pattern: None,
            },
        }
    }

    #[test]
    fn stored_frame_cannot_follow_another_unit_or_enable_unknown_effects() {
        let dir = std::env::temp_dir().join(format!("aero-lighting-test-{}", std::process::id()));
        let breathing = choice("breathing");
        assert!(choice("reactive").frame.validate("aura").is_err() && breathing.frame.validate("aura").is_ok());
        assert!(breathing.frame.validate("other").is_err());
        save(&dir, "USB-A", &breathing, &Profiles::new()).unwrap();
        assert_eq!(load(&dir, "USB-A").0, Some(breathing.clone()));
        assert_eq!(load(&dir, "USB-B").0, None);
        save(&dir, "USB-A", &choice("unknown"), &Profiles::new()).unwrap();
        assert_eq!(load(&dir, "USB-A").0, None);
        // File format written by the first 0.6.0 build.
        let old = json!({"instance":"USB-A", "frame":breathing.frame});
        fs::write(dir.join(PREFERENCE), old.to_string()).unwrap();
        assert_eq!(load(&dir, "USB-A").0, Some(breathing));
        fs::remove_dir_all(dir).unwrap();
    }

    /// Each onboard profile keeps its own lighting: going back to one puts its colors back, by itself.
    #[test]
    fn every_profile_remembers_its_own_lighting() {
        let mut desk = Desk::new("profiles");
        desk.bench.world().profile = Some(6);
        desk.set("hid", "breathing").unwrap();
        let go = |desk: &mut Desk, n: u8| { let id = desk.keyboard()["id"].clone(); desk.send("setKeyboardProfile", json!({"keyboardId": id, "profile": n})) }.unwrap();
        go(&mut desk, 2);
        assert!(desk.light()["accepted"].is_null() && desk.light()["saved"].is_null(), "a new profile is not given the colors of another");
        assert_eq!(desk.light()["profile"], 2);
        desk.set("hid", "wave").unwrap();
        go(&mut desk, 6);
        assert_eq!((desk.light()["accepted"]["effect"].clone(), desk.light()["profile"].clone()), (json!("breathing"), json!(6)));
        assert_eq!(desk.log().last().unwrap().split(' ').next_back(), Some("breathing"), "and the keyboard gets them");
        // Fn and a letter on the keyboard: Aero finds out when it next asks.
        desk.bench.world().profile = Some(2);
        { let id = desk.keyboard()["id"].clone(); desk.send("getKeyboardLighting", json!({"keyboardId": id})) }.unwrap();
        assert_eq!((desk.light()["accepted"].clone(), desk.light()["saved"]["effect"].clone()), (Value::Null, json!("wave")));
        assert_eq!((desk.light()["profiles"]["2"]["effect"].clone(), desk.light()["profiles"]["6"]["effect"].clone()), (json!("wave"), json!("breathing")));
    }
    #[test]
    fn profiles_brought_from_elsewhere_reach_the_one_in_use() {
        let mut desk = Desk::new("import");
        desk.bench.world().profile = Some(3);
        { let id = desk.keyboard()["id"].clone(); desk.send("getKeyboardLighting", json!({"keyboardId": id})) }.unwrap();
        let f = |e: &str| choice(e).frame;
        { let id = desk.keyboard()["id"].clone(); desk.send("importKeyboardLighting", json!({"keyboardId": id, "profiles": {"1": f("static"), "3": f("rainDrop")}})) }.unwrap();
        assert_eq!(desk.light()["accepted"]["effect"], "rainDrop");
        assert_eq!(desk.light()["profiles"]["1"]["effect"], "static");
        assert_eq!({ let id = desk.keyboard()["id"].clone(); desk.send("importKeyboardLighting", json!({"keyboardId": id, "profiles": {"9": f("static")}})) }.unwrap_err(), "invalidValues");
    }
    #[test]
    fn accepted_saved_and_reported_states_stay_separate() {
        let mut desk = Desk::new("states");
        let light = desk.light();
        assert_eq!(light["reportedEffect"], "quicksand");
        assert!(light["accepted"].is_null() && light["saved"].is_null());
        assert_eq!(light["status"], "ready");

        desk.set("hid", "static").unwrap();
        let light = desk.light();
        assert_eq!(light["accepted"]["color"], "#A879FF");
        assert_eq!(light["accepted"]["provider"], "hid");
        assert_eq!(light["saved"]["brightness"], 60);
        assert_eq!(light["reportedEffect"], "static");
        assert_eq!(light["overridden"], false);

        // Another program changes the effect: only a new reading can tell.
        desk.bench.world().effect = Some("wave");
        let id = desk.keyboard()["id"].clone();
        desk.send("getKeyboardLighting", json!({"keyboardId":id}))
            .unwrap();
        assert_eq!(desk.light()["reportedEffect"], "wave");
        assert_eq!(desk.light()["overridden"], true);

        // After a restart the choice is remembered, not presented as a current state,
        // and never sent to the keyboard without a request.
        desk.restart();
        let light = desk.light();
        assert!(light["accepted"].is_null());
        assert_eq!(light["saved"]["color"], "#A879FF");
        assert_eq!(light["status"], "ready");
        assert_eq!(desk.log(), ["usb #A879FF 60 static"]);
    }

    #[test]
    fn turning_off_a_running_effect_is_not_reported_as_an_override() {
        let mut desk = Desk::new("off");
        let mut payload = desk.frame("hid", "cycle");
        payload["brightness"] = json!(0);
        desk.send("setKeyboardLighting", payload).unwrap();
        assert_eq!(desk.light()["reportedEffect"], "static");
        assert_eq!(desk.light()["overridden"], false);
    }

    #[test]
    fn a_failed_write_keeps_the_last_accepted_command_and_the_saved_choice() {
        let mut desk = Desk::new("failed-write");
        desk.set("hid", "breathing").unwrap();
        desk.bench.world().usb_error = Some("busy");
        assert_eq!(desk.set("hid", "cycle").unwrap_err(), "usbBusy");
        let light = desk.light();
        assert_eq!(light["hidAvailable"], false);
        assert_eq!(light["usbError"], "usbBusy");
        assert!(light["reportedEffect"].is_null() && light["accepted"].is_null());
        assert_eq!(light["saved"]["effect"], "breathing");
        // The next scan finds USB available again without a reconnection.
        desk.bench.world().usb_error = None;
        desk.send("scan", json!(null)).unwrap();
        assert_eq!(desk.light()["hidAvailable"], true);
    }

    #[test]
    fn a_storage_error_does_not_undo_an_accepted_command() {
        let mut desk = Desk::new("storage");
        fs::write(&desk.directory, b"a file where the folder should be").unwrap();
        assert_eq!(desk.set("hid", "static").unwrap_err(), "saveFailed");
        assert_eq!(desk.light()["accepted"]["effect"], "static");
        assert!(desk.light()["saved"].is_null());
        fs::remove_file(&desk.directory).unwrap();
    }

    #[test]
    fn aura_needs_an_explicit_takeover_and_blocks_usb_until_released() {
        let mut desk = Desk::new("takeover");
        let mut payload = desk.frame("aura", "static");
        payload["takeover"] = json!(false);
        assert_eq!(
            desk.send("setKeyboardLighting", payload).unwrap_err(),
            "otherDevices"
        );
        assert_eq!(desk.set("aura", "ripple").unwrap_err(), "invalidValues");
        assert!(desk.log().is_empty());

        desk.set("aura", "static").unwrap();
        let light = desk.light();
        assert_eq!(light["canRelease"], true);
        assert_eq!(light["ledCount"], 87);
        assert!(light["reportedEffect"].is_null());
        assert_eq!(desk.set("hid", "static").unwrap_err(), "usbBusy");

        let id = desk.keyboard()["id"].clone();
        desk.send("releaseKeyboardLighting", json!({"keyboardId":id}))
            .unwrap();
        let light = desk.light();
        assert_eq!(light["canRelease"], false);
        assert!(light["accepted"].is_null());
        assert_eq!(light["reportedEffect"], "quicksand");
        assert_eq!(desk.log(), ["aura #A879FF", "release"]);
        desk.set("hid", "static").unwrap();
    }

    /// The bar is told once per profile and per choice, and again after the cable was pulled out.
    #[test]
    fn the_touch_bar_follows_the_profile_and_the_choice() {
        let mut desk = Desk::new("touch-bar");
        desk.bench.world().profile = Some(1);
        desk.set("hid", "static").unwrap();
        let bars = |desk: &Desk| desk.log().into_iter().filter(|l| l.starts_with("bar")).count();
        let (a, b) = ([1, 2, 3, 4, 5], [6, 7, 8, 9, 10]);
        let mut jobs = [a; 6];
        jobs[1] = b;
        let keep = |desk: &mut Desk, jobs: &[falchion::Bar; 6]| for _ in 0..5 { desk.controller.as_mut().unwrap().keep_touch_bar(jobs) };
        keep(&mut desk, &jobs);
        assert_eq!((bars(&desk), desk.log().last().unwrap().as_str()), (1, "bar [01, 02, 03, 04, 05]"));
        desk.bench.world().profile = Some(2);
        desk.controller.as_mut().unwrap().follow_keyboard();
        keep(&mut desk, &jobs);
        assert_eq!((bars(&desk), desk.log().last().unwrap().as_str()), (2, "bar [06, 07, 08, 09, 0A]"));
        jobs[1] = a;
        keep(&mut desk, &jobs);
        assert_eq!(bars(&desk), 3, "another choice");
        // Out and back in: the keyboard has forgotten.
        let ids = std::mem::take(&mut desk.bench.world().ids);
        desk.send("scan", json!({})).unwrap();
        keep(&mut desk, &jobs);
        desk.bench.world().ids = ids;
        desk.send("scan", json!({})).unwrap();
        keep(&mut desk, &jobs);
        assert_eq!(bars(&desk), 4);
        // Nothing chosen: nothing is said. A bar that never answers is not asked forever.
        keep(&mut desk, &[[0; 5]; 6]);
        assert_eq!(bars(&desk), 4);
        desk.bench.world().usb_error = Some("noAck");
        for _ in 0..4 { keep(&mut desk, &[b; 6]) }
        assert_eq!(bars(&desk), 7);
    }

    /// Changing profile while Aero paints: the old lighting is not written back and the new one is not written before being
    /// painted, so nothing flashes. If the painting stops right there, the keyboard still gets its lighting.
    #[test]
    fn changing_profile_while_painting_does_not_flash() {
        for interrupted in [false, true] {
            let mut desk = Desk::new(if interrupted { "no-flash-stop" } else { "no-flash" });
            desk.bench.world().profile = Some(1);
            desk.set("hid", "rainDrop").unwrap();
            let id = desk.keyboard()["id"].clone();
            desk.send("setKeyboardProfile", json!({"keyboardId": id, "profile": 2})).unwrap();
            desk.set("hid", "wave").unwrap();
            let paint = |desk: &mut Desk| desk.controller.as_mut().unwrap().stream(&mut |_| vec![[1, 0, 0, 0], [2, 200, 0, 0]]);
            assert!(paint(&mut desk));
            let before = desk.log().len();
            desk.send("setKeyboardProfile", json!({"keyboardId": id, "profile": 1})).unwrap();
            assert_eq!(desk.log()[before..], ["profile 1"], "nothing else is written");
            assert_eq!((desk.light()["accepted"]["effect"].clone(), desk.light()["overridden"].clone()), (json!("rainDrop"), json!(false)));
            if interrupted {
                desk.controller.as_mut().unwrap().stop_stream();
                assert!(desk.log().last().unwrap().ends_with("rainDrop"));
            } else {
                assert!(paint(&mut desk));
                let parked = desk.log()[before + 1].clone();
                assert!(parked.contains("#640000") && parked.ends_with("static"), "parked on the average color: {parked}");
                assert!(desk.log()[before + 2].starts_with("direct"));
            }
        }
    }

    /// Fn and a letter: Aero notices by itself, lets go of the old colors without writing them, and brings the new ones.
    #[test]
    fn a_profile_changed_on_the_keyboard_brings_its_lighting() {
        let mut desk = Desk::new("fn-profile");
        desk.bench.world().profile = Some(1);
        desk.set("hid", "breathing").unwrap();
        let go = |desk: &mut Desk, n: u8| { let id = desk.keyboard()["id"].clone(); desk.send("setKeyboardProfile", json!({"keyboardId": id, "profile": n})) }.unwrap();
        go(&mut desk, 2);
        desk.set("hid", "wave").unwrap();
        let paint = |desk: &mut Desk| desk.controller.as_mut().unwrap().stream(&mut |_| vec![[1, 2, 3, 4]]);
        let follow = |desk: &mut Desk| desk.controller.as_mut().unwrap().follow_keyboard();
        assert!(paint(&mut desk) && !follow(&mut desk), "nothing changed");
        let before = desk.log().len();
        desk.bench.world().profile = Some(1);
        assert!(follow(&mut desk) && !follow(&mut desk));
        assert_eq!((desk.light()["accepted"]["effect"].clone(), desk.light()["profile"].clone()), (json!("breathing"), json!(1)));
        assert!(desk.log()[before..].iter().all(|l| !l.contains("wave")), "the lighting just left is not written over the new profile: {:?}", desk.log());
        // A profile Aero knows nothing about keeps the keyboard's own lighting.
        desk.bench.world().profile = Some(4);
        assert!(follow(&mut desk));
        assert!(desk.light()["accepted"].is_null() && desk.light()["profile"] == 4);
        // The same while Aura paints, where the effects that answer to the keys become their color. Taking control does not
        // change what the profile holds.
        desk.bench.world().profile = Some(2);
        follow(&mut desk);
        desk.set("hid", "reactive").unwrap();
        desk.set("aura", "cycle").unwrap();
        assert_eq!(desk.light()["profiles"]["2"]["effect"], "reactive");
        desk.bench.world().profile = Some(1);
        assert!(follow(&mut desk));
        assert_eq!((desk.light()["accepted"]["effect"].clone(), desk.light()["accepted"]["provider"].clone()), (json!("breathing"), json!("aura")));
        go(&mut desk, 2);
        assert_eq!((desk.light()["accepted"]["effect"].clone(), desk.light()["profile"].clone()), (json!("static"), json!(2)));
    }
    #[test]
    fn aura_paints_every_device_and_only_what_changed() {
        let mut desk = Desk::new("aura-paint");
        let step = |desk: &mut Desk, color: &'static str| desk.controller.as_mut().unwrap().stream_aura(&mut |_, d| d.iter().map(|d| color.repeat(d.lights)).collect());
        assert!(!step(&mut desk, "FF0000"), "nothing is painted before the user connects");
        desk.set("aura", "wave").unwrap();
        assert_eq!(desk.light()["auraDevices"][1], json!({"name": "RAM", "kind": 0, "lights": 1, "on": true}));
        assert!(step(&mut desk, "FF0000") && step(&mut desk, "FF0000"));
        // Switching one off turns only that one black.
        let id = desk.keyboard()["id"].clone();
        desk.send("setAuraDevice", json!({"keyboardId": id, "index": 1, "on": false})).unwrap();
        assert!(desk.send("setAuraDevice", json!({"keyboardId": id, "index": 7, "on": false})).is_err());
        assert!(step(&mut desk, "FF0000") && step(&mut desk, "00FF00"));
        assert_eq!(desk.light()["auraDevices"][1]["on"], false);
        assert_eq!(desk.log()[1..], ["paint FF0000FF0000,FF0000", "paint ,000000", "paint 00FF0000FF00,"]);
        // The ASUS side dies: Aero lets go, says so and never takes it back alone.
        desk.bench.world().aura_error = Some("auraStopped");
        assert!(!step(&mut desk, "0000FF") && !step(&mut desk, "0000FF"));
        assert_eq!((&desk.light()["auraStopped"], &desk.light()["provider"]), (&json!(true), &json!("hid")));
    }
    #[test]
    fn a_failed_release_neither_hides_the_keyboard_nor_blocks_usb() {
        let mut desk = Desk::new("release-error");
        desk.set("aura", "static").unwrap();
        desk.bench.world().release_error = true;
        desk.bench.world().ids = vec!["USB-B".into()];
        assert_eq!(desk.send("scan", json!(null)).unwrap_err(), "releaseFailed");
        assert_eq!(desk.light()["status"], "ready");
        desk.set("hid", "static").unwrap();
    }

    #[test]
    fn unplugging_releases_aura_and_rejects_commands_for_the_old_connection() {
        let mut desk = Desk::new("unplug");
        desk.set("aura", "static").unwrap();
        let stale = desk.frame("hid", "static");
        desk.bench.world().ids.clear();
        desk.send("scan", json!(null)).unwrap();
        assert!(desk.keyboard().is_null());
        desk.bench.world().ids = vec!["USB-A".into()];
        desk.send("scan", json!(null)).unwrap();
        assert_eq!(
            desk.send("setKeyboardLighting", stale).unwrap_err(),
            "disconnected"
        );
        assert_eq!(desk.log(), ["aura #A879FF", "release"]);
    }

    #[test]
    fn unplugging_or_canceling_during_a_takeover_never_takes_control() {
        let mut desk = Desk::new("pending");
        desk.bench.world().during_takeover = Some(|bench| bench.world().ids.clear());
        assert_eq!(desk.set("aura", "static").unwrap_err(), "disconnected");
        desk.bench.world().ids = vec!["USB-A".into()];
        desk.bench.world().during_takeover = Some(|bench| bench.interrupt.cancel());
        assert_eq!(desk.set("aura", "static").unwrap_err(), "canceled");
        assert!(desk.log().is_empty());
        // A cancellation that arrives late does not affect the next command.
        desk.bench.interrupt.cancel();
        desk.bench.world().during_takeover = None;
        desk.set("aura", "static").unwrap();
    }

    #[test]
    fn cancel_before_worker_dispatch_is_consumed_exactly_once() {
        let mut desk = Desk::new("early-cancel");
        desk.bench.interrupt.arm();
        desk.bench.interrupt.cancel();
        assert_eq!(desk.set("aura", "static").unwrap_err(), "canceled");
        assert!(desk.log().is_empty() && desk.light()["saved"].is_null());
        desk.bench.interrupt.cancel();
        desk.set("aura", "static").unwrap();
        assert_eq!(desk.log(), ["aura #A879FF"]);
    }

    #[test]
    fn invalid_takeover_disarms_cancellation() {
        let mut desk = Desk::new("validation-cancel");
        desk.bench.interrupt.arm();
        desk.bench.interrupt.cancel();
        assert_eq!(desk.set("aura", "ripple").unwrap_err(), "invalidValues");
        desk.bench.interrupt.cancel();
        desk.set("aura", "static").unwrap();
        assert_eq!(desk.log(), ["aura #A879FF"]);
    }

    #[test]
    fn cancel_with_ack_releases_and_keeps_saved_usb_choice() {
        let mut desk = Desk::new("cancel-ack");
        desk.set("hid", "cycle").unwrap();
        desk.bench.world().on_ack = Some(|bench| bench.interrupt.cancel());
        assert_eq!(desk.set("aura", "static").unwrap_err(), "canceled");
        assert_eq!(
            desk.log(),
            ["usb #A879FF 60 cycle", "aura #A879FF", "release"]
        );
        assert_eq!(desk.light()["canRelease"], false);
        assert_eq!(desk.light()["provider"], "hid");
        assert!(desk.light()["accepted"].is_null());
        assert_eq!(desk.light()["saved"]["effect"], "cycle");
        desk.restart();
        assert_eq!(desk.light()["saved"]["provider"], "hid");
        assert_eq!(desk.light()["saved"]["effect"], "cycle");
    }

    #[test]
    fn stop_with_ack_has_priority_over_cancel_and_does_not_save() {
        let mut desk = Desk::new("stop-ack");
        desk.bench.world().on_ack = Some(|bench| {
            bench.interrupt.cancel();
            bench.interrupt.stop();
        });
        assert_eq!(desk.set("aura", "static").unwrap_err(), "disconnected");
        assert_eq!(desk.log(), ["aura #A879FF", "release"]);
        assert!(desk.keyboard().is_null());
        assert_eq!(desk.send("scan", json!(null)).unwrap_err(), "disconnected");
        desk.send("suspend", json!(null)).unwrap();
        desk.send("scan", json!(null)).unwrap();
        assert!(desk.light()["saved"].is_null());
        assert_eq!(desk.light()["canRelease"], false);
    }

    #[test]
    fn changed_usb_target_with_ack_releases_and_never_commits() {
        let mut desk = Desk::new("unplug-ack");
        desk.bench.world().on_ack = Some(|bench| bench.world().ids = vec!["USB-B".into()]);
        assert_eq!(desk.set("aura", "static").unwrap_err(), "disconnected");
        assert_eq!(desk.log(), ["aura #A879FF", "release"]);
        assert!(!desk.directory.join(PREFERENCE).exists());
    }

    #[test]
    fn worker_death_between_edits_clears_live_state_without_reacquiring() {
        let mut desk = Desk::new("idle-crash");
        desk.set("aura", "static").unwrap();
        desk.bench.world().controlled = false;
        assert_eq!(desk.light()["auraStopped"], true);
        assert!(desk.light()["accepted"].is_null());
        assert!(desk.light()["ledCount"].is_null());
        desk.send("scan", json!(null)).unwrap();
        let light = desk.light();
        assert_eq!(light["provider"], "hid");
        assert_eq!(light["status"], "ready");
        assert_eq!(light["auraStopped"], true);
        assert_eq!(light["canRelease"], false);
        assert_eq!(light["reportedEffect"], "quicksand");
        assert_eq!(light["saved"]["provider"], "aura");
        assert_eq!(desk.log(), ["aura #A879FF"]);
        desk.set("hid", "breathing").unwrap();
        assert_eq!(desk.light()["auraStopped"], false);
    }

    #[test]
    fn losing_worker_on_edit_never_restarts_aura_automatically() {
        let mut desk = Desk::new("edit-crash");
        desk.set("aura", "static").unwrap();
        let mut update = desk.frame("aura", "static");
        update["takeover"] = json!(false);
        desk.bench.world().controlled = false;
        assert_eq!(
            desk.send("setKeyboardLighting", update).unwrap_err(),
            "auraStopped"
        );
        assert_eq!(desk.log(), ["aura #A879FF"]);
        assert_eq!(desk.light()["provider"], "hid");
        assert!(desk.light()["accepted"].is_null());
    }

    #[test]
    fn sleep_overtakes_queued_commands_and_releases_aura() {
        let mut desk = Desk::new("sleep");
        desk.set("aura", "static").unwrap();
        desk.bench.interrupt.stop();
        assert_eq!(desk.set("aura", "static").unwrap_err(), "disconnected");
        desk.send("suspend", json!(null)).unwrap();
        assert!(desk.keyboard().is_null());
        assert_eq!(desk.log(), ["aura #A879FF", "release"]);
        // Waking up shows the keyboard again but takes nothing back on its own.
        desk.send("scan", json!(null)).unwrap();
        assert_eq!(desk.light()["canRelease"], false);
        assert_eq!(desk.log().len(), 2);
    }

    #[test]
    fn quitting_releases_aura() {
        let mut desk = Desk::new("quit");
        desk.set("aura", "static").unwrap();
        desk.controller = None;
        assert_eq!(desk.log(), ["aura #A879FF", "release"]);
    }

    #[test]
    fn an_sdk_crash_falls_back_to_usb() {
        let mut desk = Desk::new("crash");
        desk.bench.world().aura_error = Some("auraStopped");
        assert_eq!(desk.set("aura", "static").unwrap_err(), "auraStopped");
        assert_eq!(desk.light()["provider"], "hid");
        desk.set("hid", "breathing").unwrap();
    }

    #[test]
    fn aero_paints_only_its_own_lighting_and_gives_it_back() {
        let mut desk = Desk::new("stream");
        let mut paint = |frame: &Frame| if frame.effect == "static" { vec![] } else { vec![[0, 1, 2, 3]; 69] };
        let stream = |desk: &mut Desk, paint: &mut dyn FnMut(&Frame) -> Vec<[u8; 4]>| desk.controller.as_mut().unwrap().stream(paint);
        // The keyboard runs quicksand, set by something else: Aero does not touch it.
        assert!(!stream(&mut desk, &mut paint) && desk.log().is_empty());
        desk.set("hid", "breathing").unwrap();
        assert!(stream(&mut desk, &mut paint) && stream(&mut desk, &mut paint));
        // The same picture twice travels once; then a single key changes, and only that one does.
        assert_eq!(desk.log(), ["usb #A879FF 60 breathing", "usb #010203 60 static", "direct 69"]);
        let mut one = |f: &Frame| { let mut v = paint(f); v[7][1] ^= 0x40; v };
        assert!(stream(&mut desk, &mut one));
        assert_eq!(desk.log().last().map(String::as_str), Some("direct 1"));
        // While painting, "direct" is Aero's doing and not somebody else's override.
        desk.send("getKeyboardLighting", json!({"keyboardId": desk.keyboard()["id"]})).unwrap();
        assert!(stream(&mut desk, &mut paint));
        assert_eq!((desk.light()["reportedEffect"].as_str(), desk.light()["overridden"].as_bool()), (Some("direct"), Some(false)));
        // Saving needs the keyboard's own effect: it comes back first, and painting resumes after.
        desk.send("saveKeyboardLighting", json!({"keyboardId": desk.keyboard()["id"]})).unwrap();
        assert_eq!(desk.log()[5..], ["usb #A879FF 60 breathing", "save"]);
        assert!(stream(&mut desk, &mut paint));
        // A static color needs no painting, and the window closing gives the effect back.
        desk.set("hid", "static").unwrap();
        assert!(!stream(&mut desk, &mut paint));
        desk.set("hid", "cycle").unwrap();
        assert!(stream(&mut desk, &mut paint));
        desk.controller.as_mut().unwrap().stop_stream();
        assert_eq!(desk.log().last().unwrap(), "usb #A879FF 60 cycle");
        assert_eq!(desk.light()["overridden"], false);
        // A failed frame stops everything without another write.
        assert!(stream(&mut desk, &mut paint));
        let writes = desk.log().len();
        desk.bench.world().usb_error = Some("disconnected");
        assert!(!stream(&mut desk, &mut |f| paint(f).into_iter().map(|[i, r, g, b]| [i, b, g, r]).collect()));
        desk.controller.as_mut().unwrap().stop_stream();
        assert_eq!(desk.log().len(), writes);
    }

    #[test]
    fn after_a_restart_aero_follows_only_what_the_keyboard_still_runs() {
        let mut desk = Desk::new("stream-restart");
        let mut paint = |_: &Frame| vec![[0, 1, 2, 3]; 69];
        desk.set("hid", "wave").unwrap();
        desk.restart();
        desk.send("scan", json!({})).unwrap();
        assert!(desk.controller.as_mut().unwrap().stream(&mut paint), "the keyboard still runs the saved effect");
        desk.restart();
        desk.bench.world().effect = Some("ripple");
        desk.send("getKeyboardLighting", json!({"keyboardId": desk.keyboard()["id"]})).unwrap();
        assert!(!desk.controller.as_mut().unwrap().stream(&mut paint), "someone changed it meanwhile");
    }

    /// The keyboard runs its own effects, as with Armoury Crate. After an update it gets the saved one again, once, because
    /// an earlier Aero sent it in another way; nothing if somebody else took over, or if the color stands still.
    #[test]
    fn the_keyboard_runs_its_own_effects() {
        let many = |effect: &str, random| Frame { color2: Some("#00FF00".into()), more: vec!["#0000FF".into()], random, ..choice(effect).frame };
        for e in falchion::EFFECTS {
            let two = ["breathing", "reactive", "starryNight", "current", "rainDrop"].contains(&e);
            assert_eq!(many(e, false).needs_help(), two, "{e}");
            assert!(!many(e, true).needs_help() && !choice(e).frame.needs_help(), "{e}");
        }
        let mut desk = Desk::new("own-effects");
        desk.set("hid", "wave").unwrap();
        desk.controller.as_mut().unwrap().renew();
        let sent = |desk: &Desk| desk.log().iter().filter(|l| l.starts_with("usb")).count();
        let before = sent(&desk);
        desk.controller.as_mut().unwrap().renew();
        assert_eq!(sent(&desk), before, "just chosen: it is already the new one");
        desk.restart();
        for _ in 0..4 { desk.controller.as_mut().unwrap().renew() }
        assert_eq!((sent(&desk), desk.log().last().unwrap().as_str()), (before + 1, "usb #A879FF 60 wave"));
        desk.bench.world().effect = Some("ripple");
        desk.restart();
        desk.controller.as_mut().unwrap().renew();
        assert_eq!(sent(&desk), before + 1, "somebody else's effect is left alone");
    }

    /// Aero disappears without a goodbye, as when Windows ends it: the keys stay frozen on the last frame.
    #[test]
    fn killed_while_painting_aero_gives_the_light_back_at_the_next_start() {
        let mut desk = Desk::new("stream-killed");
        let mut paint = |_: &Frame| vec![[0, 1, 2, 3]; 69];
        desk.set("hid", "ripple").unwrap();
        let kill = |desk: &mut Desk| std::mem::forget(desk.controller.take());
        for frozen in ["static", "direct"] {
            assert!(desk.controller.as_mut().unwrap().stream(&mut paint));
            assert!(desk.directory.join(PAINTING).exists());
            kill(&mut desk);
            desk.bench.world().effect = Some(frozen);
            desk.restart();
            assert_eq!(desk.log().last().unwrap(), "usb #A879FF 60 ripple", "{frozen}");
            assert!(!desk.directory.join(PAINTING).exists() && !desk.controller.as_ref().unwrap().wants_touches());
        }
        // Someone else chose an effect in the meantime: it is theirs.
        assert!(desk.controller.as_mut().unwrap().stream(&mut paint));
        kill(&mut desk);
        desk.bench.world().effect = Some("wave");
        let writes = desk.log().len();
        desk.restart();
        assert_eq!(desk.log().len(), writes);
        assert!(!desk.directory.join(PAINTING).exists());
        // A plain color without the note was set on purpose, and a clean exit leaves no note.
        desk.set("hid", "ripple").unwrap();
        assert!(desk.controller.as_mut().unwrap().stream(&mut paint));
        desk.restart();
        assert!(!desk.directory.join(PAINTING).exists());
        desk.bench.world().effect = Some("static");
        let writes = desk.log().len();
        desk.restart();
        assert_eq!(desk.log().len(), writes);
    }

    #[test]
    fn two_keyboards_are_never_written_to() {
        let mut desk = Desk::new("ambiguous");
        desk.bench.world().ids.push("USB-B".into());
        assert_eq!(desk.set("hid", "static").unwrap_err(), "ambiguous");
        assert_eq!(desk.light()["status"], "ambiguous");
        assert_eq!(desk.set("hid", "static").unwrap_err(), "ambiguous");
        assert!(desk.log().is_empty());
    }

    /// The whole path Aero uses, on the real keyboard: three seconds of its own animation for
    /// the lighting stored on this PC, then the keyboard's own effect again. Volatile.
    #[test]
    #[ignore = "WRITES to the connected ROG Falchion Ace"]
    fn live_stream_through_the_controller() {
        use std::time::{Duration, Instant};
        // The stored choice is only read: the test keeps its own notes in a temporary folder.
        let stored: Value = serde_json::from_slice(&fs::read(PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("AeroHub/falchion-lighting.json")).unwrap()).unwrap();
        let stored: Frame = serde_json::from_value(stored["frame"].clone()).unwrap();
        let data = std::env::temp_dir().join(format!("aero-live-stream-{}", std::process::id()));
        let mut controller = Controller::new(Box::new(FalchionUsb), Box::new(crate::aura_host::AuraHost::default()), false, Arc::default());
        let send = |controller: &mut Controller, command: &str, payload: Value| controller.execute(serde_json::from_value(json!({"command": command, "payload": payload, "dataDirectory": data})).unwrap());
        send(&mut controller, "scan", json!({})).unwrap();
        let id = controller.snapshot()["id"].clone();
        for effect in ["breathing", "rainDrop"] {
            let mut frame = serde_json::to_value(Frame { effect: effect.into(), ..stored.clone() }).unwrap();
            (frame["keyboardId"], frame["provider"], frame["takeover"]) = (id.clone(), "hid".into(), false.into());
            send(&mut controller, "setKeyboardLighting", frame).unwrap();
            let (start, mut sent, mut worst) = (Instant::now(), 0, Duration::ZERO);
            for n in 0..60u32 {
                let frame = Instant::now();
                if controller.stream(&mut |f| crate::effetti_tastiera::dipingi(f, crate::luci::orologio(), &[])) {
                    sent += 1;
                }
                worst = worst.max(frame.elapsed());
                std::thread::sleep((Duration::from_millis(33) * (n + 1)).saturating_sub(start.elapsed()));
            }
            println!("{effect}: {sent} of 60 frames in {:?}, worst {:?}, painting {}", start.elapsed(), worst, controller.snapshot()["lighting"]["painting"]);
        }
        controller.stop_stream();
        drop(controller);
        let instance = falchion::connected_ids().unwrap().remove(0);
        println!("given back: {} -> {:?}", stored.effect, falchion::apply(&instance, &stored));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_read_only_session_never_paints() {
        let mut desk = Desk::new("stream-read-only");
        desk.set("hid", "wave").unwrap();
        desk.controller = Some(Controller::new(Box::new(desk.bench.clone()), Box::new(desk.bench.clone()), true, Arc::default()));
        desk.send("scan", json!({})).unwrap();
        let writes = desk.log().len();
        assert!(!desk.controller.as_mut().unwrap().stream(&mut |_| vec![[0, 1, 2, 3]; 69]));
        assert_eq!(desk.log().len(), writes);
    }

    #[test]
    fn a_read_only_session_cannot_write() {
        let mut desk = Desk::new("read-only");
        desk.controller.as_mut().unwrap().read_only = true;
        assert_eq!(desk.set("hid", "static").unwrap_err(), "readOnly");
        assert_eq!(desk.set("aura", "static").unwrap_err(), "readOnly");
        assert!(desk.log().is_empty());
    }
}
