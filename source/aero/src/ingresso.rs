//! Tasti veri di Windows: invio, ascolto dei pulsanti del mouse e guardia contro i tasti rimasti premuti.

use crate::hid;
use crate::macros::{PULSANTI, Passo, Uscita};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use windows::Win32::Foundation::{HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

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

/// Un pulsante premuto o lasciato: il contenitore del mouse, quale, e se è giù.
pub type Pulsante = (String, &'static str, bool);

/// Ascolta i pulsanti di tutti i mouse, anche fuori da Aero, solo quando le assegnazioni sono attive.
///
/// Windows non sa mandare solo i pulsanti: insieme arriva ogni movimento, fino a ottomila al secondo, anche durante un
/// gioco. Un filo a parte li prende a mucchi, li butta e sveglia la finestra solo per un pulsante vero.
pub struct Ascolto {
    finestra: HWND,
    pub scorciatoia: bool,
    ferma: OwnedHandle,
    filo: Option<std::thread::JoinHandle<()>>,
    eventi: Receiver<Pulsante>,
}

/// Ogni quanto si svuota il mucchio mentre il mouse corre. Un clic da fermo passa subito.
const RIPOSO: Duration = Duration::from_millis(2);

impl Ascolto {
    pub fn nuovo(finestra: HWND, avvisa: impl Fn() + Send + 'static) -> Result<Self, String> {
        let no = |_| "RawInputUnavailable".to_string();
        let e = unsafe { CreateEventW(None, true, false, None) }.map_err(|e| no(e.to_string()))?;
        let ferma = unsafe { OwnedHandle::from_raw_handle(e.0) };
        let basta = ferma.try_clone().map_err(|e| no(e.to_string()))?;
        let (manda, eventi) = channel();
        let (pronto, attendi) = channel();
        let filo = std::thread::Builder::new().name("Aero pulsanti".into()).spawn(move || ascolta(&basta, &manda, &avvisa, &pronto)).map_err(|e| no(e.to_string()))?;
        if attendi.recv() != Ok(true) {
            return Err("RawInputUnavailable".into());
        }
        // Ctrl Alt Esc: la Pausa non c'è sulle tastiere piccole come la Falchion.
        let scorciatoia = unsafe { RegisterHotKey(Some(finestra), ARRESTO, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x1B) }.is_ok();
        Ok(Self { finestra, scorciatoia, ferma, filo: Some(filo), eventi })
    }
    /// Ciò che è successo dall'ultima volta, in ordine.
    pub fn eventi(&self) -> Vec<Pulsante> {
        self.eventi.try_iter().collect()
    }
}
impl Drop for Ascolto {
    fn drop(&mut self) {
        unsafe {
            let _ = UnregisterHotKey(Some(self.finestra), ARRESTO);
            let _ = SetEvent(HANDLE(self.ferma.as_raw_handle()));
        }
        if let Some(f) = self.filo.take() {
            let _ = f.join();
        }
    }
}

/// Quanti pacchetti sono passati: serve solo alle prove.
#[cfg(test)]
static PASSATI: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// E quante volte il filo si è svegliato.
#[cfg(test)]
static GIRI: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn ascolta(basta: &OwnedHandle, manda: &Sender<Pulsante>, avvisa: &dyn Fn(), pronto: &Sender<bool>) {
    let registra = |f: RAWINPUTDEVICE_FLAGS, h: HWND| unsafe { RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: f, hwndTarget: h }], size_of::<RAWINPUTDEVICE>() as u32) };
    // Una finestra che non si vede e riceve solo messaggi.
    let Ok(io) = (unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) }) else { return };
    let ok = registra(RIDEV_INPUTSINK | RIDEV_DEVNOTIFY, io).is_ok();
    let _ = pronto.send(ok);
    if !ok {
        let _ = unsafe { DestroyWindow(io) };
        return;
    }
    let mut identita: HashMap<isize, String> = HashMap::new();
    // Il mucchio va allineato a otto byte, come chiede Windows.
    let mut mucchio = vec![0u64; 2048];
    let fermo = |ms| unsafe { WaitForSingleObject(HANDLE(basta.as_raw_handle()), ms) } == WAIT_OBJECT_0;
    let mut corre = false;
    loop {
        // Finché il mouse corre si torna a guardare dopo un attimo; se no si dorme. Si aspettano solo messaggi nuovi: di quelli
        // già presi a mucchi Windows continua a dire che ci sono. Il decimo di secondo è una rete, se ne sfuggisse uno.
        // Uno sguardo dopo ogni risveglio, anche se non c'era niente: Windows sveglia pure per i movimenti che poi raggruppa.
        let svegliato = if corre {
            std::thread::sleep(RIPOSO);
            false
        } else {
            unsafe { MsgWaitForMultipleObjectsEx(Some(&[HANDLE(basta.as_raw_handle())]), 100, QS_RAWINPUT | QS_POSTMESSAGE | QS_SENDMESSAGE, MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS(0)) }.0 == 1
        };
        if fermo(0) {
            break;
        }
        // I movimenti si prendono dopo, a mucchi: qui passano gli altri messaggi, come un mouse che si stacca.
        let mut m = MSG::default();
        for (da, a) in [(0, WM_INPUT - 1), (WM_INPUT + 1, u32::MAX)] {
            while unsafe { PeekMessageW(&mut m, None, da, a, PM_REMOVE) }.as_bool() {
                if m.message == WM_INPUT_DEVICE_CHANGE {
                    identita.remove(&m.lParam.0);
                }
                unsafe { DispatchMessageW(&m) };
            }
        }
        #[cfg(test)]
        GIRI.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut nuovi = false;
        corre = svegliato;
        loop {
            let mut n = (mucchio.len() * 8) as u32;
            let quanti = unsafe { GetRawInputBuffer(Some(mucchio.as_mut_ptr().cast()), &mut n, size_of::<RAWINPUTHEADER>() as u32) };
            if quanti == 0 || quanti == u32::MAX {
                break;
            }
            corre = true;
            let mut p = mucchio.as_ptr().cast::<RAWINPUT>();
            for _ in 0..quanti {
                // Ogni pacchetto dice quanto è lungo, e il successivo comincia al multiplo di otto dopo.
                let r = unsafe { &*p };
                #[cfg(test)]
                PASSATI.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                for e in pulsanti(r, &mut identita) {
                    nuovi |= manda.send(e).is_ok();
                }
                p = unsafe { p.byte_add((r.header.dwSize as usize).next_multiple_of(8)) };
            }
        }
        if nuovi {
            avvisa();
        }
    }
    unsafe {
        let _ = registra(RIDEV_REMOVE, HWND::default());
        let _ = DestroyWindow(io);
    }
}
/// I pulsanti di un pacchetto. Gli eventi generati da Aero si ignorano, e i movimenti non costano altro.
fn pulsanti(r: &RAWINPUT, identita: &mut HashMap<isize, String>) -> Vec<Pulsante> {
    if r.header.dwType != RIM_TYPEMOUSE.0 || r.header.hDevice.is_invalid() {
        return vec![];
    }
    let m = unsafe { r.data.mouse };
    let f = unsafe { m.Anonymous.Anonymous.usButtonFlags };
    if m.ulExtraInformation as usize == SEGNO || f & 0x3ff == 0 {
        return vec![];
    }
    let chi = identita.entry(r.header.hDevice.0 as isize).or_insert_with(|| contenitore(r.header.hDevice).unwrap_or_default()).clone();
    if chi.is_empty() {
        return vec![];
    }
    (0..5).flat_map(|i| [(f & (1 << (2 * i)) != 0, i, true), (f & (2 << (2 * i)) != 0, i, false)]).filter(|e| e.0).map(|(_, i, g)| (chi.clone(), PULSANTI[i], g)).collect()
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
    /// Un mouse da 4000 movimenti al secondo si ascolta con pochissimo lavoro, e chi aspetta un pulsante non viene svegliato.
    /// I movimenti sono di zero punti: il puntatore di chi usa il PC non si sposta.
    #[test]
    fn i_movimenti_non_svegliano_e_costano_poco() {
        use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::GetThreadTimes;
        let sveglie = std::sync::Arc::new(AtomicU32::new(0));
        let s = sveglie.clone();
        let a = Ascolto::nuovo(HWND::default(), move || { s.fetch_add(1, Relaxed); }).unwrap();
        let costo = || {
            let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
            unsafe { GetThreadTimes(HANDLE(a.filo.as_ref().unwrap().as_raw_handle()), &mut c, &mut e, &mut k, &mut u).unwrap() };
            f64::from(k.dwLowDateTime + u.dwLowDateTime) / 10_000.
        };
        let (prima, da, t) = (costo(), PASSATI.load(Relaxed), std::time::Instant::now());
        let mossa = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: MOUSEEVENTF_MOVE, dwExtraInfo: SEGNO, ..Default::default() } } };
        for i in 0..4000u32 {
            while t.elapsed() < Duration::from_micros(u64::from(i) * 250) {
                std::hint::spin_loop();
            }
            unsafe { SendInput(&[mossa], size_of::<INPUT>() as i32) };
        }
        std::thread::sleep(Duration::from_millis(30));
        let (visti, ms) = (PASSATI.load(Relaxed) - da, costo() - prima);
        println!("{visti} movimenti in {:.2} s: {ms:.0} ms di processore", t.elapsed().as_secs_f32());
        // A chi ascolta da dietro Windows 11 raggruppa già i movimenti, e ne passa almeno cento al secondo.
        assert!(visti >= 50, "i movimenti arrivano: {visti}");
        // Chi usa il PC può aver cliccato davvero: ogni risveglio deve avere il suo pulsante.
        let (sveglie, clic) = (sveglie.load(Relaxed) as usize, a.eventi().len());
        assert!(sveglie <= clic, "{sveglie} risvegli per {clic} pulsanti");
        assert!(ms < 60., "{ms} ms per un secondo di movimento");
        // Fermo il mouse, il filo dorme: solo la rete di sicurezza. Chi usa il PC può averlo mosso, e allora non conta.
        let (da, prima) = (PASSATI.load(Relaxed), GIRI.load(Relaxed));
        std::thread::sleep(Duration::from_millis(500));
        if PASSATI.load(Relaxed) == da {
            assert!(GIRI.load(Relaxed) - prima < 12, "gira a vuoto: {}", GIRI.load(Relaxed) - prima);
        }
        let t = std::time::Instant::now();
        drop(a);
        assert!(t.elapsed() < Duration::from_millis(300), "si ferma subito");
    }
    /// Un pacchetto con due pulsanti dà due eventi, uno di Aero o un movimento nessuno.
    #[test]
    fn i_pulsanti_si_leggono_dal_pacchetto() {
        let mut chi = HashMap::from([(7isize, "mio".to_string())]);
        let mut r = RAWINPUT::default();
        (r.header.dwType, r.header.hDevice) = (RIM_TYPEMOUSE.0, HANDLE(7 as _));
        assert!(pulsanti(&r, &mut chi).is_empty());
        r.data.mouse.Anonymous.Anonymous.usButtonFlags = 0x40 | 0x200;
        assert_eq!(pulsanti(&r, &mut chi), [("mio".into(), "back", true), ("mio".into(), "forward", false)]);
        r.data.mouse.ulExtraInformation = SEGNO as u32;
        assert!(pulsanti(&r, &mut chi).is_empty());
    }
    #[test]
    fn elenco_della_guardia_e_percorsi() {
        assert_eq!(leggi_elenco("K65,M1,K7,M6,X3,K,,K254"), [(false, 65), (true, 1), (false, 254)]);
        assert_eq!(istanza(r"\\?\HID#VID_046D&PID_C54D&MI_00#8&1f&0&0000#{378de44c}").as_deref(), Some(r"HID\VID_046D&PID_C54D&MI_00\8&1f&0&0000"));
        assert_eq!(istanza("altro"), None);
    }
}
