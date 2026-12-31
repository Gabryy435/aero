//! La tavolozza: tutto lo spettro in un pannello di vetro. Mentre si trascina cambia l'anteprima,
//! la tastiera riceve il colore quando si lascia.

use crate::app::{App, Sezione};
use crate::gfx::{Rett, rett};
use crate::lingue::t;
use crate::tema::{Colore, MARGINE};
use crate::ui::*;

const BIANCO: Colore = Colore::hex(0xffffff);

/// Tinta, intensità e luce, tutte da 0 a 1.
pub fn in_hsv(c: u32) -> [f32; 3] {
    let [r, g, b, _] = Colore::hex(c).0;
    let (su, giu) = (r.max(g).max(b), r.min(g).min(b));
    let d = su - giu;
    let h = if d <= 0. { 0. } else if su == r { ((g - b) / d).rem_euclid(6.) } else if su == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
    [h / 6., if su <= 0. { 0. } else { d / su }, su]
}
pub fn da_hsv([h, s, v]: [f32; 3]) -> u32 {
    let c = |n: f32| {
        let k = (n + h * 6.).rem_euclid(6.);
        ((v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u32
    };
    c(5.) << 16 | c(3.) << 8 | c(1.)
}

impl App {
    pub fn colore_scelto(&self) -> u32 {
        let c = &self.quadro_luci;
        c.colori.get(self.slot_colore).copied().unwrap_or(c.fondo)
    }
    /// `finito` vuol dire che la mano ha lasciato: solo allora il colore parte verso la tastiera.
    pub fn scegli_colore(&mut self, n: u32, finito: bool) {
        let z = &mut self.quadro_luci;
        *z.colori.get_mut(self.slot_colore).unwrap_or(&mut z.fondo) = n;
        z.toccata = true;
        if finito {
            self.manda_luci(false);
        }
    }

    /// Le icone per lo stile personale, in una griglia: una scelta e si chiude.
    pub fn menu_icone(&mut self, ui: &mut Ui, l: f32, a: f32, anc: Rett, o: f32) -> Rett {
        use crate::tema::ICONE_MIE;
        let tema = ui.tema;
        let (colonne, cella) = (5usize, 44.);
        let righe = ICONE_MIE.len().div_ceil(colonne);
        let (largo, alto) = (colonne as f32 * cella + 20., righe as f32 * cella + 20.);
        let x = anc.x.clamp(MARGINE, (l - MARGINE - largo).max(MARGINE));
        let y = if anc.basso() + 8. + alto <= a - 16. { anc.basso() + 8. } else { (anc.y - 8. - alto).max(16.) };
        let r = rett(x, y, largo, alto);
        self.esce(ui, anc, r, 22., o);
        ui.nodo(id("icone"), r, Ruolo::Finestra, t("iconaStile"), Extra::default());
        let ora = ICONE_MIE.iter().position(|i| i.0 == self.pref.custom_icon).unwrap_or(0);
        let mut scelta = None;
        for (i, (nome, icona)) in ICONE_MIE.iter().enumerate() {
            let q = rett(r.x + 10. + (i % colonne) as f32 * cella, r.y + 10. + (i / colonne) as f32 * cella, cella, cella).stringi(3.);
            let k = idn("icona mia", i);
            let e = ui.tocca(k, q, Ruolo::Radio, nome, Extra { scelto: Some(i == ora), ..Default::default() });
            let caldo = ui.anima(k ^ 1, f32::from(e.sopra), 100.);
            let su = ui.anima(k ^ 2, f32::from(i == ora), 160.);
            ui.t.riempi(q, q.a / 2., ui.velina(0.1 * caldo).verso(tema.scelto(), su));
            ui.t.icona(*icona, q.cx() - 10., q.cy() - 10., tema.testo.verso(tema.accento, su));
            ui.anello(k, q, q.a / 2.);
            if let Some(j) = ui.frecce_griglia(k, i, ICONE_MIE.len(), colonne) {
                ui.s.fuoco = Some(idn("icona mia", j));
            }
            if e.clic {
                scelta = Some(i);
            }
        }
        ui.t.fine_velo();
        if let Some(i) = scelta {
            self.pref.custom_icon = ICONE_MIE[i].0.into();
            self.cambia_pref(|_| {});
            // Il segno in basso a sinistra si ridisegna da capo, come quando cambia lo stile.
            ui.ferma(id("firma"), 0.);
            self.chiudi_menu(ui);
        }
        r
    }

    pub fn menu_colore(&mut self, ui: &mut Ui, l: f32, a: f32, anc: Rett, o: f32) -> Rett {
        if self.sezione != Sezione::Tastiera {
            self.menu = None;
            return anc;
        }
        let (largo, alto) = (288., 288.);
        let x = (anc.destra() - largo).clamp(MARGINE, (l - MARGINE - largo).max(MARGINE));
        let y = if anc.basso() + 8. + alto <= a - 16. { anc.basso() + 8. } else { (anc.y - 8. - alto).max(16.) };
        let r = rett(x, y - 4. * (1. - o), largo, alto);
        self.esce(ui, anc, r, 22., o);
        ui.nodo(id("tavolozza"), r, Ruolo::Finestra, t("tavolozza"), Extra::default());

        let ora = self.colore_scelto();
        if self.tavolozza.0 != ora {
            // Un grigio non ha tinta: resta quella di prima, così la barra non salta.
            let [h, s, v] = in_hsv(ora);
            self.tavolozza = (ora, [if s > 0. { h } else { self.tavolozza.1[0] }, s, v]);
        }
        let mut c = self.tavolozza.1;
        let mut finito = false;
        let mut mosso = false;

        // Il campo: a destra più intenso, in alto più luminoso.
        let q = rett(r.x + 16., r.y + 16., largo - 32., 160.);
        let k = id("campo colore");
        let e = ui.tocca(k, q, Ruolo::Cursore, t("tavolozza"), Extra { numero: Some((f64::from(c[1] * 100.).round(), 0., 100.)), valore: Some(format!("#{ora:06X}")), ..Default::default() });
        if e.premuto || e.trascina || e.rilascio {
            (c[1], c[2]) = (((ui.s.mouse.0 - q.x) / q.l).clamp(0., 1.), 1. - ((ui.s.mouse.1 - q.y) / q.a).clamp(0., 1.));
            (mosso, finito) = (true, e.rilascio);
        }
        if let Some(t) = ui.tasto(k) {
            let (ds, dv) = match t.vk { tasti::SINISTRA => (-0.02, 0.), tasti::DESTRA => (0.02, 0.), tasti::SU => (0., 0.02), tasti::GIU => (0., -0.02), _ => (0., 0.) };
            if (ds, dv) != (0., 0.) {
                (c[1], c[2], mosso, finito) = ((c[1] + ds).clamp(0., 1.), (c[2] + dv).clamp(0., 1.), true, true);
                ui.consuma();
            }
        }
        // La barra delle tinte.
        let b = rett(q.x, q.basso() + 16., q.l, 16.);
        let kb = id("barra tinte");
        let e = ui.tocca(kb, b.stringi(-8.), Ruolo::Cursore, t("tonalita"), Extra { numero: Some((f64::from(c[0] * 360.).round(), 0., 360.)), ..Default::default() });
        if e.premuto || e.trascina || e.rilascio {
            c[0] = ((ui.s.mouse.0 - b.x - 8.) / (b.l - 16.)).clamp(0., 0.9999);
            (mosso, finito) = (true, e.rilascio);
        }
        if let Some(t) = ui.tasto(kb) {
            let d = match t.vk { tasti::SINISTRA | tasti::GIU => -1., tasti::DESTRA | tasti::SU => 1., _ => 0. };
            if d != 0. {
                (c[0], mosso, finito) = ((c[0] + d / 120.).clamp(0., 0.9999), true, true);
                ui.consuma();
            }
        }
        if mosso {
            let n = da_hsv(c);
            self.tavolozza = (n, c);
            self.scrive = None;
            self.scegli_colore(n, finito);
        }

        let ora = self.colore_scelto();
        let piena = Colore::hex(da_hsv([c[0], 1., 1.]));
        ui.t.riempi(q, 14., piena);
        ui.t.sfumato(q, 14., (q.x, 0.), (q.destra(), 0.), &[(0., BIANCO), (1., BIANCO.alfa(0.))]);
        ui.t.sfumato(q, 14., (0., q.y), (0., q.basso()), &[(0., Colore::hex(0).alfa(0.)), (1., Colore::hex(0))]);
        ui.t.bordo(q, 14., 1., ui.velina(0.18));
        let ruota: [(f32, Colore); 7] = std::array::from_fn(|i| (i as f32 / 6., Colore::hex(da_hsv([i as f32 / 6., 1., 1.]))));
        ui.t.sfumato(b, 8., (b.x + 8., 0.), (b.destra() - 8., 0.), &ruota);
        ui.anello(k, q, 14.);
        ui.anello(kb, b, 8.);
        let pomello = |ui: &mut Ui, k: Id, x: f32, y: f32, v: Colore| {
            let p = ui.molla(k ^ 5, if ui.s.attivo == Some(k) { 1. } else { 0. }, 460., 25.).0;
            let g = 10. + 3. * p;
            ui.t.cerchio(x, y + 1., g + 1.5, Colore::hex(0).alfa(0.28));
            ui.t.cerchio(x, y, g, BIANCO);
            ui.t.cerchio(x, y, g - 3., v);
        };
        pomello(ui, k, (q.x + c[1] * q.l).clamp(q.x + 6., q.destra() - 6.), (q.basso() - c[2] * q.a).clamp(q.y + 6., q.basso() - 6.), Colore::hex(ora));
        pomello(ui, kb, b.x + 8. + c[0] * (b.l - 16.), b.cy(), piena);

        // Chi ha già un codice lo scrive qui.
        let rh = rett(q.x, b.basso() + 18., q.l, 40.);
        let kh = id("colore esatto");
        ui.casella(kh, rh, false);
        ui.t.cerchio(rh.x + 22., rh.cy(), 9., Colore::hex(ora));
        ui.t.anello_sottile(rh.x + 22., rh.cy(), 9., 1., ui.velina(0.3));
        let mut v = match &self.scrive {
            Some((q, t)) if *q == kh => t.clone(),
            _ => format!("#{ora:06X}"),
        };
        let e = ui.campo(kh, rh, &mut v, &Campo { nome: t("codiceColore"), massimo: 7, bordo_x: 42., ..Default::default() });
        if e.fuoco {
            self.scrive = Some((kh, v.clone()));
        }
        if e.invio || e.esce {
            if e.esce {
                self.scrive = None;
            }
            let h = v.trim().trim_start_matches('#');
            match u32::from_str_radix(h, 16) {
                Ok(n) if h.len() == 6 => {
                    if n != ora {
                        self.scegli_colore(n, true);
                    }
                }
                _ if e.invio => self.avvisa(ui.s.ora, t("keyboard.invalidValues"), true),
                _ => {}
            }
        }
        ui.t.fine_velo();
        r
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn ogni_colore_torna_uguale() {
        for c in [0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xf691cf, 0xffdf65, 0x123456, 0x808080, 0x4400ff] {
            assert_eq!(da_hsv(in_hsv(c)), c, "{c:06X}");
        }
    }
}
