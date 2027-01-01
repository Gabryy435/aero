//! Tastiera ROG Falchion Ace: il disegno vivo, tutti gli effetti, i tasti da bloccare e la sua memoria.
//! Ultimo comando accettato, preferenza salvata e stato letto sono tre fatti diversi e restano separati.

use crate::app::{App, Menu, Effetto, Viva};
use crate::componenti::Peso;
use crate::disegno::Icona;
use crate::effetti_tastiera::{Tocco, colore as colore_effetto, tocchi_finti};
use crate::falchion::EFFECTS;
use crate::gfx::{Allinea, Rett, rett};
use crate::keyboard::{DIRECTIONS, Frame};
use crate::lingue::{c_e, con, t};
use crate::luci::{ALTA, INVIO, LARGA, Lavoro, tasti as tasti_tastiera};
use crate::tema::{Colore, Stile, TONDO, TONDO_GRUPPO, concentrico};
use crate::ui::*;
use serde_json::Value;

pub const COLORI: [u32; 8] = [0xff3e57, 0xff9c42, 0xffdf65, 0x50e6a2, 0x48cfff, 0x3f6bff, 0xf691cf, 0xffffff];
/// Quanto sono larghe le fasce, dalla più stretta.
pub const SPESSORI: [&str; 3] = ["fasceStrette", "fasceMedie", "fasceLarghe"];
/// I codici fisici del 6 e del 7.
const SEI_SETTE: [u16; 2] = [0x07, 0x08];
pub const SCHEDE_T: [&str; 3] = ["illuminazione", "tasti", "auraNome"];

/// Freccia e nome di ogni direzione, nell'ordine di `keyboard::DIRECTIONS`.
pub const VERSI: [(&str, &str); 9] = [("←", "sinistra"), ("→", "destra"), ("↑", "su"), ("↓", "giu"), ("↖", "suSinistra"), ("↗", "suDestra"), ("↙", "giuSinistra"), ("↘", "giuDestra"), ("↔", "dalCentro")];

/// Ciò che si sta scegliendo. Nulla parte finché la persona non tocca un comando.
#[derive(Clone, Debug, PartialEq)]
pub struct Cornice {
    /// I colori scelti, nell'ordine: da uno a `MASSIMI_COLORI`.
    pub colori: Vec<u32>,
    /// Il colore dei tasti che l'effetto lascia fermi; nero vuol dire spenti.
    pub fondo: u32,
    pub luce: u8,
    pub effetto: usize,
    pub casuale: bool,
    /// Quanto corre, da 0 a 100: vedi `effetti_tastiera::corsa`.
    pub velocita: u8,
    pub direzione: usize,
    /// Quanto sono larghe le fasce di Arcobaleno e Onda, da 0 a 2.
    pub spessore: u8,
    /// Quale sfumatura pronta usa l'arcobaleno: 0 tutti i colori, poi le sette di Armoury Crate.
    pub disegno: u8,
    pub ultima_luce: u8,
    pub toccata: bool,
}
impl Default for Cornice {
    fn default() -> Self {
        Self { colori: vec![COLORI[4], COLORI[6]], fondo: 0, luce: 60, effetto: 0, casuale: false, velocita: PASSI[2], direzione: 1, spessore: 2, disegno: 0, ultima_luce: 60, toccata: false }
    }
}
impl Cornice {
    /// La stessa scelta, letta dal comando che la tastiera ha accettato.
    pub fn da(q: &Frame) -> Self {
        let hex = |c: &str| u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
        let effetto = EFFECTS.iter().position(|e| *e == q.effect).unwrap_or(0);
        Self {
            colori: elenco(effetto, [Some(&q.color), q.color2.as_ref()].into_iter().flatten().chain(&q.more).map(|c| hex(c)).collect()),
            fondo: q.color3.as_deref().map_or(0, hex), luce: q.brightness.min(100),
            effetto, casuale: q.random, velocita: q.pace.map_or(PASSI[usize::from(q.speed.min(4))], |p| p.min(100)),
            direzione: DIRECTIONS.iter().position(|d| *d == q.direction).unwrap_or(1), spessore: q.width.unwrap_or(2).min(2), disegno: q.pattern.filter(|p| *p <= 7).unwrap_or(0), ultima_luce: q.brightness.clamp(1, 100), toccata: false,
        }
    }
    pub fn quadro(&self) -> Frame {
        let h = |c: u32| format!("#{c:06X}");
        let (n, _, _, _) = usa(self.effetto);
        let v: Vec<String> = self.colori.iter().take(n.max(1)).map(|c| h(*c)).collect();
        Frame {
            color: v[0].clone(), brightness: self.luce, effect: EFFECTS[self.effetto].into(), color2: v.get(1).cloned(), color3: ha_fondo(self.effetto).then(|| h(self.fondo)),
            more: v.get(2..).unwrap_or_default().to_vec(),
            random: self.casuale && usa(self.effetto).1, speed: scatto(self.velocita), pace: Some(self.velocita), direction: DIRECTIONS[self.direzione].into(),
            width: matches!(self.effetto, 4 | 5).then_some(self.spessore), pattern: Some(self.disegno).filter(|d| self.effetto == 4 && self.casuale && *d > 0),
        }
    }
    /// I colori scelti che l'effetto usa davvero; nessuno se li decide la tastiera.
    pub fn colori_visti(&self) -> &[u32] {
        let (n, a_caso, _, _) = usa(self.effetto);
        if self.casuale && a_caso { &[] } else { &self.colori[..self.colori.len().min(n)] }
    }
    /// Un effetto fermo non ha bisogno di ridisegnarsi.
    pub fn si_muove(&self) -> bool {
        self.effetto != 0 && self.luce > 0
    }
}

/// Quanti colori si possono mettere in fila: la tastiera, da sola, ne regge sei più quello che chiude il giro.
pub const MASSIMI_COLORI: usize = 6;
/// Il posto del colore di fondo, dopo tutti gli altri.
pub const FONDO: usize = MASSIMI_COLORI;

/// Dove stanno, da 0 a 100, le cinque velocità che la tastiera sa fare da sola.
pub const PASSI: [u8; 5] = [9, 25, 40, 55, 70];
/// La velocità della tastiera più vicina a questa.
fn scatto(v: u8) -> u8 {
    (0..5).min_by_key(|&i| PASSI[i as usize].abs_diff(v)).unwrap()
}

/// Cosa si può regolare di ogni effetto: quanti colori al massimo, se li sceglie da sé, velocità, direzioni.
fn usa(effetto: usize) -> (usize, bool, bool, &'static [usize]) {
    match effetto {
        0 => (1, false, false, &[]),
        2 => (0, false, true, &[]),
        4 => (MASSIMI_COLORI, true, true, &[0, 1, 2, 3, 4, 5, 6, 7, 8]),
        7 => (MASSIMI_COLORI, true, true, &[3, 2]),
        _ => (MASSIMI_COLORI, true, true, &[]),
    }
}
fn ha_fondo(effetto: usize) -> bool {
    matches!(effetto, 6 | 8 | 9)
}
/// I colori letti da un comando. Uno solo è una scelta, se l'effetto ne regge di più; negli altri casi il secondo
/// resta pronto per quando si cambia effetto.
fn elenco(effetto: usize, mut v: Vec<u32>) -> Vec<u32> {
    v.truncate(MASSIMI_COLORI);
    if v.len() == 1 && usa(effetto).0 < 2 {
        v.push(COLORI[6]);
    }
    v
}

fn leggi(v: &Value) -> Option<Cornice> {
    let hex = |k: &str| u32::from_str_radix(v[k].as_str()?.strip_prefix('#')?, 16).ok();
    let luce = v["brightness"].as_u64()?.min(100) as u8;
    let effetto = EFFECTS.iter().position(|e| Some(*e) == v["effect"].as_str()).unwrap_or(0);
    let altri = v["more"].as_array().into_iter().flatten().filter_map(|c| u32::from_str_radix(c.as_str()?.strip_prefix('#')?, 16).ok());
    Some(Cornice {
        colori: elenco(effetto, [hex("color")?].into_iter().chain(hex("color2")).chain(altri).collect()), fondo: hex("color3").unwrap_or(0), luce,
        effetto, casuale: v["random"] == true,
        velocita: v["pace"].as_u64().map_or_else(|| PASSI[v["speed"].as_u64().unwrap_or(2).min(4) as usize], |p| p.min(100) as u8), direzione: DIRECTIONS.iter().position(|d| Some(*d) == v["direction"].as_str()).unwrap_or(1),
        spessore: v["width"].as_u64().map_or(2, |w| w.min(2) as u8), disegno: v["pattern"].as_u64().filter(|p| *p <= 7).unwrap_or(0) as u8,
        ultima_luce: if luce > 0 { luce } else { 60 }, toccata: false,
    })
}
fn k(c: &str) -> String {
    let k = format!("keyboard.{c}");
    if c_e(&k) { t(&k).into() } else { t("keyboard.unknown").into() }
}

/// Campione di colore cliccabile da 28 px in un'area da 32.
pub fn campione(ui: &mut Ui, chi: Id, x: f32, y: f32, c: u32, qui: bool, spento: bool) -> bool {
    let r = rett(x, y, 32., 32.);
    // Chi non vede il campione ne sente il nome, non il codice.
    let nome = format!("c_{c:06x}");
    let nome = if c_e(&nome) { t(&nome).to_string() } else { format!("#{c:06X}") };
    let q = ui.tocca(chi, r, Ruolo::Radio, &nome, Extra { scelto: Some(qui), spento, ..Default::default() });
    let velo = if spento { 0.45 } else { 1. };
    let (tema, a) = (ui.tema, ui.anima(chi ^ 1, if qui || q.sopra { 1. } else { 0. }, 100.));
    ui.t.cerchio(r.cx(), r.cy(), 14., tema.bordo.verso(tema.accento, a).alfa(velo));
    ui.t.cerchio(r.cx(), r.cy(), 13. - a, tema.sfondo);
    ui.t.cerchio(r.cx(), r.cy(), 13. - 3. * a, Colore::hex(c).alfa(velo));
    ui.anello(chi, r.stringi(2.), 14.);
    q.clic
}

/// Aura chiama i dispositivi coi codici di fabbrica: qui con le parole di chi li ha comprati.
fn nome_aura(n: &str) -> String {
    let n = n.trim();
    let basso = n.to_lowercase();
    let numero = |da: usize| n.chars().rev().take_while(char::is_ascii_digit).collect::<String>().chars().rev().collect::<String>().parse::<usize>().map_or(String::new(), |v| (v + da).to_string());
    if n == "M602" {
        "ROG FALCHION ACE".into()
    } else if basso.starts_with("ene_rgb") || basso.contains("dram") {
        format!("RAM {}", numero(1)).trim().into()
    } else if basso.starts_with("addressablestrip") {
        con("auraStriscia", numero(0)).trim().into()
    } else if basso.contains("mainboard") || basso.contains("motherboard") {
        t("auraScheda").into()
    } else {
        n.into()
    }
}

impl App {
    pub fn luce_k(&self) -> Value {
        self.luci.tastiera.as_ref().map(|t| t["lighting"].clone()).unwrap_or_default()
    }
    /// Si parte dall'ultimo comando accettato, poi dalla scelta salvata, poi dalla proposta.
    pub fn adotta_luci(&mut self) {
        let l = self.luce_k();
        if self.luci.in_corso.is_none() && !self.quadro_luci.toccata {
            // Di un profilo mai toccato da Aero si sa solo l'effetto, perché la tastiera non dice i colori.
            self.quadro_luci = leggi(&l["accepted"]).or_else(|| leggi(&l["saved"])).unwrap_or_else(|| Cornice {
                effetto: l["reportedEffect"].as_str().and_then(|e| EFFECTS.iter().position(|x| *x == e)).unwrap_or(0), ..Default::default()
            });
        }
    }
    /// Fn e le frecce sulla tastiera: su e giù la luminosità, a quarti come faceva lei, destra e sinistra l'effetto.
    pub fn freccia_con_fn(&mut self, f: crate::falchion::Shortcut) {
        use crate::falchion::Shortcut;
        let lu = self.luce_k();
        let in_presa = matches!(self.luci.in_corso, Some(Lavoro::Imposta { presa: true, .. } | Lavoro::Rilascia));
        if in_presa || !matches!(lu["status"].as_str(), Some("ready" | "controlled")) || !(lu["canRelease"] == true || lu["hidAvailable"] == true) {
            return;
        }
        match f {
            Shortcut::Brightness(d) => {
                let z = &mut self.quadro_luci;
                let luce = if d > 0 { (z.luce / 25 + 1) * 25 } else { z.luce.saturating_sub(1) / 25 * 25 }.min(100);
                if luce != z.luce {
                    z.luce = luce;
                    self.manda_luci(false);
                }
            }
            Shortcut::Effect(d) => {
                // Con Aura sono di meno: si gira solo fra quelli che si possono avere.
                let offerti: Vec<usize> = (0..EFFECTS.len()).filter(|&i| lu["effects"].as_array().is_none_or(|v| v.iter().any(|e| e == EFFECTS[i]))).collect();
                let n = offerti.len() as i32;
                if n > 0 {
                    let qui = offerti.iter().position(|e| *e == self.quadro_luci.effetto).unwrap_or(0) as i32;
                    self.scegli_effetto(offerti[(qui + i32::from(d)).rem_euclid(n) as usize]);
                }
            }
            Shortcut::Profile(_) => {}
        }
    }
    pub fn manda_luci(&mut self, presa: bool) {
        self.passo_fatto("light");
        let c = &mut self.quadro_luci;
        if c.luce > 0 {
            c.ultima_luce = c.luce;
        }
        c.toccata = false;
        let l = Lavoro::Imposta { quadro: c.quadro(), presa, tutti: presa && self.aura_tutti };
        self.luci.errore = None;
        // Finché il comando è in volo la scelta a schermo è quella della persona.
        self.luci.in_corso = Some(l.clone());
        self.effetti.push(Effetto::Luci(l));
    }
    /// Una volta per immagine: se i tasti di cui si parla sono cambiati lo si dice anche alla tastiera vera.
    pub fn aggiorna_indicati(&mut self, ui: &mut Ui) {
        self.indica = ui.anima(id("indica tasti"), f32::from(!self.da_indicare.is_empty()), 170.);
        // Finché la luce sfuma via si ricorda ancora quali erano.
        let nuovi = if self.da_indicare.is_empty() && self.indica > 0.01 { return self.dillo_alla_tastiera(vec![]) } else { self.da_indicare.clone() };
        self.dillo_alla_tastiera(nuovi.clone());
        self.indicati = nuovi;
    }
    fn dillo_alla_tastiera(&mut self, tasti: Vec<usize>) {
        if self.detti != tasti {
            self.detti = tasti.clone();
            self.effetti.push(Effetto::Indica(tasti));
        }
    }

    /// Il profilo della tastiera in uso; mentre un cambio è in viaggio, quello che sta arrivando.
    pub fn profilo_ora(&self) -> Option<u8> {
        if let Some(Lavoro::Profilo(n)) = self.luci.in_corso { return Some(n) }
        self.luce_k()["profile"].as_u64().map(|p| p as u8)
    }

    /// Accanto alle schede, il profilo in uso: si cambia da qui in ogni pagina della tastiera, senza andare altrove.
    /// Restituisce dove finisce; se non c'è posto resta la scelta nella pagina Tasti.
    pub fn isola_profilo(&mut self, ui: &mut Ui, x: f32, fino: f32) -> f32 {
        let lu = self.luce_k();
        let Some(ora) = self.profilo_ora() else { return x - 10. };
        let nome = nome_profilo(ora);
        // Larga quanto il nome più lungo: cambiando profilo non si muove nulla. Un nome lungo si accorcia, non fa sparire il comando.
        let intera = (1..=6).map(|n| ui.t.largo(&nome_profilo(n), Stile::Testo)).fold(0., f32::max).min(200.) + 58.;
        let largo = intera.min((fino - x).max(138.));
        if x + largo > fino {
            return x - 10.;
        }
        // Mentre una luce o un profilo sono in viaggio resta com'è: spegnersi e riaccendersi in un attimo si vede come un lampo.
        let spenta = lu["hidAvailable"] != true || self.luci.in_corso.as_ref().is_some_and(|l| !matches!(l, Lavoro::Profilo(_) | Lavoro::Imposta { presa: false, .. }));
        let aperta = matches!(self.menu, Some((Menu::ProfiloTastiera, _)));
        // Il rinculo è quello della goccia che ne esce, ma solo mentre è la sua.
        let r = rett(x, 14., largo, 40.);
        let suo = aperta || matches!(self.uscita, Some((Menu::ProfiloTastiera, _)));
        let (g, _) = ui.molla(id("rinculo menu"), 0., 161., 13.5);
        let viva = if suo { r.stringi(-r.a / 2. * g.clamp(-0.1, 0.3)) } else { r };
        if ui.tendina(id("isola profilo"), viva, &nome, t("profilo"), aperta, spenta) {
            // Che cosa teneva Armoury Crate si rilegge solo quando serve saperlo.
            self.guarda_fuori(ui.s.ora);
            self.apri_menu(ui, Menu::ProfiloTastiera, r, Some(idn("profilo t", ora.into())));
        }
        r.destra()
    }

    pub fn vista_tastiera(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let tema = ui.tema;
        let lu = self.luce_k();
        if self.luci.in_corso.is_none() && !self.quadro_luci.toccata {
            let ora = serde_json::json!([lu["profile"], lu["accepted"], lu["saved"], lu["reportedEffect"].as_str().filter(|e| *e != "direct")]);
            if ora != self.adottata {
                self.adottata = ora;
                self.adotta_luci();
            }
        }
        let vero = |n: &str| lu[n] == true;
        let stato = lu["status"].as_str().unwrap_or("unprobed").to_string();
        let (aura, usb) = (vero("canRelease"), vero("hidAvailable"));
        let presa = matches!(self.luci.in_corso, Some(Lavoro::Imposta { presa: true, .. }));
        let occupata = matches!(self.luci.in_corso, Some(Lavoro::Leggi | Lavoro::Rilascia)) || presa;
        let pronta = matches!(stato.as_str(), "ready" | "controlled") && (aura || usb) && !occupata;

        let r = self.area(l, a);
        // In Aura Sync c'è una scelta sola: lo spazio che avanza va alla tastiera.
        // In Illuminazione le scelte stanno in due righe, e di nuovo cresce lei.
        self.pesi_t = [ui.sposta(id("tastiera luci"), f32::from(self.scheda_t == 0), 300.), ui.sposta(id("tastiera piena"), f32::from(self.scheda_t == 2 && !aura), 300.)];
        let hb = self.alta_tastiera(r);
        let q = rett(r.x, r.y, r.l, hb);
        if ui.t.sotto > 0. {
            ui.t.sotto = q.basso() + 8.;
        }
        ui.t.lastra(q, TONDO, &tema);
        if !self.vola(self.volo_t) {
            let (x, y, u) = self.sede_tastiera(l, a);
            self.tastiera_viva(ui, x, y, u, true);
            self.vive.push(Viva::Pagina(q));
        }
        ui.nodo(id("disegno tastiera"), q.stringi(20.), Ruolo::Immagine, "ROG FALCHION ACE", Extra::default());
        let sotto = rett(r.x, q.basso() + 16., r.l, r.a - hb - 16.);
        match self.scheda_t {
            0 => {
                let sx = ((sotto.l - 16.) * 0.54).round();
                let re = rett(sotto.x, sotto.y, sx, sotto.a);
                self.pannello_effetti(ui, re, &lu, pronta);
                // Le miniature degli effetti seguono l'orologio: ogni immagine le vuole tutte.
                ui.s.mosso_tutto = true;
                self.vive.push(Viva::Effetti(re, pronta));
                self.pannello_opzioni(ui, rett(sotto.x + sx + 16., sotto.y, sotto.l - sx - 16., sotto.a), pronta);
            }
            1 => self.pagina_tasti(ui, sotto, &lu, pronta && usb && !aura),
            _ => {
                ui.t.lastra(sotto, TONDO, &tema);
                self.aura_sync(ui, sotto.stringi(28.), &lu, aura, presa, occupata, &stato);
            }
        }
        self.stato_tastiera(ui, l, a, &lu, &stato, aura, usb, presa, pronta);
    }

    fn alta_tastiera(&self, r: Rett) -> f32 {
        let normale = (r.a * 0.47).clamp(176., 400.);
        let con = |sotto: f32| (r.a - 16. - sotto).clamp(normale, 620.);
        let [luci, piena] = self.pesi_t;
        (normale + (con(248.) - normale) * luci + (con(176.) - normale) * piena).min(r.l * ALTA / LARGA + 40.)
    }
    /// Dove si posa la tastiera nella sua pagina: angolo del primo tasto e misura di un tasto.
    pub fn sede_tastiera(&self, l: f32, a: f32) -> (f32, f32, f32) {
        let r = self.area(l, a);
        let hb = self.alta_tastiera(r);
        let u = ((r.l - 90.) / LARGA).min((hb - 56.) / ALTA);
        ((l - LARGA * u) / 2., r.y + (hb - ALTA * u) / 2., u)
    }

    /// Tutti gli effetti insieme, ognuno con la sua anteprima che si muove davvero.
    pub fn pannello_effetti(&mut self, ui: &mut Ui, r: Rett, lu: &Value, pronta: bool) {
        let tema = ui.tema;
        ui.t.lastra(r, TONDO, &tema);
        let c = self.quadro_luci.clone();
        let offerti: Vec<usize> = (0..EFFECTS.len()).filter(|&i| lu["effects"].as_array().is_none_or(|v| v.iter().any(|e| e == EFFECTS[i]))).collect();
        // Spegnere non è un effetto: sta accanto alla luminosità.
        let n = offerti.len();
        let q = r.stringi(16.);
        // Cinque per riga, quattro se le tessere diventerebbero troppo strette per il loro nome.
        let colonne = n.min(if q.l >= 5. * 94. + 32. { 5 } else { 4 });
        let righe = n.div_ceil(colonne);
        let (lc, hc) = ((q.l - 8. * (colonne as f32 - 1.)) / colonne as f32, ((q.a - 8. * (righe as f32 - 1.)) / righe as f32).min(120.));
        let y0 = q.y + (q.a - hc * righe as f32 - 8. * (righe as f32 - 1.)) / 2.;
        let tempo = self.tempo_luci(ui);
        let (finti, veri) = (tocchi_finti(tempo, self.quadro_luci.velocita), self.tocchi_veri(ui.s.ora));
        for i in 0..n {
            let e = offerti[i];
            let v = rett(q.x + (i % colonne) as f32 * (lc + 8.), y0 + (i / colonne) as f32 * (hc + 8.), lc, hc);
            let nome = k(EFFECTS[e]);
            let qui = c.luce > 0 && e == c.effetto;
            let ki = idn("effetto", i);
            let s = ui.tocca(ki, v, Ruolo::Radio, &nome, Extra { scelto: Some(qui), spento: !pronta, ..Default::default() });
            let caldo = ui.anima(ki ^ 1, f32::from(s.sopra), 120.);
            let su = ui.anima(ki ^ 2, f32::from(qui), 200.);
            let velo = if pronta { 1. } else { 0.5 };
            ui.t.riempi(v, concentrico(TONDO, 16.), ui.velina(0.05 + 0.05 * caldo).verso(tema.scelto(), su));
            // La tastiera in miniatura: una griglia di luci con le stesse regole di quella grande.
            let d = rett(v.x + 6., v.y + 6., v.l - 12., v.a - 30.);
            ui.t.riempi(d, 8., if tema.scuro { Colore::hex(0).alfa(0.4) } else { Colore::hex(0x10141a).alfa(0.82) });
            {
                // Stessa velocità e stesso istante della tastiera. La tessera scelta è la tastiera in piccolo;
                // le altre fanno vedere il loro effetto coi colori scelti, l'arcobaleno coi suoi.
                let mut p = c.clone();
                (p.effetto, p.luce) = (e, 100);
                if !qui {
                    p.casuale = e == 4;
                }
                // Quella scelta segue i tasti veri; finché non se ne preme nessuno mostra comunque com'è fatta.
                let finti = if qui && veri.iter().any(|p| p.2 < 2.5) { &veri } else { &finti };
                // La stessa pianta della tastiera vera, in piccolo: le scie si riconoscono solo così.
                let pianta = tasti_tastiera();
                let u = ((d.l - 10.) / LARGA).min((d.a - 6.) / ALTA);
                let (bx, by) = (d.cx() - u * LARGA / 2., d.cy() - u * ALTA / 2.);
                let posto = |i: usize| if i == pianta.len() { rett(bx + 13.5 * u, by + u, 1.24 * u, 2. * u) } else { rett(bx + pianta[i].x * u, by + pianta[i].y * u, pianta[i].l * u, u) };
                // Come quella grande: la luce sta fra i tasti, e i tasti restano scuri.
                for i in 0..=pianta.len() {
                    let (x, y, m) = centro_tasto(i);
                    let (q, f) = colore_effetto(&p, x, y, m, tempo, finti);
                    if f > 0.01 {
                        ui.t.riempi(posto(i), 0., q.alfa(f * velo));
                    }
                }
                ui.t.scorta(&[210., u], &tema, d, |g, o| {
                    for i in 0..=pianta.len() {
                        let r = posto(i).sposta(-o.0, -o.1);
                        g.riempi(rett(r.x + 0.13 * u, r.y + 0.11 * u, r.l - 0.26 * u, r.a - 0.28 * u), u * 0.14, Colore::hex(0x24282e));
                    }
                });
            }
            if su > 0. {
                ui.t.bordo(v, concentrico(TONDO, 16.), 2., tema.accento.alfa(su));
            }
            let p = ui.t.impagina(&nome, Stile::Secondario, Some(v.l - 4.), 1);
            ui.t.disegna(&p, v.cx() - p.l.min(v.l - 4.) / 2., v.basso() - 21., tema.secondario.verso(tema.testo, su.max(caldo)).alfa(velo));
            ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
            ui.anello(ki, v, concentrico(TONDO, 16.));
            let mosso = ui.frecce_griglia(ki, i, n, colonne);
            if let Some(j) = mosso {
                ui.s.fuoco = Some(idn("effetto", j));
            }
            if let Some(j) = mosso.or((s.clic && !qui).then_some(i)) {
                self.scegli_effetto(offerti[j]);
            }
        }
    }
    /// Mette una luce già fatta nel profilo in uso.
    pub fn riprendi_luce(&mut self, f: &crate::keyboard::Frame) {
        if let Some(c) = serde_json::to_value(f).ok().as_ref().and_then(leggi) {
            self.quadro_luci = c;
            self.manda_luci(false);
        }
    }
    pub fn scegli_effetto(&mut self, e: usize) {
        let z = &mut self.quadro_luci;
        z.effetto = e;
        // L'onda nasce arcobaleno; se si preferiscono colori propri basta spegnere l'interruttore.
        z.casuale = e == 4 || (z.casuale && usa(e).1);
        if !usa(e).3.is_empty() && !usa(e).3.contains(&z.direzione) {
            z.direzione = usa(e).3[0];
        }
        if z.luce == 0 {
            z.luce = z.ultima_luce;
        }
        self.manda_luci(false);
    }

    /// I colori dell'effetto, uno per pallino: si tocca quello da cambiare, si aggiunge in fondo e si toglie quello scelto.
    fn fila_colori(&mut self, ui: &mut Ui, r: Rett, (quanti, massimo, fondo): (usize, usize, bool), spenta: bool) {
        let tema = ui.tema;
        let velo = if spenta { 0.45 } else { 1. };
        let stacco = if fondo { 13. } else { 0. };
        // Al massimo il + sparisce: al suo posto non deve esserci nulla che si tocchi per sbaglio.
        let pieno = quanti == massimo;
        let caselle = (quanti + 2 - usize::from(pieno) + usize::from(fondo)) as f32;
        let nome = ui.t.impagina(t("colori"), Stile::Testo, None, 0);
        let cy = r.cy();
        // In una finestra stretta il nome lascia il posto ai pallini, che devono restare facili da toccare.
        let da = if caselle * 34. + stacco <= r.l - nome.l - 14. {
            ui.t.disegna(&nome, r.x, cy - 10., tema.testo);
            r.x + nome.l + 14.
        } else {
            r.x - 2.
        };
        let passo = ((r.destra() - da - stacco) / caselle).clamp(32., 42.);
        let k = ((passo - 3.) / 36.).min(1.);
        // I due pulsanti scivolano quando la fila si allunga o si accorcia.
        let (coda, _) = ui.molla(id("coda colori"), quanti as f32, 420., 36.);
        let (su_pieno, _) = ui.molla(id("pieno colori"), f32::from(pieno), 420., 36.);
        let mut togli = None;
        let posti = (0..quanti).map(|i| (i, i as f32 * passo)).chain(fondo.then_some((FONDO, (coda + 2. - su_pieno) * passo + stacco)));
        for (i, x) in posti {
            let v = if i == FONDO { self.quadro_luci.fondo } else { self.quadro_luci.colori[i] };
            let ks = idn("slot colore", i);
            let z = rett(da + x, cy - 17., passo.min(34.), 34.);
            let nome = if i == FONDO { t("coloreFondo").to_string() } else { format!("{} {}", t("keyboard.color"), i + 1) };
            let qui = self.slot_colore == i;
            let e = ui.tocca(ks, z, Ruolo::Radio, &nome, Extra { scelto: Some(qui), spento: spenta, valore: Some(format!("#{v:06X}")), ..Default::default() });
            let su = ui.anima(ks ^ 1, f32::from(qui), 160.);
            ui.t.cerchio(z.cx(), z.cy(), 13. * k, Colore::hex(v).alfa(velo));
            ui.t.anello_sottile(z.cx(), z.cy(), 13. * k, 1., ui.velina(0.3));
            if su > 0. {
                ui.t.anello_sottile(z.cx(), z.cy(), 16.5 * k, 2., tema.accento.alfa(su * velo));
            }
            ui.anello(ks, z, 17.);
            if e.clic {
                self.slot_colore = i;
            }
            if i != FONDO && quanti > 1 && ui.s.fuoco == Some(ks) && !spenta && (ui.premuto(tasti::CANC) || ui.premuto(tasti::INDIETRO)) {
                togli = Some(i);
            }
        }
        if fondo {
            ui.t.riempi(rett(da + (coda + 2. - su_pieno) * passo + stacco / 2. - 3.5, cy - 10., 1., 20.), 0.5, ui.velina(0.22));
        }
        for (j, (nome, icona, si)) in [("aggiungiColore", Icona::Piu, quanti < massimo), ("togliColore", Icona::Riduci, quanti > 1 && self.slot_colore != FONDO)].into_iter().enumerate() {
            if j == 0 && pieno {
                continue;
            }
            let kb = id(nome);
            let z = rett(da + (coda + j as f32 * (1. - su_pieno)) * passo, cy - 17., passo.min(34.), 34.);
            let e = ui.tocca(kb, z, Ruolo::Pulsante, t(nome), Extra { spento: spenta || !si, ..Default::default() });
            let caldo = ui.anima(kb ^ 1, f32::from(e.sopra), 120.);
            let forte = ui.anima(kb ^ 2, if si { 1. } else { 0.4 }, 160.) * velo;
            ui.t.cerchio(z.cx(), z.cy(), 13. * k, ui.velina((0.09 + 0.08 * caldo) * forte));
            ui.t.icona(icona, z.cx() - 10., z.cy() - 10., tema.testo.alfa(forte));
            ui.anello(kb, z, 17.);
            if e.clic && j == 0 {
                // Il primo colore pronto che ancora non c'è: nasce già scelto, così la riga sotto lo cambia subito.
                let v = &mut self.quadro_luci.colori;
                v.truncate(quanti);
                let nuovo = COLORI.into_iter().find(|c| !v.contains(c)).unwrap_or(COLORI[0]);
                v.push(nuovo);
                self.slot_colore = quanti;
                self.manda_luci(false);
            } else if e.clic {
                togli = Some(self.slot_colore);
            }
        }
        if let Some(i) = togli {
            self.quadro_luci.colori.truncate(quanti);
            self.quadro_luci.colori.remove(i);
            self.slot_colore = self.slot_colore.min(quanti - 2);
            self.manda_luci(false);
        }
    }

    fn tendina_spessore(&mut self, ui: &mut Ui, r: Rett, spenta: bool) {
        let ora = self.quadro_luci.spessore;
        let aperta = matches!(self.menu, Some((Menu::Spessore, _)));
        if ui.tendina(id("spessore"), r, t(SPESSORI[usize::from(ora)]), t("spessore"), aperta, spenta) {
            self.apri_menu(ui, Menu::Spessore, r, Some(idn("spessore m", ora.into())));
        }
    }

    /// Le sfumature pronte dell'arcobaleno, disegnate coi loro colori: tutti, poi le sette di Armoury Crate.
    fn sfumature(&mut self, ui: &mut Ui, r: Rett, spenta: bool) {
        let tema = ui.tema;
        let velo = if spenta { 0.45 } else { 1. };
        let l = ((r.l - 7. * 8.) / 8.).min(56.);
        for n in 0..8u8 {
            let k = idn("sfumatura", n.into());
            let z = rett(r.x + f32::from(n) * (l + 8.), r.cy() - 14., l, 28.);
            let nome = if n == 0 { t("tuttiColori").to_string() } else { format!("{} {n}", t("sfumatura")) };
            let qui = self.quadro_luci.disegno == n;
            // Si tocca un po' più in alto e in basso di dove si vede.
            let e = ui.tocca(k, rett(z.x, z.y - 4., z.l, 36.), Ruolo::Radio, &nome, Extra { scelto: Some(qui), spento: spenta, ..Default::default() });
            let su = ui.anima(k ^ 1, f32::from(qui), 160.);
            let f = crate::falchion::pattern(n);
            let dentro = z.stringi(4. * su);
            ui.t.dentro(dentro, dentro.a / 2.);
            let passi = 28;
            for i in 0..passi {
                // Dalla prima fermata all'ultima, senza il tratto che le ricongiunge.
                let p = 0.14 + 0.86 * (i as f32 + 0.5) / passi as f32;
                ui.t.riempi(rett(dentro.x + dentro.l * i as f32 / passi as f32, dentro.y, dentro.l / passi as f32 + 1., dentro.a), 0., crate::effetti_tastiera::sfuma(&f, p).alfa(velo));
            }
            ui.t.fine_velo();
            if su > 0. {
                ui.t.bordo(z, z.a / 2., 2., tema.accento.alfa(su * velo));
            }
            ui.anello(k, z, z.a / 2.);
            let mosso = ui.frecce_griglia(k, n.into(), 8, 8);
            if let Some(j) = mosso {
                ui.s.fuoco = Some(idn("sfumatura", j));
            }
            if let Some(j) = mosso.or((e.clic && !qui).then_some(n.into())) {
                self.quadro_luci.disegno = j as u8;
                self.manda_luci(false);
            }
        }
    }

    /// Solo ciò che l'effetto scelto sa usare: colori, luminosità, velocità, direzione.
    fn pannello_opzioni(&mut self, ui: &mut Ui, r: Rett, pronta: bool) {
        let tema = ui.tema;
        ui.t.lastra(r, TONDO, &tema);
        let c = self.quadro_luci.clone();
        let (colori, a_caso, corre, versi) = usa(c.effetto);
        let q = rett(r.x + 24., r.y + 10., r.l - 48., r.a - 20.);
        let suoi = colori > 0 && !(c.casuale && a_caso);
        // Con un colore solo il nome sta già accanto ai colori: una riga sola, se ci sta.
        let lato = 118f32;
        let unica = colori == 1 && !a_caso && q.l - lato - 12. - 138. >= 8. * 34.;
        // Le sfumature pronte stanno sotto l'interruttore; lo spessore accanto alla direzione, o da solo se non c'è.
        let (pronte, fasce) = (c.effetto == 4 && c.casuale, matches!(c.effetto, 4 | 5));
        let righe = 2 + usize::from(pronte) + usize::from(fasce && versi.is_empty()) - usize::from(unica) + usize::from(suoi) * (1 + usize::from(a_caso)) + usize::from(corre) + usize::from(!versi.is_empty());
        let passo = (q.a / righe as f32).min(58.);
        let mut y = q.y + (q.a - passo * righe as f32) / 2.;
        let spenta = !pronta || c.luce == 0;

        // Prima riga: quali colori, oppure la scelta di lasciar fare alla tastiera.
        let (quanti, fondo) = (c.colori.len().min(colori), ha_fondo(c.effetto));
        if self.slot_colore != FONDO || !fondo {
            self.slot_colore = self.slot_colore.min(quanti.max(1) - 1);
        }
        let cy = y + passo / 2.;
        if unica {
        } else if colori == 0 {
            ui.testo(q.x, cy - 10., t("keyboard.autoColor"), Stile::Testo, tema.secondario, Allinea::Inizio);
        } else if a_caso {
            if ui.riga_interruttore(id("colori a caso"), rett(q.x, y, q.l, passo), t(if c.effetto == 4 { "coloriAuto" } else { "coloriACaso" }), "", c.casuale, spenta) {
                self.quadro_luci.casuale ^= true;
                self.manda_luci(false);
            }
            if suoi {
                y += passo;
                self.fila_colori(ui, rett(q.x, y, q.l, passo), (quanti, colori, fondo), spenta);
            }
        } else {
            // Il nome non sta accanto ai colori: sta sopra, vicino a loro.
            ui.testo(q.x, y + passo - 26., t("keyboard.color"), Stile::Testo, tema.testo, Allinea::Inizio);
        }
        if !unica {
            y += passo;
        }
        if pronte {
            self.sfumature(ui, rett(q.x, y, q.l, passo), spenta);
            y += passo;
        }
        if suoi {
            let cy = y + passo / 2.;
            let ora = self.colore_scelto();
            let mut nuovo = None;
            let lh = 122.;
            let sx = if unica {
                ui.testo(q.x, cy - 10., t("keyboard.color"), Stile::Testo, tema.testo, Allinea::Inizio);
                q.x + lato + 12.
            } else {
                q.x
            };
            let largo = q.destra() - sx - lh - 16.;
            // Il fondo può anche restare spento.
            let mut tinte = COLORI.to_vec();
            if self.slot_colore == FONDO {
                tinte[7] = 0;
            }
            // In una finestra stretta restano meno colori pronti, ma sempre grandi abbastanza da toccarli.
            let quanti = ((largo / 34.) as usize).clamp(2, 8);
            let ultimo = tinte[7];
            tinte.truncate(quanti);
            if self.slot_colore == FONDO {
                tinte[quanti - 1] = ultimo;
            }
            let pc = (largo / quanti as f32).min(44.);
            for (i, v) in tinte.iter().enumerate() {
                if campione(ui, idn("colore", i), sx - 4. + i as f32 * pc, cy - 16., *v, ora == *v, spenta) {
                    nuovo = Some(*v);
                }
            }
            // Il codice del colore apre la tavolozza con tutto lo spettro.
            let rh = rett(q.destra() - lh, cy - 18., lh, 36.);
            let kh = id("apri tavolozza");
            let aperta = matches!(self.menu, Some((Menu::Colore, _)));
            let e = ui.tocca(kh, rh, Ruolo::Pulsante, t("tavolozza"), Extra { valore: Some(format!("#{ora:06X}")), aperto: Some(aperta), spento: spenta, ..Default::default() });
            let caldo = ui.anima(kh ^ 1, f32::from(e.sopra || aperta), 120.);
            let velo = if spenta { 0.45 } else { 1. };
            ui.t.riempi(rh, 18., ui.velina((0.08 + 0.07 * caldo) * velo));
            ui.t.cerchio(rh.x + 19., rh.cy(), 7., Colore::hex(ora).alfa(velo));
            ui.t.testo(&format!("#{ora:06X}"), rh.x + 33., rh.cy() - 10., Stile::Testo, tema.testo.alfa(velo), Allinea::Inizio);
            ui.anello(kh, rh, 18.);
            if e.clic {
                self.apri_menu(ui, Menu::Colore, rh, Some(id("campo colore")));
            }
            if let Some(n) = nuovo.filter(|n| *n != ora) {
                self.scegli_colore(n, true);
            }
            y += passo;
        }
        let riga = |ui: &mut Ui, y: f32, nome: &str| {
            let p = ui.t.impagina(nome, Stile::Testo, Some(lato), 1);
            ui.t.disegna(&p, q.x, y + passo / 2. - 10., tema.testo);
            rett(q.x + lato + 12., y + passo / 2. - 16., q.l - lato - 12., 32.)
        };
        let z = riga(ui, y, t("keyboard.brightness"));
        let accese = c.luce > 0;
        if ui.interruttore(id("luci accese"), q.destra() - crate::componenti::LEVA.0, z.cy() - crate::componenti::LEVA.1 / 2., t("illuminazione"), accese, !pronta) {
            let v = &mut self.quadro_luci;
            if accese {
                v.ultima_luce = v.luce;
            }
            v.luce = if accese { 0 } else { v.ultima_luce.max(1) };
            self.manda_luci(false);
        }
        let z = rett(z.x, z.y, z.l - crate::componenti::LEVA.0 - 16., 32.);
        ui.t.testo(&format!("{}%", c.luce), z.destra(), z.cy() - 10., Stile::Testo, tema.secondario, Allinea::Fine);
        let s = ui.cursore(id("luminosita"), rett(z.x, z.y, z.l - 56., 32.), t("keyboard.brightness"), f32::from(c.luce) / 100., (c.luce.into(), 0., 100.), None, !pronta);
        let v = s.mano.or(s.lascia).map(|v| (v * 100.).round() as i32).or(s.valore.map(|v| v as i32)).or((s.passi != 0).then_some(i32::from(c.luce) + s.passi));
        if let Some(v) = v {
            let v = v.clamp(0, 100) as u8;
            // Durante il trascinamento cambia solo l'anteprima; il comando parte al rilascio.
            self.quadro_luci.luce = v;
            self.quadro_luci.toccata = s.mano.is_some();
            if s.mano.is_none() && v != c.luce || s.lascia.is_some() {
                self.manda_luci(false);
            }
        }
        y += passo;
        if corre {
            let z = riga(ui, y, t("velocitaMacro"));
            // Libera, non a scatti: la tastiera e l'anteprima la seguono già mentre si trascina.
            ui.t.testo(&format!("{}%", c.velocita), z.destra(), z.cy() - 10., Stile::Testo, tema.secondario, Allinea::Fine);
            let s = ui.cursore(id("velocita luci"), rett(z.x, z.y, z.l - 62., 32.), t("velocitaMacro"), f32::from(c.velocita) / 100., (c.velocita.into(), 0., 100.), None, spenta);
            let v = s.mano.or(s.lascia).map(|v| (v * 100.).round() as i32).or(s.valore.map(|v| v.round() as i32)).or((s.passi != 0).then_some(i32::from(c.velocita) + 5 * s.passi));
            if let Some(v) = v {
                let v = v.clamp(0, 100) as u8;
                self.quadro_luci.velocita = v;
                self.quadro_luci.toccata = s.mano.is_some();
                if s.mano.is_none() && v != c.velocita || s.lascia.is_some() {
                    self.manda_luci(false);
                }
            }
            y += passo;
        }
        if fasce && versi.is_empty() {
            let z = riga(ui, y, t("spessore"));
            let voci = SPESSORI.map(|s| t(s).to_string());
            if ui.larghezza_segmenti(&voci, 32.) > z.l {
                self.tendina_spessore(ui, rett(z.x, z.cy() - 18., z.l, 36.), spenta);
            } else if let Some(i) = ui.segmenti(id("spessore"), rett(z.x, z.cy() - 19., z.l, 38.), &voci, Some(usize::from(c.spessore)), t("spessore"), spenta) {
                self.quadro_luci.spessore = i as u8;
                self.manda_luci(false);
            }
            y += passo;
        }
        if !versi.is_empty() {
            // Due menu nella stessa riga: dove non c'è posto le loro parole bastano, senza il nome davanti.
            let mut z = if fasce && q.l - lato - 12. < 330. { rett(q.x, y + passo / 2. - 16., q.l, 32.) } else { riga(ui, y, t("direzione")) };
            if fasce {
                let l = ((z.l - 10.) / 2.).round();
                self.tendina_spessore(ui, rett(z.destra() - l, z.cy() - 18., l, 36.), spenta);
                z.l = l;
            }
            if versi.len() > 4 {
                // Apple si ferma a cinque o sette voci in fila: oltre, un menu che dice anche i nomi.
                let k = id("direzione");
                let (freccia, nome) = VERSI[c.direzione];
                let r = rett(z.x, z.cy() - 18., z.l, 36.);
                let aperta = matches!(self.menu, Some((Menu::Direzione, _)));
                // Se il nome non ci sta tutto parla la freccia.
                let scritta = Some(format!("{freccia}  {}", t(nome))).filter(|s| ui.t.largo(s, Stile::Testo) <= r.l - 56.).unwrap_or_else(|| freccia.to_string());
                if ui.tendina(k, r, &scritta, t("direzione"), aperta, spenta) {
                    self.apri_menu(ui, Menu::Direzione, r, Some(idn("direzione m", c.direzione)));
                }
            } else {
                let voci: Vec<String> = versi.iter().map(|v| t(VERSI[*v].1).into()).collect();
                // Se le parole non ci stanno parlano le frecce.
                let stretto = ui.larghezza_segmenti(&voci, 32.) > z.l;
                let voci = if stretto { versi.iter().map(|v| VERSI[*v].0.into()).collect() } else { voci };
                if let Some(i) = ui.segmenti(id("direzione"), rett(z.x, z.cy() - 19., z.l, 38.), &voci, versi.iter().position(|v| *v == c.direzione), t("direzione"), spenta) {
                    self.quadro_luci.direzione = versi[i];
                    self.manda_luci(false);
                }
            }
        }
    }

    /// Porta nelle preferenze i nomi dei profili e i tocchi della barra che c'erano in Armoury Crate. Una volta sola.
    pub fn leggi_armoury(&mut self, (nomi, tocchi): (std::collections::BTreeMap<u8, String>, std::collections::BTreeMap<u8, [u8; 3]>)) {
        self.cambia_pref(|p| (p.profile_names, p.touch_bar_taps, p.armoury_read) = (nomi, tocchi, true));
    }
    /// Che cosa fa la barra in ogni profilo, secondo le preferenze.
    pub fn barra_touch(p: &crate::preferenze::Preferenze) -> [crate::falchion::Bar; 6] {
        std::array::from_fn(|i| crate::falchion::bar(p.touch_bar_fn, p.touch_bar_taps.get(&(i as u8 + 1)).copied()))
    }

    /// Tasti da bloccare mentre si gioca, profili e memoria della tastiera.
    fn pagina_tasti(&mut self, ui: &mut Ui, r: Rett, lu: &Value, pronta: bool) {
        let tema = ui.tema;
        let meta = (r.l - 16.) / 2.;
        let basso = r.a < 250.;
        let q = ui.pannello(rett(r.x, r.y, meta, r.a), t("blocchi"));
        let p = self.pref.clone();
        type Voce = (&'static str, bool, fn(&mut crate::preferenze::Preferenze));
        let righe: [Voce; 5] = [
            ("bloccaWin", p.block_win, |p| p.block_win ^= true),
            ("bloccaAltTab", p.block_alt_tab, |p| p.block_alt_tab ^= true),
            ("bloccaAltF4", p.block_alt_f4, |p| p.block_alt_f4 ^= true),
            ("bloccaMaiuscTab", p.block_shift_tab, |p| p.block_shift_tab ^= true),
            ("barraFn", p.touch_bar_fn == Some(true), |p| p.touch_bar_fn = Some(p.touch_bar_fn != Some(true))),
        ];
        let cima = if basso { q.y - 10. } else { q.y };
        let fondo = r.basso() - if basso { 8. } else { 42. };
        let passo = ((fondo - cima) / 5.).min(52.);
        let (mut senza_f4, mut sulla_barra) = (false, false);
        for (i, (nome, su, f)) in righe.into_iter().enumerate() {
            let z = rett(q.x, cima + i as f32 * passo, q.l, passo);
            if i > 0 {
                ui.filo(z.x, z.y, z.l);
            }
            if ui.riga_interruttore(id(nome), z, t(nome), "", su, false) {
                self.cambia_pref(f);
            }
            // Fermandosi su una riga, o arrivandoci con Tab, si vede dove sono quei tasti.
            let qui = z.contiene(ui.s.mouse.0, ui.s.mouse.1) && self.menu.is_none() && self.pannello.is_none();
            if qui || (ui.s.fuoco == Some(id(nome)) && ui.s.fuoco_visibile) {
                (self.da_indicare, senza_f4, sulla_barra) = (tasti_di(nome), i == 2, i == 4);
            }
        }
        if !basso {
            ui.testo(q.x, r.basso() - 34., t(if sulla_barra { "barraFnNota" } else if senza_f4 { "f4Nota" } else { "blocchiNota" }), Stile::Secondario, tema.secondario, Allinea::Inizio);
        }

        let q = ui.pannello(rett(r.x + meta + 16., r.y, meta, r.a), t("memoriaTastiera"));
        let mut y = if basso { q.y - 10. } else { q.y - 2. };
        // I sei profili, ognuno con la luce che contiene: lo stesso ordine del menu in alto.
        let ora = self.profilo_ora();
        let hc = if basso { 36. } else { 52. };
        let lc = (q.l - 16.) / 3.;
        let posti = [6u8, 1, 2, 3, 4, 5];
        for (i, n) in posti.into_iter().enumerate() {
            let z = rett(q.x + (i % 3) as f32 * (lc + 8.), y + (i / 3) as f32 * (hc + 8.), lc, hc);
            let (k, qui, nome, luce) = (idn("profilo tastiera", n.into()), ora == Some(n), nome_profilo(n), Self::luce_del_profilo(lu, n));
            let e = ui.tocca(k, z, Ruolo::Radio, &nome, Extra { scelto: Some(qui), valore: (!luce.is_empty()).then(|| luce.clone()), spento: !pronta, ..Default::default() });
            let caldo = ui.anima(k ^ 1, f32::from(e.sopra), 100.);
            let su = ui.anima(k ^ 2, f32::from(qui), 160.);
            let velo = if pronta { 1. } else { 0.45 };
            ui.t.riempi(z, TONDO_GRUPPO, ui.velina((0.05 + 0.06 * caldo) * (1. - su)));
            ui.t.riempi(z, TONDO_GRUPPO, tema.scelto().alfa(su * velo));
            let tagliato = ui.etichetta(rett(z.x + 14., z.y, z.l - 22., z.a), &nome, if basso { "" } else { &luce }, velo);
            ui.s.nodi.last_mut().unwrap().tagliato = tagliato;
            ui.anello(k, z.stringi(2.), TONDO_GRUPPO - 2.);
            let mosso = ui.frecce_griglia(k, i, 6, 3);
            if let Some(j) = mosso {
                ui.s.fuoco = Some(idn("profilo tastiera", posti[j].into()));
            }
            if let Some(j) = mosso.or((e.clic && !qui).then_some(i)) {
                self.effetti.push(Effetto::Luci(Lavoro::Profilo(posti[j])));
            }
        }
        y += 2. * hc + 8. + if basso { 8. } else { 14. };
        let nome = t("salvaTastiera");
        let lp = ui.larghezza_pulsante(nome);
        let gia = lu["stored"] == true;
        if ui.pulsante(id("salva tastiera"), rett(q.x, y, lp, 40.), nome, Peso::Secondario, !pronta || lu["accepted"].is_null() || gia) {
            self.effetti.push(Effetto::Luci(Lavoro::Salva));
        }
        let nota = if lu["canRelease"] == true { "scollegaAura" } else if gia { "salvataTastiera" } else if lu["accepted"].is_null() { "salvaPrimaLuce" } else { "salvaTastieraNota" };
        let largo = q.l - lp - 16.;
        let alta = ui.t.impagina(t(nota), Stile::Secondario, Some(largo), 2).a;
        ui.paragrafo(rett(q.x + lp + 16., y + 20. - alta / 2., largo, alta), t(nota), Stile::Secondario, tema.secondario, 2, Allinea::Inizio);
        if y + 40. + 26. <= r.basso() - 14. {
            ui.testo(q.x, r.basso() - 34., t("profiliFn"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        }
    }
    /// Che luce ricorda Aero per un profilo: niente se non lo sa, perché la tastiera non lo dice.
    pub fn luce_del_profilo(lu: &Value, n: u8) -> String {
        let f = &lu["profiles"][n.to_string()];
        if f["brightness"] == 0 { return k("off") }
        f["effect"].as_str().map_or(String::new(), k)
    }

    fn stato_tastiera(&mut self, ui: &mut Ui, l: f32, a: f32, lu: &Value, stato: &str, aura: bool, usb: bool, presa: bool, pronta: bool) {
        let annullato = self.luci.errore.as_deref() == Some("canceled");
        let (testo, grave) = if presa {
            (k("auraConnecting"), false)
        } else if let Some(e) = &self.luci.errore {
            (if e == "readOnly" { t("e_solaLettura").into() } else if e == "notExposed" && !aura { k("unknown") } else { k(e) }, !annullato)
        } else if self.luci.in_corso.as_ref().is_some_and(|l| !matches!(l, Lavoro::Profilo(_))) {
            // Un cambio di profilo dura un attimo: scriverlo farebbe solo lampeggiare la riga.
            (k(if self.luci.in_corso == Some(Lavoro::Leggi) { "unprobed" } else { "pending" }), false)
        } else if lu["auraStopped"] == true {
            (k("auraStopped"), true)
        } else if let Some(e) = lu["usbError"].as_str().filter(|_| !aura && !usb) {
            (k(e), true)
        } else if lu["overridden"] == true {
            (k("overridden"), true)
        } else {
            match stato {
                "controlled" | "ready" if !aura && usb && self.quadro_luci.effetto == 3 && !self.quadro_luci.casuale && self.quadro_luci.colori.len() > 2 => (t("reattivoAperto").into(), false),
                "controlled" if lu["provider"] == "aura" => (k("accepted"), false),
                "ready" if !usb => (k("takeHint"), false),
                // Va tutto bene: si parla solo se un altro programma può mettere le mani sulle luci.
                "controlled" | "ready" => (if self.armoury.0 { k("directReady") } else if self.scheda_t == 0 && matches!(self.quadro_luci.effetto, 3 | 5) && self.quadro_luci.luce > 0 { t("premiProva").into() } else { String::new() }, false),
                altro => (k(altro), true),
            }
        };
        let tema = ui.tema;
        let riprova = !presa && self.luci.in_corso.is_none() && (!pronta || (self.luci.errore.is_some() && !annullato));
        // Armoury Crate aperto può riscrivere le luci: lo si guarda ogni tre secondi, non a ogni immagine.
        if ui.s.ora - self.armoury.1 > 3000. {
            self.armoury = (crate::sistema::Programma::Armoury.aperto(), ui.s.ora);
        }
        // In una finestra stretta il tasto toglierebbe il posto alla spiegazione: lì non c'è.
        let chiudi = !riprova && self.armoury.0 && self.spazio_destra(l) - ui.larghezza_pulsante(t("chiudiArmoury")) - 16. >= 150.;
        // Il testo non deve finire sotto la capsula.
        let largo = (self.spazio_destra(l) - if riprova { 120. } else if chiudi { ui.larghezza_pulsante(t("chiudiArmoury")) + 16. } else { 0. }).min(320.);
        let p = ui.t.impagina(&testo, Stile::Secondario, Some(largo), 4);
        let d = self.destra(l);
        let mut x = d;
        if riprova {
            let lp = ui.larghezza_pulsante(t("riprova"));
            if ui.pulsante(id("riprova tastiera"), rett(d - lp, a - 62., lp, 40.), t("riprova"), Peso::Secondario, false) {
                // Riprova vuol dire rifare ciò che non è riuscito; se non c'era nulla in sospeso si rilegge la tastiera.
                let l = self.luci.fallito.take().unwrap_or(Lavoro::Leggi);
                self.luci.errore = None;
                self.luci.in_corso = Some(l.clone());
                self.effetti.push(Effetto::Luci(l));
            }
            x = d - lp - 16.;
        }
        if chiudi {
            use crate::sistema::Programma::Armoury;
            let lp = ui.larghezza_pulsante(t("chiudiArmoury"));
            let in_corso = self.chiusura.is_some_and(|c| c.0 == Armoury && ui.s.ora - c.1 < 6000.);
            if ui.pulsante(id("chiudi armoury"), rett(d - lp, a - 62., lp, 40.), t("chiudiArmoury"), Peso::Secondario, in_corso) {
                self.chiusura = Some((Armoury, ui.s.ora));
                self.armoury.1 = ui.s.ora - 1500.;
                self.effetti.push(Effetto::Termina(Armoury, self.da_admin[1]));
            }
            x = d - lp - 16.;
        }
        if testo.is_empty() {
            return;
        }
        let r = rett(x - p.l, a - 21. - p.a, p.l, p.a);
        ui.t.a_destra(&p);
        ui.t.disegna(&p, x - largo, r.y, if grave { tema.ambra } else { tema.secondario });
        ui.nodo(id("stato tastiera"), r, Ruolo::Stato, &testo, Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
    }

    /// Un tasto solo per collegare tutto. Poi l'effetto è uno, quello di Illuminazione, e qui si
    /// decide soltanto quali dispositivi restano accesi.
    #[allow(clippy::too_many_arguments)]
    fn aura_sync(&mut self, ui: &mut Ui, r: Rett, lu: &Value, aura: bool, presa: bool, occupata: bool, stato: &str) {
        let tema = ui.tema;
        let sdk = lu["sdkInstalled"] == true;
        let ferma = matches!(stato, "ambiguous" | "disconnected" | "otherDevices");
        let d = r.destra();
        // La presa di controllo riguarda tutto il sistema: parte solo da qui.
        let nome = if presa { t("annulla").to_string() } else { k(if aura { "release" } else { "take" }) };
        let lp = ui.larghezza_pulsante(&nome);
        let q = rett(d - lp, r.y, lp, 40.);
        if presa {
            if ui.pulsante(id("aura annulla"), q, &nome, Peso::Secondario, false) {
                self.effetti.push(Effetto::AnnullaAura);
            }
        } else if aura {
            if ui.pulsante(id("aura rilascia"), q, &nome, Peso::Secondario, occupata) {
                self.effetti.push(Effetto::Luci(Lavoro::Rilascia));
            }
        } else if sdk && !ferma && ui.pulsante(id("aura prendi"), q, &nome, Peso::Primario, occupata) {
            self.manda_luci(true);
        }
        let largo = (r.l - if sdk { lp + 32. } else { 0. }).min(680.);
        let testo = k(if presa { "auraConnecting" } else if aura { "releaseHint" } else if sdk { "syncHint" } else { "sdkMissing" });
        let mut y = r.y + ui.paragrafo(rett(r.x, r.y, largo, 80.), &testo, Stile::Testo, tema.testo, 0, Allinea::Inizio) + 8.;
        if !sdk {
            return;
        }
        y += ui.paragrafo(rett(r.x, y, largo, 80.), &k(if aura { "controlledHint" } else { "scope" }), Stile::Secondario, tema.secondario, 0, Allinea::Inizio);
        y = y.max(r.y + 40.) + 14.;
        let resto = r.basso() - y;
        if !aura {
            let a = resto.min(56.);
            if a >= 40. && ui.riga_interruttore(id("aura tutti"), rett(r.x, y + (resto - a).min(8.), r.l, a), t("auraTutti"), if a >= 46. { t("auraTuttiNota") } else { "" }, self.aura_tutti, presa || occupata) {
                self.aura_tutti ^= true;
            }
            return;
        }
        // Una riga per dispositivo, su due colonne quando serve.
        let Some(altri) = lu["auraDevices"].as_array().filter(|v| !v.is_empty()) else { return };
        let righe = ((resto / 44.) as usize).max(1);
        let colonne = altri.len().div_ceil(righe).clamp(1, 3);
        let lc = (r.l - 32. * (colonne as f32 - 1.)) / colonne as f32;
        for (i, v) in altri.iter().take(righe * colonne).enumerate() {
            let z = rett(r.x + (i / righe) as f32 * (lc + 32.), y + (i % righe) as f32 * 44., lc, 44.);
            if i % righe > 0 {
                ui.filo(z.x, z.y, z.l);
            }
            // Aura chiama la tastiera col codice di fabbrica.
            let nome = &nome_aura(v["name"].as_str().unwrap_or("Aura"));
            let acceso = v["on"] != false;
            let n = t("auraLuci").replace("{n}", &v["lights"].to_string());
            let k = idn("aura dispositivo", i);
            if ui.riga_interruttore(k, z, nome, "", acceso, occupata) {
                self.effetti.push(Effetto::Luci(Lavoro::Dispositivo(i, !acceso)));
            }
            if lc > 380. {
                ui.testo(z.destra() - crate::componenti::LEVA.0 - 16., z.cy() - 8., &n, Stile::Secondario, tema.secondario, Allinea::Fine);
            }
        }
    }

    /// Miniatura per la Home: stessa pianta, senza scritte. Ricorda dove sta, per il volo.
    pub fn tastiera_piccola(&mut self, ui: &mut Ui, r: Rett) {
        self.adotta_luci();
        self.casa_tastiera = Self::posto_tastiera(r);
        if !self.vola(self.volo_t) {
            let (x, y, u) = self.casa_tastiera;
            self.tastiera_viva(ui, x, y, u, false);
        }
    }

    /// Dove sta la tastiera dentro un riquadro: angolo del primo tasto e misura di un tasto.
    pub fn posto_tastiera(r: Rett) -> (f32, f32, f32) {
        let u = ((r.l - 10.) / (LARGA + 0.7)).min((r.a - 6.) / (ALTA + 0.5));
        (r.cx() - LARGA * u / 2., r.cy() - ALTA * u / 2., u)
    }

    /// Colore e forza della luce sotto ogni tasto, adesso. Alla prima apparizione si accende dal centro verso i lati.
    fn luci_tasti(&self, ui: &mut Ui, tempo: f64, tocchi: &[Tocco]) -> Vec<(Colore, f32)> {
        const PIENA: f64 = 900.;
        let passato = self.accesa.map_or(PIENA, |da| ui.s.ora - da);
        let parte = passato < PIENA && !ui.s.riduci;
        if parte {
            ui.s.muove_tutto();
        }
        (0..=tasti_tastiera().len()).map(|i| {
            let (x, y, m) = centro_tasto(i);
            let (c, f) = colore_effetto(&self.quadro_luci, x, y, m, tempo, tocchi);
            let lontano = ((x - LARGA / 2.) / LARGA * 2.).hypot((y - ALTA / 2.) / ALTA * 0.6);
            let q = if parte { ((passato as f32 - lontano * 480.) / 340.).clamp(0., 1.) } else { 1. };
            // Mentre se ne indicano alcuni gli altri si abbassano, ma restano del loro colore.
            let resta = if self.indicati.contains(&i) { 1. } else { 1. - 0.85 * self.indica };
            (c, f * q * (2. - q) * resta)
        }).collect()
    }

    /// La Falchion Ace vista dall'alto, nelle proporzioni vere: bordo sottilissimo, tasti fitti con
    /// la faccia larga spostata in alto, barra a sfioramento a sinistra, luce che esce fra i tasti.
    /// I tasti premuti davvero si abbassano anche qui.
    pub fn tastiera_viva(&mut self, ui: &mut Ui, bx: f32, by: f32, u: f32, viva: bool) {
        let tema = ui.tema;
        let c = self.quadro_luci.clone();
        let ora = ui.s.ora;
        self.tocchi.retain(|x| ora - x.1 < 9000.);
        let tempo = self.tempo_luci(ui);
        let pianta = tasti_tastiera();
        let tocchi = self.tocchi_veri(ora);

        if let Some(f) = self.foto_tastiera() && let Some(misure) = ui.t.misure_foto(&f, self.alta_foto(1152)) {
            self.tastiera_in_foto(ui, &f, misure, (bx, by, u), viva, tempo, &tocchi);
            return;
        }

        // Telaio.
        let m = 0.17 * u;
        let telaio = rett(bx - m, by - m, LARGA * u + 2. * m, ALTA * u + 2. * m);
        let q = 0.26 * u;
        let intorno = telaio.stringi(-1.3 * u);
        ui.t.scorta(&[578., u], &tema, intorno, |g, o| g.bagliore(u * 0.35, 0.5, |g| g.riempi(telaio.sposta(-o.0, u * 0.16 - o.1), q, Colore::hex(0).alfa(if tema.scuro { 0.6 } else { 0.3 }))));
        // La barra a sfioramento sporge appena dal fianco, con le tacche alle estremità.
        let barra = rett(telaio.x - 0.1 * u, by + 0.62 * u, 0.13 * u, 2.72 * u);
        let (cb, fb) = colore_effetto(&c, 0., 2.5, 0.4, tempo, &tocchi);
        ui.t.riempi(rett(barra.x, barra.y - 0.24 * u, barra.l, barra.a + 0.48 * u), 0.05 * u, tema.bordo.verso(tema.testo, 0.45));
        ui.t.riempi(barra, 0.05 * u, tema.superficie.verso(cb, fb));
        let [piano, base, sopra] = tinte_tasti(&tema);
        ui.t.riempi(telaio, q, piano);
        ui.t.bordo(telaio, q, (u * 0.035).clamp(1., 1.5), tema.bordo);

        let dettaglio = u >= 22.;
        let n = pianta.len();
        let luci = self.luci_tasti(ui, tempo, &tocchi);
        let sede = |i: usize| if i == n { rett(bx + 13.5 * u, by + u, 1.24 * u, 2. * u) } else { rett(bx + pianta[i].x * u, by + pianta[i].y * u, pianta[i].l * u, u) };
        // Prima la luce, tutta insieme: piena da un tasto all'altro e fino a un bordo netto. Solo fra colori diversi si mescola.
        ui.t.dentro(rett(bx - 0.05 * u, by - 0.05 * u, (LARGA + 0.1) * u, (ALTA + 0.1) * u), 0.17 * u);
        ui.t.bagliore(u * 0.06, 1., |g| {
            for (i, (v, f)) in luci.iter().enumerate() {
                if *f > 0.01 {
                    g.riempi(sede(i).stringi(-0.05 * u), 0., v.alfa(*f));
                }
            }
        });
        ui.t.fine_velo();
        let giu: Vec<f32> = (0..=n).map(|i| if viva { ui.molla(idn("tasto fisico", i), f32::from(self.tasti_giu.contains(&i)), 900., 38.).0.clamp(0., 1.2) } else { 0. }).collect();
        let velo = ui.velina(0.1);
        let cappuccio = |g: &mut crate::gfx::Tela, r: Rett, giu: f32, v: Colore| {
            let b = u * (0.055 + 0.025 * giu);
            g.riempi(r.stringi(b), u * 0.12, base);
            let faccia = rett(r.x + u * 0.125, r.y + u * (0.06 + 0.06 * giu), r.l - u * 0.25, u * (0.74 - 0.02 * giu));
            g.riempi(faccia, u * 0.11, sopra.verso(v, 0.35 * giu));
            if dettaglio {
                g.bordo(faccia, u * 0.11, 1., velo);
            }
        };
        // Di giorno una luce chiara sbiancherebbe le scritte: si tingono solo finché si leggono.
        let tinta = |v: Colore, f: f32| {
            let quanto = |k: f32| tema.testo.verso(if tema.scuro { v } else { v.verso(tema.testo, 0.35) }, f * k);
            if tema.scuro { quanto(0.85) } else { (0..=8).map(|i| quanto(0.85 - 0.1 * i as f32)).find(|c| c.contrasto(sopra) >= 4.5).unwrap_or(tema.testo) }
        };
        // A riposo i tasti sono sempre uguali: si disegnano una volta sola, sopra la luce che cambia.
        let ballo = if viva { self.ballo(ui) } else { None };
        let fermi = ballo.is_none() && giu.iter().all(|g| *g < 0.002);
        if fermi {
            ui.t.scorta(&[579., u], &tema, telaio, |g, o| {
                for i in 0..n {
                    cappuccio(g, sede(i).sposta(-o.0, -o.1), 0., tema.accento);
                }
            });
        }
        // Chi balla passa sopra gli altri: si disegna per ultimo.
        let quanto = |i: usize| ballo.and_then(|b| b.iter().find(|x| x.0 == i).map(|x| x.1 * u));
        for i in (0..=n).filter(|i| quanto(*i).is_none()).chain(ballo.into_iter().flatten().map(|x| x.0)) {
            let giu = giu[i];
            let r = sede(i).sposta(0., quanto(i).unwrap_or(0.));
            let (v, f) = luci[i];
            let testo = if i == n { "↵" } else { pianta[i].testo };
            // La scritta è traslucida: prende la luce che ha sotto.
            let segno = tinta(v, f).verso(tema.testo, giu.min(1.) * 0.6);
            // Un tasto indicato prende il colore delle cose scelte, scritta compresa.
            let mostra = if self.indicati.contains(&i) { self.indica } else { 0. };
            let segno = segno.verso(tema.su_accento, mostra);
            if i == n {
                ui.t.invio(bx + 13.5 * u, by + u, u, giu, base, sopra.verso(v, 0.35 * giu), dettaglio.then_some(velo));
                if mostra > 0. {
                    ui.t.invio(bx + 13.5 * u, by + u, u, giu, tema.accento.alfa(0.), tema.accento.alfa(mostra), None);
                }
            } else if !fermi {
                cappuccio(ui.t, r, giu, v);
            }
            if mostra > 0. && i < n {
                ui.t.riempi(rett(r.x + u * 0.09, r.y + u * 0.05, r.l - u * 0.18, u * 0.84), u * 0.12, tema.accento.alfa(mostra));
            }
            if !dettaglio {
                continue;
            }
            let (cx, y) = if i == n { (bx + 14.24 * u, by + 1.2 * u) } else { (r.cx(), r.y + u * (0.17 + 0.06 * giu)) };
            let doppio = secondo(testo);
            scrivi(ui, testo, cx, y, u * 0.2, segno);
            if !doppio.is_empty() {
                scrivi(ui, doppio, cx, y + u * 0.34, u * 0.13, tema.secondario.verso(segno, 0.3));
            }
        }
        if ballo.is_some() {
            self.anima_pagina = true;
        }
        // Anche nella Home si vede l'effetto vero che gira.
        if c.si_muove() && !ui.s.riduci && (!matches!(c.effetto, 3 | 5) || !tocchi.is_empty()) {
            self.anima_pagina = true;
        }
    }

    /// La stessa tastiera, dalla foto del suo produttore: la luce esce fra i tasti e dalle scritte.
    #[allow(clippy::too_many_arguments)]
    fn tastiera_in_foto(&mut self, ui: &mut Ui, f: &std::path::Path, misure: (f32, f32), (bx, by, u): (f32, f32, f32), viva: bool, tempo: f64, tocchi: &[Tocco]) {
        let tema = ui.tema;
        let alta = self.alta_foto(1152);
        let c = self.quadro_luci.clone();
        let pianta = tasti_tastiera();
        let n = pianta.len();
        let r = Self::sede_foto(bx, by, u, misure);
        let telaio = rett(bx - 0.17 * u, by - 0.17 * u, LARGA * u + 0.34 * u, ALTA * u + 0.34 * u);
        ui.t.scorta(&[578., u], &tema, telaio.stringi(-1.3 * u), |g, o| g.bagliore(u * 0.35, 0.5, |g| g.riempi(telaio.sposta(-o.0, u * 0.16 - o.1), 0.26 * u, Colore::hex(0).alfa(if tema.scuro { 0.6 } else { 0.3 }))));
        ui.t.scorta(&[580., u, alta as f32], &tema, r, |g, o| g.foto(f, alta, r.sposta(-o.0, -o.1), 1.));
        let sede = |i: usize| if i == n { rett(bx + 13.5 * u, by + u, 1.24 * u, 2. * u) } else { rett(bx + pianta[i].x * u, by + pianta[i].y * u, pianta[i].l * u, u) };
        let luci = self.luci_tasti(ui, tempo, tocchi);
        // Prima l'alone, che esce da sotto ogni tasto e si posa attorno: uno stretto e vivo, uno largo e tenue. Poi la
        // luce vera, piena e pulita, che ha il bordo dove ce l'ha il tasto.
        let gonna = |g: &crate::gfx::Tela, r: Rett, c: Colore| {
            let [a, b, d, e] = crate::gfx::GONNA.map(|v| v * u);
            g.riempi(rett(r.x + a, r.y + b, r.l - a - d, r.a - b - e), 0.1 * u, c);
        };
        ui.t.dentro(telaio.stringi(1.), 0.26 * u);
        ui.t.luce_foto(f, alta, r, true, |g| {
            for (raggio, forza) in [(0.3, 0.6), (0.075, 0.9)] {
                g.bagliore(raggio * u, forza, |g| {
                    for (i, (v, f)) in luci.iter().enumerate() {
                        if *f <= 0.01 {
                            continue;
                        }
                        if i == n {
                            gonna(g, rett(bx + 13.5 * u, by + u, 1.24 * u, u), v.alfa(*f));
                            gonna(g, rett(bx + 13.75 * u, by + 1.9 * u, 0.99 * u, 1.1 * u), v.alfa(*f));
                        } else {
                            gonna(g, sede(i), v.alfa(*f));
                        }
                    }
                });
            }
        });
        ui.t.fine_velo();
        ui.t.luce_foto(f, alta, r, false, |g| {
            for (i, (v, f)) in luci.iter().enumerate() {
                if *f <= 0.01 {
                    continue;
                }
                if i == n {
                    // L'Invio a gradino: due pezzi che non si accavallano.
                    g.riempi(rett(bx + 13.5 * u, by + u, 1.24 * u, u), 0., v.alfa(*f));
                    g.riempi(rett(bx + 13.75 * u, by + 2. * u, 0.99 * u, u), 0., v.alfa(*f));
                } else {
                    g.riempi(sede(i), 0., v.alfa(*f));
                }
            }
        });
        // La barra a sfioramento, a sinistra.
        let (cb, fb) = colore_effetto(&c, 0., 2.5, 0.4, tempo, tocchi);
        ui.t.riempi(rett(bx - 0.155 * u, by + 0.42 * u, 0.1 * u, 2.6 * u), 0.03 * u, cb.alfa(0.85 * fb));
        for i in 0..=n {
            if self.indicati.contains(&i) && self.indica > 0. {
                let q = sede(i);
                let faccia = rett(q.x + 0.12 * u, q.y + 0.1 * u, q.l - 0.25 * u, q.a - 0.25 * u);
                ui.t.riempi(faccia, 0.1 * u, tema.accento.alfa(0.55 * self.indica));
                ui.t.bordo(faccia, 0.1 * u, 2., tema.accento.alfa(self.indica));
            }
            let giu = if viva { ui.molla(idn("tasto fisico", i), f32::from(self.tasti_giu.contains(&i)), 900., 38.).0.clamp(0., 1.2) } else { 0. };
            if giu > 0.01 {
                let q = sede(i);
                let q = if i == n { rett(bx + 13.75 * u, by + u, 0.99 * u, 2. * u) } else { q };
                let faccia = rett(q.x + 0.12 * u, q.y + 0.1 * u, q.l - 0.25 * u, q.a - 0.25 * u);
                ui.t.riempi(faccia, 0.1 * u, Colore::hex(0).alfa(0.35 * giu.min(1.)));
                ui.t.bordo(faccia, 0.1 * u, 1.5, tema.accento.alfa(giu.min(1.)));
            }
        }
        if let Some(b) = if viva { self.ballo(ui) } else { None } {
            // La sede resta vuota, col buio e la sua luce; il tasto è il pezzo di foto che le sta sopra, spostato.
            let pezzo = |i: usize| sede(i).stringi(0.05 * u);
            for (i, _) in b {
                ui.t.riempi(pezzo(i), 0.1 * u, Colore::hex(0x0b0b0d));
                ui.t.riempi(pezzo(i), 0.1 * u, luci[i].0.alfa(0.5 * luci[i].1));
            }
            for (i, dy) in b {
                let (q, v) = (pezzo(i).sposta(0., dy * u), luci[i]);
                ui.t.dentro(q, 0.12 * u);
                ui.t.foto(f, alta, r.sposta(0., dy * u), 1.);
                ui.t.luce_foto(f, alta, r.sposta(0., dy * u), false, |g| g.riempi(q, 0., v.0.alfa(v.1)));
                ui.t.fine_velo();
            }
            self.anima_pagina = true;
        }
        if c.si_muove() && !ui.s.riduci && (!matches!(c.effetto, 3 | 5) || !tocchi.is_empty()) {
            self.anima_pagina = true;
        }
    }

    /// I tasti premuti da poco, come li vuole chi disegna gli effetti.
    /// L'istante degli effetti: lo stesso che usa chi accende la tastiera vera, anche mentre la velocità cambia.
    fn tempo_luci(&self, ui: &Ui) -> f64 {
        if ui.s.riduci { 1.3 } else { crate::effetti_tastiera::istante(self.quadro_luci.effetto, self.quadro_luci.velocita, ui.s.ora / 1000., true) }
    }
    fn tocchi_veri(&self, ora: f64) -> Vec<Tocco> {
        // Quando i tasti li accende Aero, schermo e tastiera guardano lo stesso elenco: stesso tasto, stesso colore.
        if matches!(self.quadro_luci.effetto, 3 | 5) && let Some(v) = crate::luci::TOCCATI.lock().unwrap().as_ref() {
            return v.iter().map(|&(i, da, n)| { let (x, y, _) = centro_tasto(i); (x, y, (ora / 1000. - da).max(0.) as f32, n) }).collect();
        }
        self.tocchi.iter().map(|&(i, q, n)| { let (x, y, _) = centro_tasto(i); (x, y, ((ora - q) / 1000.) as f32, n) }).collect()
    }

    /// Il 6 e il 7 premuti insieme: uno sale mentre l'altro scende, come le mani. Quale tasto, e di quanto in altezze di tasto.
    fn ballo(&self, ui: &Ui) -> Option<[(usize, f32); 2]> {
        let (da, a) = self.sei_sette;
        let ora = ui.s.ora;
        if ui.s.riduci || ora < da || ora >= a {
            return None;
        }
        // Parte e si posa piano: agli estremi i tasti sono proprio al loro posto.
        let dolce = |x: f64| { let x = x.clamp(0., 1.); x * x * (3. - 2. * x) };
        let y = (((ora - da) / 620.) * std::f64::consts::TAU).sin() * dolce((ora - da) / 180.) * dolce((a - ora) / 420.) * 0.32;
        let [sei, sette] = SEI_SETTE.map(|c| tasti_tastiera().iter().position(|k| k.codice == c));
        Some([(sei?, -y as f32), (sette?, y as f32)])
    }

    /// Dalla finestra: un tasto della tastiera è sceso o salito.
    pub fn tasto_fisico(&mut self, codice: u16, giu: bool, ora: f64) {
        let t = tasti_tastiera();
        let Some(i) = (if codice == INVIO { Some(t.len()) } else { t.iter().position(|k| k.codice == codice && codice != 0) }) else { return };
        if !giu {
            self.tasti_giu.retain(|x| *x != i);
        } else if !self.tasti_giu.contains(&i) {
            self.tasti_giu.push(i);
            if SEI_SETTE.contains(&codice) && SEI_SETTE.iter().all(|c| self.tasti_giu.iter().any(|g| t.get(*g).is_some_and(|k| k.codice == *c))) {
                // Ripremuti mentre ballano: continuano senza ricominciare da capo.
                self.sei_sette = (if ora < self.sei_sette.1 { self.sei_sette.0 } else { ora }, ora + 3100.);
            }
            self.tocchi.push((i, ora, self.conta_tocchi));
            self.conta_tocchi = self.conta_tocchi.wrapping_add(1);
            if self.tocchi.len() > crate::luci::MOLTI {
                self.tocchi.remove(0);
            }
        }
    }
}

/// Quali tasti preme chi fa questa combinazione. La Falchion Ace non ha F4: si fa con Fn e 4.
fn tasti_di(blocco: &str) -> Vec<usize> {
    const WIN: u16 = 0x15b;
    const ALT: u16 = 0x38;
    const TAB: u16 = 0x0f;
    const MAIUSC: u16 = 0x2a;
    const QUATTRO: u16 = 0x05;
    let di = |c: u16| tasti_tastiera().iter().position(|k| k.codice == c);
    let fn_ = tasti_tastiera().iter().position(|k| k.testo == "Fn");
    match blocco {
        "bloccaWin" => vec![di(WIN)],
        "bloccaAltTab" => vec![di(ALT), di(TAB)],
        "bloccaAltF4" => vec![di(ALT), fn_, di(QUATTRO)],
        _ => vec![di(MAIUSC), di(TAB)],
    }.into_iter().flatten().collect()
}

thread_local! {
    /// Come si chiamano i profili per chi li usa, se hanno un nome. Li scrive e li legge solo la finestra.
    pub static NOMI_PROFILI: std::cell::RefCell<std::collections::BTreeMap<u8, String>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}
/// Come si chiama un profilo della tastiera: il sesto è quello di fabbrica.
pub fn nome_profilo(n: u8) -> String {
    if let Some(nome) = NOMI_PROFILI.with_borrow(|v| v.get(&n).cloned()) {
        return nome;
    }
    if n == 6 { t("profiloBase").into() } else { format!("{} {n}", t("profilo")) }
}

/// Il piano sotto i tasti, il fianco di un tasto e la sua faccia. Da chiaro i tasti sono bianchi: il piano è più scuro,
/// o a luci spente sparirebbero, e lo è anche il fianco, che li stacca da una luce bianca.
fn tinte_tasti(t: &crate::tema::Tema) -> [Colore; 3] {
    if t.scuro {
        [t.superficie.verso(t.sfondo, 0.45), t.superficie.verso(t.sfondo, 0.55), t.superficie.verso(t.attiva, 0.42)]
    } else {
        [t.superficie.verso(t.testo, 0.2), t.superficie.verso(t.testo, 0.34), t.superficie]
    }
}

/// Il centro di un tasto e metà della sua larghezza, in tasti. L'ultimo è l'Invio, alto due file.
pub fn centro_tasto(i: usize) -> (f32, f32, f32) {
    tasti_tastiera().get(i).map_or((crate::luci::CENTRO_INVIO, 2., 0.62), |k| (k.x + k.l / 2., k.y + 0.5, k.l / 2.))
}

/// Il simbolo che esce con Maiusc, stampato più piccolo sotto quello principale.
fn secondo(testo: &str) -> &'static str {
    match testo {
        "1" => "!", "2" => "\"", "3" => "£", "4" => "$", "5" => "%", "6" => "&", "7" => "/", "8" => "(", "9" => ")", "0" => "=", "'" => "?", "ì" => "^", "," => ";", "." => ":", "-" => "_", "è" => "é", "+" => "*", "<" => ">",
        "ò" => "ç", "à" => "°", "ù" => "§",
        _ => "",
    }
}

/// Scrive coi caratteri squadrati della tastiera, centrati. Le parole sono un po' più piccole.
fn scrivi(ui: &mut Ui, testo: &str, cx: f32, y: f32, alto: f32, c: Colore) {
    use crate::disegno::passo_glifo;
    let parola = testo.chars().count() > 1;
    let s = alto / 7. * if parola { 0.8 } else { 1. };
    let largo = testo.chars().map(passo_glifo).sum::<f32>() + 1.7 * (testo.chars().count() as f32 - 1.);
    let mut x = cx - largo * s / 2.;
    for n in testo.chars() {
        ui.t.glifo(n, x, y, s, c, (alto * 0.15).max(0.9));
        x += (passo_glifo(n) + 1.7) * s;
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    /// Da chiaro ogni tasto si distingue dal piano (luci spente) e dalla luce bianca (luci accese).
    #[test]
    fn i_tasti_si_vedono_in_ogni_stile_chiaro() {
        for t in crate::tema::TEMI.iter().filter(|t| !t.scuro) {
            let [piano, base, sopra] = tinte_tasti(t);
            let (spenta, bianca) = (sopra.contrasto(piano), Colore::hex(0xffffff).contrasto(base));
            assert!(spenta >= 1.35 && bianca >= 1.7, "{}: {spenta:.2} e {bianca:.2}", t.edizione);
        }
    }
    #[test]
    fn ogni_effetto_coi_colori_ne_regge_sei() {
        for (i, e) in EFFECTS.iter().enumerate().filter(|(_, e)| !matches!(**e, "static" | "cycle")) {
            assert_eq!(usa(i).0, MASSIMI_COLORI, "{e}");
        }
    }
}
