//! Pulsanti: il mouse al centro, ogni funzione collegata al suo tasto.

use crate::in_mano::{Colpo, Etichetta, Fase};
use crate::app::{App, Effetto, Menu, FONDO};
use crate::componenti::Peso;
use crate::disegno::Icona;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{c_e, errore, numero, piana, quanto_somiglia, t};
use crate::macros::{self, Azione, Categoria, Macro, Scelta};
use crate::tema::{LIVELLI, MARGINE, Stile};
use crate::ui::*;

pub struct Voce {
    pub id: &'static str,
    pub fisico: &'static str,
    pub sinistra: bool,
    pub riga: usize,
    /// Punto sul mouse in millimetri dal centro.
    pub x: f32,
    /// Area del tasto sul disegno, in millimetri.
    pub area: Rett,
    pub indice: Option<usize>,
}

const RIGHE: [f32; 3] = [25.15, 46.4, 67.6];

pub fn voci(modello: &str) -> Vec<Voce> {
    let v = |id, fisico, sinistra, riga, x, area, indice| Voce { id, fisico, sinistra, riga, x, area, indice };
    let no = rett(0., 0., 0., 0.);
    match modello {
        "superlight2" => vec![
            v("left", "tastoSinistro", true, 0, -17., rett(-27.2, 3., 21., 53.), Some(0)),
            v("forward", "lateraleAnt", true, 1, -30.2, rett(-39., 39.6, 12., 18.), Some(3)),
            v("back", "lateralePost", true, 2, -29.3, rett(-39., 58.6, 12., 18.), Some(4)),
            v("middle", "rotella", false, 0, 0., rett(-6., 13., 12., 24.), Some(2)),
            v("right", "tastoDestro", false, 1, 15., rett(6.2, 3., 21., 53.), Some(1)),
        ],
        altro => {
            let mut e = vec![
                v("left", "tastoSinistro", true, 0, 0., no, None), v("forward", "lateraleAnt", true, 1, 0., no, None), v("back", "lateralePost", true, 2, 0., no, None),
                v("middle", "rotella", false, 0, 0., no, None), v("right", "tastoDestro", false, 1, 0., no, None),
            ];
            // Tasti presenti ma che Windows non distingue: si elencano senza fingere di poterli cambiare.
            let extra: &[(&str, bool, usize)] = match altro {
                "g305" => &[("DPI", false, 2)],
                "g502" => &[("G6", true, 3), ("G7", false, 2), ("G8", false, 3), ("G9", false, 4)],
                _ => &[],
            };
            e.extend(extra.iter().map(|&(n, s, r)| v(n, n, s, r, 0., no, None)));
            e
        }
    }
}

pub fn nome_azione(m: &Macro) -> String {
    match &m.action_key {
        Some(k) => nome_catalogo(k),
        None => m.name.clone(),
    }
}
pub fn nome_catalogo(k: &str) -> String {
    let c = format!("a.action.{k}");
    if c_e(&c) { t(&c).into() } else { macros::azione(k).map_or(k.into(), |a| a.nome.clone()) }
}
fn originale(id: &str) -> &'static str {
    t(match id {
        "left" => "a.action.leftClick",
        "right" => "a.action.rightClick",
        "middle" => "a.action.middleClick",
        "back" => "a.action.back",
        _ => "a.action.forward",
    })
}

const L_MENU: f32 = 272.;
const RIGA: f32 = 32.;

/// La batteria di Apple: si svuota davvero, sotto il 20% è rossa, in carica diventa verde e
/// il fulmine cresce dal centro. Ogni passaggio è una molla, mai uno scatto.
pub fn batteria(ui: &mut Ui, k: Id, x: f32, y: f32, s: f32, m: &crate::motore::MouseQ, colore: crate::tema::Colore) {
    use crate::mouse::Carica;
    use crate::tema::Colore;
    let tema = ui.tema;
    let b = f32::from(m.letto.batteria.unwrap_or(0));
    let collegata = matches!(m.letto.carica, Carica::Attiva | Carica::Completa);
    let (carica, _) = ui.molla(k ^ 1, f32::from(collegata), 130., 15.);
    let (livello, _) = ui.molla(k ^ 2, b / 100., 90., 19.);
    let bassa = ui.anima(k ^ 3, f32::from(b < 20. && !collegata), 400.);
    let verde = Colore::hex(if tema.scuro { 0x30d158 } else { 0x28b14c });
    let rosso = Colore::hex(if tema.scuro { 0xff453a } else { 0xd92d20 });
    let c = colore.verso(rosso, bassa).verso(verde, carica.clamp(0., 1.));
    let corpo = rett(x, y, 25. * s, 13. * s);
    ui.t.bordo(corpo, 4. * s, 1.1 * s, colore.alfa(0.45));
    ui.t.riempi(rett(corpo.destra() + 1.2 * s, y + 4.4 * s, 1.6 * s, 4.2 * s), 0.8 * s, colore.alfa(0.5));
    let dentro = corpo.stringi(2. * s);
    ui.t.riempi(rett(dentro.x, dentro.y, (dentro.l * livello).clamp(2.5 * s, dentro.l), dentro.a), 2.3 * s, c);
    let p = carica.max(0.);
    if p > 0.01 {
        // Un filo dello sfondo stacca il fulmine dal riempimento, come nell'originale.
        let filo = tema.sfondo.verso(tema.superficie, 0.4);
        ui.t.icona_piena(Icona::Fulmine, corpo.cx(), corpo.cy(), 0.92 * s * p, filo.alfa(p.min(1.)), Some((filo.alfa(p.min(1.)), 2.6 * s * p)));
        ui.t.icona_piena(Icona::Fulmine, corpo.cx(), corpo.cy(), 0.92 * s * p, colore.alfa(p.min(1.)), None);
    }
}

impl App {
    fn si_assegna(id: &str) -> bool {
        macros::PULSANTI.contains(&id)
    }
    fn funzione(&self, id: &str) -> String {
        if !Self::si_assegna(id) {
            return t("nonAssegnabile").into();
        }
        self.mouse().and_then(|m| self.archivio.assegnata(&m.id, id)).map_or_else(|| originale(id).into(), nome_azione)
    }

    /// Quanto è accesa ogni parte: passaggio, pressione vera del tasto, menu aperto.
    pub fn luci_mouse(&mut self, ui: &mut Ui) -> [f32; 5] {
        let aperto = match &self.menu {
            Some((Menu::Pulsante { quale, .. }, _)) => Some(*quale),
            _ => None,
        };
        let v = voci("superlight2");
        // Con una macro in mano il clic sinistro serve a tenerla: si accende solo il pulsante che la sta per prendere.
        let in_mano = self.trascina.is_some();
        std::array::from_fn(|i| {
            let id = v.iter().find(|x| x.indice == Some(i)).unwrap().id;
            let su = self.sopra_parte == Some(id) || (self.premuti[i] && !(in_mano && i == 0)) || aperto == Some(id);
            ui.anima(idn("parte", i), if su { 1. } else { 0. }, 100.)
        })
    }


    /// La batteria, sotto il DPI.
    fn batteria_sul_mouse(&mut self, ui: &mut Ui, m: &crate::motore::MouseQ, cx: f32, y: f32, c: crate::tema::Colore) {
        let Some(b) = m.letto.batteria else { return };
        let testo = format!("{b}%");
        let lt = ui.t.largo(&testo, Stile::Testo);
        let x = cx - (31. + 8. + lt) / 2.;
        batteria(ui, id(&m.id) ^ 5, x, y + 3., 1.1, m, c);
        ui.testo(x + 39., y, &testo, Stile::Testo, c, Allinea::Inizio);
        ui.s.nodi.last_mut().unwrap().nome = format!("{} {testo}", t("batteria"));
    }

    pub fn vista_pulsanti(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let m = self.mouse().unwrap().clone();
        let tema = ui.tema;
        let (s, y0) = self.scala_mouse(a);
        let scala = s;
        let (cx, disegnato) = (l / 2., m.modello == "superlight2");
        // I punti delle linee cadono sul mouse: su quello nero devono essere chiari anche col tema chiaro.
        let punto = match self.guscio_chiaro(m.modello) {
            Some(true) => crate::tema::Colore::hex(0x14171a),
            Some(false) => crate::tema::Colore::hex(0xf4f5f7),
            None if self.pref.real_images && !tema.scuro => crate::tema::Colore::hex(0xf4f5f7),
            None => tema.testo,
        };
        let elenco = voci(m.modello);
        let testi: Vec<String> = elenco.iter().map(|v| self.funzione(v.id)).collect();
        let fisici: Vec<&str> = elenco.iter().map(|v| if c_e(v.fisico) { t(v.fisico) } else { v.fisico }).collect();
        // Un'azione si aggiunge al clic di fabbrica: sotto il nome si legge anche quello.
        let sotto: Vec<String> = elenco.iter().zip(&fisici).map(|(v, f)| if Self::si_assegna(v.id) && self.archivio.assegnata(&m.id, v.id).is_some() { t("piuOriginale").replace("{a}", f).replace("{b}", originale(v.id)) } else { f.to_string() }).collect();

        // Prima si stringono gli spazi, poi il mouse.
        let posto = l / 2. - MARGINE - 8.;
        // Dove non c'è spazio per dirlo intero resta il nome del tasto: il clic di fabbrica si legge nel suo menu.
        let sotto: Vec<String> = sotto.into_iter().zip(&fisici).map(|(s, f)| if ui.t.largo(&s, Stile::Secondario) <= posto - 31.5 * scala - 56. { s } else { f.to_string() }).collect();
        let largo_max = testi.iter().zip(&sotto).map(|(a, b)| ui.t.largo(a, Stile::Testo).max(ui.t.largo(b, Stile::Secondario))).fold(0., f32::max);
        let braccio = (posto - largo_max).clamp(31.5 * s + 56., 31.5 * s + 115.);
        let largo = posto - braccio;
        let aperto = match &self.menu {
            Some((Menu::Pulsante { quale, .. }, _)) => Some(*quale),
            _ => None,
        };
        let mut sopra = None;
        let passo = if disegnato { 0. } else { 56. };
        for (i, v) in elenco.iter().enumerate() {
            let y = if disegnato { y0 + RIGHE[v.riga] * s } else { y0 + 72. + v.riga as f32 * passo }.round() + 0.5;
            let bordo = if v.sinistra { cx - braccio } else { cx + braccio };
            let pt = ui.t.impagina(&testi[i], Stile::Testo, Some(largo), 1);
            let pf = ui.t.impagina(&sotto[i], Stile::Secondario, Some(largo), 1);
            // Le capsule sono larghe uguali: una colonna, non cinque etichette sparse.
            let lt = largo_max.min(largo).max(96f32.min(largo));
            let r = rett(if v.sinistra { bordo - lt - 22. } else { bordo - 6. }, y - 22.5, lt + 28., 44.);
            let k = id(v.id);
            let ok = Self::si_assegna(v.id);
            let q = ui.tocca(k, r, Ruolo::Pulsante, fisici[i], Extra { valore: Some(testi[i].clone()), aperto: ok.then_some(aperto == Some(v.id)), spento: !ok, ..Default::default() });
            if pt.tagliato || pf.tagliato {
                ui.s.nodi.last_mut().unwrap().tagliato = true;
            }
            let mut clic = q.clic;
            let mut su = q.sopra || (q.fuoco && ui.s.fuoco_visibile);
            if disegnato && ok {
                let z = ui.tocca(k ^ 77, rett(cx + v.area.x * s, y0 + v.area.y * s, v.area.l * s, v.area.a * s), Ruolo::Zona, fisici[i], Extra::default());
                su |= z.sopra;
                clic |= z.clic;
            }
            if su && ok {
                sopra = Some(v.id);
            }
            let scelta = aperto == Some(v.id);
            let caldo = ui.anima(k ^ 1, if su || scelta { 1. } else { 0. }, 100.);
            // La capsula si vede sempre: è ciò che dice "qui si clicca".
            if ok {
                // Quando ne esce il menu, o ci entra una macro, sente il colpo.
                let (g, _) = ui.molla(k ^ crate::menu::RINCULO, 0., 161., 13.5);
                let r = r.stringi(-r.a / 2. * g.clamp(-0.1, 0.3));
                ui.t.riempi(r, r.a / 2., ui.velina(0.12 * caldo));
                ui.t.bordo(r, r.a / 2., 1., ui.velina(0.16 + 0.1 * caldo));
            }
            let velo = if ok { 1. } else { 0.6 };
            for (p, y, c) in [(&pt, y - 18.5, tema.testo), (&pf, y + 1.5, tema.secondario.verso(tema.testo, 0.45))] {
                ui.t.disegna(p, if v.sinistra { bordo - 8. - p.l.min(largo) } else { bordo + 8. }, y, c.alfa(velo));
            }
            ui.anello(k, r, 22.);
            // Con il menu aperto resta solo la linea del tasto scelto.
            let vedo = ui.anima(k ^ 2, if aperto.is_some() && !scelta { 0. } else { 1. }, 100.);
            if disegnato && vedo > 0. {
                let (x, da) = (cx + v.x * s, if v.sinistra { bordo + 8. } else { bordo - 8. });
                let c = tema.bordo.verso(tema.accento, caldo).alfa(vedo);
                ui.t.linea((da, y), (x, y), 1., c);
                ui.t.cerchio(x, y, 2.5, punto.verso(tema.accento, caldo).alfa(vedo));
            }
            if clic {
                let pagina = None;
                let alto = rett(r.x, r.y, r.l, r.a);
                self.apri_menu(ui, Menu::Pulsante { quale: v.id, pagina, cerca: String::new() }, alto, Some(id("cerca azione")));
            }
        }
        self.sopra_parte = sopra;
        // In cima alla colonna di destra, una riga sola che dice cosa si fa in questa pagina.
        let invito = ui.anima(id("invito pulsanti"), f32::from(aperto.is_none()), 160.);
        let p = ui.t.impagina(t("pulsantiNota"), Stile::Testo, Some(l - MARGINE - cx - braccio - 8.), 3);
        // Sotto i nomi di sinistra: vicino a un nome sembrerebbe il suo titolo.
        let (x_invito, y_invito) = if disegnato {
            (cx - braccio + 6. - p.l, y0 + RIGHE[elenco.iter().filter(|v| v.sinistra).map(|v| v.riga).max().unwrap_or(0)] * s + 22.5 + 18.)
        } else {
            (cx + braccio + 8., (y0 + 72. - 22.5 - 12. - p.a).max(self.area(l, a).y))
        };
        ui.t.disegna(&p, x_invito, y_invito, tema.testo.alfa(invito));
        ui.nodo(id("invito pulsanti"), rett(x_invito, y_invito, p.l, p.a), Ruolo::Testo, t("pulsantiNota"), Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;

        // Il DPI che il mouse sta usando adesso, sul palmo.
        // Su una foto o sul mouse realistico i numeri stanno dove la plastica è libera, e sono chiari: il mouse è nero.
        let foto = self.foto_mouse(m.modello).is_some();
        let chiaro_vero = self.guscio_chiaro(m.modello);
        let nero = match chiaro_vero { Some(c) => !c && (foto || self.pref.real_images || !tema.scuro), None => foto || (self.pref.real_images && disegnato) };
        let bianco = chiaro_vero == Some(true) && (foto || self.pref.real_images || tema.scuro);
        let palmo = match (foto, m.modello) {
            (true, "g502") => y0 + 106. * s - 28.,
            (true, _) => y0 + 74.5 * s - 28.,
            _ => y0 + 88.8 * s,
        }.round();
        // Sui gusci colorati il grigio non si leggerebbe: lì anche le unità sono quasi bianche.
        let acceso = matches!(self.tinta_mouse(m.modello), crate::mouse::Tinta::Magenta | crate::mouse::Tinta::Blu);
        let (chiaro, tenue) = if nero || acceso { (crate::tema::Colore::hex(0xf4f5f7), crate::tema::Colore::hex(if acceso { 0xf4f5f7 } else { 0xb4b8be })) } else if bianco { (crate::tema::Colore::hex(0x14171a), crate::tema::Colore::hex(0x474f56)) } else { (tema.testo, tema.secondario) };
        if m.assente.is_none() && self.pref.layout.si("dpi") {
            let y = palmo;
            let n = numero(m.letto.x);
            let (ln, lu) = (ui.t.largo(&n, Stile::Nome), ui.t.largo("DPI", Stile::Secondario));
            let i = m.livelli_visibili(m.letto.x);
            let x = cx - (ln + 8. + lu) / 2. + if i.is_some() { 8. } else { 0. };
            if let Some(i) = i {
                ui.t.cerchio(x - 12., y + 13., 4., LIVELLI[i]);
            }
            ui.cifre(id("dpi sul mouse"), x, y, &n, Stile::Nome, chiaro);
            ui.t.testo("DPI", x + ln + 8., y + 7., Stile::Secondario, tenue, Allinea::Inizio);
        }
        if m.assente.is_none() && self.pref.layout.si("batteria") {
            let giu = if self.pref.layout.si("dpi") { 34. } else { 6. };
            self.batteria_sul_mouse(ui, &m, cx, palmo + giu, chiaro);
        }

        let mut sotto_nota = 40.;
        if self.archivio.quante(&m.id) > 0 {
            let y = if disegnato { y0 + RIGHE[2] * s } else { y0 + 72. + 5. * 56. };
            let x = cx + braccio;
            // Acceso vuol dire che funzionano: se non sono partite, o comanda la memoria del mouse, si legge spento.
            let ferme = self.macro_ferme();
            let su = self.pref.assignments_on && !matches!(ferme, Some("macroGuaste" | "macroMemoria"));
            if ui.interruttore(id("assegnazioni attive"), x, y - 12., t("assegnazioniAttive"), su, m.a_bordo()) {
                if su {
                    self.cambia_pref(|p| p.assignments_on = false);
                    self.effetti.push(Effetto::Attiva(false));
                } else {
                    self.rimedia_macro();
                }
            }
            // Accanto, perché sono ferme oppure come si fermano; dove è stretto, sotto l'interruttore.
            let accanto = l - MARGINE - x - 68. >= 150.;
            let (tx, ty) = if accanto { (x + 68., y - 18.) } else { (x + 8., y + 20.) };
            let largo = l - MARGINE - tx;
            let p = ui.t.impagina(t("assegnazioniAttive"), Stile::Testo, Some(largo), 2);
            let ferme = ferme.filter(|k| *k != "macroSpente");
            let nota = ferme.and_then(|_| self.macro_ferme_testo()).unwrap_or_else(|| self.come_fermarle().into());
            let n = ui.t.impagina(&nota, Stile::Secondario, Some(largo), 5);
            ui.t.disegna(&p, tx, ty, tema.testo);
            ui.t.disegna(&n, tx, ty + p.a + 1., tema.secondario);
            ui.nodo(id("nota assegnazioni"), rett(tx, ty + p.a + 1., n.l, n.a), Ruolo::Testo, &nota, Extra::default());
            ui.s.nodi.last_mut().unwrap().tagliato = n.tagliato || p.tagliato;
            sotto_nota = (ty - y + p.a + n.a + 18.).max(40.);
            // Sotto il motivo, il tasto che lo toglie.
            if let Some(testo) = ferme.and_then(|_| self.rimedio_macro()) {
                let lp = ui.larghezza_alto(testo, 36.);
                if ui.pulsante(id("rimedio macro"), rett(tx.min(l - MARGINE - lp), ty + p.a + n.a + 9., lp, 36.), testo, Peso::Primario, false) {
                    self.rimedia_macro();
                }
                sotto_nota += 45.;
            }
        }
        // Le macro pronte, sotto le scritte di destra: si prendono e si lasciano su un pulsante.
        if disegnato {
            let (x, y) = (cx + braccio, y0 + RIGHE[2] * s + sotto_nota);
            self.vassoio_macro(ui, &m, rett(x, y, l - MARGINE - x, a - crate::app::FONDO - 8. - y), sopra);
        }
    }

    /// Assegna a un pulsante e accende le assegnazioni, come fa il menu.
    fn assegna_a(&mut self, ui: &mut Ui, m: &crate::motore::MouseQ, quale: &str, s: Option<Scelta>) -> bool {
        let attiva = s.is_some();
        if attiva && !self.sinistro_sicuro(ui.s.ora, quale) {
            return false;
        }
        match self.archivio.assegna(&m.id, quale, s) {
            Ok(()) => {
                // Una scelta appena fatta vale subito.
                if attiva {
                    self.appena_assegnata(ui.s.ora);
                } else {
                    self.effetti.push(Effetto::Attiva(true));
                }
                true
            }
            Err(e) => {
                self.avvisa(ui.s.ora, errore(&e), true);
                false
            }
        }
    }

    /// Le macro come etichette da trascinare. Un clic apre la macro; il menu di ogni pulsante resta com'era.
    fn vassoio_macro(&mut self, ui: &mut Ui, m: &crate::motore::MouseQ, r: Rett, sopra: Option<&'static str>) {
        let tema = ui.tema;
        let mie: Vec<(String, String, bool)> = self.archivio.doc.macros.iter().filter(|x| x.action_key.is_none()).map(|x| (x.id.clone(), x.name.clone(), macros::errore(x, true).is_none())).collect();
        if !self.pref.layout.si("vassoio") || mie.is_empty() || r.a < 70. || r.l < 150. || self.menu.is_some() {
            (self.trascina, self.etichetta) = (None, None);
            return;
        }
        let p = ui.t.impagina(t("trascinaMacro"), Stile::Secondario, Some(r.l), 1);
        // Se la riga non ci sta intera bastano le etichette, coi puntini di ciò che si prende.
        if !p.tagliato {
            ui.t.disegna(&p, r.x + 8., r.y, tema.testo);
            ui.nodo(id("trascina macro"), rett(r.x + 8., r.y, p.l.min(r.l), 18.), Ruolo::Testo, t("trascinaMacro"), Extra::default());
        }
        let stanno = (((r.a - 28.) / 40.) as usize).clamp(1, 5);
        let largo = r.l.min(230.);
        for (i, (chi, nome, valida)) in mie.iter().take(stanno).enumerate() {
            let q = rett(r.x, r.y + 28. + i as f32 * 40., largo, 34.);
            let k = idn("macro pronta", i);
            let e = ui.tocca(k, q, Ruolo::Pulsante, nome, Extra { spento: !valida || m.assente.is_some(), ..Default::default() });
            if e.premuto {
                self.trascina = Some((chi.clone(), nome.clone(), ui.s.mouse, false));
            }
            let mia = self.trascina.as_ref().is_some_and(|x| x.0 == *chi);
            if mia && e.trascina && let Some(x) = &mut self.trascina {
                // Si stacca dopo qualche punto, così un clic resta un clic.
                if !x.3 && (ui.s.mouse.0 - x.2.0).hypot(ui.s.mouse.1 - x.2.1) > 6. {
                    x.3 = true;
                    let finale = ui.t.largo(nome, Stile::Testo).min(200.) + 36.;
                    self.etichetta = Some(Etichetta::nuova(chi.clone(), nome.clone(), q, x.2, ui.s.mouse, finale, ui.s.ora));
                }
            }
            if e.rilascio && mia {
                match (self.trascina.take(), sopra) {
                    (Some((macro_, _, _, true)), Some(quale)) => {
                        let presa = self.assegna_a(ui, m, quale, Some(Scelta::Macro(macro_)));
                        if let (Some(e), Some(n)) = (&mut self.etichetta, ui.s.nodo(id(quale)).filter(|_| presa)) {
                            e.lascia(Fase::Dentro(n.r, id(quale) ^ crate::menu::RINCULO));
                        }
                    }
                    (Some((macro_, _, _, false)), _) if e.clic => {
                        self.macro_scelta = Some(macro_);
                        self.bozza_macro = None;
                        self.vai(crate::app::Sezione::Macro);
                    }
                    _ => {}
                }
            }
            // Mentre la sua etichetta è fuori il posto si svuota, e trema quando se ne stacca o le torna dentro.
            let mut vuoto = 0.;
            if let Some(e) = self.etichetta.as_mut().filter(|e| e.chi == *chi) {
                (e.casa, vuoto) = (q, e.vuoto());
            }
            let (g, _) = ui.molla(k ^ crate::menu::RINCULO, 0., 161., 13.5);
            let q = q.stringi(-q.a / 2. * g.clamp(-0.1, 0.3));
            let caldo = ui.anima(k ^ 1, f32::from(e.sopra || mia), 100.);
            let velo = if !valida { 0.45 } else { 1. - 0.65 * vuoto };
            let scritta = if self.etichetta.as_ref().is_some_and(|e| e.chi == *chi) { 0. } else { velo };
            ui.corpo_comando(q, (0.07 + 0.07 * caldo) * velo);
            let tema = ui.tema_comando(q);
            // Sei puntini: il segno di ciò che si può prendere.
            for j in 0..6 {
                ui.t.cerchio(q.x + 14. + (j % 2) as f32 * 5., q.cy() - 5. + (j / 2) as f32 * 5., 1.2, tema.secondario.alfa(velo));
            }
            let p = ui.t.impagina(nome, Stile::Testo, Some(q.l - 44.), 1);
            ui.t.disegna(&p, q.x + 30., q.cy() - 10., tema.testo.alfa(scritta));
            ui.anello(k, q, 17.);
        }
        if mie.len() > stanno {
            ui.t.testo(&format!("+{}", mie.len() - stanno), r.x + 8., r.y + 28. + stanno as f32 * 40. + 2., Stile::Secondario, tema.secondario, Allinea::Inizio);
        }
        if ui.s.attivo.is_none() {
            self.trascina = None;
        }
        // In mano, di ritorno o mentre entra in un pulsante: vedi `in_mano`.
        let Some(mut e) = self.etichetta.take() else { return };
        if self.trascina.is_none() {
            e.lascia(Fase::Casa);
        }
        e.buono = ui.anima(id("macro in mano"), f32::from(sopra.is_some() && e.fase == Fase::Mano), 120.);
        let (viva, colpo) = e.passo(ui.s.ora, ui.s.mouse, ui.s.riduci);
        let posto = mie.iter().position(|x| x.0 == e.chi).map_or(0, |i| idn("macro pronta", i)) ^ crate::menu::RINCULO;
        match colpo {
            Colpo::Strappo => ui.urta(posto, -2.4),
            Colpo::Ritorno => ui.urta(posto, 2.8),
            Colpo::Presa(k) => ui.urta(k, 3.3),
            Colpo::Niente => {}
        }
        if viva {
            ui.s.muove_tutto();
            self.etichetta = Some(e);
        }
    }
    /// La macro in mano passa sopra a tutto, barra compresa: si disegna dopo la pagina.
    pub fn macro_in_volo(&mut self, ui: &mut Ui) {
        match &self.etichetta {
            Some(e) if self.sezione == crate::app::Sezione::Pulsanti => e.disegna(ui),
            _ => self.etichetta = None,
        }
    }

    /// Le voci dell'elenco aperto: chiave, nome, nota, se si può scegliere.
    fn scelte(&self, pagina: Option<&str>, cerca: &str) -> Vec<(Scelta, String, String, bool)> {
        let mie = |v: &mut Vec<_>| {
            for m in self.archivio.doc.macros.iter().filter(|m| m.action_key.is_none()) {
                v.push((Scelta::Macro(m.id.clone()), m.name.clone(), t(&format!("m{}", m.mode as u8)).to_string(), macros::errore(m, true).is_none()));
            }
        };
        let azione = |a: &Azione| (Scelta::Azione(a.chiave.clone()), nome_catalogo(&a.chiave), if a.aiuto.contains('+') { a.aiuto.clone() } else { String::new() }, true);
        let mut v = Vec::new();
        let categoria = |p| match p {
            "clic" => Categoria::Clic,
            "tastiera" => Categoria::Tastiera,
            _ => Categoria::Multimedia,
        };
        match pagina {
            _ if !cerca.trim().is_empty() => {
                v.extend(macros::azioni().iter().map(azione));
                mie(&mut v);
                let c = piana(cerca.trim());
                v.retain(|x| piana(&x.1).contains(&c) || piana(&x.2).contains(&c));
                // Prima i nomi che iniziano come la ricerca: "a" deve dare A, non Maiusc.
                v.sort_by_key(|x| quanto_somiglia(&piana(&x.1), &c));
            }
            Some("macro") => mie(&mut v),
            Some(p) => v.extend(macros::azioni().iter().filter(|a| a.categoria == categoria(p)).map(azione)),
            None => {}
        }
        v
    }

    pub fn menu_pulsante(&mut self, ui: &mut Ui, l: f32, a: f32, anc: Rett, quale: &'static str, pagina: Option<&'static str>, mut cerca: String, vivo: bool, o: f32) -> Rett {
        let Some(m) = self.mouse().cloned() else { return anc };
        let ora = self.archivio.assegnata(&m.id, quale).cloned();
        let pagina_ora = ora.as_ref().map(|m| match &m.action_key {
            None => "macro",
            Some(k) => match macros::azione(k).map(|a| a.categoria) {
                Some(Categoria::Clic) => "clic",
                Some(Categoria::Multimedia) => "multimedia",
                _ => "tastiera",
            },
        });
        let radice = pagina.is_none() && cerca.trim().is_empty();
        let voci = self.scelte(pagina, &cerca);
        let nota = t(if quale == "left" { "sinistroResta" } else { "siAggiunge" });
        let pn = ui.t.impagina(nota, Stile::Secondario, Some(L_MENU - 32.), 0);
        let testa = if pagina.is_some() && cerca.trim().is_empty() { RIGA } else { 0. };
        // L'elenco si accorcia prima di coprire l'etichetta da cui nasce.
        let sotto = ((a - FONDO - anc.basso() - 8. - 60. - testa - pn.a - 8.) / RIGA).floor();
        let visibili = if radice { 5. } else { (voci.len() as f32).clamp(1., sotto.clamp(4., 7.)) };
        let alto = 8. + 32. + 8. + testa + visibili * RIGA + 8. + pn.a + 12.;
        // Si apre sotto l'etichetta; se non c'è posto, sopra.
        // In fila con la sua etichetta, così si vede da quale esce.
        let x = if anc.cx() < l / 2. { anc.destra() - L_MENU } else { anc.x }.clamp(MARGINE, (l - MARGINE - L_MENU).max(MARGINE));
        let y = if anc.basso() + 8. + alto <= a - FONDO { anc.basso() + 8. } else { (anc.y - 8. - alto).max(12.) };
        let r = rett(x, y - 4. * (1. - o), L_MENU, alto);
        self.esce(ui, anc, r, 22., o);
        ui.nodo(id("menu pulsante"), r, Ruolo::Finestra, &t("funzioneDi").replace("{n}", t(self::voci("superlight2").iter().find(|v| v.id == quale).map_or("rotella", |v| v.fisico))), Extra::default());

        let c = rett(r.x + 8., r.y + 8., L_MENU - 16., 32.);
        ui.casella(id("cerca azione"), c, false);
        ui.t.icona(Icona::Cerca, c.x + 8., c.y + 6., ui.tema.secondario);
        let e = ui.campo(id("cerca azione"), c, &mut cerca, &Campo { nome: t("cerca"), segnaposto: t("cerca"), bordo_x: 36., bordo_dx: 8., massimo: 40, ..Default::default() });
        if e.cambiato {
            self.scorri = 0.;
        }
        let mut pagina = pagina;
        let mut scelta: Option<Option<Scelta>> = None;
        // Invio nella ricerca prende il primo risultato utile.
        if e.invio && !radice {
            scelta = voci.iter().find(|v| v.3).map(|v| Some(v.0.clone()));
        }
        let mut y = c.basso() + 8.;
        if radice {
            if ui.voce(id("azione originale"), rett(c.x, y, c.l, RIGA), originale(quale), t("originale"), false, ora.is_none()) {
                scelta = Some(None);
            }
            for p in ["clic", "tastiera", "multimedia", "macro"] {
                y += RIGA;
                let qui = pagina_ora == Some(p);
                let nota = if qui { ora.as_ref().map(nome_azione).unwrap_or_default() } else { String::new() };
                if ui.voce(id(p), rett(c.x, y, c.l, RIGA), t(p), &nota, true, qui) {
                    pagina = Some(p);
                    self.scorri = 0.;
                    ui.s.fuoco = Some(id("torna"));
                }
            }
            y += RIGA;
        } else {
            if testa > 0. {
                let k = id("torna");
                let rt = rett(c.x, y, c.l, RIGA);
                let q = ui.tocca(k, rt, Ruolo::Voce, t("indietro"), Extra::default());
                if q.sopra || (q.fuoco && ui.s.fuoco_visibile) {
                    ui.t.riempi(rt, 12., ui.velina(0.1));
                }
                ui.t.icona(Icona::Indietro, rt.x + 2., rt.y + 6., ui.tema.secondario);
                ui.t.testo(t(pagina.unwrap()), rt.x + 28., rt.y + 6., Stile::Testo, ui.tema.testo, Allinea::Inizio);
                let torna = q.clic || (q.fuoco && ui.premuto(tasti::SINISTRA));
                if torna {
                    ui.consuma();
                    ui.s.fuoco = pagina.map(id);
                    pagina = None;
                    self.scorri = 0.;
                }
                y += RIGA;
            }
            let area = rett(c.x, y, c.l, visibili * RIGA);
            let tot = voci.len() as f32 * RIGA;
            self.scorri_area(ui, area, tot, &voci.iter().enumerate().map(|(i, _)| idn("scelta", i)).collect::<Vec<_>>(), RIGA);
            ui.t.ritaglia(area);
            for (i, (s, nome, nota, ok)) in voci.iter().enumerate() {
                let ry = y + i as f32 * RIGA - self.scorri;
                let qui = match (s, &ora) {
                    (Scelta::Macro(i), Some(m)) => m.id == *i,
                    (Scelta::Azione(k), Some(m)) => m.action_key.as_ref() == Some(k),
                    _ => false,
                };
                let blocca = std::mem::replace(&mut ui.blocca, !ok);
                if ry > area.y - RIGA && ry < area.basso() {
                    if ui.voce(idn("scelta", i), rett(c.x, ry, c.l - 4., RIGA), nome, nota, false, qui) {
                        scelta = Some(Some(s.clone()));
                    }
                } else {
                    // Fuori vista ma raggiungibile con le frecce.
                    ui.nodo(idn("scelta", i), rett(c.x, -999., 0., 0.), Ruolo::Voce, nome, Extra::default());
                }
                ui.blocca = blocca;
            }
            ui.t.fine_ritaglio();
            if voci.is_empty() {
                ui.testo(c.x + 8., y + 6., t(if pagina == Some("macro") && cerca.is_empty() { "nessunaMacro" } else { "nessunaAzione" }), Stile::Testo, ui.tema.secondario, Allinea::Inizio);
            }
            y += visibili * RIGA;
        }
        ui.t.disegna(&pn, c.x + 8., y + 8., ui.tema.secondario);
        ui.nodo(id("nota menu"), rett(c.x + 8., y + 8., pn.l, pn.a), Ruolo::Testo, nota, Extra::default());
        ui.t.fine_velo();
        ui.frecce_menu();
        if vivo {
            self.menu = Some((Menu::Pulsante { quale, pagina, cerca }, anc));
            if let Some(s) = scelta
                && self.assegna_a(ui, &m, quale, s)
            {
                self.chiudi_menu(ui);
            }
        }
        r
    }

    /// Rotella, Pag su e giù, e voce a fuoco sempre visibile.
    pub fn scorri_area(&mut self, ui: &mut Ui, area: Rett, tot: f32, voci: &[Id], alta: f32) {
        let massimo = (tot - area.a).max(0.);
        if let Evento::Rotella(d, _) = ui.evento
            && area.contiene(ui.s.mouse.0, ui.s.mouse.1)
        {
            self.scorri -= d * 64.;
            ui.consuma();
        }
        if ui.s.fuoco_visibile
            && let Some(i) = ui.s.fuoco.and_then(|f| voci.iter().position(|&v| v == f))
        {
            let y = i as f32 * alta;
            self.scorri = self.scorri.clamp((y + alta - area.a).max(0.), y);
        }
        self.scorri = self.scorri.clamp(0., massimo);
        if massimo > 0. && !ui.t.muta {
            let h = (area.a * area.a / tot).max(24.);
            let y = area.y + (area.a - h) * self.scorri / massimo;
            ui.t.riempi(rett(area.destra() - 2., y, 3., h), 1.5, ui.tema.bordo.alfa(0.7));
        }
    }

    pub fn pulsante_secondario(&mut self, ui: &mut Ui, k: &str, x: f32, y: f32, testo: &str, spento: bool) -> bool {
        let l = ui.larghezza_pulsante(testo);
        ui.pulsante(id(k), rett(x, y, l, 40.), testo, Peso::Secondario, spento)
    }
}

impl crate::motore::MouseQ {
    /// La riga che corrisponde al valore in uso, se ce n'è una.
    pub fn livelli_visibili(&self, dpi: u32) -> Option<usize> {
        let l = if self.a_bordo() { crate::bozze::Livelli::da_slot(self.slot(self.attivo)?, None) } else { self.livelli };
        let ok = |i: &usize| l.enabled[*i] && u32::from(l.dpi[*i]) == dpi;
        Some(l.in_uso()).filter(ok).or_else(|| (0..5).find(ok))
    }
}
