//! La finestra di Windows: messaggi, vassoio, tema di sistema, ed esecuzione degli effetti.

use crate::accesso::{self, Mani, Primo};
use crate::app::{App, Cosa, Effetto};
use crate::gfx::{Tela, salva_png};
use crate::ingresso::{ARRESTO, Ascolto, UscitaWindows};
use crate::lingue::{self, errore, t};
use crate::luci::{Lavoro, Luci};
use crate::macros::{Esecutore, Macro, Modo};
use crate::motore::{Comando, Maniglia};
use crate::preferenze::Preferenze;
use crate::sistema::{self, wide};
use crate::tema::{self, Colore, EDIZIONI, Tema};
use crate::ui::*;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const NOVITA: u32 = WM_APP + 1;
/// Un programma da chiudere non si è lasciato toccare: la prossima volta serve l'amministratore.
const NEGATA: u32 = WM_APP + 9;
/// Finito di bloccare o sbloccare un programma; il primo numero dice se è andata: 0 sì, 1 no, 2 permesso negato.
const BLOCCATO: u32 = WM_APP + 21;
const PERMESSI: u32 = WM_APP + 22;
const VASSOIO: u32 = WM_APP + 2;
const RIAPRI: u32 = WM_APP + 3;
const MACRO_FERMA: u32 = WM_APP + 4;
/// È venuta in primo piano un'altra finestra.
const DAVANTI: u32 = WM_APP + 10;
const PULSANTI: u32 = WM_APP + 11;
/// La finestra da avvisare: Windows chiama una funzione sola, senza dirle di chi è.
static DA_AVVISARE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
const T_CERCA: usize = 1;
const T_SVEGLIA: usize = 2;
const T_LUCI: usize = 3;
const T_SCALDA: usize = 5;
pub struct Avvio {
    pub tempi: Option<(PathBuf, Vec<(f64, u32, f64, bool)>)>,
    /// Nelle misure: come se lo schermo andasse a questa velocità.
    pub finti_hz: Option<u32>,
    pub dati: PathBuf,
    pub verticale: bool,
    pub sola_lettura: bool,
    /// Prove: la tastiera accetta scritture temporanee anche se il mouse resta intoccabile.
    pub tastiera_viva: bool,
    pub foto: Option<PathBuf>,
    pub separata: bool,
    /// Avviata da Windows all'accesso, non dalla persona.
    pub all_accesso: bool,
}

/// Il pulsante che Windows deve riconoscere come "ingrandisci".
const INGRANDISCI: crate::ui::Id = crate::ui::idn("finestra", 1);

struct Finestra {
    hwnd: HWND,
    tela: Option<Tela>,
    /// Ogni quanti millisecondi si ridisegna lo sfondo in movimento; zero quando è fermo.
    /// Lo sfondo si sta muovendo.
    muove: bool,
    metronomo: Option<crate::metronomo::Metronomo>,
    /// Quanti millisecondi di lavoro chiede un'immagine, in media, e ogni quanti passi dello schermo se ne fa una.
    finti_hz: Option<u32>,
    costo: f32,
    ogni: u32,
    /// Gli stessi due numeri per le sole anteprime in movimento.
    lieve: (f32, u32),
    /// Solo nelle prove: quando è uscita ogni immagine, a che passo dello schermo, quanto è costata, e se era in movimento.
    tempi: Option<(PathBuf, Vec<(f64, u32, f64, bool)>)>,
    /// Immagini al secondo dello schermo, e quante volte si è rifatta la sola tastiera.
    hz: u32,
    /// Misura e numero di pagine già preparate.
    scaldate: ((u32, u32), usize),
    s: Stato,
    app: App,
    mouse: Maniglia,
    luci: Luci,
    misure: crate::misure::Misure,
    aggiorna: std::sync::Arc<std::sync::Mutex<crate::aggiorna::Stato>>,
    /// Quando si guarda da soli se c'è una versione nuova, nell'orologio della finestra.
    prossimo_controllo: f64,
    /// Alla chiusura si riparte con la versione appena installata.
    riavvia: bool,
    macro_: Option<(Esecutore<UscitaWindows>, Ascolto)>,
    /// L\'ultimo tentativo di accendere le assegnazioni è andato male: non si insiste a ogni novità.
    prova: Option<Esecutore<UscitaWindows>>,
    dati: PathBuf,
    isolata: bool,
    /// Le ventole della scheda madre, attraverso l'Aero coi permessi.
    ventole: crate::ventole::Maniglia,
    chiude: bool,
    vassoio: bool,
    segue: bool,
    /// Il puntatore si è mosso, o la rotella ha girato, dopo l'ultima immagine: se ne tiene conto una volta per immagine.
    /// Un mouse da gioco manda fino a ottomila messaggi al secondo: disegnare a ognuno bloccava tutto.
    mosso: bool,
    rotella: Option<(f32, bool)>,
    /// Quando si è disegnata la pagina sul suo foglio.
    foglio_da: f64,
    /// L'ultima immagine ha rifatto solo una zona: quando tutto si ferma se ne fa una intera, per sicurezza.
    a_zone: bool,
    zone: crate::ui::Zone,
    /// Chi chiede l'immagine è il ritmo dello schermo, non un clic o una notizia: può bastare una zona.
    in_ritmo: bool,
    /// "Dimensioni del testo" di Windows, da 1 a 2,25.
    testo: f32,
    surrogato: u16,
    lettori: Option<accesskit_windows::Adapter>,
    richieste: Receiver<(Id, Azione)>,
    /// Avvisi per i lettori di schermo: partono solo quando la finestra è libera di rispondere.
    annunci: Vec<accesskit_windows::QueuedEvents>,
    contrasto: Option<Tema>,
    foto: Option<PathBuf>,
}

thread_local! {
    static F: RefCell<Option<Finestra>> = const { RefCell::new(None) };
    /// Messaggi arrivati mentre la finestra era già al lavoro.
    static CODA: RefCell<VecDeque<(u32, WPARAM, LPARAM)>> = const { RefCell::new(VecDeque::new()) };
    static RIPRESA: Cell<u32> = const { Cell::new(0) };
    /// L'installatore chiede ad Aero di uscire davvero, anche se di solito resta vicino all'orologio.
    static SPEGNI: Cell<u32> = const { Cell::new(0) };
}

/// Maniglia della finestra che può viaggiare fra i thread, solo per inviare messaggi.
#[derive(Clone, Copy)]
struct Campanello(isize);
impl Campanello {
    fn suona(self, m: u32) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as _)), m, WPARAM(0), LPARAM(0));
        }
    }
}

/// Fa fare una cosa a chi ha i permessi di amministratore e aspetta che finisca. Nulla se il permesso non arriva.
fn da_amministratore(hwnd: isize, cosa: &str) -> Option<u32> {
    Some(crate::permessi::avvia(hwnd, cosa)?.esito(120).unwrap_or(1))
}

/// Windows lo dice da solo quando cambia il programma davanti: non serve guardare di continuo.
unsafe extern "system" fn cambia_davanti(_: windows::Win32::UI::Accessibility::HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    Campanello(DA_AVVISARE.load(std::sync::atomic::Ordering::Relaxed)).suona(DAVANTI);
}

fn con<R>(f: impl FnOnce(&mut Finestra) -> R) -> Option<R> {
    F.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.as_mut().map(f)))
}

pub fn apri(a: Avvio) -> Result<i32, String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Un solo Aero per volta, anche rispetto alle versioni precedenti.
        let evento = CreateEventW(None, false, false, w!("Local\\AeroHub.Restore")).map_err(|e| e.message())?;
        if !a.separata {
            CreateMutexW(None, true, w!("Local\\AeroHub.Superlight2")).map_err(|e| e.message())?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = SetEvent(evento);
                return Ok(0);
            }
        }
        let ist: HINSTANCE = GetModuleHandleW(None).map_err(|e| e.message())?.into();
        let icona = LoadImageW(Some(ist), PCWSTR(1 as _), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE).map(|h| HICON(h.0)).unwrap_or_default();
        let classe = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(procedura),
            hInstance: ist,
            hIcon: icona,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("AeroFinestra"),
            ..Default::default()
        };
        RegisterClassExW(&classe);
        RIPRESA.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        SPEGNI.set(RegisterWindowMessageW(w!("Aero.Spegni")));

        // Senza preferenze è il primo avvio: si parte in inglese, e la lingua si sceglie nel benvenuto.
        // Le prove partono da dati vuoti ma non sono un primo avvio: restano come sono sempre state.
        let nuovo = !a.dati.join("settings.json").exists() && !(a.separata || a.verticale || a.sola_lettura);
        let mut pref = Preferenze::carica(&a.dati.join("settings.json"));
        if nuovo {
            pref.language = "en".into();
        }
        lingue::scegli(&pref.language);
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW, w!("AeroFinestra"), w!("Aero"), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 1080, 720, None, None, Some(ist), None,
        )
        .map_err(|e| e.message())?;
        posiziona(hwnd, a.verticale)?;
        let intera = !a.verticale && pref.window.is_some_and(|w| rimetti(hwnd, w));
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyTopHeight: 1, ..Default::default() });

        let c = Campanello(hwnd.0 as isize);
        let (manda, richieste) = channel();
        let lettori = accesskit_windows::Adapter::new(hwnd, false, Mani(manda, Box::new(move || c.suona(NOVITA))));
        let mouse = Maniglia::avvia(a.dati.clone(), a.sola_lettura, move || c.suona(NOVITA));
        let luci = Luci::avvia(a.dati.clone(), a.sola_lettura && !a.tastiera_viva, move || c.suona(NOVITA));
        luci.manda(Lavoro::Cerca);
        let misure = crate::misure::Misure::avvia(move || c.suona(NOVITA));
        let nascosta = a.all_accesso && pref.start_minimized && !a.verticale && a.foto.is_none();
        let nel_vassoio = nascosta && pref.minimize_tray;
        let mut f = Finestra {
            hwnd, tela: None, muove: false, metronomo: crate::metronomo::Metronomo::nuovo(), finti_hz: a.finti_hz, costo: 2., ogni: 1, lieve: (4., 2), tempi: a.tempi, hz: 60, scaldate: ((0, 0), 0), s: Stato::default(), app: { let mut app = App::nuova(a.dati.clone(), pref); app.benvenuto = nuovo; app.novita = !nuovo && !(a.separata || a.verticale || a.sola_lettura) && app.pref.seen_version != crate::novita::DI; app }, mouse, luci, misure, aggiorna: Default::default(), prossimo_controllo: crate::luci::orologio() * 1000. + 20_000., riavvia: false, macro_: None, prova: None, dati: a.dati, ventole: Default::default(), isolata: a.separata || a.verticale || a.sola_lettura,
            chiude: false, vassoio: false, segue: false, mosso: false, rotella: None, foglio_da: 0., a_zone: false, zone: Default::default(), in_ritmo: false, testo: sistema::testo_di_windows(), surrogato: 0, lettori: Some(lettori), richieste, annunci: vec![], contrasto: None, foto: a.foto,
        };
        if !f.isolata {
            f.applica_tastiera();
            if !f.app.pref.armoury_read {
                f.app.leggi_armoury(crate::migra::tastiera_di_armoury());
            }
            crate::blocchi::applica(&f.app.pref);
            // Un aggiornamento che non si è potuto mettere: lo si dice alla prima occasione, una volta sola.
            let errore = f.dati.join("aggiornamento-errore.txt");
            if let Ok(e) = std::fs::read_to_string(&errore) {
                let _ = std::fs::remove_file(errore);
                f.app.avvisa(crate::luci::orologio() * 1000., t(if e.starts_with("agg") { &e } else { "aggErrore" }), true);
            }
        }
        f.aggiorna_sistema();
        if !nascosta {
            f.crea_tela();
            f.fotogramma(Evento::Nessuno);
        }
        f.aggiorna_vassoio(nel_vassoio);
        F.with(|x| *x.borrow_mut() = Some(f));
        // Dopo un aggiornamento l'avvio con Windows deve puntare a questa copia, non alla vecchia.
        if !(a.separata || a.verticale || a.sola_lettura) && con(|f| f.app.pref.start_windows) == Some(true) {
            let _ = sistema::avvio_con_windows(true);
        }
        DA_AVVISARE.store(hwnd.0 as isize, std::sync::atomic::Ordering::Relaxed);
        if !(a.separata || a.verticale || a.sola_lettura) {
            let _ = windows::Win32::UI::Accessibility::SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(cambia_davanti), 0, 0, WINEVENT_OUTOFCONTEXT);
        }
        con(|f| f.leggi_hz());
        SetTimer(Some(hwnd), T_LUCI, 30_000, None);
        SetTimer(Some(hwnd), T_SCALDA, 250, None);
        if !nel_vassoio {
            let _ = ShowWindow(hwnd, if nascosta { SW_SHOWMINNOACTIVE } else if a.verticale { SW_SHOWNOACTIVATE } else if intera { SW_SHOWMAXIMIZED } else { SW_SHOW });
        } else {
            con(|f| f.mouse.manda(Comando::Visibile(false)));
        }
        std::thread::spawn({
            let e = evento.0 as isize;
            move || {
                while WaitForSingleObject(HANDLE(e as _), INFINITE) == WAIT_OBJECT_0 {
                    c.suona(RIAPRI);
                }
            }
        });
        let codice = ciclo();
        if let Some(mut f) = F.with(|x| x.borrow_mut().take()) {
            f.macro_ = None;
            f.prova = None;
            f.luci.chiudi();
            f.mouse.chiudi();
            if let Some((dove, v)) = f.tempi.take() {
                let righe: Vec<String> = v.iter().map(|(t, p, c, m)| format!("{t:.3} {p} {c:.3} {}", u8::from(*m))).collect();
                let _ = std::fs::write(dove, format!("{} 0 0 0\n{}", f.hz, righe.join("\n")));
            }
            // La versione scaricata prende il posto di questa solo adesso, a lavoro finito.
            let pronta = match &*f.aggiorna.lock().unwrap() {
                crate::aggiorna::Stato::Pronta(n) => Some(n.clone()),
                _ => None,
            };
            if let (Some(n), Ok(io), false) = (pronta, std::env::current_exe(), f.isolata) {
                let fatto = crate::aggiorna::installa(&f.dati, &n, &io);
                if f.riavvia {
                    // La nuova aspetta che questa sia davvero uscita: di Aero ce n'è una per volta.
                    let _ = std::process::Command::new(&io).args(["--dopo", &std::process::id().to_string()]).spawn();
                }
                if let Err(e) = fatto {
                    let _ = sistema::scrivi_file(&f.dati.join("aggiornamento-errore.txt"), e.as_bytes());
                }
            }
        }
        Ok(codice)
    }
}

/// Ogni quanto si rifà ciò che si muove da solo: sessanta immagini al secondo, regolari.
/// L'ora da mostrare, dopo `prima`, quando l'orologio segna `vera`: se è passato all'incirca un numero intero di passi
/// dello schermo si avanza di quei passi esatti, riprendendo piano il ritardo; altrimenti vale l'orologio.
fn al_secondo(hz: u32, quante: f32) -> u32 {
    ((hz as f32 / quante).round() as u32).max(1)
}
/// Ogni quanti passi dello schermo fare un'immagine di un'animazione. Tutti, finché il lavoro del processore e della scheda
/// video insieme occupa al massimo quattro quinti del tempo; se no uno ogni due, e così via, mai sotto le 60 al secondo. Per tornare più svelti serve un po' di margine: un
/// ritmo che va e viene si vede più di uno lento.
fn passi_per_immagine(hz: u32, costo: f32, ora: u32) -> u32 {
    let passo = 1000. / hz.max(30) as f32;
    // Oltre le 180 al secondo l'occhio non guadagna niente.
    let (pochi, tanti) = (al_secondo(hz, 180.), al_secondo(hz, 60.));
    let serve = |quota: f32| (pochi..=tanti).find(|n| costo <= passo * *n as f32 * quota).unwrap_or(tanti);
    let (largo, stretto) = (serve(0.8), serve(0.62));
    if largo > ora { largo } else { ora.min(stretto).clamp(pochi, tanti) }
}
fn a_tempo(prima: f64, vera: f64, passo: f64) -> f64 {
    let passati = (vera - prima) / passo;
    let n = passati.round();
    if (1. ..=6.).contains(&n) && (passati - n).abs() < 0.45 { prima + n * passo + (passati - n) * passo * 0.08 } else { vera.max(prima) }
}

/// Fermi finché non arriva un messaggio. Mentre qualcosa si muove si va al ritmo giusto e non un'immagine di più:
/// il ritmo lo decide `battito`.
fn ciclo() -> i32 {
    let metronomo = con(|f| f.metronomo.as_ref().map(crate::metronomo::Metronomo::segnale)).flatten();
    let mut m = MSG::default();
    let mut andava = false;
    // Tutto tranne il puntatore che si sposta: a quello si guarda quando si disegna, non a ogni suo messaggio.
    let tranne_mosse = QS_ALLINPUT & !QS_MOUSEMOVE;
    loop {
        let mut mosse = false;
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                mosse |= m.message == WM_MOUSEMOVE;
                if m.message == WM_QUIT {
                    return m.wParam.0 as i32;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        let (moto, anima) = con(|f| {
            let r = f.ritmo();
            let n = if r.0 || r.1 { f.battito() } else { 0 };
            if let Some(m) = &f.metronomo { m.vai(n) }
            r
        }).unwrap_or((false, false));
        if !moto && !anima {
            andava = false;
            // Mentre il mouse corre sulla finestra ferma bastano duecentocinquanta sguardi al secondo.
            unsafe {
                if mosse {
                    MsgWaitForMultipleObjectsEx(None, 4, tranne_mosse, MWMO_INPUTAVAILABLE);
                } else {
                    let _ = WaitMessage();
                }
            }
            continue;
        }
        // La prima immagine parte subito, le altre quando lo schermo torna. Un messaggio, per esempio il mouse, interrompe
        // l'attesa ma non la salta: una sola immagine per battito.
        if std::mem::replace(&mut andava, true) {
            let r = unsafe { match metronomo {
                Some(h) => MsgWaitForMultipleObjectsEx(Some(&[h]), 100, tranne_mosse, MWMO_INPUTAVAILABLE),
                None => { std::thread::sleep(Duration::from_millis(16)); WAIT_OBJECT_0 }
            } };
            if r.0 == 1 && metronomo.is_some() {
                continue;
            }
        }
        // Dove sta la mano adesso, non all'immagine prima.
        unsafe {
            while PeekMessageW(&mut m, None, WM_MOUSEMOVE, WM_MOUSEMOVE, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        if moto || !con(|f| f.leggero()).unwrap_or(true) {
            con(|f| f.in_ritmo = true);
            con(|f| match (f.rotella.take(), f.mosso) {
                (Some((d, m)), _) => f.evento(Evento::Rotella(d, m)),
                (None, true) => { f.mosso = false; f.evento(Evento::Muovi) }
                _ if f.scorre_lo_sfondo() => {}
                _ => f.fotogramma(Evento::Nessuno),
            });
            con(|f| f.in_ritmo = false);
            esegui_effetti();
        }
    }
}

/// Vero se davanti c'è un'altra finestra che occupa tutto il suo schermo, di solito un gioco: allora Aero sta ferma.
fn altra_a_tutto_schermo(davanti: HWND) -> bool {
    unsafe {
        let mut r = RECT::default();
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if davanti.is_invalid() || GetWindowRect(davanti, &mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(davanti, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() {
            return false;
        }
        let q = i.rcMonitor;
        r.left <= q.left && r.top <= q.top && r.right >= q.right && r.bottom >= q.bottom
    }
}

/// Rimette la finestra dov'era, solo se quel posto esiste ancora: un monitor staccato non la fa sparire.
/// Dice se era a tutto schermo.
fn rimetti(hwnd: HWND, [x, y, l, a, intera]: [i32; 5]) -> bool {
    unsafe {
        let r = RECT { left: x, top: y, right: x + l, bottom: y + a };
        // Conta la barra in alto: è da lì che si riprende una finestra.
        let cima = RECT { bottom: y + 48, left: x + 60, right: x + l - 60, ..r };
        if l < 400 || a < 300 || MonitorFromRect(&cima, MONITOR_DEFAULTTONULL).is_invalid() {
            return false;
        }
        let p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_HIDE.0 as u32, rcNormalPosition: r, ..Default::default() };
        SetWindowPlacement(hwnd, &p).is_ok() && intera != 0
    }
}

fn posiziona(hwnd: HWND, verticale: bool) -> Result<(), String> {
    unsafe extern "system" fn uno(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> windows::core::BOOL {
        unsafe { (*(l.0 as *mut Vec<HMONITOR>)).push(m) };
        true.into()
    }
    unsafe {
        let mut v: Vec<HMONITOR> = vec![];
        let _ = EnumDisplayMonitors(None, None, Some(uno), LPARAM(&raw mut v as isize));
        let info = |m: HMONITOR| {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            i
        };
        let m = if verticale {
            // Le prove non si aprono mai sopra ciò che c'è sul monitor principale.
            v.into_iter().find(|&m| { let r = info(m).rcMonitor; r.bottom - r.top > r.right - r.left }).ok_or("Nessun monitor verticale disponibile.")?
        } else {
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY)
        };
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        // Col testo grande la finestra nasce più grande, così c'è posto per ingrandire.
        let s = dx as f32 / 96. * sistema::testo_di_windows();
        let a = info(m).rcWork;
        let (l, h) = (((1080. * s) as i32).min(a.right - a.left), ((720. * s) as i32).min(a.bottom - a.top));
        let x = a.left + (a.right - a.left - l) / 2;
        let y = if verticale { a.top + 24 } else { a.top + (a.bottom - a.top - h) / 2 };
        // Due volte: passando a un monitor con altra scala Windows ricalcola la dimensione.
        for _ in 0..2 {
            let _ = SetWindowPos(hwnd, None, x, y, l, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        Ok(())
    }
}

impl Finestra {
    /// Scala di Windows, più quella della finestra e del testo: una finestra grande ingrandisce tutto insieme.
    fn scala(&self) -> f32 {
        let s = unsafe { GetDpiForWindow(self.hwnd) }.max(96) as f32 / 96.;
        let (l, a) = self.misura();
        s * zoom_testo(l as f32 / s, a as f32 / s, self.testo)
    }
    fn misura(&self) -> (u32, u32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        ((r.right - r.left) as u32, (r.bottom - r.top) as u32)
    }

    fn crea_tela(&mut self) {
        let (l, a) = self.misura();
        // Prima la scheda grafica, poi il processore: un errore grafico non chiude Aero.
        for software in [false, true] {
            if let Ok(mut t) = Tela::nuova(software)
                && t.finestra(self.hwnd, l, a, self.scala()).is_ok()
            {
                self.tela = Some(t);
                self.aggiorna_sistema();
                return;
            }
        }
    }

    /// Tema di sistema, trasparenza, animazioni, contrasto elevato.
    fn aggiorna_sistema(&mut self) {
        unsafe {
            let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
            let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some((&raw mut h).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            self.contrasto = h.dwFlags.contains(HCF_HIGHCONTRASTON).then(|| {
                let c = |i| {
                    let v = GetSysColor(i);
                    Colore::hex((v & 0xff) << 16 | v & 0xff00 | v >> 16 & 0xff)
                };
                tema::alto_contrasto(c(COLOR_WINDOW), c(COLOR_WINDOWTEXT), c(COLOR_HIGHLIGHT), c(COLOR_HIGHLIGHTTEXT), c(COLOR_BTNFACE))
            });
            let mut animazioni = windows::core::BOOL(1);
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut animazioni).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            self.s.riduci = self.app.pref.reduced_motion || !animazioni.as_bool();
        }
        let software = self.tela.as_ref().is_some_and(|t| t.software);
        self.app.vetro_no = sistema::risparmio_batteria() || self.contrasto.is_some() || software || !sistema::trasparenza_di_windows();
        self.segui_testo();
        self.app.pref_viva = (self.app.pref.glass_blur, self.app.pref.glass_opacity);
        let scuro = windows::core::BOOL::from(self.tema().scuro);
        unsafe {
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const scuro).cast(), 4);
        }
    }

    /// Alla prossima apertura Aero torna dov'era e grande com'era.
    fn ricorda_posto(&mut self) {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if self.isolata || unsafe { GetWindowPlacement(self.hwnd, &mut p) }.is_err() {
            return;
        }
        let r = p.rcNormalPosition;
        let intera = p.showCmd == SW_SHOWMAXIMIZED.0 as u32 || p.flags.contains(WPF_RESTORETOMAXIMIZED);
        let ora = Some([r.left, r.top, r.right - r.left, r.bottom - r.top, i32::from(intera)]);
        if ora != self.app.pref.window {
            self.app.pref.window = ora;
            // Se non si riesce a scrivere, la prossima volta si apre al centro: non vale un avviso.
            let _ = self.app.pref.salva(&self.dati.join("settings.json"));
        }
    }

    /// Il testo di Windows è cambiato: si rifà la misura di tutto.
    fn segui_testo(&mut self) -> bool {
        let testo = sistema::testo_di_windows();
        if testo == self.testo {
            return false;
        }
        self.testo = testo;
        let ((l, a), s) = (self.misura(), self.scala());
        if let Some(t) = &mut self.tela {
            let _ = t.dimensiona(l, a, s);
        }
        true
    }

    fn tema(&self) -> Tema {
        if let Some(t) = self.contrasto {
            return t;
        }
        let p = &self.app.pref;
        let scuro = match p.mode.as_str() {
            "system" => !sistema::sistema_chiaro(),
            m => m != "light",
        };
        p.tema(scuro)
    }

    fn fotogramma(&mut self, e: Evento) {
        if self.tela.is_none() {
            return;
        }
        self.batti();
        let inizio = crate::luci::orologio() * 1000.;
        let partenza = std::time::Instant::now();
        let tema = self.tema();
        // Prima di un clic o di un tasto si finisce il movimento che lo precede: l'ordine resta quello della mano.
        if std::mem::take(&mut self.mosso) && e != Evento::Muovi {
            self.passata(tema, Evento::Muovi, true);
        }
        // Com'era nell'ultima immagine vera: in quella muta non si sa.
        let ferma = !self.muove && !self.app.anima_pagina;
        let mut zone = self.zone;
        zone.prima(&self.s, &e);
        if e != Evento::Nessuno {
            self.passata(tema, e, true);
            zone.dopo(&self.s);
        }
        let zona = zone.quale().filter(|_| self.in_ritmo && ferma);
        self.zone = zone;
        self.a_zone = self.tela.as_mut().is_some_and(|t| t.limita(zona));
        self.s.ridisegna = false;
        if !self.passata(tema, Evento::Nessuno, false) {
            // Scheda grafica persa: si ricrea tutto e si ridisegna.
            self.tela = None;
            self.crea_tela();
            self.passata(tema, Evento::Nessuno, false);
        }
        if self.s.ridisegna || self.a_zone && !self.s.in_moto {
            self.s.muove_tutto();
        }
        if let Some((p, video)) = self.tela.as_ref().and_then(|t| Some((t.pronta?, t.scheda_video()))) {
            // Una pagina che si apre per la prima volta costa molto più delle immagini che seguono: conta poco.
            let c = (p.saturating_duration_since(partenza).as_secs_f32() * 1000. + video).min(14.);
            self.costo += (c - self.costo) * 0.15;
            self.ogni = passi_per_immagine(self.hz, self.costo, self.ogni);
        }
        self.sveglia();
        if let Some((_, v)) = &mut self.tempi {
            let ora = crate::luci::orologio() * 1000.;
            v.push((ora, self.metronomo.as_ref().map_or(0, |m| m.passi()), ora - inizio, self.s.in_moto));
        }
        let (scala, s) = (self.scala(), &self.s);
        let nuovi = self.lettori.as_mut().and_then(|a| a.update_if_active(|| accesso::albero(s, scala)));
        self.annunci.extend(nuovi);
    }

    /// A finestra ferma si muove solo lo sfondo: la pagina già pronta gli si appoggia sopra. Falso se serve un'immagine intera.
    fn scorre_lo_sfondo(&mut self) -> bool {
        if self.s.in_moto || self.mosso || self.rotella.is_some() || !self.muove || self.app.anima_pagina {
            return false;
        }
        let inizio = crate::luci::orologio() * 1000.;
        self.batti();
        let tema = self.tema();
        // Nell'Aspetto si muovono anche le miniature degli stili: lì il foglio si rinnova al loro passo.
        let ora = self.s.ora;
        let miniature = self.app.sezione == crate::app::Sezione::Impostazioni && self.app.pagina_imp == 0 && ora - self.foglio_da > 1000. / 15.;
        let Some(t) = &mut self.tela else { return true };
        let pronto = if miniature { None } else { t.solo_sfondo(&tema) };
        let fatto = match pronto {
            Some(bene) => bene,
            // La prima volta la pagina si disegna sul suo foglio, poi basta lui.
            None if t.stacca(true) => {
                self.foglio_da = ora;
                let bene = self.passata(tema, Evento::Nessuno, false);
                if let Some(t) = &mut self.tela { t.stacca(false); }
                bene
            }
            None => return false,
        };
        if let Some((_, v)) = self.tempi.as_mut().filter(|_| fatto) {
            let ora = crate::luci::orologio() * 1000.;
            v.push((ora, self.metronomo.as_ref().map_or(0, |m| m.passi()), ora - inizio, true));
        }
        fatto
    }
    /// Se c'è da ridisegnare, o se basta ciò che si muove da solo.
    fn ritmo(&self) -> (bool, bool) {
        unsafe {
            if self.tela.is_none() || !IsWindowVisible(self.hwnd).as_bool() || IsIconic(self.hwnd).as_bool() {
                return (false, false);
            }
            if self.s.in_moto || self.muove || self.mosso || self.rotella.is_some() {
                return (true, false);
            }
            let davanti = GetForegroundWindow();
            (false, self.app.anima_pagina && !self.s.riduci && (davanti == self.hwnd || !altra_a_tutto_schermo(davanti)))
        }
    }
    /// Ogni quanti passi dello schermo si cambia immagine. Lo decide lo schermo stesso, non un orologio a parte: due
    /// orologi che non vanno a tempo fanno durare un'immagine più dell'altra, e il movimento sembra a scatti anche se
    /// le immagini al secondo sono tante. Un'animazione o una mano che trascina vedono ogni passo, se il PC ci sta dentro
    /// comodo; lo sfondo e la tastiera, che si muovono sempre, vanno a 60.
    fn battito(&self) -> u32 {
        if self.s.in_moto || self.s.attivo.is_some() || self.rotella.is_some() {
            return self.ogni;
        }
        // Con le anteprime in movimento il passo resta uno, anche se il mouse si sposta: cambiarlo di continuo si vede come uno scatto.
        if self.app.anima_pagina {
            return self.ogni.max(self.lieve.1).max(al_secondo(self.hz, 90.));
        }
        if self.mosso { self.ogni } else { al_secondo(self.hz, 60.) }
    }
    /// L'istante di questa immagine. In movimento cade sempre su un passo intero dello schermo: chi disegna può partire un
    /// millisecondo prima o dopo, ma ciò che si muove avanza ogni volta della stessa misura.
    fn batti(&mut self) {
        let vera = crate::luci::orologio() * 1000.;
        let passo = 1000. / f64::from(self.hz.max(30));
        let prima = self.s.ora;
        self.s.ora = a_tempo(prima, vera, passo);
        if self.muove && let Some(t) = &mut self.tela {
            // Dopo una sosta riprende da dov'era, non da dove sarebbe arrivato.
            t.deriva += ((self.s.ora - prima) as f32 / 1000.).min(0.1);
        }
    }
    /// Rifà solo la tastiera e le miniature. Falso se serve un'immagine intera.
    fn leggero(&mut self) -> bool {
        if self.tela.is_none() { return true }
        self.batti();
        let Some(t) = &mut self.tela else { return true };
        let inizio = std::time::Instant::now();
        t.pronta = None;
        let fatto = self.app.leggero(t, &mut self.s, true).unwrap_or(false);
        if let Some(p) = t.pronta.filter(|_| fatto) {
            let c = (p.saturating_duration_since(inizio).as_secs_f32() * 1000. + t.scheda_video()).min(14.);
            self.lieve.0 += (c - self.lieve.0) * 0.15;
            self.lieve.1 = passi_per_immagine(self.hz, self.lieve.0, self.lieve.1);
            if let Some((_, v)) = &mut self.tempi {
                v.push((crate::luci::orologio() * 1000., self.metronomo.as_ref().map_or(0, |m| m.passi()), f64::from(c), false));
            }
        }
        fatto
    }
    /// Quante immagini al secondo mostra lo schermo su cui sta la finestra.
    fn leggi_hz(&mut self) {
        if let Some(hz) = self.finti_hz {
            self.hz = hz;
            if let Some(m) = &self.metronomo { m.dove(0, hz) }
            if let Some(t) = &mut self.tela { t.attesa = 0 }
            return;
        }
        unsafe {
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            if GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &raw mut i.monitorInfo).as_bool() && EnumDisplaySettingsW(PCWSTR(i.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut d).as_bool() {
                self.hz = d.dmDisplayFrequency;
                if let Some(m) = &self.metronomo {
                    m.dove(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST).0 as isize, self.hz);
                }
            }
        }
    }

    /// Una pagina per volta, quando la finestra è ferma: aprirla poi è immediato.
    fn scalda(&mut self) {
        let misura = self.misura();
        if self.scaldate.0 != misura {
            self.scaldate = (misura, 0);
        }
        let i = self.scaldate.1;
        let finite = i >= crate::app::PAGINE.len();
        if finite || self.s.in_moto || self.s.attivo.is_some() || self.app.mouse().is_none() || unsafe { IsIconic(self.hwnd) }.as_bool() {
            if finite {
                unsafe { let _ = KillTimer(Some(self.hwnd), T_SCALDA); }
            }
            return;
        }
        let tema = self.tema();
        if let Some(t) = &mut self.tela {
            self.app.scalda(t, &mut self.s, tema, crate::app::PAGINE[i].0);
            self.scaldate.1 += 1;
        }
    }

    fn passata(&mut self, tema: Tema, e: Evento, muta: bool) -> bool {
        let Some(t) = &mut self.tela else { return true };
        t.muta = muta;
        // Il vetro limpido sfoca poco ma non smette mai di piegare i bordi.
        (t.senza, t.tono) = (self.app.pref.senza_vetro(), self.app.pref.tono_vetro());
        (t.vetro, t.sfoca, t.opaco) = (self.app.pref.transparency && !self.app.vetro_no, f32::from(self.app.pref_viva.0) * 0.4, f32::from(self.app.pref_viva.1) / 100.);
        if !muta {
            self.app.transizione(t, &mut self.s, tema);
        }
        t.inizia(&tema);
        let mut ui = Ui::nuova(t, &mut self.s, tema, e);
        self.app.disegna(&mut ui);
        ui.finisci();
        t.finisci()
    }

    /// Un messaggio a tempo o un conto alla rovescia richiedono un solo risveglio.
    fn sveglia(&mut self) {
        let ora = self.s.ora;
        if self.app.conto.is_some_and(|c| c <= ora) {
            self.app.conto = None;
            if let Some(m) = self.app.bozza_macro.clone() {
                self.app.effetti.push(Effetto::Prova(m));
            }
        }
        // L'avviso con Annulla comincia a svanire poco prima della fine.
        let quando = self.app.messaggio.as_ref().map(|m| m.2).into_iter().chain(self.s.sveglia).chain(self.app.tolto.as_ref().map(|x| x.1 - 150.)).reduce(f64::min);
        // Lo sfondo si muove solo mentre Aero è in primo piano.
        let p = &self.app.pref;
        self.muove = !self.s.riduci && p.moving_background && p.sfondo(&p.edition).si_muove() && (self.tempi.is_some() || unsafe { GetForegroundWindow() } == self.hwnd);
        unsafe {
            match quando {
                Some(q) => {
                    SetTimer(Some(self.hwnd), T_SVEGLIA, (q - ora).max(20.) as u32 + 10, None);
                }
                None => {
                    let _ = KillTimer(Some(self.hwnd), T_SVEGLIA);
                }
            }
        }
    }

    fn evento(&mut self, e: Evento) {
        self.fotogramma(e);
        let c = match self.s.puntatore {
            Puntatore::Testo => IDC_IBEAM,
            _ => IDC_ARROW,
        };
        unsafe { SetCursor(LoadCursorW(None, c).ok()) };
    }

    /// Ogni ora, e solo se lo si vuole, guarda se è uscita una versione nuova. Trovata una, non c'è altro da cercare.
    fn controlla_aggiornamenti(&mut self) {
        let ora = crate::luci::orologio() * 1000.;
        if self.isolata || !self.app.pref.auto_update || ora < self.prossimo_controllo || self.app.aggiornamento.nuova().is_some() {
            return;
        }
        self.prossimo_controllo = ora + 3_600_000.;
        self.aggiorna_aero(crate::aggiorna::Lavoro::Cerca(true));
    }
    fn aggiorna_aero(&mut self, l: crate::aggiorna::Lavoro) {
        // Le prove non usano la rete.
        if !self.isolata {
            let c = Campanello(self.hwnd.0 as isize);
            crate::aggiorna::avvia(&self.aggiorna, &self.dati, l, move || c.suona(NOVITA));
        }
    }

    fn novita(&mut self) {
        let ultimo = self.app.q.clone();
        let mut nuovo = self.mouse.quadro.lock().unwrap().clone();
        if nuovo.visto < self.mouse.inviati.get() {
            nuovo.tieni_scelte(&ultimo);
        }
        self.app.q = nuovo;
        self.app.consumo = *self.misure.ultimo.lock().unwrap();
        self.app.ventole = self.ventole.quadro.lock().unwrap().clone();
        let agg = self.aggiorna.lock().unwrap().clone();
        if agg != self.app.aggiornamento {
            // Se ne è occupata da sola: una riga basta a farlo sapere.
            if let crate::aggiorna::Stato::Pronta(n) = &agg && self.app.sezione != crate::app::Sezione::Impostazioni {
                self.app.avvisa(crate::luci::orologio() * 1000., &crate::lingue::con("aggPronta", &n.versione), false);
            }
            self.app.aggiornamento = agg;
            // Premuto "Aggiorna" mentre stava ancora scaricando: appena è pronta si riavvia, senza un secondo clic.
            if matches!(self.app.aggiornamento, crate::aggiorna::Stato::Errore(_)) {
                self.app.aggiorna_subito = false;
            }
            if self.app.aggiorna_subito && matches!(self.app.aggiornamento, crate::aggiorna::Stato::Pronta(_)) {
                self.app.aggiorna_subito = false;
                self.app.effetti.push(Effetto::Aggiorna(crate::aggiorna::Lavoro::Riavvia));
            }
        }
        let luci = self.luci.stato.lock().unwrap().clone();
        let attesa = matches!(self.app.luci.in_corso, Some(Lavoro::Imposta { .. })) && luci.in_corso.is_none() && luci == self.app.luci;
        if !attesa {
            self.app.luci = luci;
        }
        self.app.adotta_luci();
        for f in std::mem::take(&mut *self.luci.frecce.lock().unwrap()) {
            self.app.freccia_con_fn(f);
        }
        let (giro, nuovi, scartati) = self.app.q.importati;
        if giro != ultimo.importati.0 {
            let n = crate::lingue::con(if scartati > 0 { "importatiMeta" } else { "importatiProfili" }, nuovi);
            self.app.avvisa(crate::luci::orologio() * 1000., if nuovi == 0 { t("giaTrasferito") } else { &n }, scartati > 0);
        }
        if let Some(e) = self.app.q.avviso.clone().filter(|e| ultimo.avviso.as_ref() != Some(e)) {
            let ora = crate::luci::orologio() * 1000.;
            self.app.avvisa(ora, errore(&e), true);
        }
        // Un mouse che torna, o che cambia, può essere una buona occasione per riprovare.
        let come = |q: &crate::motore::Quadro| q.mouse.iter().map(|m| (m.id.clone(), m.assente, m.a_bordo())).collect::<Vec<_>>();
        if come(&ultimo) != come(&self.app.q) {
            self.app.guasto_macro = None;
        }
        self.allinea_macro();
        while let Ok((k, a)) = self.richieste.try_recv() {
            if let Some(e) = accesso::evento(&self.s, k, a) {
                self.fotogramma(e);
            }
        }
        self.fotogramma(Evento::Nessuno);
        self.scatta_foto();
    }

    /// Le assegnazioni si fermano quando il mouse si stacca, dorme o usa la sua memoria, e ripartono da sole appena torna.
    fn allinea_macro(&mut self) {
        let volute = self.app.macro_volute();
        if !volute && self.macro_.is_some() {
            self.spegni_macro();
        } else if volute && self.macro_.is_none() && self.app.guasto_macro.is_none() && !self.isolata {
            // Se non partono lo si legge al posto di "Pronta"; la scorciatoia di arresto occupata invece non ferma nulla.
            let e = self.accendi_macro().err();
            self.app.guasto_macro = e.filter(|_| self.macro_.is_none());
        }
    }
    /// Il gruppo di pulsanti del gioco si accende quando il gioco viene davanti, e se ne va con lui.
    fn segui_davanti(&mut self) {
        let a = &self.app.archivio;
        if self.isolata || (a.dal_programma.is_none() && a.doc.profiles.iter().all(|p| p.program.is_none())) {
            return;
        }
        let (Some(file), Some(mouse)) = (sistema::programma_davanti(), self.app.mouse().map(|m| m.id.clone())) else { return };
        if self.app.archivio.davanti(&mouse, &file) {
            // Una macro che si ripete non deve continuare nel gruppo di un altro gioco.
            if let Some((e, _)) = &self.macro_ {
                e.ferma();
            }
            self.allinea_macro();
            self.fotogramma(Evento::Nessuno);
        }
    }
    /// L'arresto di emergenza vale finché una persona non le riaccende.
    fn ferma_macro(&mut self) {
        self.spegni_macro();
        self.prova = None;
        let ora = self.s.ora;
        if self.app.pref.assignments_on && self.app.mouse().is_some_and(|m| self.app.archivio.quante(&m.id) > 0) {
            self.preferenze(Preferenze { assignments_on: false, ..self.app.pref.clone() });
            self.app.avvisa(ora, t("macroFermate"), false);
        }
        self.fotogramma(Evento::Nessuno);
    }
    fn spegni_macro(&mut self) {
        self.macro_ = None;
        self.app.attive = false;
    }
    fn accendi_macro(&mut self) -> Result<(), String> {
        // Già accese: ciò che stava correndo si ferma e le assegnazioni nuove valgono da sole, senza rifare tutto da capo.
        if let Some((e, _)) = &self.macro_ {
            e.ferma();
            self.app.attive = true;
            return Ok(());
        }
        self.spegni_macro();
        if self.isolata {
            // Nelle prove nessun tasto vero parte dalle assegnazioni.
            return Err("solaLettura".into());
        }
        let c = Campanello(self.hwnd.0 as isize);
        let e = Esecutore::nuovo(UscitaWindows::nuova()?, move |_| c.suona(MACRO_FERMA));
        let a = Ascolto::nuovo(self.hwnd, move || Campanello(c.0).suona(PULSANTI))?;
        let libera = a.scorciatoia;
        self.macro_ = Some((e, a));
        (self.app.attive, self.app.arresto_preso) = (true, !libera);
        if libera { Ok(()) } else { Err("HotkeyUnavailable".into()) }
    }

    fn pulsanti_veri(&mut self) {
        let Some((e, a)) = &self.macro_ else { return };
        for (chi, b, giu) in a.eventi() {
            let Some(m) = self.app.mouse().filter(|m| m.contenitore == chi) else { continue };
            if let Some(x) = self.app.archivio.assegnata(&m.id, b) {
                e.scatta(&format!("{chi}:{b}"), x, giu);
            }
        }
    }

    fn preferenze(&mut self, p: Preferenze) {
        let ora = self.s.ora;
        if p.start_windows != self.app.pref.start_windows {
            let r = if self.isolata { Err(String::new()) } else { sistema::avvio_con_windows(p.start_windows) };
            if r.is_err() {
                self.app.avvisa(ora, errore("avvio"), true);
                return;
            }
        }
        if let Err(e) = p.salva(&self.dati.join("settings.json")) {
            self.app.avvisa(ora, errore(&e), true);
            return;
        }
        lingue::scegli(&p.language);
        if !self.isolata && !crate::blocchi::applica(&p) {
            self.app.avvisa(ora, errore("blocchi"), true);
        }
        self.app.pref = p;
        self.applica_tastiera();
        self.aggiorna_sistema();
        self.aggiorna_vassoio(false);
    }
    /// Barra touch e nomi dei profili: li usano il filo della tastiera e ogni scritta che nomina un profilo.
    fn applica_tastiera(&self) {
        if !self.isolata {
            *crate::luci::BARRA.lock().unwrap() = App::barra_touch(&self.app.pref);
            crate::tastiera_vista::NOMI_PROFILI.set(self.app.pref.profile_names.clone());
        }
    }

    fn icona_vassoio(&self) -> NOTIFYICONDATAW {
        let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: VASSOIO, ..Default::default() };
        for (a, b) in n.szTip.iter_mut().zip(wide("Aero")) {
            *a = b;
        }
        n.hIcon = unsafe { LoadImageW(Some(GetModuleHandleW(None).unwrap_or_default().into()), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR) }.map(|h| HICON(h.0)).unwrap_or_default();
        n
    }
    /// Restituisce false se Windows non mostra l'icona: allora la finestra non si nasconde.
    fn aggiorna_vassoio(&mut self, nascosta: bool) -> bool {
        let serve = nascosta || self.app.pref.run_background || self.app.pref.minimize_tray;
        unsafe {
            if serve && !self.vassoio {
                self.vassoio = Shell_NotifyIconW(NIM_ADD, &self.icona_vassoio()).as_bool();
            } else if !serve && self.vassoio {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.icona_vassoio());
                self.vassoio = false;
            }
        }
        self.vassoio
    }

    /// Nel vassoio si scarica tutta la grafica; restano mouse, assegnazioni e tastiera.
    fn nascondi(&mut self) -> bool {
        if !self.aggiorna_vassoio(true) {
            return false;
        }
        self.app.fine_registrazione(self.s.ora);
        self.tela = None;
        self.s = Stato { riduci: self.s.riduci, ..Default::default() };
        (self.app.menu, self.app.uscita, self.app.pannello) = (None, None, None);
        self.mouse.manda(Comando::Visibile(false)); self.luci.segui(false); self.misure.visibile(false);
        true
    }
    fn mostra(&mut self) {
        if self.tela.is_none() {
            self.crea_tela();
        }
        self.mouse.manda(Comando::Visibile(true)); self.luci.segui(!self.s.riduci); self.misure.visibile(true);
        self.luci.manda(Lavoro::Cerca);
        self.fotogramma(Evento::Nessuno);
    }

    /// Prove: immagini della finestra vera con i dispositivi davvero collegati.
    fn scatta_foto(&mut self) {
        let Some(dir) = self.foto.clone() else { return };
        if !self.app.q.cercato || !self.app.luci.cercato {
            return;
        }
        self.foto = None;
        let _ = std::fs::create_dir_all(&dir);
        let mut dati = vec![];
        let base = self.app.pref.clone();
        for (edizione, modo) in EDIZIONI.iter().flat_map(|e| [(*e, "dark"), (*e, "light")]) {
            let tema = format!("{}-{}", edizione.to_lowercase(), if modo == "dark" { "scuro" } else { "chiaro" });
            self.app.pref = Preferenze { edition: edizione.into(), mode: modo.into(), ..base.clone() };
            self.aggiorna_sistema();
            for (s, n) in crate::app::PAGINE {
                self.app.sezione = s;
                self.scatto(&dir.join(format!("{n}-{tema}.png")), &mut dati);
            }
            if self.app.luci.tastiera.is_some() {
                self.app.sezione = crate::app::Sezione::Tastiera;
                self.app.adotta_luci();
                self.scatto(&dir.join(format!("tastiera-{tema}.png")), &mut dati);
            }
        }
        let m = self.app.q.mouse.first().map(|m| format!("{:#?}", (m.nome, &m.letto, &m.frequenze, m.dpis.len(), m.dpis.first(), m.dpis.last(), m.slot.as_ref().map(|v| v.iter().map(|s| (s.settore, s.abilitato, s.nome.clone(), s.valori())).collect::<Vec<_>>()), &m.errore_memoria)));
        let testo = format!("mouse: {}\n\nG HUB aperto: {}\n\ntastiera: {:#}\n\nimmagini:\n{}\n", m.unwrap_or("nessuno".into()), self.app.q.ghub, self.app.luci.tastiera.clone().unwrap_or_default(), dati.join("\n"));
        let _ = std::fs::write(dir.join("dati-letti.txt"), testo);
        self.chiude = true;
        Campanello(self.hwnd.0 as isize).suona(WM_CLOSE);
    }
    fn scatto(&mut self, f: &std::path::Path, dati: &mut Vec<String>) {
        for _ in 0..40 {
            self.fotogramma(Evento::Nessuno);
            if !self.s.in_moto {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
        let esito = foto_finestra(self.hwnd).and_then(|(l, a, px)| salva_png(f, l, a, &px).ok().map(|_| format!("{l}x{a}")));
        let problemi = crate::scatti::controlla(&self.s, self.tela.as_ref().unwrap());
        dati.push(format!("{}: {} {}", f.file_name().unwrap().to_string_lossy(), esito.unwrap_or("non riuscita".into()), problemi.join("; ")));
    }
}

/// L'immagine che Windows compone per la finestra, non un ridisegno.
fn foto_finestra(hwnd: HWND) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r).ok()?;
        let (l, a) = (r.right, r.bottom);
        let schermo = GetDC(Some(hwnd));
        let dc = CreateCompatibleDC(Some(schermo));
        let b = CreateCompatibleBitmap(schermo, l, a);
        let vecchio = SelectObject(dc, b.into());
        let ok = windows::Win32::Storage::Xps::PrintWindow(hwnd, dc, windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT)).as_bool();
        let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: l, biHeight: -a, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = vec![0u8; (l * a * 4) as usize];
        let n = GetDIBits(dc, b, 0, a as u32, Some(px.as_mut_ptr().cast()), &mut i, DIB_RGB_COLORS);
        SelectObject(dc, vecchio);
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(dc);
        ReleaseDC(Some(hwnd), schermo);
        (ok && n == a).then_some((l as u32, a as u32, px))
    }
}
const PW_CLIENTONLY: windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS = windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(1);
const PW_RENDERFULLCONTENT: u32 = 2;

/// Fino a 1240 x 780 le misure sono quelle disegnate, oltre crescono in proporzione.
/// Su un monitor in verticale conta soprattutto la larghezza.
pub fn zoom(l: f32, a: f32) -> f32 {
    (l / 1240.).min(a / 780.).max((l / 900.).min(a / 1300.)).clamp(1., 1.75)
}

/// Chi legge a caratteri grandi in Windows li trova grandi anche qui: cresce tutto insieme, così
/// nulla si taglia. Ci si ferma dove la finestra sarebbe più piccola della sua misura minima.
fn zoom_testo(l: f32, a: f32, testo: f32) -> f32 {
    let z = zoom(l, a);
    (z * testo).min(l / 880.).min(a / 600.).max(z)
}

fn annuncia() {
    for q in con(|f| std::mem::take(&mut f.annunci)).unwrap_or_default() {
        q.raise();
    }
}

/// Fuori dal prestito della finestra: questi effetti possono generare altri messaggi.
fn esegui_effetti() {
    while let Some(v) = con(|f| std::mem::take(&mut f.app.effetti)).filter(|v| !v.is_empty()) {
        let Some(hwnd) = con(|f| f.hwnd) else { return };
        for e in v {
            unsafe {
                match e {
                    Effetto::Mouse(c) => { con(|f| f.mouse.manda(c)); }
                    Effetto::Luci(l) => { con(|f| f.luci.manda(l)); }
                    Effetto::AnnullaAura => { con(|f| f.luci.annulla()); }
                    Effetto::Indica(v) => { con(|f| f.luci.indica(v)); }
                    Effetto::MouseWindows => { let _ = ShellExecuteW(Some(hwnd), w!("open"), w!("ms-settings:mousetouchpad"), None, None, SW_SHOWNORMAL); }
                    Effetto::Riduci => { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
                    Effetto::Massimizza => { let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }); }
                    Effetto::Chiudi => { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                    Effetto::Preferenze(p) => { con(|f| f.preferenze(*p)); }
                    Effetto::Attiva(su) => {
                        con(|f| {
                            f.app.guasto_macro = None;
                            let r = if su && f.app.macro_volute() { f.accendi_macro() } else { f.spegni_macro(); Ok(()) };
                            if let Err(e) = r {
                                let ora = f.s.ora;
                                f.app.avvisa(ora, errore(&e), true);
                                f.app.guasto_macro = (f.macro_.is_none() && !f.isolata).then_some(e);
                            }
                        });
                    }
                    Effetto::Prova(m) => {
                        con(|f| {
                            let c = Campanello(f.hwnd.0 as isize);
                            match UscitaWindows::nuova() {
                                Ok(u) => {
                                    let e = Esecutore::nuovo(u, move |_| c.suona(MACRO_FERMA));
                                    e.scatta("prova", &Macro { mode: Modo::UnaVolta, ..m }, true);
                                    f.prova = Some(e);
                                }
                                Err(e) => {
                                    let ora = f.s.ora;
                                    f.app.avvisa(ora, errore(&e), true);
                                }
                            }
                        });
                    }
                    Effetto::Immagine => {
                        if let Some(p) = scegli_immagine(hwnd) {
                            con(|f| {
                                let ora = f.s.ora;
                                match crate::gfx::copia_immagine(&p, &f.dati.join(crate::app::SFONDO_MIO)) {
                                    Ok(nome) => f.app.metti_immagine(nome),
                                    Err(e) => f.app.avvisa(ora, t(&e), true),
                                }
                            });
                        }
                    }
                    Effetto::Importa(c) => {
                        if let Some(p) = scegli_file(hwnd, false, c) {
                            con(|f| {
                                let ora = f.s.ora;
                                match c {
                                    Cosa::Macro => {
                                        f.app.bozza_macro = None;
                                        if let Err(e) = f.app.archivio.importa(&p) {
                                            f.app.avvisa(ora, errore(&e), true);
                                        }
                                    }
                                    Cosa::Profili => {
                                        if let Some(id) = f.app.mouse().map(|m| m.id.clone()) {
                                            f.mouse.manda(Comando::ImportaProfili(id, p));
                                        }
                                    }
                                }
                            });
                        }
                    }
                    Effetto::Aggiorna(crate::aggiorna::Lavoro::Riavvia) => {
                        con(|f| (f.riavvia, f.chiude) = (true, true));
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    Effetto::Aggiorna(l) => {
                        con(|f| {
                            f.aggiorna_aero(l);
                            f.app.aggiornamento = f.aggiorna.lock().unwrap().clone();
                        });
                    }
                    Effetto::Termina(programma, admin) => {
                        // Le prove non chiudono mai i programmi di chi usa il PC.
                        if con(|f| f.isolata) == Some(false) {
                            if admin && crate::permessi::stato() == crate::permessi::Stato::Si {
                                // Il permesso c'è già: nessuna domanda.
                                let c = Campanello(hwnd.0 as isize);
                                let _ = std::thread::Builder::new().name("Aero chiude".into()).spawn(move || {
                                    let bene = da_amministratore(c.0, &format!("--chiudi {}", programma.sigla())) == Some(0);
                                    c.suona(if bene { NOVITA } else { NEGATA });
                                });
                            } else if admin {
                                let io = wide(&std::env::current_exe().unwrap_or_default().to_string_lossy());
                                let cosa = wide(&format!("--chiudi {}", programma.sigla()));
                                // "runas": Windows chiede il permesso con la sua finestra. Fino a 32 vuol dire rifiutato.
                                let esito = ShellExecuteW(Some(hwnd), w!("runas"), PCWSTR(io.as_ptr()), PCWSTR(cosa.as_ptr()), None, SW_HIDE);
                                if esito.0 as usize <= 32 {
                                    con(|f| {
                                        let ora = f.s.ora;
                                        f.app.chiusura = None;
                                        f.app.avvisa(ora, t("chiusuraNegata"), true);
                                    });
                                }
                            } else {
                                // Chiudere può richiedere un paio di secondi: non si ferma la finestra ad aspettare.
                                let c = Campanello(hwnd.0 as isize);
                                let _ = std::thread::Builder::new().name("Aero chiude".into()).spawn(move || {
                                    let (_, negati) = crate::sistema::chiudi_processi(programma.processi());
                                    c.suona(if negati > 0 { NEGATA } else { NOVITA });
                                });
                            }
                        }
                    }
                    Effetto::Blocca(p, si) => {
                        if con(|f| f.isolata) == Some(false) {
                            let c = Campanello(hwnd.0 as isize);
                            // La domanda di Windows può restare aperta quanto vuole: la finestra intanto vive.
                            let _ = std::thread::Builder::new().name("Aero blocca".into()).spawn(move || {
                                let esito = da_amministratore(c.0, &format!("{} {}", if si { "--blocca" } else { "--sblocca" }, p.sigla()));
                                if esito == Some(0) {
                                    crate::blocca::voce_di_avvio(p, si);
                                }
                                let _ = PostMessageW(Some(HWND(c.0 as _)), BLOCCATO, WPARAM(match esito { Some(0) => 0, Some(_) => 1, None => 2 }), LPARAM(0));
                            });
                        } else {
                            con(|f| f.app.bloccando = None);
                        }
                    }
                    Effetto::Permessi(si) => {
                        if con(|f| f.isolata) == Some(false) {
                            let c = Campanello(hwnd.0 as isize);
                            let _ = std::thread::Builder::new().name("Aero permessi".into()).spawn(move || {
                                let esito = crate::permessi::cambia(c.0, si);
                                let _ = PostMessageW(Some(HWND(c.0 as _)), PERMESSI, WPARAM(esito.map_or(9, |e| e as usize)), LPARAM(0));
                            });
                        } else {
                            con(|f| f.app.dando = false);
                        }
                    }
                    Effetto::Copia(testo) => {
                        crate::sistema::scrivi_appunti(&testo);
                        con(|f| { let ora = f.s.ora; f.app.avvisa(ora, t("vCopiati"), false); });
                    }
                    Effetto::Energia(i) => {
                        if con(|f| f.isolata) == Some(false) && !crate::scheda_madre::metti_energia(i) {
                            con(|f| {
                                let ora = f.s.ora;
                                f.app.energia.2 = f64::NEG_INFINITY;
                                f.app.avvisa(ora, t("energiaNo"), true);
                            });
                        }
                    }
                    Effetto::Ventole(l) => {
                        let c = Campanello(hwnd.0 as isize);
                        con(|f| if f.isolata { f.app.ventole.in_corso = None } else { f.ventole.manda(c.0, l, move || c.suona(NOVITA)) });
                    }
                    Effetto::SitoAsus => {
                        if let Some(sito) = con(|f| f.app.scheda.as_ref().filter(|_| !f.isolata).map(|s| wide(&s.sito()))).flatten() {
                            let _ = ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(sito.as_ptr()), None, None, SW_SHOWNORMAL);
                        }
                    }
                    Effetto::ApriCartella => {
                        if let Some(cartella) = con(|f| (!f.isolata).then(|| wide(&f.dati.to_string_lossy()))).flatten() {
                            let _ = ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(cartella.as_ptr()), None, None, SW_SHOWNORMAL);
                        }
                    }
                    Effetto::Esporta(c) => {
                        if let Some(p) = scegli_file(hwnd, true, c) {
                            con(|f| match c {
                                Cosa::Macro => {
                                    if sistema::scrivi_file(&p, &f.app.archivio.esporta()).is_err() {
                                        let ora = f.s.ora;
                                        f.app.avvisa(ora, errore("salvataggio"), true);
                                    }
                                }
                                Cosa::Profili => {
                                    if let Some(id) = f.app.mouse().map(|m| m.id.clone()) {
                                        f.mouse.manda(Comando::EsportaProfili(id, p));
                                    }
                                }
                            });
                        }
                    }
                }
            }
        }
        con(|f| f.fotogramma(Evento::Nessuno));
    }
    annuncia();
}


fn scegli_file(hwnd: HWND, salva: bool, c: Cosa) -> Option<PathBuf> {
    unsafe {
        let d: IFileDialog = CoCreateInstance(if salva { &FileSaveDialog } else { &FileOpenDialog }, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Aero"), pszSpec: w!("*.json") }]).ok()?;
        d.SetDefaultExtension(w!("json")).ok()?;
        if salva {
            d.SetFileName(if c == Cosa::Macro { w!("aero-macros.json") } else { w!("aero-profili.json") }).ok()?;
        }
        d.Show(Some(hwnd)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let r = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0.cast()));
        r
    }
}

/// La finestra di Windows per scegliere una foto: solo i formati che sa leggere da sé.
fn scegli_immagine(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let d: IFileDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let nome = wide(t("s_Image"));
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(nome.as_ptr()), pszSpec: w!("*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.gif;*.tif;*.tiff;*.heic") }]).ok()?;
        d.Show(Some(hwnd)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let r = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0.cast()));
        r
    }
}

fn menu_vassoio(hwnd: HWND) {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let voci = [(1, t("apri")), (2, t("fermaMacro")), (3, t("esci"))];
        for (i, v) in voci {
            let _ = AppendMenuW(m, MF_STRING, i, PCWSTR(wide(v).as_ptr()));
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd);
        let s = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None);
        let _ = DestroyMenu(m);
        match s.0 {
            1 => riapri(hwnd),
            2 => { con(|f| f.ferma_macro()); }
            3 => {
                con(|f| f.chiude = true);
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            _ => {}
        }
    }
}
fn riapri(hwnd: HWND) {
    unsafe {
        con(|f| f.mostra());
        let _ = ShowWindow(hwnd, if IsIconic(hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(hwnd);
    }
}

extern "system" fn procedura(hwnd: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Se la finestra è già occupata il messaggio aspetta, invece di andare perso.
    let occupata = F.with(|c| c.try_borrow_mut().is_err());
    if occupata && matches!(m, NOVITA | WM_SIZE | WM_SETTINGCHANGE | RIAPRI | MACRO_FERMA) {
        CODA.with(|c| c.borrow_mut().push_back((m, w, l)));
        return LRESULT(0);
    }
    let r = tratta(hwnd, m, w, l);
    if !occupata {
        while let Some((m, w, l)) = CODA.with(|c| c.borrow_mut().pop_front()) {
            tratta(hwnd, m, w, l);
        }
        esegui_effetti();
    }
    r.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, m, w, l) })
}

fn tratta(hwnd: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    let zero = Some(LRESULT(0));
    let xy = || ((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32);
    unsafe {
        match m {
            WM_NCCALCSIZE if w.0 != 0 => {
                // Niente cornice; da massimizzata si toglie il bordo che uscirebbe dallo schermo.
                if IsZoomed(hwnd).as_bool() {
                    let p = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
                    let d = GetDpiForWindow(hwnd);
                    let b = GetSystemMetricsForDpi(SM_CXSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d);
                    let r = &mut p.rgrc[0];
                    (r.left, r.top, r.right, r.bottom) = (r.left + b, r.top + b, r.right - b, r.bottom - b);
                    // Con la barra delle applicazioni a scomparsa la finestra riempirebbe lo schermo intero, e
                    // Windows la tratterebbe come un gioco a tutto schermo: barra, dock e finestre in primo
                    // piano non le passerebbero più sopra. Un pixel in meno in basso basta a evitarlo.
                    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                    if GetMonitorInfoW(MonitorFromRect(r, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() {
                        let m = i.rcMonitor;
                        if r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom {
                            r.bottom -= 1;
                        }
                    }
                }
                return zero;
            }
            WM_NCACTIVATE => return Some(LRESULT(1)),
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_NCHITTEST => {
                let mut p = POINT { x: xy().0 as i32, y: xy().1 as i32 };
                let mut r = RECT::default();
                let _ = ScreenToClient(hwnd, &mut p);
                let _ = GetClientRect(hwnd, &mut r);
                let s = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
                let scala = con(|f| f.scala()).unwrap_or(s);
                if !IsZoomed(hwnd).as_bool() {
                    let b = (6. * s) as i32;
                    let (sx, dx, su, giu) = (p.x < b, p.x >= r.right - b, p.y < b, p.y >= r.bottom - b);
                    let q = match (sx, dx, su, giu) {
                        (true, _, true, _) => HTTOPLEFT,
                        (_, true, true, _) => HTTOPRIGHT,
                        (true, _, _, true) => HTBOTTOMLEFT,
                        (_, true, _, true) => HTBOTTOMRIGHT,
                        (true, ..) => HTLEFT,
                        (_, true, ..) => HTRIGHT,
                        (_, _, true, _) => HTTOP,
                        (_, _, _, true) => HTBOTTOM,
                        _ => 0,
                    };
                    if q != 0 {
                        return Some(LRESULT(q as isize));
                    }
                }
                let mut ingrandisci = false;
                let trascina = con(|f| {
                    let prima = f.s.mouse;
                    f.s.mouse = (p.x as f32 / scala, p.y as f32 / scala);
                    ingrandisci = f.s.colpito() == Some(INGRANDISCI) && f.s.attivo.is_none_or(|k| k == INGRANDISCI);
                    let libero = f.s.mouse.1 < 64. && f.s.colpito().is_none() && !f.s.modale && f.s.attivo.is_none();
                    f.s.mouse = prima;
                    libero
                });
                // Detto così, Windows 11 apre su Ingrandisci le disposizioni delle finestre.
                return Some(LRESULT(if ingrandisci { HTMAXBUTTON } else if trascina == Some(true) { HTCAPTION } else { HTCLIENT } as isize));
            }
            // Quel pulsante ora è "di Windows": i suoi movimenti e i suoi clic arrivano da qui.
            WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => {
                let mut p = POINT { x: xy().0 as i32, y: xy().1 as i32 };
                let _ = ScreenToClient(hwnd, &mut p);
                con(|f| {
                    let s = f.scala();
                    f.s.mouse = (p.x as f32 / s, p.y as f32 / s);
                    let sopra = f.s.colpito();
                    if m != WM_NCMOUSEMOVE {
                        f.s.sopra = sopra;
                        f.evento(if m == WM_NCLBUTTONUP { Evento::Su(1) } else { Evento::Giu(1, false) });
                        return;
                    }
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                    if sopra != f.s.sopra {
                        f.s.sopra = sopra;
                        f.mosso = true;
                    }
                });
                return if m == WM_NCMOUSEMOVE { None } else { zero };
            }
            WM_NCMOUSELEAVE => {
                con(|f| {
                    // Uscendo col tasto premuto si rinuncia, come negli altri pulsanti.
                    if f.s.attivo == Some(INGRANDISCI) {
                        f.s.attivo = None;
                    }
                    if f.s.sopra == Some(INGRANDISCI) {
                        (f.s.mouse, f.s.sopra) = ((-1., -1.), None);
                        f.fotogramma(Evento::Nessuno);
                    }
                });
                return None;
            }
            WM_GETMINMAXINFO => {
                let i = &mut *(l.0 as *mut MINMAXINFO);
                let s = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
                i.ptMinTrackSize = POINT { x: (880. * s) as i32, y: (600. * s) as i32 };
                return zero;
            }
            WM_SIZE => {
                if w.0 as u32 == SIZE_MINIMIZED {
                    let via = con(|f| {
                        f.app.fine_registrazione(f.s.ora);
                        f.mouse.manda(Comando::Visibile(false)); f.luci.segui(false); f.misure.visibile(false);
                        f.app.pref.minimize_tray && !f.chiude && f.nascondi()
                    });
                    if via == Some(true) {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                } else {
                    con(|f| {
                        f.app.massimizzata = w.0 as u32 == SIZE_MAXIMIZED;
                        let (a, b) = f.misura();
                        let s = f.scala();
                        if f.tela.is_none() && IsWindowVisible(hwnd).as_bool() {
                            f.crea_tela();
                        }
                        if f.tela.as_mut().is_some_and(|t| t.dimensiona(a, b, s).is_err()) {
                            f.crea_tela();
                        }
                        f.fotogramma(Evento::Nessuno);
                        SetTimer(Some(hwnd), T_SCALDA, 250, None);
                        f.mouse.manda(Comando::Visibile(true)); f.luci.segui(!f.s.riduci); f.misure.visibile(true);
                    });
                }
                return zero;
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                return zero;
            }
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut p);
                let _ = EndPaint(hwnd, &p);
                con(|f| f.fotogramma(Evento::Nessuno));
                return zero;
            }
            WM_MOUSEMOVE => {
                con(|f| {
                    let s = f.scala();
                    let p = (xy().0 / s, xy().1 / s);
                    if !f.segue {
                        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        f.segue = TrackMouseEvent(&mut t).is_ok();
                    }
                    if p == f.s.mouse {
                        return;
                    }
                    f.s.mouse = p;
                    let sopra = f.s.colpito();
                    // Senza passaggi né trascinamenti il movimento non ridisegna nulla.
                    if sopra != f.s.sopra || f.s.attivo.is_some() {
                        f.s.sopra = sopra;
                        f.mosso = true;
                    }
                });
                return zero;
            }
            WM_MOUSELEAVE => {
                con(|f| {
                    f.segue = false;
                    if f.s.attivo.is_none() {
                        f.s.mouse = (-1., -1.);
                        if f.s.sopra.take().is_some() {
                            f.fotogramma(Evento::Nessuno);
                        }
                    }
                });
                return zero;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_MBUTTONDOWN | WM_MBUTTONDBLCLK | WM_XBUTTONDOWN | WM_XBUTTONDBLCLK | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => {
                let b = match m {
                    WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP => 1,
                    WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_RBUTTONUP => 2,
                    WM_MBUTTONDOWN | WM_MBUTTONDBLCLK | WM_MBUTTONUP => 3,
                    _ => 3 + (w.0 >> 16 & 3) as u8,
                };
                let su = matches!(m, WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP);
                let doppio = matches!(m, WM_LBUTTONDBLCLK);
                if su { let _ = ReleaseCapture(); } else { SetCapture(hwnd); }
                con(|f| {
                    let s = f.scala();
                    f.s.mouse = (xy().0 / s, xy().1 / s);
                    f.s.sopra = f.s.colpito();
                    if !su && f.s.sopra.is_none() && !f.s.modale {
                        f.s.fuoco = None;
                    }
                    f.evento(if su { Evento::Su(b) } else { Evento::Giu(b, doppio) });
                });
                return Some(LRESULT(isize::from(m == WM_XBUTTONUP || m == WM_XBUTTONDOWN)));
            }
            WM_MOUSEWHEEL => {
                con(|f| {
                    let maiusc = w.0 & 4 != 0;
                    let prima = f.rotella.filter(|r| r.1 == maiusc).map_or(0., |r| r.0);
                    f.rotella = Some((prima + (w.0 >> 16) as i16 as f32 / 120., maiusc));
                });
                return zero;
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                // Il codice fisico serve al disegno della tastiera, che si preme insieme a quella vera.
                let codice = (l.0 >> 16 & 0xff) as u16 | ((l.0 >> 24 & 1) as u16) << 8;
                con(|f| {
                    if f.app.sezione == crate::app::Sezione::Tastiera {
                        let ora = crate::luci::orologio() * 1000.;
                        f.app.tasto_fisico(codice, matches!(m, WM_KEYDOWN | WM_SYSKEYDOWN), ora);
                    }
                });
                let su = |k: VIRTUAL_KEY| GetKeyState(k.0.into()) < 0;
                let k = Tasto { vk: w.0 as u16, ctrl: su(VK_CONTROL), maiusc: su(VK_SHIFT), alt: su(VK_MENU) };
                let giu = matches!(m, WM_KEYDOWN | WM_SYSKEYDOWN);
                let ripetuto = giu && l.0 & 0x4000_0000 != 0;
                let registra = con(|f| {
                    let registra = f.app.registra.is_some();
                    if !(registra && ripetuto) {
                        f.evento(if giu { Evento::Tasto(k) } else { Evento::Rilascio(k) });
                    }
                    registra
                });
                // Alt+F4 e simili restano a Windows, tranne mentre si registra una macro.
                if matches!(m, WM_SYSKEYDOWN | WM_SYSKEYUP) && registra != Some(true) && k.vk != VK_F10.0 {
                    return None;
                }
                return zero;
            }
            WM_CHAR => {
                con(|f| {
                    let u = w.0 as u16;
                    if (0xd800..0xdc00).contains(&u) {
                        f.surrogato = u;
                        return;
                    }
                    let v = if (0xdc00..0xe000).contains(&u) { vec![f.surrogato, u] } else { vec![u] };
                    if let Some(Ok(c)) = char::decode_utf16(v).next()
                        && !c.is_control()
                    {
                        f.evento(Evento::Carattere(c));
                    }
                });
                return zero;
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                con(|f| {
                    let su = m == WM_SETFOCUS;
                    f.s.riposo = !su;
                    if su && f.segui_testo() {
                        f.fotogramma(Evento::Nessuno);
                    }
                    if !su {
                        f.app.fine_registrazione(f.s.ora);
                        f.app.premuti = [false; 5];
                        f.app.ctrl = false;
                        f.app.tasti_giu.clear();
                    }
                    let nuovi = f.lettori.as_mut().and_then(|a| a.update_window_focus_state(su));
                    f.annunci.extend(nuovi);
                    f.fotogramma(Evento::Nessuno);
                });
                return zero;
            }
            WM_GETOBJECT => {
                let r = con(|f| {
                    let scala = f.scala();
                    let mut primo = Primo(Some(accesso::albero(&f.s, scala)));
                    f.lettori.as_mut()?.handle_wm_getobject(w, l, &mut primo)
                })??;
                return Some(r.into());
            }
            PULSANTI => {
                con(|f| f.pulsanti_veri());
                return zero;
            }
            WM_HOTKEY if w.0 as i32 == ARRESTO => {
                con(|f| f.ferma_macro());
                return zero;
            }
            DAVANTI => {
                con(|f| f.segui_davanti());
                return zero;
            }
            MACRO_FERMA => {
                con(|f| {
                    f.spegni_macro();
                    f.app.guasto_macro = Some("InputRejected".into());
                    let ora = f.s.ora;
                    f.app.avvisa(ora, errore("InputRejected"), true);
                    f.fotogramma(Evento::Nessuno);
                });
                return zero;
            }
            NOVITA => {
                con(|f| f.novita());
                esegui_effetti();
                return zero;
            }
            PERMESSI => {
                con(|f| {
                    let ora = f.s.ora;
                    (f.app.dando, f.app.permessi.1) = (false, f64::NEG_INFINITY);
                    match w.0 {
                        0 => {}
                        3 => f.app.avvisa(ora, t("permessiAltro"), true),
                        9 => f.app.avvisa(ora, t("bloccoNegato"), true),
                        _ => f.app.avvisa(ora, t("permessiErrore"), true),
                    }
                    f.fotogramma(Evento::Nessuno);
                });
                return zero;
            }
            BLOCCATO => {
                con(|f| {
                    let ora = f.s.ora;
                    (f.app.bloccando, f.app.blocchi.1) = (None, f64::NEG_INFINITY);
                    match w.0 {
                        0 => {}
                        1 => f.app.avvisa(ora, t("bloccoAMeta"), true),
                        _ => f.app.avvisa(ora, t("bloccoNegato"), true),
                    }
                    f.fotogramma(Evento::Nessuno);
                });
                return zero;
            }
            NEGATA => {
                con(|f| {
                    let ora = f.s.ora;
                    if let Some((p, _)) = f.app.chiusura.take() {
                        f.app.da_admin[usize::from(p == crate::sistema::Programma::Armoury)] = true;
                    }
                    f.app.avvisa(ora, t("serveAdmin"), true);
                    f.fotogramma(Evento::Nessuno);
                });
                return zero;
            }
            WM_TIMER => {
                match w.0 {
                    T_CERCA => {
                        let _ = KillTimer(Some(hwnd), T_CERCA);
                        con(|f| {
                            f.mouse.manda(Comando::Cerca);
                            f.luci.manda(Lavoro::Cerca);
                        });
                    }
                    T_SCALDA => { con(|f| f.scalda()); }
                    T_LUCI => { con(|f| { f.leggi_hz(); f.luci.manda(Lavoro::Cerca); f.controlla_aggiornamenti(); }); }
                    _ => { con(|f| f.fotogramma(Evento::Nessuno)); }
                }
                return zero;
            }
            WM_DEVICECHANGE => {
                SetTimer(Some(hwnd), T_CERCA, 750, None);
                return Some(LRESULT(1));
            }
            WM_POWERBROADCAST => {
                match w.0 as u32 {
                    PBT_APMSUSPEND => {
                        con(|f| {
                            f.spegni_macro();
                            f.luci.manda(Lavoro::Sospendi);
                            f.mouse.manda(Comando::Sospendi);
                        });
                    }
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                        con(|f| f.mouse.manda(Comando::Riprendi));
                        SetTimer(Some(hwnd), T_CERCA, 1500, None);
                    }
                    PBT_APMPOWERSTATUSCHANGE => { con(|f| { f.aggiorna_sistema(); f.fotogramma(Evento::Nessuno); }); }
                    _ => {}
                }
                return Some(LRESULT(1));
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                con(|f| {
                    f.aggiorna_sistema();
                    f.fotogramma(Evento::Nessuno);
                });
                return zero;
            }
            VASSOIO => {
                match l.0 as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => riapri(hwnd),
                    WM_RBUTTONUP => menu_vassoio(hwnd),
                    _ => {}
                }
                return zero;
            }
            RIAPRI => {
                riapri(hwnd);
                return zero;
            }
            WM_DISPLAYCHANGE => {
                con(|f| f.leggi_hz());
                return None;
            }
            WM_EXITSIZEMOVE => {
                con(|f| f.leggi_hz());
                con(|f| f.ricorda_posto());
                return zero;
            }
            WM_CLOSE => {
                let resta = con(|f| {
                    f.ricorda_posto();
                    if !f.chiude && f.app.pref.run_background && f.nascondi() {
                        return true;
                    }
                    f.app.lascia_macro();
                    f.spegni_macro();
                    f.aggiorna_vassoio(false);
                    if f.vassoio {
                        let _ = Shell_NotifyIconW(NIM_DELETE, &f.icona_vassoio());
                        f.vassoio = false;
                    }
                    false
                });
                if resta == Some(true) { let _ = ShowWindow(hwnd, SW_HIDE); } else { let _ = DestroyWindow(hwnd); }
                return zero;
            }
            // Il PC si spegne o qualcuno chiede ad Aero di uscire: la tastiera riprende la sua luce prima, non resta congelata.
            WM_ENDSESSION if w.0 != 0 => {
                con(|f| {
                    f.chiude = true;
                    f.luci.chiudi();
                });
                SendMessageW(hwnd, WM_CLOSE, None, None);
                return zero;
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return zero;
            }
            _ if m == SPEGNI.get() && m != 0 => {
                con(|f| f.chiude = true);
                SendMessageW(hwnd, WM_CLOSE, None, None);
                return zero;
            }
            _ if m == RIPRESA.get() && m != 0 => {
                // Esplora risorse è ripartito: l'icona va rimessa.
                con(|f| {
                    let c_era = std::mem::replace(&mut f.vassoio, false);
                    f.aggiorna_vassoio(c_era);
                });
                return zero;
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod prove {
    #[test]
    fn il_ritmo_segue_lo_schermo_e_il_lavoro() {
        use super::passi_per_immagine as p;
        // A 180 Hz: leggera a ogni passo, media a 90 al secondo, pesante a 60 e mai meno.
        assert_eq!([2., 4.4, 6., 10., 40.].map(|c| p(179, c, 1)), [1, 1, 2, 3, 3]);
        assert_eq!([60, 75, 120, 144, 165, 240, 360].map(|hz| p(hz, 1., 1)), [1, 1, 1, 1, 1, 1, 2]);
        assert_eq!(p(60, 30., 1), 1);
        // Al confine non va avanti e indietro: sale solo con margine.
        assert_eq!((p(179, 4., 2), p(179, 3.3, 2), p(179, 4., 1)), (2, 1, 1));
    }
    /// Anche se il disegno parte un po' prima o un po' dopo, ciò che si muove avanza di passi uguali e non resta indietro.
    #[test]
    fn il_tempo_avanza_a_passi_uguali() {
        let passo = 1000. / 179.;
        let (mut ora, mut vera) = (0f64, 0f64);
        for i in 1..400 {
            vera = i as f64 * 2. * passo + [0.9, -0.7, 0.2, 1.3, -1.1][i % 5];
            let nuova = super::a_tempo(ora, vera, passo);
            assert!(((nuova - ora) / passo - 2.).abs() < 0.06, "{i}: {}", (nuova - ora) / passo);
            ora = nuova;
        }
        assert!((ora - vera).abs() < 2., "va a tempo con l'orologio vero");
        // Dopo una sosta si riparte dall'ora vera, e non si torna mai indietro.
        assert_eq!(super::a_tempo(ora, ora + 5000., passo), ora + 5000.);
        assert_eq!(super::a_tempo(ora, ora - 3., passo), ora);
    }
    #[test]
    fn il_testo_grande_ingrandisce_senza_stringere_le_pagine() {
        use super::{zoom, zoom_testo};
        for (l, a) in [(880f32, 600f32), (1080., 720.), (1920., 1040.), (1080., 1880.), (3840., 2100.)] {
            assert_eq!(zoom_testo(l, a, 1.), zoom(l, a), "al 100% non cambia nulla");
            let mut prima = 0.;
            for t in [1., 1.25, 1.5, 2., 2.25] {
                let z = zoom_testo(l, a, t);
                // Le pagine restano sempre almeno 880 x 600, la misura minima già provata in ogni lingua.
                assert!(z >= prima && z >= zoom(l, a) && l / z > 879.9 && a / z > 599.9, "{l}x{a} {t}: {z}");
                prima = z;
            }
        }
        assert!(zoom_testo(1620., 1080., 1.5) > 1.7, "in una finestra grande cresce davvero");
    }
}
