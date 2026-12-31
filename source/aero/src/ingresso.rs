//! Tasti veri di Windows: invio, ascolto dei pulsanti del mouse e guardia contro i tasti rimasti premuti.

use crate::hid;
use crate::macros::{PULSANTI, Passo, Uscita};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;

pub const GUARDIA: &str = "--macro-guard";
/// Il segno sui tasti e sui clic mandati da Aero: serve a riconoscerli quando tornano indietro.
pub const SEGNO: usize = 0xa3e0;
pub const ARRESTO: i32 = 0xa30e;

fn invia(clic: bool, v: i32, giu: bool) -> Result<(), String> {
    let i = if clic {
        let f = match (v, giu) {
            (1, true) => MOUSEEVENTF_LEFTDOWN,
            (1, false) => MOUSEEVENTF_LEFTUP,
            (2, true) => MOUSEEVENTF_RIGHTDOWN,
            (2, false) => MOUSEEVENTF_RIGHTUP,
            (3, true) => MOUSEEVENTF_MIDDLEDOWN,
            (3, false) => MOUSEEVENTF_MIDDLEUP,
            (_, true) => MOUSEEVENTF_XDOWN,
            (_, false) => MOUSEEVENTF_XUP,
        };
        INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, mouseData: if v >= 4 { (v - 3) as u32 } else { 0 }, dwExtraInfo: SEGNO, ..Default::default() } } }
    } else {
        let esteso = matches!(v, 0x21..=0x28 | 0x2d | 0x2e | 0x5b | 0x5c | 0x6f | 0xa3 | 0xa5);
        let mut f = if giu { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
        if esteso {
            f |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(v as u16), dwFlags: f, dwExtraInfo: SEGNO, ..Default::default() } } }
    };
    if unsafe { SendInput(&[i], size_of::<INPUT>() as i32) } == 1 { Ok(()) } else { Err("InputRejected".into()) }
}

/// Un secondo processo minuscolo che sa quali tasti sono premuti: se Aero muore, li rilascia lui.
pub struct Guardia {
    figlio: Child,
    voce: ChildStdin,
}

impl Guardia {
    pub fn avvia() -> Result<Self, String> {
        let mut figlio = std::env::current_exe()
            .and_then(|exe| Command::new(exe).arg(GUARDIA).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn())
            .map_err(|_| "GuardUnavailable")?;
        let voce = figlio.stdin.take().ok_or("GuardUnavailable")?;
        Ok(Self { figlio, voce })
    }
    fn elenco(&mut self, tenuti: &HashSet<(bool, i32)>) -> Result<(), String> {
        let t: Vec<String> = tenuti.iter().map(|(c, v)| format!("{}{v}", if *c { 'M' } else { 'K' })).collect();
        writeln!(self.voce, "{}", t.join(",")).and_then(|_| self.voce.flush()).map_err(|_| "GuardUnavailable".into())
    }
}
impl Drop for Guardia {
    fn drop(&mut self) {
        let _ = writeln!(self.voce, "fine");
        let _ = self.voce.flush();
        let _ = self.figlio.try_wait();
    }
}

fn leggi_elenco(riga: &str) -> Vec<(bool, i32)> {
    riga.split(',')
        .filter_map(|t| {
            let v: i32 = t.get(1..)?.parse().ok()?;
            match t.as_bytes()[0] {
                b'K' if (8..=254).contains(&v) => Some((false, v)),
                b'M' if (1..=5).contains(&v) => Some((true, v)),
                _ => None,
            }
        })
        .collect()
}

pub fn fai_la_guardia() {
    let mut tenuti = vec![];
    for riga in std::io::stdin().lock().lines().map_while(Result::ok) {
        if riga == "fine" {
            return;
        }
        tenuti = leggi_elenco(&riga);
    }
    for (c, v) in tenuti {
        let _ = invia(c, v, false);
    }
}

pub struct UscitaWindows {
    guardia: Guardia,
    tenuti: HashSet<(bool, i32)>,
    prestati: HashSet<(bool, i32)>,
}
impl UscitaWindows {
    pub fn nuova() -> Result<Self, String> {
        Ok(Self { guardia: Guardia::avvia()?, tenuti: HashSet::new(), prestati: HashSet::new() })
    }
}
impl Uscita for UscitaWindows {
    fn applica(&mut self, p: Passo) -> Result<(), String> {
        let k = (p.kind.clic(), p.value);
        if p.kind.giu() {
            if self.tenuti.contains(&k) || self.prestati.contains(&k) {
                return Ok(());
            }
            // Un tasto che la persona sta già premendo non si tocca.
            let vk = if k.0 { [0, 1, 2, 4, 5, 6][p.value as usize] } else { p.value };
            if unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 != 0 {
                self.prestati.insert(k);
                return Ok(());
            }
            self.tenuti.insert(k);
            let e = self.guardia.elenco(&self.tenuti).and_then(|_| invia(k.0, k.1, true));
            if e.is_err() {
                self.tenuti.remove(&k);
            }
            e
        } else {
            if self.prestati.remove(&k) || !self.tenuti.contains(&k) {
                return Ok(());
            }
            invia(k.0, k.1, false)?;
            self.tenuti.remove(&k);
            self.guardia.elenco(&self.tenuti)
        }
    }
    fn rilascia(&mut self) {
        if self.tenuti.is_empty() && self.prestati.is_empty() {
            return;
        }
        self.tenuti.retain(|k| invia(k.0, k.1, false).is_err());
        self.prestati.clear();
        let _ = self.guardia.elenco(&self.tenuti);
    }
}

/// Ascolta i pulsanti di tutti i mouse, anche fuori da Aero, solo quando le assegnazioni sono attive.
pub struct Ascolto {
    finestra: HWND,
    identita: HashMap<isize, String>,
    pub scorciatoia: bool,
}

impl Ascolto {
    pub fn nuovo(finestra: HWND) -> Result<Self, String> {
        let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY, hwndTarget: finestra };
        unsafe { RegisterRawInputDevices(&[d], size_of::<RAWINPUTDEVICE>() as u32) }.map_err(|_| "RawInputUnavailable")?;
        // Ctrl Alt Esc: la Pausa non c'è sulle tastiere piccole come la Falchion.
        let scorciatoia = unsafe { RegisterHotKey(Some(finestra), ARRESTO, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x1B) }.is_ok();
        Ok(Self { finestra, identita: HashMap::new(), scorciatoia })
    }
    pub fn dimentica(&mut self, h: isize) {
        self.identita.remove(&h);
    }
    /// Contenitore del mouse, pulsante e verso. Gli eventi generati da Aero si ignorano.
    pub fn eventi(&mut self, l: LPARAM) -> Vec<(String, &'static str, bool)> {
        let mut r = RAWINPUT::default();
        let mut n = size_of::<RAWINPUT>() as u32;
        let letti = unsafe { GetRawInputData(HRAWINPUT(l.0 as _), RID_INPUT, Some((&raw mut r).cast()), &mut n, size_of::<RAWINPUTHEADER>() as u32) };
        if letti == u32::MAX || r.header.dwType != RIM_TYPEMOUSE.0 || r.header.hDevice.is_invalid() {
            return vec![];
        }
        let m = unsafe { r.data.mouse };
        let f = unsafe { m.Anonymous.Anonymous.usButtonFlags };
        if m.ulExtraInformation as usize == SEGNO || f & 0x3ff == 0 {
            return vec![];
        }
        let chi = self.identita.entry(r.header.hDevice.0 as isize).or_insert_with(|| contenitore(r.header.hDevice).unwrap_or_default()).clone();
        if chi.is_empty() {
            return vec![];
        }
        (0..5).flat_map(|i| [(f & (1 << (2 * i)) != 0, i, true), (f & (2 << (2 * i)) != 0, i, false)]).filter(|e| e.0).map(|(_, i, g)| (chi.clone(), PULSANTI[i], g)).collect()
    }
}
impl Drop for Ascolto {
    fn drop(&mut self) {
        let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_REMOVE, hwndTarget: HWND::default() };
        unsafe {
            let _ = UnregisterHotKey(Some(self.finestra), ARRESTO);
            let _ = RegisterRawInputDevices(&[d], size_of::<RAWINPUTDEVICE>() as u32);
        }
    }
}

fn contenitore(h: HANDLE) -> Option<String> {
    let mut n = 0;
    unsafe { GetRawInputDeviceInfoW(Some(h), RIDI_DEVICENAME, None, &mut n) };
    if n == 0 || n > 4096 {
        return None;
    }
    let mut b = vec![0u16; n as usize + 1];
    if unsafe { GetRawInputDeviceInfoW(Some(h), RIDI_DEVICENAME, Some(b.as_mut_ptr().cast()), &mut n) } == u32::MAX {
        return None;
    }
    let p = String::from_utf16_lossy(&b).trim_end_matches('\0').to_owned();
    hid::container_id(&istanza(&p)?)
}
/// `\\?\HID#VID_…#7&…#{guid}` diventa `HID\VID_…\7&…`.
fn istanza(p: &str) -> Option<String> {
    let p = p.strip_prefix(r"\\?\")?;
    Some(p[..p.rfind("#{")?].replace('#', "\\"))
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn elenco_della_guardia_e_percorsi() {
        assert_eq!(leggi_elenco("K65,M1,K7,M6,X3,K,,K254"), [(false, 65), (true, 1), (false, 254)]);
        assert_eq!(istanza(r"\\?\HID#VID_046D&PID_C54D&MI_00#8&1f&0&0000#{378de44c}").as_deref(), Some(r"HID\VID_046D&PID_C54D&MI_00\8&1f&0&0000"));
        assert_eq!(istanza("altro"), None);
    }
}
