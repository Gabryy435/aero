#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::items_after_test_module)]
#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Installatore di Aero: una schermata, una frase, un tasto. Sceglie la cartella, aggiorna, toglie.
//! Usa lo stesso motore grafico, gli stessi comandi e gli stessi testi di Aero.

#[path = "../accesso.rs"]
#[allow(dead_code)]
mod accesso;
#[path = "../aggiorna.rs"]
#[allow(dead_code)]
mod aggiorna;
#[path = "../app.rs"]
#[allow(dead_code)]
mod app;
#[path = "../aura.rs"]
#[allow(dead_code)]
mod aura;
#[path = "../aura_host.rs"]
#[allow(dead_code)]
mod aura_host;
#[path = "../aura_protocol.rs"]
#[allow(dead_code)]
mod aura_protocol;
#[path = "../blocca.rs"]
#[allow(dead_code)]
mod blocca;
#[path = "../permessi.rs"]
#[allow(dead_code)]
mod permessi;
#[path = "../novita.rs"]
#[allow(dead_code)]
mod novita;
#[path = "../scheda_madre.rs"]
#[allow(dead_code)]
mod scheda_madre;
#[path = "../ventole.rs"]
#[allow(dead_code)]
mod ventole;
#[path = "../wmi.rs"]
#[allow(dead_code)]
mod wmi;
#[path = "../blocchi.rs"]
#[allow(dead_code)]
mod blocchi;
#[path = "../bozze.rs"]
#[allow(dead_code)]
mod bozze;
#[path = "../comandi.rs"]
#[allow(dead_code)]
mod comandi;
#[path = "../componenti.rs"]
#[allow(dead_code)]
mod componenti;
#[path = "../disegno.rs"]
#[allow(dead_code)]
mod disegno;
#[path = "../dpi_vista.rs"]
#[allow(dead_code)]
mod dpi_vista;
#[path = "../effetti_tastiera.rs"]
#[allow(dead_code)]
mod effetti_tastiera;
#[path = "../migra.rs"]
#[allow(dead_code)]
mod migra;
#[path = "../misure.rs"]
#[allow(dead_code)]
mod misure;
#[path = "../tavolozza.rs"]
#[allow(dead_code)]
mod tavolozza;
#[path = "../falchion.rs"]
#[allow(dead_code)]
mod falchion;
#[path = "../finestra.rs"]
#[allow(dead_code)]
mod finestra;
#[path = "../foto.rs"]
#[allow(dead_code)]
mod foto;
#[path = "../gfx.rs"]
#[allow(dead_code)]
mod gfx;
#[path = "../hid.rs"]
#[allow(dead_code)]
mod hid;
#[path = "../home.rs"]
#[allow(dead_code)]
mod home;
#[path = "../in_mano.rs"]
#[allow(dead_code)]
mod in_mano;
#[path = "../impostazioni.rs"]
#[allow(dead_code)]
mod impostazioni;
#[path = "../ingresso.rs"]
#[allow(dead_code)]
mod ingresso;
#[path = "../keyboard.rs"]
#[allow(dead_code)]
mod keyboard;
#[path = "../layout.rs"]
#[allow(dead_code)]
mod layout;
#[path = "../lingue.rs"]
#[allow(dead_code)]
mod lingue;
#[path = "../liquido.rs"]
#[allow(dead_code)]
mod liquido;
#[path = "../luci.rs"]
#[allow(dead_code)]
mod luci;
#[path = "../macro_vista.rs"]
#[allow(dead_code)]
mod macro_vista;
#[path = "../macros.rs"]
#[allow(dead_code)]
mod macros;
#[path = "../metronomo.rs"]
#[allow(dead_code)]
mod metronomo;
#[path = "../memoria.rs"]
#[allow(dead_code)]
mod memoria;
#[path = "../menu.rs"]
#[allow(dead_code)]
mod menu;
#[path = "../motore.rs"]
#[allow(dead_code)]
mod motore;
#[path = "../mouse.rs"]
#[allow(dead_code)]
mod mouse;
#[path = "../pannello.rs"]
#[allow(dead_code)]
mod pannello;
#[path = "../preferenze.rs"]
#[allow(dead_code)]
mod preferenze;
#[path = "../pulsanti_vista.rs"]
#[allow(dead_code)]
mod pulsanti_vista;
#[path = "../scatti.rs"]
#[allow(dead_code)]
mod scatti;
#[path = "../sistema.rs"]
#[allow(dead_code)]
mod sistema;
#[path = "../tastiera_vista.rs"]
#[allow(dead_code)]
mod tastiera_vista;
#[path = "../tema.rs"]
#[allow(dead_code)]
mod tema;
#[path = "../ui.rs"]
#[allow(dead_code)]
mod ui;
mod lavoro;

use accesso::{Mani, Primo};
use componenti::Peso;
use disegno::Icona;
use gfx::{Allinea, Tela, rett};
use lavoro::{Guaio, Posto, TOGLI, VERSIONE};
use lingue::t;
use sistema::wide;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use tema::{Colore, MARGINE, Stile, TONDO, Tema};
use ui::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const LARGA: f32 = 640.;
const ALTA: f32 = 612.;
const NOVITA: u32 = WM_APP + 1;

#[derive(Clone, Debug, PartialEq)]
enum Pagina {
    Scelta,
    Lavoro,
    Fatto,
    Errore(String),
    Togliere,
    Tolta,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Effetto {
    Installa,
    Togli,
    Cartella,
    Apri,
    Riduci,
    Chiudi,
}
struct App {
    posto: Posto,
    pagina: Pagina,
    /// La cartella in cui finirà Aero, già completa.
    dove: PathBuf,
    /// Versione già installata.
    prima: Option<String>,
    desktop: bool,
    /// Dare ad Aero il permesso di amministratore una volta per tutte.
    permessi: bool,
    /// Aero è installata, ma Windows non ha dato il permesso.
    negato: bool,
    dati: bool,
    ci_sono_dati: bool,
    disinstalla: bool,
    effetti: Vec<Effetto>,
    vista: Option<Pagina>,
}
impl App {
    fn nuova(posto: Posto, togliere: Option<PathBuf>) -> Self {
        let c = lavoro::installata(&posto);
        let disinstalla = togliere.is_some();
        Self {
            pagina: if disinstalla { Pagina::Togliere } else { Pagina::Scelta },
            desktop: c.is_none() || lavoro::icona_sul_desktop(&posto),
            permessi: !posto.di_prova() && permessi::copia().is_some_and(|f| permessi::stato_di(&f) != permessi::Stato::No), negato: false,
            dove: togliere.or(c.as_ref().map(|x| x.0.clone())).unwrap_or(posto.proposta.clone()),
            prima: c.map(|x| x.1), ci_sono_dati: lavoro::ha_dati(&posto), posto, dati: false, disinstalla, effetti: vec![], vista: None,
        }
    }

    fn disegna(&mut self, ui: &mut Ui) {
        let tema = ui.tema;
        let (l, a) = ui.t.misure();
        let cx = l / 2.;
        let al_lavoro = self.pagina == Pagina::Lavoro;
        match self.pagina.clone() {
            Pagina::Scelta if self.prima.as_deref().is_some_and(|v| aggiorna::piu_nuova(v, VERSIONE)) => {
                self.testa(ui, cx, t("i_nuova_t"), t("i_nuova_f"), Some(true));
                self.grande(ui, "avanti", cx, 384., t("chiudi"), Effetto::Chiudi);
            }
            Pagina::Scelta => {
                let (titolo, frase, tasto) = match self.prima.as_deref() {
                    None => ("i_installa_t", "i_installa_f", "i_installa"),
                    Some(v) if aggiorna::piu_nuova(VERSIONE, v) => ("i_aggiorna_t", "i_aggiorna_f", "aggiornaDa"),
                    _ => ("i_ce_t", "i_ce_f", "i_ancora"),
                };
                self.testa(ui, cx, t(titolo), t(frase), None);
                let r = rett(MARGINE + 24., 316., l - 2. * MARGINE - 48., 186.);
                ui.t.lastra(r, TONDO, &tema);
                let q = rett(r.x + 24., r.y + 6., r.l - 48., 58.);
                let lb = ui.larghezza_pulsante(t("i_cambia"));
                let dove = accorcia(ui, &self.dove.to_string_lossy(), q.l - lb - 16.);
                let tagliato = ui.etichetta(rett(q.x, q.y, q.l - lb - 12., q.a), t("i_dove"), &dove, 1.);
                ui.nodo(id("cartella"), rett(q.x, q.y + 8., q.l - lb - 16., 42.), Ruolo::Testo, &format!("{}: {}", t("i_dove"), self.dove.display()), Extra::default());
                ui.s.nodi.last_mut().unwrap().tagliato = tagliato;
                if ui.pulsante(id("cambia"), rett(q.destra() - lb, q.cy() - 20., lb, 40.), t("i_cambia"), Peso::Secondario, false) {
                    self.effetti.push(Effetto::Cartella);
                }
                ui.filo(q.x, q.basso(), q.l);
                if ui.riga_interruttore(id("desktop"), q.sposta(0., 58.), t("i_desktop"), "", self.desktop, false) {
                    self.desktop ^= true;
                }
                ui.filo(q.x, q.basso() + 58., q.l);
                if ui.riga_interruttore(id("permessi"), q.sposta(0., 116.), t("permessi"), t("i_permessi_f"), self.permessi, false) {
                    self.permessi ^= true;
                }
                self.grande(ui, "avanti", cx, 522., t(tasto), Effetto::Installa);
            }
            Pagina::Togliere => {
                self.testa(ui, cx, t("i_togli_t"), t("i_togli_f"), None);
                if self.ci_sono_dati {
                    let r = rett(MARGINE + 24., 316., l - 2. * MARGINE - 48., 70.);
                    ui.t.lastra(r, TONDO, &tema);
                    if ui.riga_interruttore(id("dati"), rett(r.x + 24., r.y + 6., r.l - 48., 58.), t("i_dati"), t("i_dati_f"), self.dati, false) {
                        self.dati ^= true;
                    }
                }
                self.grande(ui, "togli", cx, 412., t("i_togli"), Effetto::Togli);
                self.sotto(ui, cx, 472., t("annulla"), Effetto::Chiudi);
            }
            Pagina::Lavoro => {
                self.testa(ui, cx, t(if self.disinstalla { "i_tolgo" } else { "i_lavoro" }), t("i_permesso"), None);
                // Non si sa quanto manca: si vede solo che sta lavorando.
                let r = rett(cx - 110., 344., 220., 4.);
                ui.t.riempi(r, 2., ui.velina(0.16));
                let p = if ui.s.riduci { 0.5 } else { (ui.s.ora as f32 / 900.).sin() * 0.5 + 0.5 };
                ui.s.in_moto |= !ui.s.riduci;
                ui.t.riempi(rett(r.x + (r.l - 72.) * p, r.y, 72., 4.), 2., tema.accento);
            }
            Pagina::Fatto => {
                self.testa(ui, cx, t("i_fatto_t"), t(if self.negato { "i_fatto_no" } else { "i_fatto_f" }), Some(true));
                self.grande(ui, "apri", cx, 372., t("apri"), Effetto::Apri);
                self.sotto(ui, cx, 432., t("chiudi"), Effetto::Chiudi);
            }
            Pagina::Tolta => {
                let frase = if self.ci_sono_dati && !self.dati { "i_tolta_dati" } else { "i_tolta_f" };
                self.testa(ui, cx, t("i_tolta_t"), t(frase), Some(true));
                self.grande(ui, "chiudi", cx, 372., t("chiudi"), Effetto::Chiudi);
            }
            Pagina::Errore(e) => {
                self.testa(ui, cx, t("i_errore_t"), &e, Some(false));
                self.grande(ui, "riprova", cx, 384., t("riprova"), if self.disinstalla { Effetto::Togli } else { Effetto::Installa });
                if self.disinstalla {
                    self.sotto(ui, cx, 444., t("chiudi"), Effetto::Chiudi);
                } else {
                    self.sotto(ui, cx, 444., t("i_altra"), Effetto::Cartella);
                }
            }
        }
        ui.testo(MARGINE, a - 34., &aggiorna::questa(), Stile::Secondario, tema.secondario, Allinea::Inizio);
        let nuova = ui.anima(id("vista"), 1., 260.);
        ui.t.sfuma(1. - nuova);
        ui.t.sopra();
        ui.strato = 3;
        for (i, (icona, nome, e)) in [(Icona::Riduci, "riduci", Effetto::Riduci), (Icona::Chiudi, "chiudi", Effetto::Chiudi)].into_iter().enumerate() {
            // A metà copia non si chiude: finisce in un attimo.
            if !(al_lavoro && e == Effetto::Chiudi) && ui.icona_pulsante(idn("finestra", i), rett(l - 14. - 64. + 32. * i as f32, 17., 32., 32.), icona, t(nome), None) {
                self.effetti.push(e);
            }
        }
        ui.strato = 0;
        if let Evento::Tasto(k) = ui.evento
            && k.vk == tasti::ESC
            && !al_lavoro
        {
            self.effetti.push(Effetto::Chiudi);
            ui.consuma();
        }
    }
    /// Il nome di Aero, il titolo e una frase. `esito`: finita bene, finita male, o non ancora.
    fn testa(&self, ui: &mut Ui, cx: f32, titolo: &str, frase: &str, esito: Option<bool>) {
        let tema = ui.tema;
        // A fine lavoro il punto del nome diventa il segno: è andata, oppure no.
        let (la, lp) = (ui.t.largo("aero", Stile::Insegna), if esito.is_some() { 38. } else { ui.t.largo(".", Stile::Insegna) });
        let (x0, y0) = ((cx - (la + lp) / 2.).round(), 88.);
        ui.t.testo("aero", x0, y0, Stile::Insegna, tema.testo, Allinea::Inizio);
        ui.nodo(id("marchio"), rett(x0, y0, la + lp, Stile::Insegna.riga()), Ruolo::Immagine, "Aero", Extra::default());
        if esito.is_none() {
            ui.t.testo(".", x0 + la, y0, Stile::Insegna, tema.accento, Allinea::Inizio);
        }
        if let Some(bene) = esito {
            let (x, y) = (x0 + la + 23., y0 + 71.);
            ui.t.cerchio(x, y, 15., if bene { tema.accento } else { tema.ambra });
            ui.t.icona(if bene { Icona::Spunta } else { Icona::Attenzione }, x - 10., y - 10., if bene { tema.su_accento } else { tema.sfondo });
        }
        let lt = ui.t.testo(titolo, cx, 228., Stile::Grande, tema.testo, Allinea::Centro);
        ui.nodo(id("titolo"), rett(cx - lt / 2., 228., lt, 40.), Ruolo::Stato, titolo, Extra::default());
        ui.paragrafo(rett(cx - 250., 274., 500., 0.), frase, Stile::Testo, tema.secondario, 3, Allinea::Centro);
    }
    /// L'azione della pagina, una sola.
    fn grande(&mut self, ui: &mut Ui, chi: &str, cx: f32, y: f32, testo: &str, e: Effetto) {
        let l = (ui.larghezza_alto(testo, 48.) + 24.).max(200.);
        if ui.pulsante(id(chi), rett((cx - l / 2.).round(), y, l, 48.), testo, Peso::Primario, false) {
            self.effetti.push(e);
        }
    }
    fn sotto(&mut self, ui: &mut Ui, cx: f32, y: f32, testo: &str, e: Effetto) {
        let l = ui.larghezza_pulsante(testo);
        if ui.pulsante(id("sotto"), rett((cx - l / 2.).round(), y, l, 40.), testo, Peso::Secondario, false) {
            self.effetti.push(e);
        }
    }
    fn transizione(&mut self, t: &mut Tela, s: &mut Stato) {
        if self.vista.as_ref() != Some(&self.pagina) && self.vista.replace(self.pagina.clone()).is_some() {
            t.dissolvi();
            s.ferma(id("vista"), 0.);
        }
    }
    fn finito(&mut self, r: Result<PathBuf, Guaio>) {
        self.pagina = match r {
            Ok(d) => {
                self.dove = d;
                self.negato = NEGATO.swap(false, std::sync::atomic::Ordering::Relaxed);
                if self.disinstalla { Pagina::Tolta } else { Pagina::Fatto }
            }
            Err(Guaio::Permesso) => Pagina::Errore(t("i_e_permesso").into()),
            Err(Guaio::Testo(e)) => Pagina::Errore(e),
        };
    }
}

/// Lo dice il filo che installa: Aero c'è, il permesso no.
static NEGATO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Un percorso lungo perde il mezzo: contano il disco e l'ultima cartella.
fn accorcia(ui: &mut Ui, s: &str, l: f32) -> String {
    let v: Vec<char> = s.chars().collect();
    let mut via = 0;
    loop {
        let testo = if via == 0 { s.to_string() } else {
            let meta = (v.len() - via) / 2;
            format!("{}…{}", v[..meta].iter().collect::<String>(), v[meta + via..].iter().collect::<String>())
        };
        if via + 8 >= v.len() || ui.t.largo(&testo, Stile::Secondario) <= l {
            return testo;
        }
        via += 1;
    }
}

fn passata(t: &mut Tela, s: &mut Stato, app: &mut App, tema: Tema, vetro: bool, e: Evento, muta: bool) -> bool {
    t.muta = muta;
    (t.vetro, t.sfoca, t.opaco) = (vetro, 8., 0.2);
    if !muta {
        app.transizione(t, s);
    }
    t.inizia(&tema);
    let mut ui = Ui::nuova(t, s, tema, e);
    app.disegna(&mut ui);
    ui.finisci();
    t.finisci()
}

// ---------- finestra ----------

struct Finestra {
    hwnd: HWND,
    tela: Option<Tela>,
    s: Stato,
    app: App,
    inizio: std::time::Instant,
    segue: bool,
    lettori: accesskit_windows::Adapter,
    richieste: Receiver<(Id, Azione)>,
    annunci: Vec<accesskit_windows::QueuedEvents>,
    esiti: (Sender<Result<PathBuf, Guaio>>, Receiver<Result<PathBuf, Guaio>>),
    codice: i32,
}
thread_local! {
    static F: RefCell<Option<Finestra>> = const { RefCell::new(None) };
    static RIFAI: Cell<bool> = const { Cell::new(false) };
}
fn con<R>(f: impl FnOnce(&mut Finestra) -> R) -> Option<R> {
    F.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.as_mut().map(f)))
}

impl Finestra {
    fn scala(&self) -> f32 {
        // Su uno schermo piccolo la finestra è più bassa: si rimpicciolisce tutto insieme.
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        (r.bottom as f32 / ALTA).min(r.right as f32 / LARGA).max(0.3)
    }
    fn crea_tela(&mut self) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        for software in [false, true] {
            if let Ok(mut t) = Tela::nuova(software)
                && t.finestra(self.hwnd, r.right as u32, r.bottom as u32, self.scala()).is_ok()
            {
                self.tela = Some(t);
                return;
            }
        }
    }
    fn tema(&mut self) -> (Tema, bool) {
        unsafe {
            let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
            let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some((&raw mut h).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            if h.dwFlags.contains(HCF_HIGHCONTRASTON) {
                let c = |i| {
                    let v = GetSysColor(i);
                    Colore::hex((v & 0xff) << 16 | v & 0xff00 | v >> 16 & 0xff)
                };
                return (tema::alto_contrasto(c(COLOR_WINDOW), c(COLOR_WINDOWTEXT), c(COLOR_HIGHLIGHT), c(COLOR_HIGHLIGHTTEXT), c(COLOR_BTNFACE)), false);
            }
            let mut animazioni = windows::core::BOOL(1);
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut animazioni).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            self.s.riduci = !animazioni.as_bool();
        }
        (tema::scegli("Carbon", true), !sistema::risparmio_batteria() && self.tela.as_ref().is_some_and(|t| !t.software))
    }
    fn fotogramma(&mut self, e: Evento) {
        self.s.ora = self.inizio.elapsed().as_secs_f64() * 1000.;
        let (tema, vetro) = self.tema();
        self.s.ridisegna = false;
        for giro in 0..2 {
            let Some(t) = &mut self.tela else { return };
            if giro == 0 && e != Evento::Nessuno {
                passata(t, &mut self.s, &mut self.app, tema, vetro, e.clone(), true);
            }
            if passata(t, &mut self.s, &mut self.app, tema, vetro, Evento::Nessuno, false) {
                break;
            }
            // Scheda grafica persa: si ricrea tutto e si ridisegna.
            self.tela = None;
            self.crea_tela();
        }
        self.s.in_moto |= self.s.ridisegna;
        let (scala, s) = (self.scala(), &self.s);
        self.annunci.extend(self.lettori.update_if_active(|| accesso::albero(s, scala)));
    }
}

/// Fuori dal prestito della finestra: qui si aprono altre finestre e si avvia il lavoro.
fn esegui_effetti() {
    while let Some(v) = con(|f| std::mem::take(&mut f.app.effetti)).filter(|v| !v.is_empty()) {
        let Some(hwnd) = con(|f| f.hwnd) else { return };
        for e in v {
            match e {
                Effetto::Riduci => unsafe { let _ = ShowWindow(hwnd, SW_MINIMIZE); },
                Effetto::Chiudi => unsafe { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); },
                Effetto::Apri => {
                    let ok = con(|f| lavoro::apri(&f.app.dove)).unwrap_or(false);
                    if ok {
                        unsafe { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                    }
                }
                Effetto::Cartella => {
                    let ora = con(|f| f.app.dove.clone()).unwrap_or_default();
                    let scelta = match scegli(hwnd, &ora) {
                        Ok(None) => continue,
                        Ok(Some(p)) => lavoro::cartella(&p),
                        Err(e) => Err(Guaio::Testo(lingue::con("i_e_altro", e.message()))),
                    };
                    con(|f| match scelta {
                        Ok(d) => (f.app.dove, f.app.pagina) = (d, Pagina::Scelta),
                        Err(e) => f.app.finito(Err(e)),
                    });
                }
                Effetto::Installa | Effetto::Togli => {
                    let Some((posto, dove, desktop, dati, permessi, manda)) = con(|f| {
                        f.app.pagina = Pagina::Lavoro;
                        (f.app.posto.clone(), f.app.dove.clone(), f.app.desktop, f.app.dati, f.app.permessi, f.esiti.0.clone())
                    }) else { return };
                    let h = hwnd.0 as isize;
                    std::thread::spawn(move || {
                        let inizio = std::time::Instant::now();
                        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
                        let r = if e == Effetto::Installa { lavoro::installa(&posto, &dove, desktop, h) } else { lavoro::disinstalla(&posto, &dove, dati, h).map(|()| dove) };
                        // I permessi vengono dopo: se Windows dice di no Aero è installata lo stesso.
                        if let Ok(d) = &r && e == Effetto::Installa && !lavoro::permessi(&posto, d, permessi, h) {
                            NEGATO.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        // Più veloce di così sarebbe solo un lampo sullo schermo.
                        std::thread::sleep(std::time::Duration::from_millis(700).saturating_sub(inizio.elapsed()));
                        let _ = manda.send(r);
                        unsafe { let _ = PostMessageW(Some(HWND(h as _)), NOVITA, WPARAM(0), LPARAM(0)); }
                    });
                }
            }
        }
        con(|f| f.fotogramma(Evento::Nessuno));
    }
    for q in con(|f| std::mem::take(&mut f.annunci)).unwrap_or_default() {
        q.raise();
    }
}

fn scegli(hwnd: HWND, ora: &Path) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT | FOS_PICKFOLDERS)?;
        d.SetTitle(PCWSTR(wide(t("i_scegli")).as_ptr()))?;
        // Si parte dalla prima cartella che esiste già.
        if let Some(c) = ora.ancestors().skip(1).find(|x| x.is_dir())
            && let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide(&c.to_string_lossy()).as_ptr()), None)
        {
            let _ = d.SetDefaultFolder(&i);
        }
        if let Err(e) = d.Show(Some(hwnd)) {
            // Chi annulla non ha sbagliato niente.
            return if e.code() == ERROR_CANCELLED.to_hresult() { Ok(None) } else { Err(e) };
        }
        let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let r = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0.cast()));
        Ok(r)
    }
}

fn apri_finestra(app: App, verticale: bool) -> Result<i32, String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let titolo = wide(t(if app.disinstalla { "i_togli" } else { "i_installa_t" }));
        let ist: HINSTANCE = GetModuleHandleW(None).map_err(|e| e.message())?.into();
        let icona = LoadImageW(Some(ist), PCWSTR(1 as _), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE).map(|h| HICON(h.0)).unwrap_or_default();
        let classe = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(procedura), hInstance: ist, hIcon: icona, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: w!("AeroInstallatore"), ..Default::default() };
        RegisterClassExW(&classe);
        let stile = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let hwnd = CreateWindowExW(WS_EX_APPWINDOW, w!("AeroInstallatore"), PCWSTR(titolo.as_ptr()), stile, CW_USEDEFAULT, CW_USEDEFAULT, LARGA as i32, ALTA as i32, None, None, Some(ist), None).map_err(|e| e.message())?;
        let mut m = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        if verticale {
            // Le prove non si aprono sopra ciò che c'è sul monitor principale.
            unsafe extern "system" fn uno(m: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> windows::core::BOOL {
                unsafe {
                    if (*r).bottom - (*r).top > (*r).right - (*r).left {
                        *(l.0 as *mut HMONITOR) = m;
                    }
                }
                true.into()
            }
            let _ = EnumDisplayMonitors(None, None, Some(uno), LPARAM(&raw mut m as isize));
        }
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let a = i.rcWork;
        let s = (dx as f32 / 96.).min((a.bottom - a.top) as f32 / (ALTA + 24.));
        let (l, h) = ((LARGA * s) as i32, (ALTA * s) as i32);
        for _ in 0..2 {
            let _ = SetWindowPos(hwnd, None, (a.left + a.right - l) / 2, (a.top + a.bottom - h) / 2, l, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyTopHeight: 1, ..Default::default() });
        let scuro = windows::core::BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const scuro).cast(), 4);
        let (manda, richieste) = channel();
        let h2 = hwnd.0 as isize;
        let sveglia = Box::new(move || { let _ = PostMessageW(Some(HWND(h2 as _)), NOVITA, WPARAM(0), LPARAM(0)); });
        let lettori = accesskit_windows::Adapter::new(hwnd, false, Mani(manda, sveglia));
        let mut f = Finestra { hwnd, tela: None, s: Stato::default(), app, inizio: std::time::Instant::now(), segue: false, lettori, richieste, annunci: vec![], esiti: channel(), codice: 0 };
        f.crea_tela();
        if f.tela.is_none() {
            return Err(t("i_e_grafica").into());
        }
        f.fotogramma(Evento::Nessuno);
        F.with(|x| *x.borrow_mut() = Some(f));
        let _ = ShowWindow(hwnd, if verticale { SW_SHOWNOACTIVATE } else { SW_SHOW });
        if !verticale {
            let _ = SetForegroundWindow(hwnd);
        }
        let mut m = MSG::default();
        loop {
            let muove = con(|f| f.s.in_moto && !IsIconic(f.hwnd).as_bool()).unwrap_or(false);
            let c_e = if muove { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() } else { GetMessageW(&mut m, None, 0, 0).as_bool() };
            if m.message == WM_QUIT {
                break;
            }
            if c_e {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            } else if muove {
                con(|f| f.fotogramma(Evento::Nessuno));
                esegui_effetti();
            }
        }
        Ok(F.with(|x| x.borrow_mut().take()).map_or(0, |f| f.codice))
    }
}

extern "system" fn procedura(hwnd: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let occupata = F.with(|c| c.try_borrow_mut().is_err());
    if occupata && matches!(m, NOVITA | WM_SIZE | WM_SETTINGCHANGE) {
        RIFAI.set(true);
        return LRESULT(0);
    }
    let r = tratta(hwnd, m, w, l);
    if !occupata {
        if RIFAI.take() {
            unsafe { let _ = PostMessageW(Some(hwnd), NOVITA, WPARAM(0), LPARAM(0)); }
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
            WM_NCCALCSIZE if w.0 != 0 => return zero,
            WM_NCACTIVATE | WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_NCHITTEST => {
                let mut p = POINT { x: xy().0 as i32, y: xy().1 as i32 };
                let _ = ScreenToClient(hwnd, &mut p);
                let trascina = con(|f| {
                    let (s, prima) = (f.scala(), f.s.mouse);
                    f.s.mouse = (p.x as f32 / s, p.y as f32 / s);
                    let libero = f.s.mouse.1 < 64. && f.s.colpito().is_none() && f.s.attivo.is_none();
                    f.s.mouse = prima;
                    libero
                });
                return Some(LRESULT(if trascina == Some(true) { HTCAPTION } else { HTCLIENT } as isize));
            }
            WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => {
                con(|f| {
                    let s = f.scala();
                    if f.tela.as_mut().is_some_and(|t| t.dimensiona((l.0 & 0xffff) as u32, (l.0 >> 16 & 0xffff) as u32, s).is_err()) {
                        f.crea_tela();
                    }
                    f.fotogramma(Evento::Nessuno);
                });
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
                    if !f.segue {
                        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        f.segue = TrackMouseEvent(&mut t).is_ok();
                    }
                    f.s.mouse = (xy().0 / s, xy().1 / s);
                    let sopra = f.s.colpito();
                    if sopra != f.s.sopra || f.s.attivo.is_some() {
                        f.s.sopra = sopra;
                        f.fotogramma(Evento::Muovi);
                    }
                });
                return zero;
            }
            WM_MOUSELEAVE => {
                con(|f| {
                    f.segue = false;
                    if f.s.attivo.is_none() {
                        (f.s.mouse, f.s.sopra) = ((-1., -1.), None);
                        f.fotogramma(Evento::Nessuno);
                    }
                });
                return zero;
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP => {
                let su = m == WM_LBUTTONUP;
                if su { let _ = ReleaseCapture(); } else { SetCapture(hwnd); }
                con(|f| {
                    let s = f.scala();
                    f.s.mouse = (xy().0 / s, xy().1 / s);
                    f.s.sopra = f.s.colpito();
                    f.fotogramma(if su { Evento::Su(1) } else { Evento::Giu(1, false) });
                });
                return zero;
            }
            WM_KEYDOWN | WM_KEYUP => {
                let su = |k: VIRTUAL_KEY| GetKeyState(k.0.into()) < 0;
                let k = Tasto { vk: w.0 as u16, ctrl: su(VK_CONTROL), maiusc: su(VK_SHIFT), alt: su(VK_MENU) };
                con(|f| f.fotogramma(if m == WM_KEYDOWN { Evento::Tasto(k) } else { Evento::Rilascio(k) }));
                return zero;
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                con(|f| {
                    let nuovi = f.lettori.update_window_focus_state(m == WM_SETFOCUS);
                    f.annunci.extend(nuovi);
                });
                return zero;
            }
            WM_GETOBJECT => {
                let r = con(|f| {
                    let mut primo = Primo(Some(accesso::albero(&f.s, f.scala())));
                    f.lettori.handle_wm_getobject(w, l, &mut primo)
                })??;
                return Some(r.into());
            }
            NOVITA | WM_SETTINGCHANGE => {
                con(|f| {
                    while let Ok(r) = f.esiti.1.try_recv() {
                        f.codice = i32::from(r.is_err());
                        f.app.finito(r);
                    }
                    while let Ok((k, a)) = f.richieste.try_recv() {
                        if let Some(e) = accesso::evento(&f.s, k, a) {
                            f.fotogramma(e);
                        }
                    }
                    f.fotogramma(Evento::Nessuno);
                });
                return zero;
            }
            WM_CLOSE => {
                // A metà copia si aspetta: dura un attimo.
                if con(|f| f.app.pagina == Pagina::Lavoro) != Some(true) {
                    let _ = DestroyWindow(hwnd);
                }
                return zero;
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return zero;
            }
            _ => {}
        }
    }
    None
}

fn main() {
    // Le librerie caricate dopo l'avvio si cercano solo fra quelle di Windows.
    unsafe { let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32); }
    // In inglese per tutti: la lingua si sceglie alla prima apertura di Aero.
    lingue::scegli("en");
    let args: Vec<String> = std::env::args().collect();
    let dopo = |a: &str| args.iter().position(|x| x == a).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    // La copia avviata come amministratore fa una cosa sola, su una cartella controllata, e si chiude.
    match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("--copia"), Some(d)) => std::process::exit(i32::from(lavoro::cartella(Path::new(d)).and_then(|d| lavoro::copia(&d)).is_err())),
        (Some("--togli"), Some(d)) => std::process::exit(i32::from(lavoro::cartella(Path::new(d)).and_then(|d| lavoro::togli_file(&d)).is_err())),
        _ => {}
    }
    if let Some(d) = dopo("--scatti") {
        std::process::exit(scatti(&d));
    }
    let prova = dopo("--prova").filter(|d| d.is_absolute());
    let posto = prova.as_deref().map_or_else(Posto::vero, Posto::prova);
    let mut togliere = None;
    if args.iter().any(|a| a == "--disinstalla") {
        let Some(d) = dopo("--da") else {
            let io = std::env::current_exe().unwrap_or_default();
            if let Err(e) = lavoro::trasloca(io.parent().unwrap_or(Path::new("")), prova.as_deref()) {
                errore(&lingue::con("i_e_altro", e));
            }
            return;
        };
        if !d.join(TOGLI).is_file() {
            errore(t("i_e_manca"));
        }
        togliere = Some(d);
    }
    match apri_finestra(App::nuova(posto, togliere), prova.is_some()) {
        Ok(c) => std::process::exit(c),
        Err(e) => errore(&e),
    }
}
fn errore(testo: &str) {
    unsafe { MessageBoxW(None, PCWSTR(wide(testo).as_ptr()), w!("Aero"), MB_ICONERROR) };
    std::process::exit(1);
}

/// Ogni schermata disegnata senza finestra, e i difetti che si vedono a occhio cercati a macchina.
fn scatti(dir: &Path) -> i32 {
    let _ = std::fs::create_dir_all(dir);
    let mut guasti = vec![];
    for (nome, prepara) in SCENE {
        let mut app = App::nuova(Posto::prova(&dir.join("vuota")), None);
        app.dove = r"C:\Users\io\AppData\Local\Programs\Aero".into();
        prepara(&mut app);
        let mut t = Tela::nuova(false).expect("grafica");
        t.dimensiona((LARGA * 1.5) as u32, (ALTA * 1.5) as u32, 1.5).unwrap();
        let mut s = Stato { ora: 1000., ..Default::default() };
        for _ in 0..4 {
            s.ora += 400.;
            passata(&mut t, &mut s, &mut app, tema::scegli("Carbon", true), true, Evento::Nessuno, false);
        }
        let _ = t.salva_png(&dir.join(format!("{nome}.png")));
        guasti.extend(difetti(&s).into_iter().map(|g| format!("{nome}: {g}")));
    }
    let _ = std::fs::write(dir.join("difetti.txt"), guasti.join("\n"));
    i32::from(!guasti.is_empty())
}
type Prepara = fn(&mut App);
const SCENE: &[(&str, Prepara)] = &[
    ("scelta", |_| {}),
    ("scelta-lunga", |a| a.dove = r"D:\Programmi\una cartella con un nome davvero lunghissimo\un'altra ancora più lunga di prima\Aero".into()),
    ("aggiorna", |a| a.prima = Some("0.7.2".into())),
    ("uguale", |a| a.prima = Some(VERSIONE.into())),
    ("nuova", |a| a.prima = Some("99.0.0".into())),
    ("lavoro", |a| a.pagina = Pagina::Lavoro),
    ("fatto", |a| a.pagina = Pagina::Fatto),
    ("errore", |a| a.pagina = Pagina::Errore(t("i_e_disco").into())),
    ("togliere", |a| (a.pagina, a.disinstalla, a.ci_sono_dati) = (Pagina::Togliere, true, true)),
    ("tolta", |a| (a.pagina, a.disinstalla, a.ci_sono_dati) = (Pagina::Tolta, true, true)),
];
fn difetti(s: &Stato) -> Vec<String> {
    let mut v = vec![];
    let muto = |n: &Nodo| matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato | Ruolo::Immagine);
    for (i, n) in s.nodi.iter().enumerate() {
        if n.tagliato {
            v.push(format!("testo tagliato: {}", n.nome));
        }
        if !muto(n) && (n.r.l < 31.9 || n.r.a < 27.9) {
            v.push(format!("area piccola: {}", n.nome));
        }
        if n.r.x < 7.5 || n.r.destra() > LARGA - 7.5 || n.r.y < 7.5 || n.r.basso() > ALTA - 7.5 {
            v.push(format!("fuori margine: {}", n.nome));
        }
        for q in &s.nodi[i + 1..] {
            let (x, y) = (n.r.destra().min(q.r.destra()) - n.r.x.max(q.r.x), n.r.basso().min(q.r.basso()) - n.r.y.max(q.r.y));
            if x > 2. && y > 2. {
                v.push(format!("sovrapposti: {} / {}", n.nome, q.nome));
            }
        }
    }
    v
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn nessun_difetto_e_ogni_tasto_fa_la_sua_cosa() {
        for lingua in preferenze::LINGUE {
        lingue::scegli(lingua);
        for (nome, tasto, atteso) in [("scelta", "avanti", Effetto::Installa), ("scelta", "cambia", Effetto::Cartella), ("aggiorna", "avanti", Effetto::Installa), ("nuova", "avanti", Effetto::Chiudi), ("fatto", "apri", Effetto::Apri), ("errore", "riprova", Effetto::Installa), ("togliere", "togli", Effetto::Togli), ("togliere", "sotto", Effetto::Chiudi), ("tolta", "chiudi", Effetto::Chiudi)] {
            let mut app = App::nuova(Posto::prova(Path::new(r"C:\non-c-e")), None);
            SCENE.iter().find(|s| s.0 == nome).unwrap().1(&mut app);
            let mut t = Tela::nuova(true).unwrap();
            t.dimensiona(LARGA as u32, ALTA as u32, 1.).unwrap();
            let mut s = Stato::default();
            let te = tema::scegli("Carbon", true);
            passata(&mut t, &mut s, &mut app, te, false, Evento::Nessuno, false);
            assert!(difetti(&s).is_empty(), "{lingua} {nome}: {:?}", difetti(&s));
            let r = s.nodi.iter().find(|n| n.id == id(tasto)).unwrap().r;
            s.mouse = (r.cx(), r.cy());
            for e in [Evento::Muovi, Evento::Giu(1, false), Evento::Su(1)] {
                s.sopra = s.colpito();
                passata(&mut t, &mut s, &mut app, te, false, e, true);
            }
            assert_eq!(app.effetti, [atteso], "{nome}/{tasto}");
        }
        }
    }
}
