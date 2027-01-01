//! Comandi rapidi (Ctrl+K), scorciatoie da tastiera e avvisi con Annulla.

use crate::app::{App, BARRA, Effetto, Fonte, Menu, Pannello, SCHEDE, Sezione};
use crate::bozze::{Bozza, Profilo};
use crate::componenti::Peso;
use crate::disegno::Icona;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{NOMI, con, errore, numero, piana, quanto_somiglia, t};
use crate::luci::Lavoro;
use crate::macros::{Legame, Macro};
use crate::motore::{Comando, Sessione};
use crate::preferenze::{LINGUE, MODI};
use crate::tema::{EDIZIONI, Stile};
use crate::ui::*;

const RIGA: f32 = 36.;
/// Quanto resta il tempo per ripensarci.
const DURATA: f64 = 7000.;

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Vai(Sezione),
    Mouse(usize),
    Tastiera,
    Regolazioni,
    MouseWindows,
    Livello(usize),
    Frequenza(u8),
    NuovaMacro,
    Macro(String),
    Edizione(usize),
    Modo(usize),
    Vetro,
    Lingua(usize),
    /// Una scheda della tastiera.
    Luci(usize),
    Effetto(usize),
    /// Una pagina delle impostazioni.
    Pagina(usize),
    Disposizione,
    Trasferisci,
    /// Di nuovo i primi passi nella Home.
    Guida,
    Novita,
    /// Il colore del mouse, scelto a mano.
    ColoreMouse(usize),
}

pub struct Voce {
    pub cmd: Cmd,
    pub nome: String,
    gruppo: String,
    tasti: String,
    qui: bool,
}

/// Ciò che è stato appena tolto, intero: rimetterlo non tocca le modifiche fatte nel frattempo.
#[derive(Clone, Debug, PartialEq)]
pub enum Tolto {
    Macro { m: Macro, posto: usize, legami: Vec<Legame>, attive: bool },
    Profilo(usize, Profilo),
    /// Le modifiche non ancora scritte in un profilo del mouse.
    Bozza { mouse: String, n: u8, b: Bozza },
    Gruppo { p: crate::macros::ProfiloSoftware, posto: usize, legami: Vec<Legame>, era_scelto: bool },
    /// Sfocatura, opacità, tono e parti senza vetro.
    Vetro(u8, u8, String, Vec<String>),
    /// I tasti di una macro prima di registrarla di nuovo, coi tempi che si potevano rimettere.
    Sequenza { id: String, prima: Vec<crate::macros::Passo> },
    /// Non toglie nulla: dice, nello stesso posto, che chiudendo la finestra le macro si fermano, e offre di tenerla attiva.
    RestaAttiva,
}

impl App {
    pub fn vai(&mut self, s: Sezione) {
        self.lascia_macro();
        self.lascia_pagina();
        (self.scrive, self.mano) = (None, None);
        self.sezione = s;
        self.ritrova_pagina();
        if s == Sezione::Tastiera {
            self.effetti.push(Effetto::Luci(Lavoro::Leggi));
        }
        self.rileggi_memoria();
    }

    pub fn storia(&mut self, rifai: bool, ora: f64) {
        self.lascia_macro();
        self.bozza_macro = None;
        if let Err(e) = self.archivio.annulla(rifai) {
            self.avvisa(ora, errore(&e), true);
        }
    }

    /// Prima di tutto il resto, ma mai mentre si registra un tasto.
    pub fn scorciatoie(&mut self, ui: &mut Ui) {
        match &ui.evento {
            Evento::Tasto(k) => self.ctrl = k.ctrl || k.vk == tasti::CTRL,
            Evento::Rilascio(k) if k.vk == tasti::CTRL => self.ctrl = false,
            _ => {}
        }
        if self.registra.is_some() || self.cambia_tasto.is_some() {
            self.ctrl = false;
            return;
        }
        let Evento::Tasto(Tasto { vk, ctrl: true, alt: false, maiusc: false }) = ui.evento else { return };
        let ora = ui.s.ora;
        let libero = self.menu.is_none() && self.pannello.is_none();
        let scrive = ui.s.testo.id != 0 && ui.s.fuoco == Some(ui.s.testo.id);
        match u8::try_from(vk).unwrap_or(0) {
            // Ctrl F cerca ovunque; Ctrl virgola apre le impostazioni, come su Mac e in molti programmi.
            b'K' | b'F' => {
                let gia = matches!(self.menu, Some((Menu::Comandi(_), _)));
                self.chiudi_menu(ui);
                if !gia {
                    self.apri_comandi(ui);
                }
                self.comandi_subito(ui, !gia);
            }
            0xBC if libero => self.vai(Sezione::Impostazioni),
            n @ b'1'..=b'3' if libero => match self.pref.layout.visibili("barra").get(usize::from(n - b'1')) {
                Some(&i) => self.vai(BARRA[i].0),
                None => return,
            },
            // Le schede sono quelle che si vedono in alto: nella pagina della tastiera, le sue.
            n @ b'4'..=b'7' if libero && self.sezione == Sezione::Tastiera => match self.pref.layout.visibili("luci").get(usize::from(n - b'4')) {
                Some(&i) => self.scheda_t = i,
                None => return,
            },
            n @ b'4'..=b'7' if libero && self.mouse().is_some() => match self.pref.layout.visibili("schede").get(usize::from(n - b'4')) {
                Some(&i) => self.vai(SCHEDE[i].0),
                None => return,
            },
            b'N' if libero && self.mouse().is_some() => self.nuova_macro(ui),
            b'Z' if self.tolto.as_ref().is_some_and(|x| x.0 != Tolto::RestaAttiva) && !scrive => self.rimetti(ora),
            k @ (b'Z' | b'Y') if libero && !scrive && self.sezione == Sezione::Macro && !self.tastiera => {
                if if k == b'Y' { self.archivio.puo_ripetere() } else { self.archivio.puo_annullare() } {
                    self.storia(k == b'Y', ora);
                }
            }
            _ => return,
        }
        ui.consuma();
    }

    /// Chi usa la tastiera ha già in mente cosa cercare: la ricerca c'è subito e se ne va subito. La goccia resta a chi
    /// la apre col mouse, perché mostra da dove nasce.
    pub fn comandi_subito(&mut self, ui: &mut Ui, aperti: bool) {
        let miei = |m: &Option<(Menu, Rett)>| matches!(m, Some((Menu::Comandi(_), _)));
        if !(if aperti { miei(&self.menu) } else { miei(&self.uscita) }) {
            return;
        }
        let v = f32::from(aperti);
        for i in 1..6 {
            ui.s.ferma_molla(id("cerca bolla") ^ i, if i < 4 { v } else { 0. });
        }
        ui.s.ferma_molla(id("rinculo cerca"), 0.);
        ui.ferma(id("menu apre"), v);
        ui.ferma(id("menu esce"), 0.);
        self.bolla_cerca = if aperti { crate::menu::Bolla::intera() } else { Default::default() };
        if !aperti {
            self.uscita = None;
        }
    }
    pub fn apri_comandi(&mut self, ui: &mut Ui) {
        ui.urta(id("rinculo cerca"), 3.3);
        self.apri_menu(ui, Menu::Comandi(String::new()), rett(0., 0., 0., 0.), Some(id("cerca comando")));
    }

    /// Il pulsante in alto: fa scoprire la scorciatoia a chi non la conosce.
    pub fn cerca_in_alto(&mut self, ui: &mut Ui, l: f32, da: f32) -> f32 {
        let (nome, tasti) = (t("cercaMacro"), format!("{} K", t("tastoCtrl")));
        // Nelle pagine di un dispositivo lo spazio serve alle sue schede: resta solo la lente.
        let corto = self.sezione.del_mouse() || self.tastiera || (self.sezione == Sezione::Impostazioni && l < 1120.);
        let (ln, lt) = (ui.t.largo(nome, Stile::Testo), ui.t.largo(&tasti, Stile::Secondario));
        let largo = if corto { 36. } else { 12. + 20. + 8. + ln + 16. + lt + 16. };
        let r = rett(l - 14. - 96. - 12. - largo, 16., largo, 36.);
        let k = id("comandi");
        let aperto = matches!(self.menu, Some((Menu::Comandi(_), _)));
        // Quando la ricerca se ne stacca la pillola si gonfia un attimo e torna, come una goccia che ne perde un'altra.
        let gonfia = |ui: &mut Ui, chi: &str, r: Rett| { let (g, _) = ui.molla(id(chi), 0., 161., 13.5); r.stringi(-r.a / 2. * g.clamp(-0.1, 0.3)) };
        let viva = gonfia(ui, "rinculo cerca", r);
        self.pillola_cerca = viva;
        self.bolla_cerca = self.bolla_cerca.muovi(ui, id("cerca bolla"), id("rinculo cerca"), aperto);
        let q = ui.tocca(k, r, Ruolo::Pulsante, t("comandi"), Extra { valore: Some(tasti.clone()), aperto: Some(aperto), ..Default::default() });
        let caldo = ui.anima(k ^ 1, if q.sopra || aperto { 1. } else { 0. }, 100.);
        ui.corpo_comando(viva, 0.08 + 0.07 * caldo);
        let tema = ui.tema_comando(viva);
        ui.t.icona(Icona::Cerca, r.x + if corto { 8. } else { 12. }, r.y + 8., tema.secondario);
        if !corto {
            ui.t.testo(nome, r.x + 40., r.y + 8., Stile::Testo, tema.testo, Allinea::Inizio);
            ui.t.testo(&tasti, r.destra() - 16., r.y + 10., Stile::Secondario, tema.secondario, Allinea::Fine);
        }
        ui.anello(k, r, 18.);
        if corto {
            ui.suggerisci(k, r, &format!("{nome}  {tasti}"), q.sopra && !aperto);
        }
        if q.clic {
            self.apri_comandi(ui);
        }
        // A sinistra della ricerca il layout, se c'è posto: stesso vetro, e il pannello nasce da qui.
        let q = rett(r.x - 8. - 36., 16., 36., 36.);
        if q.x - 12. < da || ((self.sezione.del_mouse() || self.tastiera) && l < 1000.) {
            return r.x;
        }
        let k = id("layout in alto");
        let aperto = self.pannello == Some(Pannello::Layout);
        let e = ui.tocca(k, q, Ruolo::Pulsante, t("layout"), Extra { aperto: Some(aperto), ..Default::default() });
        let caldo = ui.anima(k ^ 1, f32::from(e.sopra || aperto), 100.);
        let viva = gonfia(ui, "rinculo layout", q);
        if aperto || self.bolla_pannello.si_vede() {
            self.pannello_da = viva;
        }
        ui.corpo_comando(viva, 0.08 + 0.07 * caldo);
        ui.t.icona(Icona::Layout, q.x + 8., q.y + 8., tema.secondario.verso(tema.testo, caldo));
        ui.anello(k, q, 18.);
        ui.suggerisci(k, q, t("layout"), e.sopra && !aperto);
        if e.clic && !aperto {
            self.apri_pannello_da(ui, Pannello::Layout, q);
        }
        q.x
    }

    pub fn comandi(&self, cerca: &str) -> Vec<Voce> {
        let mut v = vec![];
        let mut e = |cmd, nome: String, gruppo: &str, tasti: &str, qui: bool| v.push(Voce { cmd, nome, gruppo: gruppo.into(), tasti: tasti.into(), qui });
        // Anche ciò che il layout nasconde si raggiunge da qui: solo, senza una scorciatoia sua.
        let tasto = |gruppo, i, da: usize| self.pref.layout.visibili(gruppo).iter().position(|&x| x == i).map_or(String::new(), |p| format!("{} {}", t("tastoCtrl"), p + da));
        for (i, (s, n, _)) in BARRA.iter().enumerate() {
            e(Cmd::Vai(*s), t(n).into(), t("vaiA"), &tasto("barra", i, 1), *s == self.sezione);
        }
        if self.mouse().is_some() {
            for (i, (s, n)) in SCHEDE.iter().enumerate() {
                // Dalla pagina della tastiera Ctrl 4 apre le sue schede, non queste.
                e(Cmd::Vai(*s), t(n).into(), t("vaiA"), &if self.tastiera { String::new() } else { tasto("schede", i, 4) }, *s == self.sezione);
            }
            e(Cmd::NuovaMacro, t("nuovaMacro").into(), t("macro"), &format!("{} N", t("tastoCtrl")), false);
        }
        if self.luci.tastiera.is_some() {
            for (i, n) in crate::tastiera_vista::SCHEDE_T.iter().enumerate() {
                e(Cmd::Luci(i), t(n).into(), t("tastiera"), &if self.tastiera { tasto("luci", i, 4) } else { String::new() }, self.tastiera && self.scheda_t == i);
            }
        }
        for (i, m) in self.q.mouse.iter().enumerate() {
            e(Cmd::Mouse(i), m.nome.into(), t("dispositivo"), "", self.sezione.del_mouse() && self.mouse().is_some_and(|x| x.id == m.id));
        }
        if self.luci.tastiera.is_some() {
            e(Cmd::Tastiera, "ROG FALCHION ACE".into(), t("dispositivo"), "", self.tastiera);
        }
        if let Some(m) = self.mouse() {
            e(Cmd::Regolazioni, t("memoria").into(), t("dispositivo"), "", false);
            e(Cmd::MouseWindows, t("mouseWindows").into(), "Windows", "", false);
            if m.assente.is_none() {
                let l = self.livelli(m);
                let uso = self.riga_in_uso(m, &l);
                for i in (0..5).filter(|&i| l.enabled[i]) {
                    e(Cmd::Livello(i), format!("{} DPI", numero(l.dpi[i].into())), &con("confLivello", i + 1), "", uso == Some(i));
                }
                let ora = self.frequenza_ora(m);
                for &c in &m.frequenze {
                    e(Cmd::Frequenza(c), format!("{} Hz", 125u32 << c), t("frequenza"), "", c == ora);
                }
            }
        }
        for m in self.archivio.doc.macros.iter().filter(|m| m.action_key.is_none() && !self.q.mouse.is_empty()) {
            e(Cmd::Macro(m.id.clone()), m.name.clone(), t("macro"), "", false);
        }
        if self.luce_k()["hidAvailable"] == true {
            for (i, n) in crate::falchion::EFFECTS.iter().enumerate() {
                e(Cmd::Effetto(i), t(&format!("keyboard.{n}")).into(), t("effetto"), "", self.quadro_luci.luce > 0 && self.quadro_luci.effetto == i);
            }
        }
        if let Some(s) = &self.scheda {
            e(Cmd::Vai(Sezione::Scheda), format!("{}: {}", s.nome, t("ventole")), t("schedaMadre"), "", self.sezione == Sezione::Scheda);
        }
        for (i, n) in crate::impostazioni::PAGINE.iter().enumerate() {
            e(Cmd::Pagina(i), t(n).into(), t("impostazioni"), "", self.sezione == Sezione::Impostazioni && self.pagina_imp == i);
        }
        e(Cmd::Disposizione, t("layout").into(), t("aspetto"), "", false);
        e(Cmd::Trasferisci, t("trasferimento").into(), "G HUB, Armoury Crate", "", false);
        e(Cmd::Guida, t("guidaTitolo").into(), "Aero", "", false);
        e(Cmd::Novita, con("novitaDi", crate::aggiorna::questa()), "Aero", "", false);
        for (i, n) in ["bloccaGhub", "bloccaArmoury"].into_iter().enumerate() {
            if self.blocchi.0[i] != crate::blocca::Stato::Assente {
                e(Cmd::Pagina(2), t(n).into(), t("generali"), "", false);
            }
        }
        for (i, n) in EDIZIONI.iter().enumerate() {
            e(Cmd::Edizione(i), self.pref.nome_edizione(n, self.scuro), t("edizione"), "", self.pref.edition == *n);
        }
        if self.mouse().is_some() {
            for (i, (c, n)) in crate::impostazioni::COLORI_MOUSE.iter().enumerate() {
                e(Cmd::ColoreMouse(i), format!("{}: {}", t("coloreMouse"), t(n)), t("aspetto"), "", self.pref.mouse_color == *c);
            }
        }
        for (i, n) in MODI.iter().enumerate() {
            e(Cmd::Modo(i), t(&format!("m_{n}")).into(), t("modalita"), "", self.pref.mode == *n);
        }
        e(Cmd::Vetro, "Liquid Glass".into(), t(if self.pref.transparency { "spegni" } else { "accendi" }), "", false);
        for (i, n) in NOMI.iter().enumerate() {
            e(Cmd::Lingua(i), n.to_string(), t("lingua"), "", self.pref.language == LINGUE[i]);
        }
        let c = piana(cerca.trim());
        if !c.is_empty() {
            v.retain(|x| {
                // Uno stile si trova con tutti e due i suoi nomi, anche con quello dell'altra modalità.
                // Le altre cose anche con le parole di chi non sa come si chiamano qui.
                let anche = match x.cmd {
                    Cmd::Edizione(i) => crate::tema::nomi(EDIZIONI[i]).map(|n| n.join(" ")).unwrap_or_default(),
                    Cmd::Luci(i) => t(["trovaLuci", "trovaGioco", "trovaAura"][i]).into(),
                    Cmd::Effetto(_) => t("trovaLuci").into(),
                    Cmd::Guida => t("trovaGuida").into(),
                    Cmd::Vai(Sezione::Scheda) => t("trovaScheda").into(),
                    Cmd::Pagina(i) => t(["trovaAspetto", "trasparenza", "trovaGenerali", "lingua"][i]).into(),
                    Cmd::Vai(Sezione::Sensibilita) => t("trovaDpi").into(),
                    Cmd::Vai(Sezione::Pulsanti) => t("trovaPulsanti").into(),
                    Cmd::Vai(Sezione::Profili) => t("trovaProfili").into(),
                    _ => String::new(),
                };
                let tutto = piana(&format!("{} {} {anche}", x.nome, x.gruppo));
                c.split_whitespace().all(|p| tutto.contains(p))
            });
            // Prima ciò che si legge: chi scrive "ice" vuole lo stile che adesso si chiama così, non quello che lo era in un'altra modalità.
            v.sort_by_key(|x| quanto_somiglia(&piana(&x.nome), &c));
        }
        v
    }

    pub fn apri_mouse(&mut self, i: usize) {
        let Some(id) = self.q.mouse.get(i).map(|m| m.id.clone()) else { return };
        let prima = self.mouse().map(|m| m.id.clone());
        if self.scelto.as_ref() != Some(&id) {
            self.fonte = None;
            // Ogni mouse ha le sue assegnazioni. Se era già quello in uso, anche senza averlo mai scelto, non cambia nulla:
            // rifarle qui vorrebbe dire avviare un processo proprio mentre il disegno vola.
            if prima.as_ref() != Some(&id) {
                self.effetti.push(Effetto::Attiva(true));
            }
            self.scelto = Some(id);
        }
        self.vai(Sezione::Pulsanti);
    }

    pub fn frequenza_ora(&self, m: &crate::motore::MouseQ) -> u8 {
        match self.fonte_ora(m) {
            Fonte::App => Self::sessione(m).frequenza,
            Fonte::Slot(n) => m.bozza(m.slot(n).unwrap()).frequenza,
        }
    }

    pub fn esegui_comando(&mut self, ui: &mut Ui, c: Cmd) {
        match c {
            Cmd::Vai(s) => self.vai(s),
            Cmd::Mouse(i) => self.apri_mouse(i),
            Cmd::Tastiera => self.vai(Sezione::Tastiera),
            Cmd::Regolazioni => self.vai(Sezione::Profili),
            Cmd::MouseWindows => self.effetti.push(Effetto::MouseWindows),
            Cmd::Livello(i) => {
                let Some(m) = self.mouse().cloned() else { return };
                let prima = self.livelli(&m);
                let mut l = prima;
                l.stage = i as u8;
                self.prova_livelli(ui, l, prima, true);
            }
            Cmd::Frequenza(c) => {
                let Some(m) = self.mouse().cloned() else { return };
                match self.fonte_ora(&m) {
                    Fonte::App => self.metti_sessione(Sessione { frequenza: c, ..Self::sessione(&m) }),
                    Fonte::Slot(n) => self.metti_bozza(n, Bozza { frequenza: c, ..m.bozza(m.slot(n).unwrap()) }),
                }
            }
            Cmd::NuovaMacro => self.nuova_macro(ui),
            Cmd::Macro(id) => {
                self.vai(Sezione::Macro);
                (self.macro_scelta, self.bozza_macro) = (Some(id), None);
            }
            Cmd::Edizione(i) => self.cambia_pref(|p| p.edition = EDIZIONI[i].into()),
            Cmd::Modo(i) => self.cambia_pref(|p| p.mode = MODI[i].into()),
            Cmd::Vetro => self.cambia_pref(crate::preferenze::Preferenze::commuta_vetro),
            Cmd::Lingua(i) => self.cambia_pref(|p| p.language = LINGUE[i].into()),
            Cmd::Luci(i) => {
                self.vai(Sezione::Tastiera);
                self.scheda_t = i;
            }
            Cmd::Effetto(i) => {
                self.vai(Sezione::Tastiera);
                self.scheda_t = 0;
                self.scegli_effetto(i);
            }
            Cmd::Pagina(i) => {
                self.vai(Sezione::Impostazioni);
                self.lascia_pagina();
                self.pagina_imp = i;
                self.ritrova_pagina();
            }
            Cmd::ColoreMouse(i) => self.cambia_pref(|p| p.mouse_color = crate::impostazioni::COLORI_MOUSE[i].0.into()),
            Cmd::Novita => self.apri_novita(ui),
            Cmd::Guida => {
                self.vai(Sezione::Home);
                self.cambia_pref(|p| (p.first_steps, p.steps_done) = (true, vec![]));
            }
            Cmd::Disposizione => self.apri_pannello(ui, Pannello::Layout),
            Cmd::Trasferisci => {
                self.vai(Sezione::Impostazioni);
                self.pagina_imp = 2;
                // È l'ultimo gruppo della pagina.
                self.scorri_pagina = 9999.;
            }
        }
    }

    pub fn menu_comandi(&mut self, ui: &mut Ui, l: f32, a: f32, mut cerca: String, vivo: bool, o: f32) -> Rett {
        let voci = self.comandi(&cerca);
        let da_tastiera = matches!(ui.evento, Evento::Tasto(_));
        let largo = (l - 160.).clamp(360., 560.);
        let visibili = (voci.len() as f32).clamp(1., ((a * 0.8 - 160.) / RIGA).floor().clamp(5., 9.));
        // L'altezza è quella dell'elenco pieno: il campo di ricerca non si sposta mentre si scrive.
        let alto = 8. + 44. + 8. + visibili * RIGA + 8.;
        let r = rett(((l - largo) / 2.).round(), (a * 0.14).max(72.).round() - 6. * (1. - o), largo, alto);
        let tema = ui.tema;
        // La pagina sotto si fa da parte: le sue scritte tagliate dal pannello non devono distrarre.
        ui.t.riempi(rett(0., 0., l, a), 0., tema.sfondo.alfa(0.5 * o));
        self.bolla_cerca = self.bolla(ui, self.pillola_cerca, r, 22., self.bolla_cerca, o);
        ui.nodo(id("menu comandi"), r, Ruolo::Finestra, t("comandi"), Extra::default());
        let c = rett(r.x + 8., r.y + 8., largo - 16., 44.);
        ui.t.icona(Icona::Cerca, c.x + 12., c.y + 12., tema.secondario);
        let e = ui.campo(id("cerca comando"), c, &mut cerca, &Campo { nome: t("comandi"), segnaposto: t("cercaComando"), bordo_x: 42., bordo_dx: 48., massimo: 40, ..Default::default() });
        ui.t.testo(t("tastoEsc"), c.destra() - 12., c.cy() - 8., Stile::Secondario, tema.secondario, Allinea::Fine);
        if e.cambiato {
            self.scorri = 0.;
        }
        ui.t.linea((r.x + 16., c.basso() + 3.5), (r.destra() - 16., c.basso() + 3.5), 1., tema.bordo.alfa(0.3));
        // Invio prende il primo risultato, che si vede già evidenziato.
        // Senza aver scritto nulla non c'è un primo risultato: Invio non fa niente.
        let mut scelta = if e.invio && !cerca.trim().is_empty() { voci.first().map(|v| v.cmd.clone()) } else { None };
        let nel_campo = ui.s.fuoco == Some(id("cerca comando"));
        let area = rett(r.x + 8., c.basso() + 8., largo - 16., visibili * RIGA);
        let chiavi: Vec<Id> = (0..voci.len()).map(|i| idn("comando", i)).collect();
        self.scorri_area(ui, area, voci.len() as f32 * RIGA, &chiavi, RIGA);
        ui.t.ritaglia(area);
        for (i, v) in voci.iter().enumerate() {
            let y = area.y + i as f32 * RIGA - self.scorri;
            if y > area.y - RIGA && y < area.basso() {
                let q = rett(area.x, y, area.l - 6., RIGA);
                if i == 0 && nel_campo && !cerca.trim().is_empty() {
                    ui.t.riempi(q, 6., tema.attiva);
                }
                // La scelta attuale si legge nella nota: lo sfondo indica solo dove si trova la tastiera.
                let gruppo = if v.qui { format!("{}, {}", v.gruppo, t("inUso").to_lowercase()) } else { v.gruppo.clone() };
                if ui.voce(chiavi[i], q, &v.nome, if v.tasti.is_empty() { &gruppo } else { &v.tasti }, false, false) {
                    scelta = Some(v.cmd.clone());
                }
            } else {
                ui.nodo(chiavi[i], rett(area.x, -999., 0., 0.), Ruolo::Voce, &v.nome, Extra { valore: Some(v.gruppo.clone()), ..Default::default() });
            }
        }
        ui.t.fine_ritaglio();
        if voci.is_empty() {
            ui.testo(area.x + 12., area.y + 8., t("nessunComando"), Stile::Testo, tema.secondario, Allinea::Inizio);
        }
        ui.t.fine_velo();
        ui.frecce_menu();
        if vivo {
            self.menu = Some((Menu::Comandi(cerca), rett(0., 0., 0., 0.)));
            if let Some(c) = scelta {
                ui.consuma();
                self.chiudi_menu(ui);
                if da_tastiera {
                    self.comandi_subito(ui, false);
                }
                self.esegui_comando(ui, c);
            }
        }
        r
    }

    pub fn togli(&mut self, ui: &mut Ui, cosa: Tolto) {
        ui.ferma(id("tolto"), 0.);
        self.tolto = Some((cosa, ui.s.ora + DURATA));
    }

    pub fn rimetti(&mut self, ora: f64) {
        match self.tolto.take().map(|x| x.0) {
            Some(Tolto::Macro { m, posto, legami, attive }) => {
                let id = m.id.clone();
                let r = self.archivio.cambia(|d| {
                    let i = posto.min(d.macros.len());
                    d.macros.insert(i, m);
                    // Un tasto che nel frattempo ha preso un'altra funzione la conserva.
                    for l in legami {
                        if !d.bindings.iter().any(|b| b.device_id == l.device_id && b.profile == l.profile && b.button == l.button) {
                            d.bindings.push(l);
                        }
                    }
                });
                match r {
                    Ok(()) => {
                        self.lascia_macro();
                        (self.macro_scelta, self.bozza_macro) = (Some(id), None);
                        if attive {
                            self.effetti.push(Effetto::Attiva(true));
                        }
                    }
                    Err(e) => self.avvisa(ora, errore(&e), true),
                }
            }
            Some(Tolto::Profilo(i, p)) => self.chiedi(Comando::RimettiProfilo(i, p)),
            Some(Tolto::Bozza { mouse, n, b }) => {
                if let Some(m) = self.q.mouse.iter_mut().find(|m| m.id == mouse) {
                    m.bozze.insert(n, b);
                }
                self.chiedi(Comando::Bozza(mouse, n, Some(b)));
            }
            Some(Tolto::Gruppo { p, posto, legami, era_scelto }) => {
                let r = self.archivio.cambia(|d| {
                    let (mouse, chi) = (p.device_id.clone(), p.id.clone());
                    d.profiles.insert(posto.min(d.profiles.len()), p);
                    // Una macro cancellata nel frattempo non torna.
                    let ci_sono: Vec<String> = d.macros.iter().map(|m| m.id.clone()).collect();
                    d.bindings.extend(legami.into_iter().filter(|b| ci_sono.contains(&b.macro_id)));
                    if era_scelto {
                        d.active_profiles.insert(mouse, chi);
                    }
                });
                match r {
                    Ok(()) => self.effetti.push(Effetto::Attiva(true)),
                    Err(e) => self.avvisa(ora, errore(&e), true),
                }
            }
            Some(Tolto::Vetro(b, o, tono, spente)) => self.cambia_pref(|p| (p.glass_blur, p.glass_opacity, p.glass_tone, p.glass_off) = (b, o, tono, spente)),
            Some(Tolto::Sequenza { id, prima }) => {
                self.lascia_macro();
                match self.archivio.cambia(|d| d.macros.iter_mut().filter(|m| m.id == id).for_each(|m| m.events.clone_from(&prima))) {
                    Ok(()) => {
                        (self.bozza_macro, self.pause_prima) = (None, None);
                        self.effetti.push(Effetto::Attiva(true));
                    }
                    Err(e) => self.avvisa(ora, errore(&e), true),
                }
            }
            Some(Tolto::RestaAttiva) => {
                self.cambia_pref(|p| p.run_background = true);
                self.avvisa(ora, t("restaAccesa"), false);
            }
            None => {}
        }
    }

    /// Prima si fa, poi si può tornare indietro: nessuna domanda a interrompere.
    pub fn avviso_tolto(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let ora = ui.s.ora;
        if self.tolto.as_ref().is_some_and(|x| x.1 <= ora) {
            self.tolto = None;
        }
        let Some((cosa, fine)) = self.tolto.clone() else {
            // Il prossimo entrerà piano, chiunque lo chieda.
            ui.ferma(id("tolto"), 0.);
            return;
        };
        let testo = match &cosa {
            Tolto::Macro { m, .. } => con("tolto", &m.name),
            Tolto::Profilo(_, p) => con("tolto", &p.name),
            Tolto::Gruppo { p, .. } => con("tolto", Self::nome_gruppo(p)),
            Tolto::Bozza { .. } => t("scartate").into(),
            Tolto::Vetro(..) => t("vetroTornato").into(),
            Tolto::Sequenza { .. } => t("macroRifatta").into(),
            Tolto::RestaAttiva => t("chiudendoFerme").into(),
        };
        let (azione, massimo) = match &cosa {
            Tolto::RestaAttiva => (t("tienilaAttiva"), 440.),
            _ => (t("annulla"), 260.),
        };
        let tema = ui.tema;
        let p = ui.t.impagina(&testo, Stile::Testo, Some(massimo), 1);
        let (lt, lp) = (p.l.min(massimo), ui.larghezza_alto(azione, 36.));
        let largo = 20. + lt + 16. + lp + 8.;
        let entra = ui.anima(id("tolto"), 1., 160.);
        let esce = ((fine - ora) / 150.).clamp(0., 1.) as f32;
        if esce < 1. {
            ui.s.muove_tutto();
        }
        let o = entra.min(esce);
        let r = rett(((l - largo) / 2.).round(), a - 140. + if ui.s.riduci { 0. } else { 8. * (1. - o) }, largo, 48.);
        ui.t.vetro(r, 24., &tema, o);
        ui.t.velo(r, o);
        ui.t.disegna(&p, r.x + 20., r.y + 14., tema.testo);
        ui.nodo(id("avviso tolto"), rett(r.x + 20., r.y + 14., lt, 20.), Ruolo::Stato, &testo, Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato && matches!(cosa, Tolto::RestaAttiva | Tolto::Sequenza { .. });
        let clic = ui.pulsante(id("rimetti"), rett(r.destra() - 8. - lp, r.y + 6., lp, 36.), azione, Peso::Secondario, false);
        ui.t.fine_velo();
        // Con il puntatore sopra, o arrivandoci con Tab, il tempo non corre.
        if (r.contiene(ui.s.mouse.0, ui.s.mouse.1) || ui.s.fuoco == Some(id("rimetti"))) && fine - ora < 2000. {
            self.tolto = Some((cosa, ora + 2000.));
        }
        if clic {
            self.rimetti(ora);
        }
    }
}
