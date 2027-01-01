//! Dove sta ogni cosa in Aero: ordine delle pagine e dei riquadri, posto della barra, pezzi da
//! mostrare o no. Si cambia trascinando le voci nel pannello Layout, aperto da Impostazioni, Aspetto.

use crate::app::App;
use crate::componenti::Peso;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{con, t};
use crate::tema::{Stile, TONDO_GRUPPO};
use crate::ui::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub struct Gruppo {
    pub chiave: &'static str,
    /// Il nome di ogni voce e se si può nascondere.
    pub voci: &'static [(&'static str, bool)],
}

/// Ciò che si può riordinare. L'ordine qui è quello di fabbrica, e i numeri sono quelli delle pagine.
pub const GRUPPI: [Gruppo; 7] = [
    Gruppo { chiave: "home", voci: &[("lMouse", false), ("lTastiera", false), ("schedaMadre", true)] },
    Gruppo { chiave: "schede", voci: &[("pulsanti", false), ("sensibilita", true), ("macro", true), ("profili", true)] },
    Gruppo { chiave: "luci", voci: &[("illuminazione", false), ("tasti", true), ("auraNome", true)] },
    Gruppo { chiave: "profili", voci: &[("memoria", true), ("profiliPc", true), ("assegnazioni", true)] },
    Gruppo { chiave: "info", voci: &[("infoCollegati", true), ("consumoTitolo", true), ("infoDati", true), ("infoVersione", true), ("infoDispositivi", true), ("infoPc", true)] },
    Gruppo { chiave: "barra", voci: &[("informazioni", true), ("home", false), ("impostazioni", false)] },
    Gruppo { chiave: "imp", voci: &[("aspetto", false), ("vetroNome", false), ("generali", false), ("lingua", false)] },
];

/// I pezzi che si mostrano o no, senza un ordine.
pub const PEZZI: [&str; 6] = ["firma", "consumo", "numeri", "dpi", "batteria", "vassoio"];
const LATI: [&str; 3] = ["left", "center", "right"];
const SCHEDE: [&str; 3] = ["compact", "normal", "large"];

fn centro() -> String {
    "center".into()
}
fn normale() -> String {
    "normal".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Layout {
    /// Il posto della barra in basso.
    #[serde(default = "centro")]
    pub bar: String,
    /// Quanto sono alte le schede della Home.
    #[serde(default = "normale")]
    pub cards: String,
    /// L'ordine scelto, solo per i gruppi cambiati.
    #[serde(default)]
    pub order: BTreeMap<String, Vec<String>>,
    /// Ciò che non si vede: "gruppo.voce", oppure il nome di un pezzo.
    #[serde(default)]
    pub hidden: Vec<String>,
}
impl Default for Layout {
    fn default() -> Self {
        Self { bar: centro(), cards: normale(), order: BTreeMap::new(), hidden: vec![] }
    }
}

fn gruppo(chiave: &str) -> &'static Gruppo {
    GRUPPI.iter().find(|g| g.chiave == chiave).expect("gruppo del layout")
}

impl Layout {
    /// Un file scritto a mano o da un'altra versione non deve mai far sparire una pagina.
    pub fn sana(&mut self) {
        if !LATI.contains(&self.bar.as_str()) {
            self.bar = centro();
        }
        if !SCHEDE.contains(&self.cards.as_str()) {
            self.cards = normale();
        }
        self.order.retain(|k, _| GRUPPI.iter().any(|g| g.chiave == k));
        self.hidden.retain(|h| match h.split_once('.') {
            Some((g, v)) => GRUPPI.iter().any(|x| x.chiave == g && x.voci.iter().any(|y| y.0 == v && y.1)),
            None => PEZZI.contains(&h.as_str()),
        });
        self.hidden.sort();
        self.hidden.dedup();
        for g in &GRUPPI {
            if self.visibili(g.chiave).is_empty() {
                self.hidden.retain(|h| !h.starts_with(&format!("{}.", g.chiave)));
            }
        }
    }
    /// Tutte le voci di un gruppo, nell'ordine scelto. Quelle nuove finiscono in fondo.
    pub fn tutte(&self, chiave: &str) -> Vec<usize> {
        let g = gruppo(chiave);
        let mut v: Vec<usize> = vec![];
        for nome in self.order.get(chiave).into_iter().flatten() {
            if let Some(i) = g.voci.iter().position(|x| x.0 == nome) && !v.contains(&i) {
                v.push(i);
            }
        }
        v.extend((0..g.voci.len()).filter(|i| !v.contains(i)).collect::<Vec<_>>());
        v
    }
    pub fn visibili(&self, chiave: &str) -> Vec<usize> {
        let g = gruppo(chiave);
        self.tutte(chiave).into_iter().filter(|&i| !self.nascosta(chiave, g.voci[i].0)).collect()
    }
    fn nascosta(&self, chiave: &str, voce: &str) -> bool {
        self.hidden.iter().any(|h| h.split_once('.') == Some((chiave, voce)))
    }
    fn ordina(&mut self, chiave: &str, ordine: &[usize]) {
        if ordine.iter().copied().eq(0..ordine.len()) {
            self.order.remove(chiave);
        } else {
            self.order.insert(chiave.into(), ordine.iter().map(|&i| gruppo(chiave).voci[i].0.into()).collect());
        }
    }
    fn mostra(&mut self, cosa: String, si: bool) {
        self.hidden.retain(|h| *h != cosa);
        if !si {
            self.hidden.push(cosa);
            self.hidden.sort();
        }
    }
    /// Un pezzo si vede?
    pub fn si(&self, pezzo: &str) -> bool {
        !self.hidden.iter().any(|h| h == pezzo)
    }
    /// Meno uno a sinistra, zero al centro, uno a destra.
    pub fn lato(&self) -> f32 {
        match self.bar.as_str() {
            "left" => -1.,
            "right" => 1.,
            _ => 0.,
        }
    }
    /// L'altezza minima e massima di una scheda della Home.
    pub fn schede_home(&self) -> (f32, f32) {
        match self.cards.as_str() {
            "compact" => (112., 144.),
            "large" => (112., 296.),
            _ => (112., 240.),
        }
    }
}

/// Una voce presa col mouse: di quale gruppo, quale, da che altezza, e l'ordine mentre si sposta.
#[derive(Clone, Debug, PartialEq)]
pub struct InMano {
    gruppo: &'static str,
    voce: usize,
    presa: f32,
    ordine: Vec<usize>,
}

const RIGA_L: f32 = 44.;

impl App {
    fn cambia_layout(&mut self, f: impl FnOnce(&mut Layout)) {
        self.cambia_pref(|p| f(&mut p.layout));
    }

    pub fn pannello_layout(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        let tema = ui.tema;
        let mut y = x.y;
        y += ui.paragrafo(rett(x.x, y, x.l, 0.), t("layoutNota"), Stile::Secondario, tema.secondario, 0, Allinea::Inizio) + 14.;
        self.miniatura(ui, rett(x.x, y, x.l, 176.));
        y += 176. + 24.;

        for (k, voci, ora) in [("lBarra", LATI, self.pref.layout.bar.clone()), ("lSchede", SCHEDE, self.pref.layout.cards.clone())] {
            y = Self::gruppo(ui, x, y, t(k));
            let nomi: Vec<String> = voci.iter().map(|v| t(&format!("l_{v}")).into()).collect();
            if let Some(i) = ui.segmenti(id(k), rett(x.x, y, x.l, 40.), &nomi, voci.iter().position(|v| *v == ora), t(k), false) {
                self.cambia_layout(|p| if k == "lBarra" { p.bar = voci[i].into() } else { p.cards = voci[i].into() });
            }
            y += 40. + 24.;
        }
        for g in &GRUPPI {
            y = Self::gruppo(ui, x, y, t(&format!("lg_{}", g.chiave)));
            y = self.lista(ui, rett(x.x, y, x.l, 0.), g) + 24.;
        }
        y = Self::gruppo(ui, x, y, t("lPezzi"));
        ui.t.riempi(rett(x.x, y, x.l, PEZZI.len() as f32 * RIGA_L), TONDO_GRUPPO, ui.velina(0.05));
        for (i, p) in PEZZI.iter().enumerate() {
            let q = rett(x.x + 14., y + i as f32 * RIGA_L, x.l - 24., RIGA_L);
            if i > 0 {
                ui.filo(q.x, q.y, q.l);
            }
            let si = self.pref.layout.si(p);
            if ui.riga_interruttore(idn("pezzo", i), q, t(&format!("lp_{p}")), "", si, false) {
                self.cambia_layout(|l| l.mostra(p.to_string(), !si));
            }
        }
        y += PEZZI.len() as f32 * RIGA_L + 24.;
        if ui.pulsante(id("layout base"), rett(x.x, y, x.l, 40.), t("layoutBase"), Peso::Secondario, self.pref.layout == Layout::default()) {
            self.cambia_layout(|l| *l = Layout::default());
        }
        y + 40. + 8.
    }

    /// Le voci di un gruppo: si prendono e si spostano, oppure con le frecce su e giù della tastiera.
    fn lista(&mut self, ui: &mut Ui, x: Rett, g: &'static Gruppo) -> f32 {
        let tema = ui.tema;
        let n = g.voci.len();
        let tutta = rett(x.x, x.y, x.l, n as f32 * RIGA_L);
        ui.t.riempi(tutta, TONDO_GRUPPO, ui.velina(0.05));
        for i in 1..n {
            ui.filo(x.x + 14., x.y + i as f32 * RIGA_L, x.l - 28.);
        }
        let mio = self.in_mano.as_ref().filter(|m| m.gruppo == g.chiave).cloned();
        let ordine = mio.as_ref().map_or_else(|| self.pref.layout.tutte(g.chiave), |m| m.ordine.clone());
        let restano = self.pref.layout.visibili(g.chiave).len();
        // Quella in mano si disegna per ultima, sopra le altre.
        let mut giro: Vec<usize> = (0..n).collect();
        if let Some(m) = &mio {
            giro.sort_by_key(|&v| v == m.voce);
        }
        for v in giro {
            let (nome, si_toglie) = g.voci[v];
            let k = id(g.chiave) ^ ((v as u64 + 11) << 20);
            let posto = ordine.iter().position(|&i| i == v).unwrap();
            let (p, _) = ui.molla(k ^ 1, posto as f32, 460., 36.);
            let presa = mio.as_ref().filter(|m| m.voce == v);
            let su = match presa {
                Some(m) => (ui.s.mouse.1 - m.presa).clamp(x.y - 6., tutta.basso() - RIGA_L + 6.),
                None => x.y + p * RIGA_L,
            };
            let r = rett(x.x, su, x.l, RIGA_L);
            let nascosta = self.pref.layout.nascosta(g.chiave, nome);
            let leva = if si_toglie { 66. } else { 0. };
            let detto = con("lSposta", t(nome));
            let e = ui.tocca(k, rett(r.x, r.y, r.l - leva, r.a), Ruolo::Pulsante, &detto, Extra { valore: Some(format!("{}", posto + 1)), ..Default::default() });
            if e.premuto {
                self.in_mano = Some(InMano { gruppo: g.chiave, voce: v, presa: ui.s.mouse.1 - r.y, ordine: ordine.clone() });
            }
            if e.trascina && let Some(m) = self.in_mano.as_mut().filter(|m| m.voce == v && m.gruppo == g.chiave) {
                let dove = (((ui.s.mouse.1 - m.presa - x.y) / RIGA_L).round().max(0.) as usize).min(n - 1);
                if dove != posto {
                    m.ordine.retain(|&i| i != v);
                    m.ordine.insert(dove, v);
                }
            }
            if e.rilascio && let Some(m) = self.in_mano.take() {
                // Torna al suo posto da dove è stata lasciata, non di colpo.
                ui.s.ferma_molla(k ^ 1, (r.y - x.y) / RIGA_L);
                self.cambia_layout(|l| l.ordina(g.chiave, &m.ordine));
            }
            if let Some(tasto) = ui.tasto(k) {
                let nuovo = match tasto.vk {
                    tasti::SU => posto.checked_sub(1),
                    tasti::GIU => Some(posto + 1).filter(|&i| i < n),
                    _ => None,
                };
                if let Some(j) = nuovo {
                    ui.consuma();
                    let mut o = ordine.clone();
                    o.swap(posto, j);
                    self.cambia_layout(|l| l.ordina(g.chiave, &o));
                }
            }
            let mano = ui.anima(k ^ 2, f32::from(presa.is_some()), 140.);
            let caldo = ui.anima(k ^ 3, f32::from(e.sopra || presa.is_some()), 100.);
            if mano > 0.01 {
                ui.t.riempi(r.sposta(0., 4.), TONDO_GRUPPO, crate::tema::Colore::hex(0).alfa(0.22 * mano));
                ui.t.riempi(r, TONDO_GRUPPO, tema.superficie.verso(tema.accento, 0.18).alfa(mano));
                ui.t.bordo(r, TONDO_GRUPPO, 1., tema.accento.alfa(0.6 * mano));
            }
            let velo = if nascosta { 0.45 } else { 1. };
            for j in 0..6 {
                ui.t.cerchio(r.x + 16. + (j % 2) as f32 * 5., r.cy() - 5. + (j / 2) as f32 * 5., 1.2, tema.secondario.verso(tema.testo, caldo).alfa(velo));
            }
            let testo = ui.t.impagina(t(nome), Stile::Testo, Some(r.l - 36. - leva - 8.), 1);
            ui.t.disegna(&testo, r.x + 36., r.cy() - 10., tema.testo.alfa(velo));
            if let Some(n) = ui.s.nodi.iter_mut().rfind(|n| n.id == k) {
                n.tagliato = testo.tagliato;
            }
            ui.anello(k, r.stringi(3.), TONDO_GRUPPO - 3.);
            if si_toglie && ui.interruttore(k ^ 5, r.destra() - 62., r.cy() - 14., &con("lMostra", t(nome)), !nascosta, !nascosta && restano == 1) {
                self.cambia_layout(|l| l.mostra(format!("{}.{nome}", g.chiave), nascosta));
            }
        }
        if ui.s.attivo.is_none() && self.in_mano.as_ref().is_some_and(|m| m.gruppo == g.chiave) {
            self.in_mano = None;
        }
        tutta.basso()
    }

    /// La Home in piccolo, com'è adesso: si vede l'effetto di ogni scelta senza chiudere il pannello.
    fn miniatura(&mut self, ui: &mut Ui, r: Rett) {
        let tema = ui.tema;
        ui.t.quadro(r, TONDO_GRUPPO, &tema);
        ui.t.bordo(r, TONDO_GRUPPO, 1., ui.velina(0.14));
        let l = self.pref.layout.clone();
        let (velina, forte) = (ui.velina(0.12), ui.velina(0.4));
        ui.t.riempi(rett(r.x + 14., r.y + 13., 30., 6.), 3., forte);
        for i in 0..3 {
            ui.t.cerchio(r.destra() - 16. - i as f32 * 9., r.y + 16., 2., forte);
        }
        // Le due schede, che si scambiano di posto scivolando.
        let alto = match l.cards.as_str() { "compact" => 34., "large" => 52., _ => 44. };
        let alto = ui.sposta(id("mini alto"), alto, 260.);
        let cima = r.y + 30. + (108. - 2. * alto - 8.) / 2.;
        for (posto, chi) in l.visibili("home").into_iter().filter(|c| *c < 2).enumerate() {
            let p = ui.sposta(idn("mini scheda", chi), posto as f32, 260.);
            let c = rett(r.x + 14., cima + p * (alto + 8.), r.l - 28., alto);
            ui.t.riempi(c, 8., tema.superficie.alfa(0.8));
            ui.t.bordo(c, 8., 1., velina);
            if chi == 0 {
                let s = (alto - 10.) / 125.;
                self.figura_mouse(ui, "superlight2", c.x + 22., c.y + 5., s, [0.; 5], 1.);
                if l.si("numeri") {
                    for (i, w) in [(0., 26.), (1., 18.)] {
                        ui.t.riempi(rett(c.destra() - 40., c.cy() - 8. + i * 10., w, 5.), 2.5, forte);
                    }
                }
            } else {
                // Una tastiera in piccolo: cinque file di tasti nelle loro larghezze vere.
                let u = ((alto - 14.) / 5.).min(6.4);
                let (x0, y0) = (c.x + 8., c.cy() - u * 2.5);
                ui.t.riempi(rett(x0 - 2., y0 - 2., crate::luci::LARGA * u + 4., 5. * u + 4.), 3., ui.velina(0.1));
                for k in crate::luci::tasti() {
                    ui.t.riempi(rett(x0 + k.x * u + 0.4, y0 + k.y * u + 0.4, k.l * u - 0.8, u - 0.8), 1., tema.accento.alfa(0.6));
                }
                ui.t.riempi(rett(x0 + 13.75 * u + 0.4, y0 + u + 0.4, 0.99 * u - 0.8, 2. * u - 0.8), 1., tema.accento.alfa(0.6));
            }
            let xt = c.x + if chi == 0 { 48. } else { 20. + crate::luci::LARGA * ((alto - 14.) / 5.).min(6.4) };
            ui.t.riempi(rett(xt, c.cy() - 8., 64., 6.), 3., forte);
            ui.t.riempi(rett(xt, c.cy() + 3., 34., 7.), 3.5, tema.accento);
        }
        // La barra e i due angoli.
        let voci = l.visibili("barra");
        let n = voci.len() as f32;
        let largo = 22. * n + 8.;
        let lato = ui.sposta(id("mini barra"), l.lato(), 320.);
        let mezzo = (r.l - 28. - largo) / 2.;
        let b = rett(r.x + 14. + mezzo * (1. + lato), r.basso() - 28., largo, 18.);
        ui.t.riempi(b, 9., tema.superficie.alfa(0.9));
        ui.t.bordo(b, 9., 1., velina);
        for (i, voce) in voci.iter().enumerate() {
            ui.t.cerchio(b.x + 15. + i as f32 * 22., b.cy(), 3., if gruppo("barra").voci[*voce].0 == "home" { tema.accento } else { forte });
        }
        let (xf, xc) = (if lato < -0.5 { b.destra() + 10. } else { r.x + 14. }, if lato > 0.5 { b.x - 10. } else { r.destra() - 14. });
        for (si, x, w) in [(l.si("firma"), xf, 34.), (l.si("consumo"), xc - 44., 44.)] {
            if si {
                ui.t.riempi(rett(x, b.cy() - 3., w, 6.), 3., forte);
            }
        }
        ui.nodo(id("miniatura"), r, Ruolo::Immagine, t("layout"), Extra::default());
    }

}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn il_layout_non_perde_mai_una_pagina() {
        // Un file rovinato: nomi inventati, doppi, tutto nascosto.
        let mut l: Layout = serde_json::from_str(r#"{"Bar":"su","Cards":"x","Order":{"schede":["macro","boh","macro"],"altro":["a"]},"Hidden":["schede.pulsanti","schede.macro","profili.memoria","profili.profiliPc","profili.assegnazioni","dpi","niente"]}"#).unwrap();
        l.sana();
        assert_eq!((l.bar.as_str(), l.cards.as_str()), ("center", "normal"));
        assert_eq!(l.tutte("schede"), [2, 0, 1, 3]);
        assert_eq!(l.visibili("schede"), [0, 1, 3], "Pulsanti non si può nascondere, Macro sì");
        assert_eq!(l.visibili("profili").len(), 3, "una pagina vuota non serve a nessuno");
        assert!(!l.si("dpi") && l.si("firma"));
        // Rimettere l'ordine di fabbrica non lascia tracce nel file.
        l.ordina("schede", &[0, 1, 2, 3]);
        l.hidden.clear();
        assert_eq!(l, Layout::default());
        assert_eq!(serde_json::from_str::<Layout>("{}").unwrap(), Layout::default());
    }
}
