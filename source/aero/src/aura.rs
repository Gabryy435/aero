//! ASUS Aura SDK v3.1, used only inside the worker process (see aura_host.rs).
//! SwitchMode and ReleaseControl affect the whole Aura session. Discovery in Aero
//! itself therefore looks at registration only, and acquisition needs an explicit edit.

use crate::aura_protocol::{AuraDevice, Color, DISCOVER, MARK, Paint, RELEASED, Reply};
use std::ffi::c_void;
use std::io::Write;
use std::ptr::{NonNull, null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const EXTERNAL_KEYBOARD: u32 = 0x0008_0000;
/// The x86 SDK can discover only keyboards. The x64-only fallback needs the
/// generic enumeration followed by the same strict model check.
const DEVICE_FILTER: u32 = if cfg!(target_arch = "x86") {
    EXTERNAL_KEYBOARD
} else {
    0
};
/// Aero closed the channel: it quit, went to sleep, or the user canceled.
static ORPHANED: AtomicBool = AtomicBool::new(false);
static CONTROLLING: AtomicBool = AtomicBool::new(false);

/// End without unloading vendor drivers, whose cleanup could hang or change the code.
fn end(code: i32) -> ! {
    unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    std::process::abort()
}

/// Worker process entry point.
pub fn serve() -> ! {
    const NO_ERROR_DIALOGS: u32 = 0x1 | 0x2 | 0x8000;
    unsafe { SetErrorMode(NO_ERROR_DIALOGS) };
    let (tx, commands) = mpsc::channel();
    thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
        ORPHANED.store(true, SeqCst);
        drop(tx);
        if CONTROLLING.load(SeqCst) {
            // The main thread is about to release. Do not outlive Aero if it is stuck.
            thread::sleep(Duration::from_secs(20));
        }
        // Without control there is nothing to give back, only a device listing to stop.
        end(if CONTROLLING.load(SeqCst) {
            1
        } else {
            RELEASED
        });
    });
    let mut aura = AuraLighting::default();
    for line in commands {
        if ORPHANED.load(SeqCst) {
            break;
        }
        // The discovery reply is a barrier. Until the parent explicitly sends a
        // color after receiving it, this process cannot call SwitchMode.
        let reply = if line == DISCOVER {
            let result = aura.prepare();
            Reply {
                ready: result.is_ok(),
                leds: None,
                error: result.err(),
                devices: Some(aura.listing()),
            }
        } else if let Ok(Paint { paint }) = serde_json::from_str(&line) {
            let result = aura.paint(&paint);
            Reply {
                leds: result.as_ref().ok().copied(),
                error: result.err(),
                ..Default::default()
            }
        } else {
            let result = serde_json::from_str(&line)
                .map_err(|_| "invalidValues".to_string())
                .and_then(|Color { color, brightness }| aura.apply(&color, brightness));
            Reply {
                ready: false,
                leds: result.as_ref().ok().copied(),
                error: result.err(),
                devices: Some(aura.listing()),
            }
        };
        let failed = reply.error.is_some();
        let Ok(text) = serde_json::to_string(&reply) else {
            break;
        };
        // One write keeps the line whole even while a driver is printing.
        let mut output = std::io::stdout().lock();
        if output
            .write_all(format!("{MARK}{text}\n").as_bytes())
            .is_err()
            || output.flush().is_err()
            || failed
        {
            break;
        }
    }
    for _ in 0..3 {
        if aura.release().is_ok() {
            end(RELEASED);
        }
        thread::sleep(Duration::from_millis(300));
    }
    end(1)
}

const SDK_CLASS: Guid = Guid(
    0x05921124,
    0x5057,
    0x483e,
    [0xa0, 0x37, 0xe9, 0x49, 0x7b, 0x52, 0x35, 0x90],
);
const SDK2_INTERFACE: Guid = Guid(
    0xee69dbae,
    0x33ff,
    0x4e45,
    [0xb3, 0x78, 0x01, 0x79, 0x7a, 0x59, 0x85, 0x2d],
);

const KEYBOARD_INTERFACE: Guid = Guid(
    0x87b03dd6,
    0x59e6,
    0x44f5,
    [0x87, 0x72, 0x56, 0xa7, 0x49, 0x4f, 0x99, 0x00],
);

#[derive(Default)]
pub struct AuraLighting {
    // Drop the devices before their COM session.
    devices: Vec<Listed>,
    prepared: Option<Session>,
    session: Option<Session>,
}

/// A device with its lights at hand: listing them again for every frame would be slow.
struct Listed {
    lights: Vec<Com<Light>>,
    device: Com<Device>,
    info: AuraDevice,
}

impl AuraLighting {
    pub fn is_installed() -> bool {
        Self::registered(0) || (cfg!(target_arch = "x86_64") && Self::x86_registered())
    }

    pub fn x86_registered() -> bool {
        const RRF_SUBKEY_WOW6432KEY: u32 = 0x0002_0000;
        Self::registered(RRF_SUBKEY_WOW6432KEY)
    }

    fn registered(view: u32) -> bool {
        let key: Vec<u16> = r"CLSID\{05921124-5057-483E-A037-E9497B523590}\InprocServer32"
            .encode_utf16()
            .chain([0])
            .collect();
        let mut path = [0u16; 1024];
        let mut bytes = std::mem::size_of_val(&path) as u32;
        const CLASSES_ROOT: Raw = -2147483648isize as Raw;
        const STRING_OR_EXPAND_STRING: u32 = 0x2 | 0x4;
        // RegGetValueW expands REG_EXPAND_SZ and includes the terminating NUL.
        let result = unsafe {
            RegGetValueW(
                CLASSES_ROOT,
                key.as_ptr(),
                null(),
                STRING_OR_EXPAND_STRING | view,
                null_mut(),
                path.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if result != 0 || bytes < 4 || bytes as usize > std::mem::size_of_val(&path) {
            return false;
        }
        let path = String::from_utf16_lossy(&path[..bytes as usize / 2 - 1]);
        std::path::Path::new(path.trim().trim_matches('"')).is_file()
    }

    fn listing(&self) -> Vec<AuraDevice> {
        self.devices.iter().map(|d| d.info.clone()).collect()
    }

    fn prepare(&mut self) -> Result<(), String> {
        if self.session.is_some() || self.prepared.is_some() {
            return Err("invalidValues".into());
        }
        let session = Session::connect()?;
        self.devices = session.devices()?;
        self.prepared = Some(session);
        Ok(())
    }

    fn apply(&mut self, color: &str, brightness: u8) -> Result<usize, String> {
        let channels = channels(color, brightness)?;
        if self.session.is_none() {
            let session = self.prepared.take().ok_or("notExposed")?;
            // Paired with the stdin thread: one of the two always sees the other's flag.
            CONTROLLING.store(true, SeqCst);
            if ORPHANED.load(SeqCst) {
                CONTROLLING.store(false, SeqCst);
                self.devices.clear();
                return Err("disconnected".into());
            }
            self.session = Some(session);
        } else if let Some(session) = &self.session {
            // List again on each user edit: a USB host switch invalidates the old pointers.
            self.devices.clear();
            self.devices = session.devices()?;
        }
        let session = self.session.as_ref().ok_or("serviceUnavailable")?;
        if !session.controlled.get() {
            session.take_control()?;
        }
        self.devices.iter().try_fold(0, |sum, d| {
            d.write(std::iter::repeat_n(channels, d.lights.len()))?;
            Ok(sum + d.lights.len())
        })
    }

    /// One frame of an effect computed by Aero. Never takes control by itself.
    fn paint(&mut self, frame: &[String]) -> Result<usize, String> {
        if self.session.is_none() || frame.len() != self.devices.len() {
            return Err("invalidValues".into());
        }
        let colors = frame.iter().map(|f| lights(f)).collect::<Result<Vec<_>, _>>()?;
        if colors.iter().zip(&self.devices).any(|(c, d)| !c.is_empty() && c.len() != d.lights.len()) {
            return Err("invalidValues".into());
        }
        let mut sum = 0;
        for (colors, device) in colors.into_iter().zip(&self.devices).filter(|(c, _)| !c.is_empty()) {
            sum += colors.len();
            device.write(colors.into_iter())?;
        }
        Ok(sum)
    }

    fn release(&mut self) -> Result<(), String> {
        if let Some(session) = &self.session {
            // Also after a failed SwitchMode: releasing twice is harmless, holding is not.
            // The SDK reserves this parameter and requires zero.
            let code = unsafe { (session.sdk.table().release_control)(session.sdk.raw(), 0) };
            check(code, "releaseFailed")?;
        }
        self.devices.clear();
        self.session = None;
        self.prepared = None;
        Ok(())
    }
}

impl Drop for AuraLighting {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

fn channels(color: &str, brightness: u8) -> Result<[u8; 3], String> {
    let hex = color.strip_prefix('#').ok_or("invalidValues")?;
    if brightness > 100 || hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalidValues".into());
    }
    let rgb = u32::from_str_radix(hex, 16).map_err(|_| "invalidValues")?;
    Ok([16, 8, 0].map(|shift| ((((rgb >> shift) & 255) * u32::from(brightness) + 50) / 100) as u8))
}

/// A frame of one device: six hex digits per light, nothing for "unchanged".
fn lights(text: &str) -> Result<Vec<[u8; 3]>, String> {
    if !text.len().is_multiple_of(6) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalidValues".into());
    }
    let byte = |i: usize| u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| "invalidValues".to_string());
    (0..text.len()).step_by(6).map(|i| Ok([byte(i)?, byte(i + 2)?, byte(i + 4)?])).collect()
}

impl Listed {
    fn read(device: Com<Device>) -> Result<Self, String> {
        let (mut kind, mut width, mut height) = (0, 0, 0);
        // The size only helps to place the lights: a device that cannot tell is a plain strip.
        unsafe {
            check((device.table().device_type)(device.raw(), &mut kind), "notExposed")?;
            let _ = (device.table().width)(device.raw(), &mut width);
            let _ = (device.table().height)(device.raw(), &mut height);
        }
        let all: Com<Collection<Light>> =
            unsafe { Com::receive(|out| (device.table().lights)(device.raw(), out), "notExposed")? };
        let count = all.count()?;
        if !(0..=4096).contains(&count) {
            return Err("notExposed".into());
        }
        let lights = (0..count).map(|i| all.item(i)).collect::<Result<Vec<_>, _>>()?;
        let info = AuraDevice {
            name: device.name()?,
            kind,
            width,
            height,
            lights: lights.len(),
            keys: if kind >> 16 == EXTERNAL_KEYBOARD >> 16 { keys(&device).unwrap_or_default() } else { vec![] },
        };
        Ok(Self { lights, device, info })
    }

    fn write(&self, colors: impl Iterator<Item = [u8; 3]>) -> Result<(), String> {
        for (light, [red, green, blue]) in self.lights.iter().zip(colors) {
            // Separate properties avoid ambiguity in packed SDK color formats.
            unsafe {
                check((light.table().put_red)(light.raw(), red), "applyFailed")?;
                check((light.table().put_green)(light.raw(), green), "applyFailed")?;
                check((light.table().put_blue)(light.raw(), blue), "applyFailed")?;
            }
        }
        // Apply is the only commit. S_OK confirms acceptance by the SDK only.
        check(unsafe { (self.device.table().apply)(self.device.raw()) }, "applyFailed")
    }
}

/// Where every key sits, from the SDK's own keyboard interface. Read only.
fn keys(device: &Com<Device>) -> Result<Vec<(u16, i32, i32)>, String> {
    let keyboard: Com<Keyboard> =
        unsafe { Com::receive(|out| (device.table()._base.query)(device.raw(), &KEYBOARD_INTERFACE, out), "notExposed")? };
    let all: Com<Collection<Key>> =
        unsafe { Com::receive(|out| (keyboard.table().keys)(keyboard.raw(), out), "notExposed")? };
    let count = all.count()?.clamp(0, 512);
    (0..count)
        .map(|i| {
            let key = all.item(i)?;
            let (mut code, mut x, mut y) = (0, 0, 0);
            unsafe {
                check((key.table().code)(key.raw(), &mut code), "notExposed")?;
                check((key.table().x)(key.raw(), &mut x), "notExposed")?;
                check((key.table().y)(key.raw(), &mut y), "notExposed")?;
            }
            Ok((code, x, y))
        })
        .collect()
}

#[cfg(test)]
fn falchion_ace(name: &str) -> bool {
    let name = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_uppercase();
    let name = name.strip_prefix("ASUS ").unwrap_or(&name);
    let name = name.strip_suffix(" KEYBOARD").unwrap_or(name);
    // The installed SDK reports ASUS's product code instead of the retail name. Its own
    // log pairs <name>M602</name> with <model>ROG FALCHION ACE</model> for 0B05:1A64.
    matches!(name, "M602" | "ROG FALCHION ACE" | "FALCHION ACE")
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // Balanced for both S_OK and S_FALSE from CoInitializeEx.
        unsafe { CoUninitialize() };
    }
}

struct Session {
    // Rust drops fields in declaration order. Release all COM pointers before
    // uninitializing the apartment, including on early returns.
    sdk: Com<Sdk>,
    _apartment: Apartment,
    controlled: std::cell::Cell<bool>,
}

/// ASUS's keyboard module (AacKbHal_x86.dll and AacKbHal_x64.dll) allocates a
/// 2152-byte log record, never fills in its name and prints it into a 512-character
/// buffer. Leftovers in recycled memory end the process with 0xC0000409. Creating that
/// module alone on the reference PC worked in 1 of 12 starts (x86) and 0 of 24 (x64);
/// with such blocks handed back empty first, 24 of 24 worked on each.
/// Only this worker's own free memory is touched.
fn clear_recycled_memory() {
    const LOG_RECORD: usize = 2152;
    let blocks: Vec<Vec<u8>> = (0..4000)
        .map(|_| std::hint::black_box(vec![0; LOG_RECORD]))
        .collect();
    for (index, block) in blocks.into_iter().enumerate() {
        // A few stay allocated so that Windows keeps the emptied area for reuse.
        if index % 16 == 0 {
            std::mem::forget(block);
        }
    }
}

impl Session {
    /// Load the SDK without taking control of any device.
    fn connect() -> Result<Self, String> {
        if !AuraLighting::is_installed() {
            return Err("sdkMissing".into());
        }
        const MTA: u32 = 0;
        const INPROC_SERVER: u32 = 1;
        if unsafe { CoInitializeEx(null_mut(), MTA) } < 0 {
            return Err("serviceUnavailable".into());
        }
        let apartment = Apartment;
        // Request IAuraSdk2 directly. An SDK lacking explicit ReleaseControl
        // must never be allowed to acquire global control.
        let sdk: Com<Sdk> = unsafe {
            Com::receive(
                |out| CoCreateInstance(&SDK_CLASS, null_mut(), INPROC_SERVER, &SDK2_INTERFACE, out),
                "serviceUnavailable",
            )?
        };
        clear_recycled_memory();
        Ok(Self {
            sdk,
            _apartment: apartment,
            controlled: std::cell::Cell::new(false),
        })
    }

    /// Global effect: every Aura device stops following Armoury Crate until release.
    fn take_control(&self) -> Result<(), String> {
        check(
            unsafe { (self.sdk.table().switch_mode)(self.sdk.raw()) },
            "serviceUnavailable",
        )?;
        self.controlled.set(true);
        Ok(())
    }

    fn devices(&self) -> Result<Vec<Listed>, String> {
        let sdk = &self.sdk;
        let all: Com<Collection<Device>> = unsafe {
            Com::receive(
                |out| (sdk.table().enumerate)(sdk.raw(), DEVICE_FILTER, out),
                "serviceUnavailable",
            )?
        };
        let count = all.count()?;
        if !(0..=256).contains(&count) {
            return Err("serviceUnavailable".into());
        }
        let mut found = Vec::new();
        for index in 0..count {
            let device = Listed::read(all.item(index)?)?;
            // Something without lights cannot be lit.
            if !device.lights.is_empty() {
                found.push(device);
            }
        }
        if found.is_empty() { Err("notExposed".into()) } else { Ok(found) }
    }
}

fn check(result: i32, error: &str) -> Result<(), String> {
    if result == 0 {
        Ok(())
    } else {
        Err(error.into())
    }
}

// Each pointer owns one reference. NonNull also keeps the object !Send and
// !Sync, so it cannot leave the COM worker accidentally.
struct Com<V>(NonNull<*const V>);

impl<V> Com<V> {
    /// The caller must guarantee that a successful call returns a fresh COM
    /// reference with vtable V. All V tables below start with IDispatch.
    unsafe fn receive(call: impl FnOnce(*mut Raw) -> i32, error: &str) -> Result<Self, String> {
        let mut ptr = null_mut();
        check(call(&mut ptr), error)?;
        NonNull::new(ptr.cast())
            .map(Self)
            .ok_or_else(|| error.into())
    }

    fn raw(&self) -> Raw {
        self.0.as_ptr().cast()
    }

    fn table(&self) -> &V {
        // The interface's vtable remains valid while this reference is held.
        unsafe { &**self.0.as_ptr() }
    }
}

impl<V> Drop for Com<V> {
    fn drop(&mut self) {
        unsafe {
            let dispatch = &**self.0.as_ptr().cast::<*const Dispatch>();
            (dispatch.release)(self.raw());
        }
    }
}

impl<V> Com<Collection<V>> {
    fn count(&self) -> Result<i32, String> {
        let mut count = 0;
        check(
            unsafe { (self.table().count)(self.raw(), &mut count) },
            "notExposed",
        )?;
        Ok(count)
    }

    fn item(&self, index: i32) -> Result<Com<V>, String> {
        unsafe {
            Com::receive(
                |out| (self.table().item)(self.raw(), index, out),
                "notExposed",
            )
        }
    }
}

impl Com<Device> {
    fn name(&self) -> Result<String, String> {
        let mut name = null_mut();
        check(
            unsafe { (self.table().name)(self.raw(), &mut name) },
            "notExposed",
        )?;
        if name.is_null() {
            return Err("notExposed".into());
        }
        // BSTR length is in UTF-16 code units, excluding the terminator.
        unsafe {
            let length = SysStringLen(name) as usize;
            let text = String::from_utf16(std::slice::from_raw_parts(name, length));
            SysFreeString(name);
            text.map_err(|_| "notExposed".into())
        }
    }
}

// AuraServiceLib dual-interface layout, verified against the installed x64
// type library. Unused slots preserve the exact binary ordering.
type Raw = *mut c_void;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[repr(C)]
struct Dispatch {
    query: unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32,
    _add_ref: usize,
    release: unsafe extern "system" fn(Raw) -> u32,
    _dispatch: [usize; 4],
}

#[repr(C)]
struct Sdk {
    _base: Dispatch,
    enumerate: unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32,
    switch_mode: unsafe extern "system" fn(Raw) -> i32,
    release_control: unsafe extern "system" fn(Raw, u32) -> i32,
}

#[repr(C)]
struct Collection<V> {
    _base: Dispatch,
    _new_enum: usize,
    count: unsafe extern "system" fn(Raw, *mut i32) -> i32,
    item: unsafe extern "system" fn(Raw, i32, *mut Raw) -> i32,
    _kind: std::marker::PhantomData<V>,
}

#[repr(C)]
struct Device {
    _base: Dispatch,
    lights: unsafe extern "system" fn(Raw, *mut Raw) -> i32,
    device_type: unsafe extern "system" fn(Raw, *mut u32) -> i32,
    name: unsafe extern "system" fn(Raw, *mut *mut u16) -> i32,
    width: unsafe extern "system" fn(Raw, *mut u32) -> i32,
    height: unsafe extern "system" fn(Raw, *mut u32) -> i32,
    apply: unsafe extern "system" fn(Raw) -> i32,
}

#[repr(C)]
struct Keyboard {
    _base: Device,
    _key: usize,
    keys: unsafe extern "system" fn(Raw, *mut Raw) -> i32,
}

#[repr(C)]
struct Key {
    _base: Light,
    _name_and_color: [usize; 3],
    code: unsafe extern "system" fn(Raw, *mut u16) -> i32,
    x: unsafe extern "system" fn(Raw, *mut i32) -> i32,
    y: unsafe extern "system" fn(Raw, *mut i32) -> i32,
}

#[repr(C)]
struct Light {
    _base: Dispatch,
    _get_red: usize,
    put_red: unsafe extern "system" fn(Raw, u8) -> i32,
    _get_green: usize,
    put_green: unsafe extern "system" fn(Raw, u8) -> i32,
    _get_blue: usize,
    put_blue: unsafe extern "system" fn(Raw, u8) -> i32,
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: Raw, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const Guid,
        outer: Raw,
        context: u32,
        iid: *const Guid,
        out: *mut Raw,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetErrorMode(mode: u32) -> u32;
    fn GetCurrentProcess() -> Raw;
    fn TerminateProcess(process: Raw, code: u32) -> i32;
}

#[link(name = "oleaut32")]
unsafe extern "system" {
    fn SysStringLen(value: *const u16) -> u32;
    fn SysFreeString(value: *mut u16);
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: Raw,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        kind: *mut u32,
        data: Raw,
        bytes: *mut u32,
    ) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_model_excludes_related_keyboards() {
        assert!(falchion_ace("ASUS ROG  FALCHION ACE Keyboard"));
        assert!(falchion_ace("ROG Falchion Ace"));
        assert!(falchion_ace("M602"));
        for other in [
            "ROG Falchion",
            "ROG Falchion Ace HFX",
            "Falchion Ace 75 HE",
            "ROG Falchion RX",
            "M601",
            "M6020",
        ] {
            assert!(!falchion_ace(other));
        }
    }

    #[test]
    fn brightness_and_invalid_input_never_require_takeover() {
        assert_eq!(channels("#FF0080", 50).unwrap(), [128, 0, 64]);
        assert_eq!(channels("#0a3Cff", 100).unwrap(), [10, 60, 255]);
        assert_eq!(channels("#FFFFFF", 0).unwrap(), [0; 3]);
        let mut sdk = AuraLighting::default();
        assert_eq!(sdk.apply("#50E6A2", 100).unwrap_err(), "notExposed");
        for (color, brightness) in [
            ("#123456", 101),
            ("#+12345", 100),
            ("123456", 50),
            ("#1234zz", 10),
        ] {
            assert_eq!(sdk.apply(color, brightness).unwrap_err(), "invalidValues");
            assert!(sdk.session.is_none());
        }
        sdk.release().unwrap();
    }

    #[test]
    fn a_frame_is_read_whole_or_not_at_all() {
        assert_eq!(lights("FF000000ff7f").unwrap(), [[255, 0, 0], [0, 255, 127]]);
        assert!(lights("").unwrap().is_empty());
        assert!(["FF00", "GG0000", "+10000"].iter().all(|f| lights(f).is_err()));
        // Painting never takes control on its own.
        let mut sdk = AuraLighting::default();
        assert_eq!(sdk.paint(&[]).unwrap_err(), "invalidValues");
        assert!(sdk.session.is_none());
    }

    #[test]
    fn passive_registration_check() {
        println!(
            "ASUS SDK registration present: {}",
            AuraLighting::is_installed()
        );
    }

    /// The read-only half of a takeover. SwitchMode is never called.
    #[test]
    #[ignore = "requires the ASUS Aura SDK; the first listing can take two minutes"]
    fn live_enumeration_without_control() {
        let start = std::time::Instant::now();
        let session = Session::connect().expect("SDK available");
        let found: Vec<AuraDevice> = session.devices().unwrap().into_iter().map(|d| d.info).collect();
        println!("{found:?} after {:?}", start.elapsed());
        assert!(found.iter().any(|d| falchion_ace(&d.name)));
    }
}
