//! Macro, pensate per chi non ne ha mai fatta una: tre passi numerati, una domanda per volta.
//! 1 cosa fare, 2 quale tasto del mouse, 3 quando. Tutto si salva da solo.

use crate::app::{App, Effetto, Menu};
use crate::comandi::Tolto;
use crate::componenti::Peso;
use crate::disegno::Icona;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{c_e, errore, t};
use crate::macros::{self, MODI, Macro, Modo, Passo, Tipo, passo};
use crate::tema::{Stile, TONDO, TONDO_GRUPPO};
use crate::ui::*;
use std::collections::HashSet;

/// Una registrazione in corso: solo ciò che arriva nella finestra di Aero.
pub struct Registra {
    pub tenuti: HashSet<(bool, i32)>,
    pub ultimo: Option<f64>,
    /// Com'era la macro prima, coi tempi da poter rimettere: se non si preme niente torna lei.
    pub prima: (Vec<Passo>, Option<(String, Vec<Passo>)>),
}

pub fn nome_tasto(p: &Passo) -> String {
    let v = p.value;
    if p.kind.clic() {
        return t(&format!("m.{}", macros::PULSANTI[(v.clamp(1, 5) - 1) as usize])).into();
    }
    // I nomi che cambiano da una tastiera all'altra stanno nelle lingue: Canc, Del, Entf, Suppr.
    let lato = |nome: &str, sinistro: bool| format!("{nome} {}", t(if sinistro { "latoSinistro" } else { "latoDestro" }));
    match v {
        160 | 161 => return lato("Shift", v == 160),
        162 | 163 => return lato(t("tastoCtrl"), v == 162),
        164 => return lato("Alt", true),
        _ => {}
    }
    let fisso = match v {
        8 => "⌫", 9 => "Tab", 16 => "Shift", 17 => t("tastoCtrl"), 18 => "Alt", 19 => "Pause", 20 => "Caps", 27 => t("tastoEsc"), 33 => t("tastoPagSu"), 34 => t("tastoPagGiu"), 35 => t("tastoFine"), 36 => t("tastoInizio"),
        37 => "←", 38 => "↑", 39 => "→", 40 => "↓", 45 => t("tastoIns"), 46 => t("tastoCanc"), 91 | 92 => "Win", 93 => "Menu", 165 => "AltGr",
        186..=192 | 219..=226 => return simbolo(v),
        _ => "",
    };
    if !fisso.is_empty() {
        return fisso.into();
    }
    if (48..=90).contains(&v) {
        return (v as u8 as char).into();
    }
    if (112..=135).contains(&v) {
        return format!("F{}", v - 111);
    }
    if (96..=105).contains(&v) {
        return format!("Num {}", v - 96);
    }
    let k = match v {
        13 => "enter", 32 => "space", 173 => "mute", 174 => "volumeDown", 175 => "volumeUp", 176 => "nextTrack", 177 => "previousTrack", 178 => "stopMedia", 179 => "playPause", _ => "",
    };
    let k = format!("a.action.{k}");
    if c_e(&k) { t(&k).into() } else { format!("{} {v}", t("aggTasto")) }
}
/// I segni dipendono dalla tastiera in uso: li dice Windows.
fn simbolo(v: i32) -> String {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MapVirtualKeyW};
    let c = unsafe { MapVirtualKeyW(v as u32, MAPVK_VK_TO_CHAR) } & 0x7fff_ffff;
    char::from_u32(c).filter(|c| !c.is_control()).map_or_else(|| v.to_string(), |c| c.to_uppercase().to_string())
}

const TIPI: [Icona; 4] = [Icona::Volta, Icona::Tieni, Icona::Alterna, Icona::Coda];

/// Un pezzo leggibile della sequenza: un tasto premuto e lasciato subito vale come uno solo.
#[derive(Clone, Debug, PartialEq)]
pub struct Blocco {
    pub da: usize,
    pub a: usize,
    pub forma: Forma,
    /// La pausa prima del pezzo successivo.
    pub pausa: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forma {
    Tocco,
    Tieni,
    Lascia,
    Attesa,
}

pub fn blocchi(e: &[Passo]) -> Vec<Blocco> {
    let mut v: Vec<Blocco> = vec![];
    let mut i = 0;
    while i < e.len() {
        let p = e[i];
        if p.kind == Tipo::Pausa {
            match v.last_mut() {
                Some(b) => b.pausa += p.value,
                None => v.push(Blocco { da: i, a: i, forma: Forma::Attesa, pausa: 0 }),
            }
            i += 1;
            continue;
        }
        let j = (i + 1..e.len()).find(|&j| e[j].kind != Tipo::Pausa);
        let (forma, a) = match j {
            Some(j) if p.kind.giu() && !e[j].kind.giu() && e[j].kind.clic() == p.kind.clic() && e[j].value == p.value => (Forma::Tocco, j),
            _ => (if p.kind.giu() { Forma::Tieni } else { Forma::Lascia }, i),
        };
        v.push(Blocco { da: i, a, forma, pausa: 0 });
        i = a + 1;
    }
    v
}

/// Gli eventi di partenza, nell'ordine e con le pause dei blocchi.
pub fn ricomponi(e: &[Passo], v: &[Blocco]) -> Vec<Passo> {
    let mut o = vec![];
    for b in v {
        o.extend_from_slice(&e[b.da..=b.a]);
        if b.pausa > 0 {
            o.push(passo(Tipo::Pausa, b.pausa.min(10_000)));
        }
    }
    o
}

/// Le velocità pronte, in millisecondi fra un tasto e l'altro.
const VELOCITA: [(&str, i32); 3] = [("lenta", 200), ("normale", 80), ("veloce", 20)];
/// Macro già fatte, per cominciare senza registrare nulla: nome e tasti da premere insieme.
const IDEE: [(&str, &[i32]); 4] = [("ideaCopia", &[17, 67]), ("ideaIncolla", &[17, 86]), ("ideaSchermata", &[91, 16, 83]), ("ideaFinestra", &[18, 9])];

/// La pausa comune, se fra ogni coppia di eventi ce n'è una sola e sempre uguale.
pub fn pausa_uguale(e: &[Passo]) -> Option<i32> {
    let v = e.get(1).filter(|p| p.kind == Tipo::Pausa)?.value;
    (e.len() >= 3 && e.len() % 2 == 1 && e.iter().enumerate().all(|(i, p)| if i % 2 == 1 { *p == passo(Tipo::Pausa, v) } else { p.kind != Tipo::Pausa })).then_some(v)
}
pub fn con_pausa(e: &[Passo], v: i32) -> Vec<Passo> {
    let mut o = Vec::new();
    for p in e.iter().filter(|p| p.kind != Tipo::Pausa) {
        if !o.is_empty() {
            o.push(passo(Tipo::Pausa, v));
        }
        o.push(*p);
    }
    o
}

impl App {
    fn mie(&self) -> Vec<&Macro> {
        self.archivio.doc.macros.iter().filter(|m| m.action_key.is_none()).collect()
    }

    pub fn salva_macro(&mut self, ora: f64) {
        let Some(m) = self.bozza_macro.clone() else { return };
        // Un nome vuoto non si salva finché non è completo.
        if m.name.trim().is_empty() || self.archivio.doc.macros.contains(&m) {
            return;
        }
        let r = self.archivio.cambia(|d| match d.macros.iter_mut().find(|x| x.id == m.id) {
            Some(x) => *x = m,
            None => d.macros.push(m),
        });
        match r {
            // Una macro che cambia non deve partire a metà modifica.
            Ok(()) if self.attive => self.effetti.push(Effetto::Attiva(true)),
            Ok(()) => {}
            Err(e) => self.avvisa(ora, errore(&e), true),
        }
    }
    pub fn lascia_macro(&mut self) {
        self.fine_registrazione(self.adesso);
        self.cambia_tasto = None;
        self.scrive = None;
        if self.bozza_macro.as_ref().is_some_and(|m| m.name.trim().is_empty()) {
            self.bozza_macro = None;
        }
        // Aperta e mai riempita, col nome che le ha dato Aero: andandosene non resta niente.
        let sola = format!("{} ", t("macro"));
        if let Some(m) = self.bozza_macro.take_if(|m| m.events.is_empty() && m.name.strip_prefix(&sola).is_some_and(|n| n.parse::<u32>().is_ok())) {
            self.archivio.dimentica_vuota(&m.id);
            self.macro_scelta = None;
        }
    }
    pub fn duplica_macro(&mut self, ora: f64) {
        let Some(m) = self.bozza_macro.clone() else { return };
        let coda = format!(" {}", self.mie().len() + 1);
        let nome: String = m.name.chars().take(64 - coda.len()).collect();
        let m = Macro { id: macros::nuovo_id(), name: nome + &coda, ..m };
        self.macro_scelta = Some(m.id.clone());
        self.bozza_macro = Some(m);
        self.salva_macro(ora);
    }
    pub fn elimina_macro(&mut self, ui: &mut Ui) {
        let (ora, attive) = (ui.s.ora, self.attive);
        self.lascia_macro();
        let Some(id) = self.macro_scelta.take() else { return };
        self.bozza_macro = None;
        let d = &self.archivio.doc;
        let Some(posto) = d.macros.iter().position(|m| m.id == id) else { return };
        let tolto = Tolto::Macro { m: d.macros[posto].clone(), posto, legami: d.bindings.iter().filter(|b| b.macro_id == id).cloned().collect(), attive };
        let r = self.archivio.cambia(|d| {
            d.macros.retain(|m| m.id != id);
            d.bindings.retain(|b| b.macro_id != id);
        });
        match r {
            Ok(()) => {
                self.togli(ui, tolto);
                if self.attive {
                    let resta = self.mouse().is_some_and(|m| self.archivio.quante(&m.id) > 0);
                    self.effetti.push(Effetto::Attiva(resta));
                }
            }
            Err(e) => self.avvisa(ora, errore(&e), true),
        }
    }
    /// Cambiare un tasto cambia anche il suo rilascio, se c'è.
    pub fn cambia_valore(&mut self, i: usize, v: i32, ora: f64) {
        let Some(m) = &mut self.bozza_macro else { return };
        let Some(p) = m.events.get(i).copied() else { return };
        if p.kind != Tipo::Pausa {
            let compagno = passo(p.kind.opposto(), p.value);
            let j = if p.kind.giu() { (i + 1..m.events.len()).find(|&j| m.events[j] == compagno) } else { (0..i).rev().find(|&j| m.events[j] == compagno) };
            if let Some(j) = j {
                m.events[j].value = v;
            }
        }
        m.events[i].value = v;
        self.salva_macro(ora);
    }

    fn registra_evento(&mut self, clic: bool, giu: bool, v: i32, ora: f64) {
        let (Some(r), Some(m)) = (&mut self.registra, &mut self.bozza_macro) else { return };
        let valido = if clic { 1..=5 } else { 8..=254 }.contains(&v);
        if !valido || giu == r.tenuti.contains(&(clic, v)) {
            return;
        }
        // Serve posto anche per i rilasci che la fine della registrazione aggiunge.
        if m.events.len() + r.tenuti.len() + 3 >= 1000 {
            self.fine_registrazione(ora);
            return self.avvisa(ora, errore("TooManyEvents"), true);
        }
        if let Some(u) = r.ultimo {
            let gia: i32 = m.events.iter().filter(|p| p.kind == Tipo::Pausa).map(|p| p.value).sum();
            let (attesa, resto) = ((ora - u).round() as i32, 25_000 - gia);
            if attesa >= resto {
                self.fine_registrazione(ora);
                return self.avvisa(ora, errore("TooLong"), true);
            }
            if attesa > 0 {
                m.events.push(passo(Tipo::Pausa, attesa.min(10_000)));
            }
        }
        r.ultimo = Some(ora);
        m.events.push(passo(match (clic, giu) { (true, true) => Tipo::ClicGiu, (true, false) => Tipo::ClicSu, (false, true) => Tipo::TastoGiu, _ => Tipo::TastoSu }, v));
        if giu { r.tenuti.insert((clic, v)); } else { r.tenuti.remove(&(clic, v)); }
        self.scorri_macro = f32::MAX;
    }
    pub fn fine_registrazione(&mut self, ora: f64) {
        let Some(r) = self.registra.take() else { return };
        // Non si è premuto niente: chi ha cambiato idea ritrova la macro com'era.
        if let Some(m) = self.bozza_macro.as_mut().filter(|m| m.events.is_empty()) {
            (m.events, self.pause_prima) = r.prima;
            return self.effetti.push(Effetto::Attiva(true));
        }
        if let Some(m) = &mut self.bozza_macro {
            let mut tenuti: Vec<_> = r.tenuti.into_iter().collect();
            tenuti.sort();
            m.events.extend(tenuti.into_iter().map(|(c, v)| passo(if c { Tipo::ClicSu } else { Tipo::TastoSu }, v)));
            // Quella di prima si può ancora rimettere, da un avviso che lo dice.
            if !r.prima.0.is_empty() && r.prima.0 != m.events {
                self.tolto = Some((Tolto::Sequenza { id: m.id.clone(), prima: r.prima.0 }, ora + 9000.));
            }
        }
        self.salva_macro(ora);
        // Erano ferme solo per la registrazione.
        self.effetti.push(Effetto::Attiva(true));
    }

    pub fn vista_macro(&mut self, ui: &mut Ui, l: f32, a: f32) {
        self.ascolta_tasti(ui);
        let r = self.area(l, a);
        if self.bozza_macro.is_none() {
            let m = self.macro_scelta.as_ref().and_then(|i| self.mie().into_iter().find(|m| m.id == *i)).or_else(|| self.mie().into_iter().next()).cloned();
            self.macro_scelta = m.as_ref().map(|m| m.id.clone());
            self.bozza_macro = m;
        }
        if self.bozza_macro.is_none() {
            self.prima_macro(ui, r);
            return;
        }
        let sx = (r.l * 0.19).clamp(188., 248.);
        self.elenco_macro(ui, rett(r.x, r.y, sx, r.a));
        self.tre_passi(ui, rett(r.x + sx + 16., r.y, r.l - sx - 16., r.a));
    }

    /// Un numero nel cerchio che diventa una spunta quando il passo è fatto, e la domanda accanto.
    fn domanda(ui: &mut Ui, r: Rett, n: usize, testo: &str, fatto: bool, largo: f32) {
        let tema = ui.tema;
        let y = r.y + if r.a < 200. { 10. } else { 18. };
        let c = rett(r.x + 18., y, 26., 26.);
        ui.t.riempi(c, 13., if fatto { tema.accento } else { tema.accento.alfa(0.2) });
        if fatto {
            ui.t.icona(Icona::Spunta, c.x + 3., c.y + 3., tema.su_accento);
        } else {
            ui.t.testo(&n.to_string(), c.cx(), c.y + 3., Stile::Testo, tema.testo, Allinea::Centro);
        }
        let p = ui.t.impagina(testo, Stile::Titolo, Some(largo - 60.), 1);
        ui.t.disegna(&p, r.x + 54., y + 2., tema.testo);
        ui.nodo(id("domanda") ^ n as u64, rett(r.x + 54., y + 2., p.l.min(largo - 60.), 22.), Ruolo::Titolo, testo, Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
    }

    /// La prima volta: cosa sono le macro, in tre disegni, e un pulsante solo.
    fn prima_macro(&mut self, ui: &mut Ui, r: Rett) {
        let tema = ui.tema;
        let basso = r.a < 430.;
        let alto = if basso { r.a } else { 430. };
        let r = rett(r.cx() - r.l.min(820.) / 2., r.cy() - alto / 2., r.l.min(820.), alto);
        ui.t.lastra(r, TONDO, &tema);
        let y = r.y + if basso { 18. } else { 40. };
        ui.testo(r.cx(), y, t("macroTitolo"), Stile::Grande, tema.testo, Allinea::Centro);
        ui.testo(r.cx(), y + 48., t("macroFrase"), Stile::Testo, tema.secondario, Allinea::Centro);
        // I tre passi stanno su una linea sola, coi puntini: la stessa che in Pulsanti lega un nome al suo tasto.
        let lc = (r.l - 48.) / 3.;
        let yl = y + if basso { 108. } else { 142. };
        let centro = |i: usize| r.x + 24. + (i as f32 + 0.5) * lc;
        ui.t.linea((centro(0), yl), (centro(2), yl), 1., tema.bordo);
        for (i, (k, icona)) in [("passo1", Icona::Registra), ("passo2", Icona::Topo), ("passo3", Icona::Fulmine)].into_iter().enumerate() {
            ui.t.cerchio(centro(i), yl, 3.5, tema.accento);
            ui.t.icona(icona, centro(i) - 10., yl - 36., tema.accento);
            ui.paragrafo(rett(centro(i) - lc / 2. + 12., yl + 16., lc - 24., 40.), t(k), Stile::Testo, tema.testo, 2, Allinea::Centro);
        }
        let yb = yl + if basso { 62. } else { 88. };
        let lp = ui.larghezza_alto(t("creaMacro"), 44.) + 26.;
        if ui.pulsante_con(id("nuova macro"), rett(r.cx() - lp / 2., yb, lp, 44.), t("creaMacro"), Some(Icona::Piu), Peso::Primario, false) {
            self.nuova_macro(ui);
        }
        self.idee(ui, r, yb + if basso { 58. } else { 72. });
    }

    /// Macro già pronte: un clic e resta solo da scegliere il tasto.
    fn idee(&mut self, ui: &mut Ui, r: Rett, y: f32) {
        let tema = ui.tema;
        let larghi: Vec<f32> = IDEE.iter().map(|i| ui.larghezza_alto(t(i.0), 36.)).collect();
        let lt = ui.t.largo(t("oppure"), Stile::Secondario);
        let tot = lt + 14. + larghi.iter().sum::<f32>() + 8. * 3.;
        let mut x = r.cx() - tot / 2.;
        ui.testo(x, y + 10., t("oppure"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        x += lt + 14.;
        for (i, (nome, tasti)) in IDEE.iter().enumerate() {
            if ui.pulsante(idn("idea", i), rett(x, y, larghi[i], 36.), t(nome), Peso::Secondario, false) {
                // Dentro una macro ancora vuota l'idea riempie quella.
                if self.bozza_macro.as_ref().is_none_or(|m| !m.events.is_empty()) {
                    self.nuova_macro(ui);
                }
                let mut e: Vec<Passo> = tasti.iter().map(|v| passo(Tipo::TastoGiu, *v)).collect();
                e.extend(tasti.iter().rev().map(|v| passo(Tipo::TastoSu, *v)));
                let m = self.bozza_macro.as_mut().unwrap();
                (m.name, m.events) = (t(nome).into(), con_pausa(&e, 20));
                self.salva_macro(ui.s.ora);
                ui.s.fuoco = None;
            }
            x += larghi[i] + 8.;
        }
    }

    fn pulsanti_di(&self, mouse: &str, m: &str) -> Vec<&'static str> {
        PULSANTI.iter().filter(|(b, _)| self.archivio.assegnata(mouse, b).is_some_and(|x| x.id == m)).map(|(_, n)| t(n)).collect()
    }

    fn elenco_macro(&mut self, ui: &mut Ui, r: Rett) {
        let tema = ui.tema;
        let q = ui.pannello(r, t("libreria"));
        let elenco: Vec<Macro> = self.mie().into_iter().cloned().collect();
        let area = rett(r.x + 10., q.y - 6., r.l - 20., r.basso() - 68. - q.y + 6.);
        let alta = 60.;
        let tot = elenco.len() as f32 * alta;
        if let Evento::Rotella(d, _) = ui.evento
            && area.contiene(ui.s.mouse.0, ui.s.mouse.1)
        {
            self.scorri_elenco -= d * alta;
            ui.consuma();
        }
        self.scorri_elenco = self.scorri_elenco.clamp(0., (tot - area.a).max(0.));
        let mouse = self.mouse().map(|m| m.id.clone()).unwrap_or_default();
        ui.t.ritaglia(area);
        for (i, m) in elenco.iter().enumerate() {
            let e = rett(area.x, area.y + i as f32 * alta - self.scorri_elenco, area.l, alta - 4.);
            if e.basso() < area.y + 8. || e.y > area.basso() - 8. {
                continue;
            }
            let qui = self.macro_scelta.as_ref() == Some(&m.id);
            let k = idn("macro", i);
            // Sotto il nome si legge quale tasto la fa partire.
            let dove = self.pulsanti_di(&mouse, &m.id);
            let nota = if dove.is_empty() { t("nonAssegnata").to_string() } else { dove.join(", ") };
            let s = ui.tocca(k, e, Ruolo::Scheda, &m.name, Extra { scelto: Some(qui), valore: Some(nota.clone()), ..Default::default() });
            let caldo = ui.anima(k ^ 1, if s.sopra { 1. } else { 0. }, 100.);
            let su = ui.anima(k ^ 2, if qui { 1. } else { 0. }, 160.);
            ui.t.riempi(e, TONDO_GRUPPO, ui.velina(0.07 * caldo * (1. - su)));
            ui.t.riempi(e, TONDO_GRUPPO, tema.scelto().alfa(su));
            let p = ui.t.impagina(&m.name, Stile::Testo, Some(e.l - 28.), 1);
            ui.t.disegna(&p, e.x + 14., e.y + 9., tema.testo);
            let p = ui.t.impagina(&nota, Stile::Secondario, Some(e.l - 28.), 1);
            ui.t.disegna(&p, e.x + 14., e.y + 31., if dove.is_empty() { tema.secondario.verso(tema.testo, 0.35 * su) } else { tema.accento });
            ui.anello(k, e.stringi(4.), TONDO_GRUPPO - 4.);
            if s.clic && !qui {
                self.lascia_macro();
                self.macro_scelta = Some(m.id.clone());
                self.bozza_macro = Some(m.clone());
                self.scorri_macro = 0.;
            }
        }
        ui.t.fine_ritaglio();
        if ui.pulsante_con(id("nuova macro"), rett(r.x + 16., r.basso() - 56., r.l - 32., 40.), t("nuovaMacro"), Some(Icona::Piu), Peso::Secondario, false) {
            self.nuova_macro(ui);
        }
    }

    fn tre_passi(&mut self, ui: &mut Ui, r: Rett) {
        let (tema, ora) = (ui.tema, ui.s.ora);
        let m = self.bozza_macro.clone().unwrap();
        let registra = self.registra.is_some();
        let mouse = self.mouse().cloned();
        let dove = self.pulsanti_di(mouse.as_ref().map_or("", |m| &m.id), &m.id);
        let non_va = macros::errore(&m, true);

        // Nome, a che punto si è, prova.
        let ln = (r.l * 0.32).clamp(170., 300.);
        let rn = rett(r.x, r.y, ln, 40.);
        ui.casella(id("nome macro"), rn, false);
        let mut nome = m.name.clone();
        ui.tema = ui.tema_comando(rn);
        let e = ui.campo(id("nome macro"), rn, &mut nome, &Campo { nome: t("nomeMacro"), segnaposto: t("nomeMacro"), stile: Stile::Titolo, bordo_x: 18., bordo_dx: 14., ..Default::default() });
        ui.tema = tema;
        if e.cambiato {
            self.bozza_macro.as_mut().unwrap().name = nome.clone();
        }
        if e.esce || e.invio {
            if nome.trim().is_empty() {
                let vecchio = self.archivio.doc.macros.iter().find(|x| x.id == m.id).map(|x| x.name.clone());
                self.bozza_macro.as_mut().unwrap().name = vecchio.unwrap_or_else(|| t("macro").into());
            }
            self.salva_macro(ora);
        }
        let ra = rett(r.destra() - 40., r.y, 40., 40.);
        let aperto = matches!(self.menu, Some((Menu::MacroAltro, _)));
        if ui.icona_pulsante(id("altro macro"), ra, Icona::Punti, t("altreAzioni"), Some(aperto)) {
            self.fine_registrazione(ora);
            self.apri_menu(ui, Menu::MacroAltro, ra, None);
        }
        let prove = self.conto.is_some();
        let testo = t(if prove { "annulla" } else { "prova" });
        let lp = ui.larghezza_pulsante(testo);
        let rp = rett(ra.x - 8. - lp, r.y, lp, 40.);
        if ui.pulsante(id("prova"), rp, testo, Peso::Secondario, registra || (non_va.is_some() && !prove)) {
            if prove { self.conto = None } else { self.conto = Some(ora + 3000.) }
        }
        // Assegnata ma ferma: si dice il perché, e se dipende da una scelta c'è il tasto per rimediare.
        let ferme = self.macro_ferme().filter(|_| !dove.is_empty() && !registra);
        let mut fino = rp.x;
        let rimedio = self.rimedio_macro();
        if !dove.is_empty() && !registra && (ferme.is_none() || rimedio.is_some()) {
            let accese = ferme.is_none();
            let testo = rimedio.unwrap_or(t("fermaMacro"));
            let la = ui.larghezza_pulsante(testo);
            // Fermarle non è urgente come accenderle: in una finestra stretta resta la scorciatoia, se funziona.
            if !accese || self.arresto_preso || fino - la - 8. - rn.destra() > 330. {
                fino -= la + 8.;
                if ui.pulsante(id("ferma macro"), rett(fino, r.y, la, 40.), testo, if accese { Peso::Secondario } else { Peso::Primario }, false) {
                    if accese {
                        self.cambia_pref(|p| p.assignments_on = false);
                        self.effetti.push(Effetto::Attiva(false));
                    } else {
                        self.rimedia_macro();
                    }
                }
            }
        }
        let (stato, c) = if registra {
            (t("registrando").to_string(), tema.accento)
        } else if m.events.is_empty() {
            (t("mancaUno").into(), tema.testo)
        } else if let Some(e) = non_va {
            (errore(e).into(), tema.ambra)
        } else if dove.is_empty() {
            (t("mancaDue").into(), tema.testo)
        } else if ferme.is_some() {
            (self.macro_ferme_testo().unwrap_or_default(), tema.ambra)
        } else {
            // "Pronta" vale finché Aero resta aperta, se non le si è detto di restare anche dopo.
            let k = if self.pref.run_background { "prontaMacro" } else { "prontaAperta" };
            // Di molti pulsanti se ne nominano due.
            let quali = if dove.len() > 3 { format!("{} +{}", dove[..2].join(", "), dove.len() - 2) } else { dove.join(", ") };
            let pronta = t(k).replace("{n}", &quali);
            // Come fermarle si scrive se funziona la scorciatoia; se no c'è il tasto qui accanto.
            (if self.arresto_preso { pronta } else { format!("{pronta} {}", t("fermaTutto").replace(" + ", "\u{a0}+\u{a0}")) }, tema.testo)
        };
        let spazio = fino - rn.destra() - 32.;
        // Se la frase intera non ci sta resta cosa succede; il perché si legge premendo il tasto accanto.
        let mut p = ui.t.impagina(&stato, Stile::Secondario, Some(spazio), 3);
        if p.tagliato {
            p = ui.t.impagina(stato.split([':', '.']).next().unwrap_or(&stato), Stile::Secondario, Some(spazio), 3);
            // Nella finestra più stretta, con la parola più lunga sul tasto accanto, resta "Pronta".
            if p.tagliato && ferme.is_none() {
                p = ui.t.impagina(t("prontaMacro").split(':').next().unwrap_or_default(), Stile::Secondario, Some(spazio), 3);
            }
        }
        ui.t.disegna(&p, rn.destra() + 16., rn.cy() - p.a / 2., c);
        ui.nodo(id("stato macro"), rett(rn.destra() + 16., rn.cy() - p.a / 2., p.l, p.a), Ruolo::Stato, &stato, Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;

        let y = r.y + 52.;
        let h = r.a - 52.;
        let basso = h < 420.;
        let h1 = if basso { h * 0.45 } else { (h * 0.44).min(300.) };
        let h2 = if basso { h - h1 - 12. } else { (h - h1 - 16.).min(380.) };
        self.passo_tasti(ui, rett(r.x, y, r.l, h1), &m, registra);
        let y2 = y + h1 + if basso { 12. } else { 16. };
        let meta = (r.l - 16.) / 2.;
        // Un nome accende il suo tasto sul disegno accanto: si rifà tutto il riquadro.
        let prima = ui.zona.replace(rett(r.x, y2, meta, h2));
        self.passo_mouse(ui, rett(r.x, y2, meta, h2), &m, !dove.is_empty(), registra || non_va.is_some());
        ui.zona = prima;
        self.passo_quando(ui, rett(r.x + meta + 16., y2, meta, h2), &m, !dove.is_empty() && !registra);
    }

    /// 1. Cosa deve fare.
    fn passo_tasti(&mut self, ui: &mut Ui, r: Rett, m: &Macro, registra: bool) {
        let (tema, ora) = (ui.tema, ui.s.ora);
        ui.t.lastra(r, TONDO, &tema);
        let basso = r.a < 200.;
        let kr = id("registra");
        let nome_r = t(if registra { "ferma" } else if m.events.is_empty() { "registra" } else { "registraDiNuovo" });
        let hb = if basso { 34. } else { 40. };
        let lr = ui.larghezza_alto(nome_r, hb) + 26.;
        let la = ui.larghezza_alto(t("aggiungi"), hb);
        let yb = r.y + if basso { 6. } else { 14. };
        let ra = rett(r.destra() - 16. - la, yb, la, hb);
        Self::domanda(ui, r, 1, t("domanda1"), !m.events.is_empty() && !registra, r.l - lr - la - 40.);
        let clic = ui.pulsante_con(kr, rett(ra.x - 8. - lr, yb, lr, hb), nome_r, Some(if registra { Icona::Spunta } else { Icona::Registra }), if registra || m.events.is_empty() { Peso::Primario } else { Peso::Secondario }, false);
        if ui.pulsante(id("aggiungi"), ra, t("aggiungi"), Peso::Secondario, registra) {
            self.apri_menu(ui, Menu::MacroAggiungi, ra, None);
        }
        let veri = m.events.iter().filter(|p| p.kind != Tipo::Pausa).count();
        let piede = if veri >= 2 && !registra { if basso { 46. } else { 58. } } else { 14. };
        let cima = if basso { 46. } else { 66. };
        let area = rett(r.x + 16., r.y + cima, r.l - 32., r.a - cima - piede);
        if registra {
            // I clic fanno parte della macro, tranne quelli sul pulsante che la ferma.
            match ui.evento.clone() {
                Evento::Giu(b, _) if ui.s.sopra != Some(kr) && area.contiene(ui.s.mouse.0, ui.s.mouse.1) => self.registra_evento(true, true, b.into(), ora),
                Evento::Su(b) => self.registra_evento(true, false, b.into(), ora),
                _ => {}
            }
        }
        if clic {
            if registra {
                self.fine_registrazione(ora);
            } else {
                // Si riparte da un foglio pulito; quella di prima resta da parte finché non ce n'è una nuova.
                let prima = (std::mem::take(&mut self.bozza_macro.as_mut().unwrap().events), self.pause_prima.take());
                self.effetti.push(Effetto::Attiva(false));
                self.registra = Some(Registra { tenuti: HashSet::new(), ultimo: None, prima });
            }
        }
        ui.t.riempi(area, TONDO_GRUPPO, ui.velina(0.05));
        if registra {
            ui.t.bordo(area, TONDO_GRUPPO, 2., tema.accento);
        }
        if m.events.is_empty() {
            // Chi non sa da dove cominciare trova anche qui quelle già pronte, se c'è posto.
            let idee = !registra && area.a >= 116. && area.l >= 560.;
            if idee {
                self.idee(ui, area, area.cy() + 6.);
            }
            ui.paragrafo(rett(area.x + 24., area.cy() - if idee { 34. } else { 20. }, area.l - 48., 40.), t(if registra { "premiTasti" } else { "macroVuota" }), Stile::Testo, if registra { tema.accento } else { tema.secondario }, 2, Allinea::Centro);
        } else {
            self.sequenza(ui, area, m, registra);
        }
        if piede > 20. {
            self.velocita(ui, rett(r.x + 20., area.basso() + if basso { 4. } else { 10. }, r.l - 40., if basso { 38. } else { 40. }), m);
        }
    }

    /// Quanto corre la sequenza: tre parole, più i tempi veri di chi l'ha registrata.
    fn velocita(&mut self, ui: &mut Ui, r: Rett, m: &Macro) {
        let tema = ui.tema;
        let uguale = pausa_uguale(&m.events);
        let vere = uguale.is_none().then(|| m.events.clone()).or_else(|| self.pause_prima.clone().filter(|p| p.0 == m.id).map(|p| p.1));
        let mut voci: Vec<String> = VELOCITA.iter().map(|v| t(v.0).into()).collect();
        if vere.is_some() {
            voci.push(t("comeRegistrata").into());
        }
        let scelto = match uguale {
            None => Some(3),
            Some(v) => VELOCITA.iter().enumerate().min_by_key(|(_, x)| (x.1 - v).abs()).map(|x| x.0),
        };
        let lt = ui.testo(r.x, r.cy() - 10., t("velocitaMacro"), Stile::Testo, tema.testo, Allinea::Inizio);
        let ls = (r.l - lt - 16.).min(ui.larghezza_segmenti(&voci, r.a));
        if let Some(i) = ui.segmenti(id("velocita"), rett(r.destra() - ls, r.y, ls, r.a), &voci, scelto, t("velocitaMacro"), false) {
            let e = if i == 3 {
                vere.unwrap()
            } else {
                if uguale.is_none() {
                    self.pause_prima = Some((m.id.clone(), m.events.clone()));
                }
                con_pausa(&m.events, VELOCITA[i].1)
            };
            self.bozza_macro.as_mut().unwrap().events = e;
            self.salva_macro(ui.s.ora);
        }
    }

    /// I pezzi scorrono come parole: riempiono la riga e vanno a capo.
    fn sequenza(&mut self, ui: &mut Ui, area: Rett, m: &Macro, registra: bool) {
        let (tema, ora) = (ui.tema, ui.s.ora);
        let v = blocchi(&m.events);
        let n = v.len();
        let tempi = pausa_uguale(&m.events).is_none();
        let hp = if area.a < 90. { 36. } else { 44. };
        let nomi: Vec<String> = v.iter().map(|b| match b.forma {
            Forma::Attesa => format!("{} ms", m.events[b.da].value),
            Forma::Tocco => nome_tasto(&m.events[b.da]),
            Forma::Tieni => t("tieni").replace("{n}", &nome_tasto(&m.events[b.da])),
            Forma::Lascia => t("lascia").replace("{n}", &nome_tasto(&m.events[b.da])),
        }).collect();
        let (mut x, mut y) = (area.x + 14., 12.);
        let mut posti = Vec::with_capacity(n);
        for (i, b) in v.iter().enumerate() {
            let l = (ui.t.largo(&nomi[i], Stile::Testo) + 32.).clamp(hp, 220.);
            let dopo = if i + 1 == n && b.pausa == 0 { 0. } else if tempi { 74. } else { 22. };
            // Anche la sua pausa deve starci: se no uscirebbe dal riquadro.
            if x + l + if tempi { dopo } else { 0. } > area.destra() - 14. && x > area.x + 14. {
                (x, y) = (area.x + 14., y + hp + 10.);
            }
            posti.push((rett(x, y, l, hp), dopo));
            x += l + dopo;
        }
        let tot = y + hp + 12.;
        // Una riga sola sta in mezzo anche per il largo.
        if y == 12. && let Some((q, d)) = posti.last().copied() {
            let resto = (area.destra() - 14. - q.destra() - d).max(0.) / 2.;
            for p in &mut posti {
                p.0.x += resto;
            }
        }
        // Una riga sola sta al centro del riquadro.
        let su = if tot < area.a { (area.a - tot) / 2. } else { 0. };
        let massimo = (tot - area.a).max(0.);
        if let Evento::Rotella(d, _) = ui.evento
            && area.contiene(ui.s.mouse.0, ui.s.mouse.1)
        {
            self.scorri_macro -= d * 54.;
            ui.consuma();
        }
        if ui.s.fuoco_visibile
            && let Some(i) = ui.s.fuoco.and_then(|f| (0..n).find(|&i| idn("passo", v[i].da) == f || idn("pausa", i) == f))
        {
            self.scorri_macro = self.scorri_macro.min(posti[i].0.y - 12.).max(posti[i].0.basso() + 12. - area.a);
        }
        self.scorri_macro = self.scorri_macro.clamp(0., massimo);
        ui.t.ritaglia(area.stringi(1.));
        for (i, b) in v.iter().enumerate() {
            let (q, dopo) = posti[i];
            let r = rett(q.x, area.y + su + q.y - self.scorri_macro, q.l, q.a);
            if r.basso() < area.y + 10. || r.y > area.basso() - 10. {
                continue;
            }
            let k = idn("passo", b.da);
            let attesa = self.cambia_tasto == Some(b.da);
            let aperto = matches!(self.menu, Some((Menu::Evento(j), _)) if j == b.da);
            let e = ui.tocca(k, r, Ruolo::Pulsante, &nomi[i], Extra { aperto: Some(aperto), spento: registra, ..Default::default() });
            let caldo = ui.anima(k ^ 1, if e.sopra || attesa || aperto { 1. } else { 0. }, 100.);
            // Un tasto intero è pieno; tenere e lasciare sono le due metà, più leggere.
            let base = match b.forma {
                Forma::Tocco => 0.3,
                Forma::Tieni => 0.18,
                _ => 0.09,
            } * if tema.edizione == "Contrasto" { 0.7 } else { 1. };
            ui.t.riempi(r, 12., tema.accento.alfa(base + 0.12 * caldo));
            let testo = if attesa { "…" } else { nomi[i].as_str() };
            let p = ui.t.impagina(testo, Stile::Testo, Some(r.l - 16.), 1);
            ui.t.disegna(&p, r.cx() - p.l.min(r.l - 16.) / 2., r.cy() - 10., tema.testo);
            ui.anello(k, r.stringi(2.), 10.);
            if let Some(tasto) = ui.tasto(k) {
                match (tasto.vk, tasto.ctrl) {
                    (tasti::SINISTRA, true) => { ui.consuma(); self.sposta_blocco(ui, i, -1); }
                    (tasti::DESTRA, true) => { ui.consuma(); self.sposta_blocco(ui, i, 1); }
                    (tasti::SINISTRA | tasti::DESTRA, _) => {
                        ui.consuma();
                        let j = if tasto.vk == tasti::DESTRA { (i + 1).min(n - 1) } else { i.saturating_sub(1) };
                        ui.s.fuoco = Some(idn("passo", v[j].da));
                    }
                    (tasti::CANC | tasti::INDIETRO, _) => { ui.consuma(); self.togli_blocco(b.da, ora); }
                    _ => {}
                }
            }
            if e.clic || e.destro {
                self.apri_menu(ui, Menu::Evento(b.da), r, None);
            }
            if dopo == 0. {
                continue;
            }
            if !tempi {
                ui.t.linea((r.destra() + 6., r.cy()), (r.destra() + 16., r.cy()), 1.5, ui.velina(0.25));
                continue;
            }
            // Coi tempi veri ogni pausa si legge e si può scrivere.
            let c = rett(r.destra() + 3., r.cy() - 16., 68., 32.);
            let kp = idn("pausa", i);
            let mut v = match &self.scrive {
                Some((q, t)) if *q == kp => t.clone(),
                _ => b.pausa.to_string(),
            };
            if ui.s.fuoco == Some(kp) {
                ui.casella(kp, c, false);
            }
            let e = ui.campo(kp, c, &mut v, &Campo { nome: t("pausaMs"), massimo: 5, solo_cifre: true, bordo_x: 4., bordo_dx: 26., allinea: Allinea::Centro, spento: registra, stile: Stile::Secondario, colore: Some(tema.secondario), ..Default::default() });
            ui.t.testo("ms", c.destra() - 8., c.cy() - 8., Stile::Secondario, tema.secondario, Allinea::Fine);
            if e.fuoco {
                self.scrive = Some((kp, v.clone()));
            }
            if e.invio || e.esce {
                if e.esce {
                    self.scrive = None;
                }
                let nuovo = v.parse().unwrap_or(b.pausa).min(10_000);
                if nuovo != b.pausa {
                    self.cambia_blocchi(ora, |v| v[i].pausa = nuovo);
                }
            }
        }
        ui.t.fine_ritaglio();
        if massimo > 0. {
            let h = (area.a * area.a / tot).max(24.);
            ui.t.riempi(rett(area.destra() - 8., area.y + 6. + (area.a - 12. - h) * self.scorri_macro / massimo, 3., h), 1.5, ui.velina(0.35));
        }
    }

    fn cambia_blocchi(&mut self, ora: f64, f: impl FnOnce(&mut Vec<Blocco>)) {
        let Some(m) = &mut self.bozza_macro else { return };
        let mut v = blocchi(&m.events);
        f(&mut v);
        m.events = ricomponi(&m.events, &v);
        self.pause_prima = None;
        self.salva_macro(ora);
    }
    /// Toglie il pezzo che comincia all'evento indicato, con tutto ciò che contiene.
    pub fn togli_blocco(&mut self, da: usize, ora: f64) {
        self.cambia_blocchi(ora, |v| v.retain(|b| b.da != da));
    }
    /// Sposta un pezzo intero; le pause restano al loro posto nella fila.
    pub fn sposta_blocco(&mut self, ui: &mut Ui, i: usize, d: i32) {
        let j = i as i32 + d;
        let Some(m) = &self.bozza_macro else { return };
        if j < 0 || j as usize >= blocchi(&m.events).len() {
            return;
        }
        let j = j as usize;
        self.cambia_blocchi(ui.s.ora, |v| {
            v.swap(i, j);
            let p = v[i].pausa;
            v[i].pausa = v[j].pausa;
            v[j].pausa = p;
        });
        let da = blocchi(&self.bozza_macro.as_ref().unwrap().events).get(j).map(|b| b.da);
        ui.s.fuoco = da.map(|d| idn("passo", d));
    }

    /// 2. Quale tasto del mouse: si tocca il disegno oppure il nome.
    fn passo_mouse(&mut self, ui: &mut Ui, r: Rett, m: &Macro, fatto: bool, fermo: bool) {
        let (tema, ora) = (ui.tema, ui.s.ora);
        ui.t.lastra(r, TONDO, &tema);
        Self::domanda(ui, r, 2, t("domanda2"), fatto, r.l);
        let mouse = self.mouse().cloned();
        let spento = fermo || mouse.as_ref().is_none_or(|m| m.assente.is_some());
        // Il clic di fabbrica resta: va detto prima di scegliere, non dopo.
        let nota = r.a >= 290.;
        if nota {
            let p = ui.t.impagina(t("ancheClic"), Stile::Secondario, Some(r.l - 32.), 1);
            ui.t.disegna(&p, r.x + 18., r.y + 50., tema.secondario);
            ui.nodo(id("anche clic"), rett(r.x + 18., r.y + 50., p.l, p.a), Ruolo::Testo, t("ancheClic"), Extra::default());
            ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
        }
        let cima = r.y + if r.a < 200. { 44. } else if nota { 78. } else { 62. };
        let spazio = r.basso() - 14. - cima;
        let vero = mouse.as_ref().is_some_and(|m| m.modello == "superlight2");
        let disegno = vero && spazio >= 170. && r.l >= 300.;
        let ld = if disegno { (r.l * 0.42).min(spazio * 0.62 + 24.) } else { 0. };
        let x = r.x + 16. + ld;
        let colonne = if disegno || spazio >= 5. * 40. { 1 } else { 2 };
        let righe = 5usize.div_ceil(colonne) as f32;
        let passo = ((spazio + 6.) / righe).min(48.);
        let hp = passo - 6.;
        let lp = (r.destra() - 16. - x - 8. * (colonne as f32 - 1.)) / colonne as f32;
        let y0 = cima + (spazio + 6. - passo * righe) / 2.;
        let mut luci = [0f32; 5];
        let mut scelto = None;
        // Prima i tasti che di solito sono liberi; il sinistro, che serve a tutto il resto, per ultimo.
        for (posto, i) in [3usize, 4, 2, 1, 0].into_iter().enumerate() {
            let (b, nome) = PULSANTI[i];
            let nome = if b == "left" && ora < self.sinistro_fino { "sinistroSicuro" } else { nome };
            let su = mouse.as_ref().is_some_and(|x| self.archivio.assegnata(&x.id, b).is_some_and(|a| a.id == m.id));
            let e = rett(x + (posto % colonne) as f32 * (lp + 8.), y0 + (posto / colonne) as f32 * passo, lp, hp);
            let k = idn("assegna", i);
            let s = ui.tocca(k, e, Ruolo::Interruttore, t(nome), Extra { scelto: Some(su), spento, ..Default::default() });
            let velo = if spento { 0.45 } else { 1. };
            let caldo = ui.anima(k ^ 1, if s.sopra { 1. } else { 0. }, 100.);
            let acceso = ui.anima(k ^ 2, if su { 1. } else { 0. }, 160.);
            luci[i] = acceso.max(caldo * 0.5);
            ui.t.riempi(e, hp / 2., ui.velina((0.08 + 0.07 * caldo) * (1. - acceso) * velo));
            ui.t.riempi(e, hp / 2., tema.accento.alfa(acceso * velo));
            // In una finestra stretta il nome lungo si scrive più piccolo, mai tagliato.
            let stile = if ui.t.largo(t(nome), Stile::Testo) > lp - 20. { Stile::Secondario } else { Stile::Testo };
            let p = ui.t.impagina(t(nome), stile, Some(lp - 14.), 1);
            ui.t.disegna(&p, e.cx() - p.l.min(lp - 14.) / 2., e.cy() - stile.riga() / 2., tema.testo.verso(tema.su_accento, acceso).alfa(velo));
            ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
            ui.anello(k, e, hp / 2.);
            if s.clic {
                scelto = Some((i, su));
            }
        }
        if disegno {
            let s = ((spazio - 8.) / 125.).min((ld - 16.) / 66.);
            let (cx, y) = (r.x + 16. + (ld - 12.) / 2., cima + (spazio - 125. * s) / 2.);
            // Anche il disegno si tocca: è il modo più ovvio di dire "questo qui".
            for v in crate::pulsanti_vista::voci("superlight2") {
                let Some(i) = PULSANTI.iter().position(|p| p.0 == v.id) else { continue };
                let q = rett(cx + v.area.x * s, y + v.area.y * s, v.area.l * s, v.area.a * s);
                let e = ui.tocca(idn("zona macro", i), q, Ruolo::Zona, t(PULSANTI[i].1), Extra { spento, ..Default::default() });
                if e.sopra {
                    luci[i] = luci[i].max(0.5);
                }
                if e.clic {
                    scelto = Some((i, luci[i] > 0.9));
                }
            }
            self.figura_mouse(ui, "superlight2", cx, y, s, luci, if spento { 0.5 } else { 1. });
        }
        if let (Some((i, su)), Some(x)) = (scelto, &mouse) {
            if !su && !self.sinistro_sicuro(ora, PULSANTI[i].0) {
                return;
            }
            let cosa = (!su).then(|| macros::Scelta::Macro(m.id.clone()));
            match self.archivio.assegna(&x.id, PULSANTI[i].0, cosa) {
                Ok(()) if !su => self.appena_assegnata(ora),
                Ok(()) => self.effetti.push(Effetto::Attiva(true)),
                Err(e) => self.avvisa(ora, errore(&e), true),
            }
        }
    }

    /// 3. Quando lo premi: quattro risposte, ognuna spiegata.
    fn passo_quando(&mut self, ui: &mut Ui, r: Rett, m: &Macro, fatto: bool) {
        let (tema, ora) = (ui.tema, ui.s.ora);
        ui.t.lastra(r, TONDO, &tema);
        Self::domanda(ui, r, 3, t("domanda3"), fatto, r.l);
        let cima = r.y + if r.a < 200. { 44. } else { 62. };
        let spazio = r.basso() - 14. - cima;
        let note = spazio >= 4. * 48.;
        let colonne = if spazio >= 4. * 38. { 1 } else { 2 };
        let righe = (4 / colonne) as f32;
        let passo = ((spazio + 6.) / righe).min(66.);
        let l = (r.l - 32. - 8. * (colonne as f32 - 1.)) / colonne as f32;
        let y0 = cima + (spazio + 6. - passo * righe) / 2.;
        for (i, icona) in TIPI.into_iter().enumerate() {
            let e = rett(r.x + 16. + (i % colonne) as f32 * (l + 8.), y0 + (i / colonne) as f32 * passo, l, passo - 6.);
            let (k, qui) = (idn("tipo macro", i), m.mode as usize == i);
            let (nome, nota) = (t(&format!("m{i}")), t(&format!("d{i}")));
            let s = ui.tocca(k, e, Ruolo::Radio, nome, Extra { scelto: Some(qui), valore: Some(nota.into()), ..Default::default() });
            let caldo = ui.anima(k ^ 1, if s.sopra { 1. } else { 0. }, 100.);
            let su = ui.anima(k ^ 2, if qui { 1. } else { 0. }, 160.);
            let tondo = TONDO_GRUPPO.min(e.a / 2.);
            ui.t.riempi(e, tondo, ui.velina((0.05 + 0.06 * caldo) * (1. - su)));
            ui.t.riempi(e, tondo, tema.scelto().alfa(su));
            let dx = if colonne == 1 { 46. } else { 16. };
            if colonne == 1 {
                ui.t.icona(icona, e.x + 14., e.cy() - 10., tema.secondario.verso(tema.accento, su));
            }
            let tagliato = ui.etichetta(rett(e.x + dx, e.y, e.l - dx - if colonne == 1 { 40. } else { 8. }, e.a), nome, if note { nota } else { "" }, 1.);
            ui.s.nodi.last_mut().unwrap().tagliato = tagliato;
            if qui && colonne == 1 {
                ui.t.icona(Icona::Spunta, e.destra() - 32., e.cy() - 10., tema.accento);
            }
            ui.anello(k, e.stringi(3.), tondo);
            let nuovo = ui.frecce_griglia(k, i, 4, colonne);
            if let Some(j) = nuovo {
                ui.s.fuoco = Some(idn("tipo macro", j));
            }
            if let Some(j) = nuovo.or((s.clic && !qui).then_some(i)) {
                self.bozza_macro.as_mut().unwrap().mode = MODI[j];
                self.salva_macro(ora);
            }
        }
    }

    pub fn nuova_macro(&mut self, ui: &mut Ui) {
        self.lascia_macro();
        self.sezione = crate::app::Sezione::Macro;
        let m = Macro { id: macros::nuovo_id(), name: format!("{} {}", t("macro"), self.mie().len() + 1), mode: Modo::UnaVolta, events: vec![], action_key: None };
        self.macro_scelta = Some(m.id.clone());
        self.bozza_macro = Some(m);
        self.salva_macro(ui.s.ora);
        ui.s.fuoco = Some(id("nome macro"));
    }

    /// Prima di tutto il resto: i tasti di una registrazione non devono muovere il focus.
    fn ascolta_tasti(&mut self, ui: &mut Ui) {
        let ora = ui.s.ora;
        if self.registra.is_some() {
            match ui.evento.clone() {
                Evento::Tasto(k) => {
                    ui.consuma();
                    if k.vk == tasti::ESC { self.fine_registrazione(ora) } else { self.registra_evento(false, true, k.vk.into(), ora) }
                }
                Evento::Rilascio(k) => self.registra_evento(false, false, k.vk.into(), ora),
                Evento::Carattere(_) => ui.consuma(),
                _ => {}
            }
        }
        if let Some(i) = self.cambia_tasto {
            match ui.evento.clone() {
                Evento::Tasto(k) => {
                    ui.consuma();
                    self.cambia_tasto = None;
                    if k.vk != tasti::ESC {
                        self.cambia_valore(i, k.vk.into(), ora);
                    }
                }
                Evento::Carattere(_) => ui.consuma(),
                Evento::Giu(..) => self.cambia_tasto = None,
                _ => {}
            }
        }
    }








}

/// I cinque pulsanti nell'ordine del disegno del mouse.
pub const PULSANTI: [(&str, &str); 5] = [("left", "tastoSinistro"), ("right", "tastoDestro"), ("middle", "rotella"), ("forward", "lateraleAnt"), ("back", "lateralePost")];

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn i_blocchi_si_leggono_e_si_ricompongono() {
        let g = |v| passo(Tipo::TastoGiu, v);
        let s = |v| passo(Tipo::TastoSu, v);
        let p = |v| passo(Tipo::Pausa, v);
        let e = [g(17), p(30), g(67), p(5), s(67), p(40), s(17), p(9)];
        let v = blocchi(&e);
        assert_eq!(v.iter().map(|b| (b.da, b.a, b.forma, b.pausa)).collect::<Vec<_>>(), [(0, 0, Forma::Tieni, 30), (2, 4, Forma::Tocco, 40), (6, 6, Forma::Lascia, 9)]);
        assert_eq!(ricomponi(&e, &v), e);
        // Tasti incrociati e clic uguali per numero non si confondono.
        let e = [p(10), g(65), g(66), s(65), s(66), passo(Tipo::ClicGiu, 1), s(1)];
        assert_eq!(blocchi(&e).iter().map(|b| b.forma).collect::<Vec<_>>(), [Forma::Attesa, Forma::Tieni, Forma::Tieni, Forma::Lascia, Forma::Lascia, Forma::Tieni, Forma::Lascia]);
        assert_eq!(ricomponi(&e, &blocchi(&e)), e);
    }

    #[test]
    fn pausa_unica() {
        let e = [passo(Tipo::TastoGiu, 17), passo(Tipo::Pausa, 30), passo(Tipo::TastoGiu, 67), passo(Tipo::TastoSu, 67), passo(Tipo::Pausa, 5), passo(Tipo::Pausa, 5), passo(Tipo::TastoSu, 17)];
        assert_eq!(pausa_uguale(&e), None);
        let u = con_pausa(&e, 50);
        assert_eq!((u.len(), pausa_uguale(&u)), (7, Some(50)));
        assert_eq!(con_pausa(&u, 0).iter().filter(|p| p.kind == Tipo::Pausa).count(), 3);
        assert_eq!(pausa_uguale(&[passo(Tipo::TastoGiu, 65), passo(Tipo::TastoSu, 65)]), None);
    }
}
