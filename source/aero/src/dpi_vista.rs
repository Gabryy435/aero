//! Sensibilità: sopra i cinque livelli di velocità, sotto la frequenza. Nient'altro.

use crate::app::{App, Fonte, Menu};
use crate::bozze::{Bozza, Livelli};
use crate::componenti::{LEVA, Peso};
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{con, numero, t};
use crate::motore::{Fase, MouseQ, Sessione};
use crate::mouse::vicino;
use crate::tema::{LIVELLI, Stile, TONDO, concentrico};
use crate::ui::*;

/// Scala logaritmica: 400 e 800 distano quanto 4000 e 8000.
pub fn posizione(dpis: &[u32], v: u32) -> f32 {
    let (a, b) = (dpis[0] as f32, *dpis.last().unwrap() as f32);
    if b <= a { 0. } else { ((v as f32 / a).ln() / (b / a).ln()).clamp(0., 1.) }
}
pub fn valore(dpis: &[u32], p: f32) -> u32 {
    let (a, b) = (dpis[0] as f32, *dpis.last().unwrap() as f32);
    let v = (a * (b / a).powf(p.clamp(0., 1.))).round() as u32;
    vicino(dpis, v.clamp(dpis[0], *dpis.last().unwrap())).unwrap()
}
pub fn sposta(dpis: &[u32], v: u32, passi: i32) -> u32 {
    let i = dpis.partition_point(|&x| x < v) as i64;
    dpis[(i + i64::from(passi)).clamp(0, dpis.len() as i64 - 1) as usize]
}

impl App {
    pub fn vista_sensibilita(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let m = self.mouse().unwrap().clone();
        let r = self.area(l, a);
        let largo = r.l.min(1120.);
        let r = rett(((l - largo) / 2.).round(), r.y, largo, r.a.min(720.));
        let basso = r.a < 520.;
        // Sotto la frequenza c'è una seconda riga: quella col cavo, se si guarda un profilo del mouse, e il sollevamento.
        let due = matches!(self.fonte_ora(&m), Fonte::Slot(_)) || m.ha_lod;
        let hf = match (basso, due) {
            (true, false) => 68.,
            (true, true) => 112.,
            (false, false) => 148.,
            (false, true) => 208.,
        } + if self.mostra_bhop(&m) { if basso { 44. } else { 54. } } else { 0. };
        self.pannello_dpi(ui, &m, rett(r.x, r.y, r.l, r.a - hf - 16.));
        self.pannello_frequenza(ui, &m, rett(r.x, r.basso() - hf, r.l, hf), basso);
    }


    /// Un selettore solo, con una frase che dice cosa cambia davvero.
    fn pannello_frequenza(&mut self, ui: &mut Ui, m: &MouseQ, r: Rett, basso: bool) {
        let tema = ui.tema;
        ui.t.lastra(r, TONDO, &tema);
        let f = self.fonte_ora(m);
        let ora = self.frequenza_ora(m);
        let nomi = |v: &[u8]| v.iter().map(|&c| (125u32 << c).to_string()).collect::<Vec<_>>();
        let x = r.x + 24.;
        let largo = r.l - 48.;
        let lt = ui.testo(x, r.y + if basso { 23. } else { 20. }, t("frequenza"), Stile::Titolo, tema.testo, Allinea::Inizio);
        let q = if basso { rett(x + lt + 24., r.y + 14., largo - lt - 24., 40.) } else { rett(x, r.y + 54., largo, 44.) };
        if !basso {
            // Se il mouse ne sta usando un'altra lo si dice qui, coi numeri.
            let vera = m.letto.frequenza;
            if f == Fonte::App && m.assente.is_none() && ora != vera && Self::in_sospeso(m) {
                ui.testo(r.destra() - 24., r.y + 22., &con("oraFrequenza", 125u32 << vera), Stile::Testo, tema.ambra, Allinea::Fine);
            } else {
                // Quale sia lo dice già la scelta qui sotto: in alto basta l'unità.
                ui.testo(r.destra() - 24., r.y + 22., "Hz", Stile::Testo, tema.secondario, Allinea::Fine);
            }
        }
        if let Some(i) = ui.segmenti(id("frequenza"), q, &nomi(&m.frequenze), m.frequenze.iter().position(|&c| c == ora), "Hz", false) {
            let c = m.frequenze[i];
            match f {
                Fonte::App => self.metti_sessione(Sessione { frequenza: c, ..Self::sessione(m) }),
                Fonte::Slot(n) => self.metti_bozza(n, Bozza { frequenza: c, ..m.bozza(m.slot(n).unwrap()) }),
            }
        }
        let mut y = q.basso() + if basso { 8. } else { 14. };
        if !basso {
            let nota = if m.letto.batteria.is_none() && m.collegamento == crate::mouse::Collegamento::Cavo { "freqFilo" } else { ["freqBassa", "freqGiusta", "freqAlta"][usize::from(ora >= 3) + usize::from(ora > 3)] };
            ui.testo(x, y, t(nota), Stile::Secondario, tema.secondario, Allinea::Inizio);
            y += 34.;
        }
        // Un profilo dentro il mouse ha anche la frequenza per quando è attaccato al cavo.
        if let Fonte::Slot(n) = f {
            let b = m.bozza(m.slot(n).unwrap());
            let lc = ui.testo(x, y + 10., t("conCavo"), Stile::Testo, tema.testo, Allinea::Inizio);
            let v = [0u8, 1, 2, 3];
            let x2 = if basso { q.x.max(x + lc + 24.) } else { x + lc + 24. };
            let ls = ui.larghezza_segmenti(&nomi(&v), 40.).min(x + largo - x2);
            if let Some(i) = ui.segmenti(id("frequenza cavo"), rett(x2, y, ls, 40.), &nomi(&v), v.iter().position(|&c| c == b.cavo), t("conCavo"), false) {
                self.metti_bozza(n, Bozza { cavo: v[i], ..b });
            }
        }
        if m.ha_lod {
            let nel_mouse = matches!(f, Fonte::Slot(_));
            let zona = if nel_mouse { rett(x + largo * 0.5, y, largo * 0.5, 40.) } else { rett(x, y, largo, 40.) };
            self.sollevamento(ui, m, f, zona, !nel_mouse);
            y += if basso { 44. } else { 54. };
        }
        if self.mostra_bhop(m) {
            self.riga_bhop(ui, m, rett(x, y, largo, 40.));
        }
    }

    /// Solo per i mouse che ce l'hanno, e solo quando comanda Aero: nella memoria del mouse non si scrive.
    fn mostra_bhop(&self, m: &MouseQ) -> bool {
        m.ha_bhop && !m.a_bordo() && self.fonte_ora(m) == Fonte::App
    }
    /// BHOP: uno scatto solo della rotella non conta, se non ne arriva un altro entro il tempo scelto.
    fn riga_bhop(&mut self, ui: &mut Ui, m: &MouseQ, r: Rett) {
        let (su, fermo) = (m.bhop > 0, m.assente.is_some());
        let (min, max) = crate::mouse::BHOP_TEMPI;
        if su {
            self.bhop_scelto = m.bhop;
        }
        let corsa = (r.l * 0.26).clamp(150., 260.);
        let x_leva = r.destra() - LEVA.0;
        let (x_testo, x_corsa) = (x_leva - 24., x_leva - 24. - 72. - corsa);
        let tagliato = ui.etichetta(rett(r.x, r.y, x_corsa - 20. - r.x, r.a), "BHOP", t("bhopNota"), if fermo { 0.5 } else { 1. });
        let k = id("bhop tempo");
        let mostra = match self.mano { Some((h, v)) if h == k => Self::bhop_da(v), _ => self.bhop_scelto };
        let p = |ms: u16| f32::from(ms - min) / f32::from(max - min);
        let c = ui.cursore(k, rett(x_corsa, r.cy() - 16., corsa, 32.), t("bhopTempo"), p(mostra), (mostra.into(), min.into(), max.into()), None, !su || fermo);
        ui.testo(x_testo, r.cy() - 10., &format!("{mostra} ms"), Stile::Testo, ui.tema.secondario.alfa(if su && !fermo { 1. } else { 0.5 }), Allinea::Fine);
        if let Some(v) = c.mano {
            self.mano = Some((k, v));
        }
        let nuovo = c.lascia.map(Self::bhop_da).or(c.valore.map(|v| Self::bhop_da(p((v.clamp(min.into(), max.into())) as u16)))).or((c.passi != 0).then(|| (i32::from(mostra) + 100 * c.passi.clamp(-9, 9)).clamp(min.into(), max.into()) as u16));
        if c.lascia.is_some() {
            self.mano = None;
        }
        let mut manda = nuovo.filter(|n| su && *n != m.bhop);
        if ui.interruttore(id("bhop"), x_leva, r.cy() - LEVA.1 / 2., "BHOP", su, fermo) {
            manda = Some(if su { 0 } else { self.bhop_scelto });
        }
        ui.s.nodi.last_mut().unwrap().tagliato = tagliato;
        if let Some(ms) = manda {
            if let Some(x) = self.mouse_mut() {
                x.bhop = ms;
            }
            self.chiedi(crate::motore::Comando::Bhop(m.id.clone(), ms));
        }
    }
    fn bhop_da(p: f32) -> u16 {
        let (min, max) = crate::mouse::BHOP_TEMPI;
        ((f32::from(min) + f32::from(max - min) * p.clamp(0., 1.)) / 100.).round() as u16 * 100
    }
    /// Quanto si può alzare il mouse prima che smetta di muovere il puntatore.
    fn sollevamento(&mut self, ui: &mut Ui, m: &MouseQ, f: Fonte, r: Rett, spiega: bool) {
        let ora = match f {
            Fonte::App => Self::sessione(m).lod,
            Fonte::Slot(n) => m.bozza(m.slot(n).unwrap()).lod,
        };
        let voci = ["bassa", "media", "alta"].map(|k| t(k).to_string());
        let ls = ui.larghezza_segmenti(&voci, 40.);
        let tagliato = ui.etichetta(rett(r.x, r.y, r.l - ls - 16., r.a), t("sollevamento"), if spiega { t("sollevamentoNota") } else { "" }, 1.);
        let k = id("sollevamento");
        if let Some(i) = ui.segmenti(k, rett(r.destra() - ls, r.y, ls, 40.), &voci, Some(usize::from(ora.clamp(1, 3)) - 1), t("sollevamento"), m.assente.is_some()) {
            let lod = i as u8 + 1;
            match f {
                Fonte::App => self.metti_sessione(Sessione { lod, ..Self::sessione(m) }),
                Fonte::Slot(n) => self.metti_bozza(n, Bozza { lod, ..m.bozza(m.slot(n).unwrap()) }),
            }
        }
        ui.s.nodi.last_mut().unwrap().tagliato |= tagliato;
    }

    /// Una scelta fatta in Aero che il mouse non ha ancora preso, o non ha voluto.
    pub fn in_sospeso(m: &MouseQ) -> bool {
        matches!(m.fase, Fase::AttesaGhub | Fase::Fallita(_)) && m.sessione.is_some()
    }


    pub fn riga_in_uso(&self, m: &MouseQ, l: &Livelli) -> Option<usize> {
        match self.fonte_ora(m) {
            Fonte::App if m.a_bordo() => None,
            Fonte::App => {
                let dpi = Self::sessione(m).dpi;
                let ok = |i: &usize| l.enabled[*i] && u32::from(l.dpi[*i]) == dpi;
                Some(l.in_uso()).filter(ok).or_else(|| (0..5).find(ok))
            }
            Fonte::Slot(_) => Some(l.in_uso()),
        }
    }

    fn pannello_dpi(&mut self, ui: &mut Ui, m: &MouseQ, r: Rett) {
        let tema = ui.tema;
        ui.t.lastra(r, TONDO, &tema);
        let mut liv = self.livelli(m);
        let prima = liv;
        let mut usa = false;
        let in_uso = self.riga_in_uso(m, &liv);
        let basso = r.a < 360.;
        let testa = if basso { 44. } else { 78. };
        ui.testo(r.x + 24., r.y + if basso { 14. } else { 20. }, t("velocita"), Stile::Titolo, tema.testo, Allinea::Inizio);
        // Con G HUB aperto la scelta resta in attesa: lo si legge qui, dove la si è appena fatta.
        let ferma = m.fase == Fase::AttesaGhub && m.sessione.is_some() && self.fonte_ora(m) == Fonte::App;
        if ferma {
            let (y, largo) = (r.y + if basso { 17. } else { 46. }, r.l - 48. - if basso { ui.t.largo(t("velocita"), Stile::Titolo) + 24. } else { 0. });
            let k = if ui.t.largo(t("ghubAttesa"), Stile::Secondario) <= largo { "ghubAttesa" } else { "ghubAttesaCorto" };
            ui.testo(if basso { r.destra() - 24. } else { r.x + 24. }, y, t(k), Stile::Secondario, tema.ambra, if basso { Allinea::Fine } else { Allinea::Inizio });
            ui.s.nodi.last_mut().unwrap().ruolo = Ruolo::Stato;
        } else if !basso {
            let nota = if in_uso.is_none() && m.assente.is_none() { con("altroValore", numero(m.letto.x)) } else { t("velocitaNota").to_string() };
            ui.testo(r.x + 24., r.y + 46., &nota, Stile::Secondario, tema.secondario, Allinea::Inizio);
        }
        // Se si guarda un profilo dentro il mouse lo si dice qui. Se il mouse non lo sta usando si può usarlo, o tornare.
        let mut di_partenza = false;
        if let Fonte::Slot(n) = self.fonte_ora(m) {
            di_partenza = !Self::fonte_in_uso(m, Fonte::Slot(n));
            let y = r.y + if basso { 7. } else { 20. };
            let mut x = r.destra() - 20.;
            if di_partenza {
                for (k, nome, peso) in [("usa profilo", "usaProfilo", Peso::Primario), ("torna aero", "fatto", Peso::Secondario)] {
                    let lp = ui.larghezza_alto(t(nome), 32.);
                    x -= lp;
                    if ui.pulsante(id(k), rett(x, y, lp, 32.), t(nome), peso, m.assente.is_some() && k == "usa profilo") {
                        if k == "usa profilo" { self.usa_memoria(Some(n)) } else { self.fonte = None }
                    }
                    x -= 8.;
                }
            }
            let nome = Self::nome_slot(m.slot(n).unwrap());
            ui.testo(x - 6., y + 8., &con(if di_partenza { "nonUsato" } else { "nelProfilo" }, nome), Stile::Secondario, if di_partenza { tema.ambra } else { tema.accento }, Allinea::Fine);
        }
        let attesa = self.fonte_ora(m) == Fonte::App && Self::in_sospeso(m) && Self::sessione(m).dpi != m.letto.x;
        // Le righe si dividono tutta l'altezza.
        let (cima, fondo) = (r.y + testa, r.basso() - if basso { 6. } else { 14. });
        let passo = (fondo - cima) / 5.;
        let alta = (passo - 3.).min(76.);
        let x_leva = r.destra() - 28. - LEVA.0;
        let x_dpi = x_leva - 24. - 124.;
        let corsa = (r.x + 180., x_dpi - 36.);
        let (minimo, massimo) = (m.dpis[0], *m.dpis.last().unwrap());
        let in_uso_c_e = in_uso.is_some();
        for i in 0..5 {
            let q = rett(r.x + 12., cima + passo * i as f32 + (passo - alta) / 2., r.l - 24., alta);
            let nome = con("confLivello", i + 1);
            let acceso = liv.enabled[i];
            let uso = in_uso == Some(i);
            let k = idn("livello", i);
            // La parte sinistra della riga sceglie il livello in uso.
            let e = ui.tocca(k, rett(q.x, q.y, corsa.0 - q.x - 16., q.a), Ruolo::Radio, &nome, Extra { scelto: Some(uso), valore: Some(format!("{} DPI", liv.dpi[i])), spento: !acceso, ..Default::default() });
            let scelto = ui.anima(k ^ 1, if uso { 1. } else if e.sopra { 0.4 } else { 0. }, 160.);
            ui.t.riempi(q, concentrico(TONDO, 12.).min(q.a / 2.), tema.scelto().alfa(scelto * 0.85));
            let velo = if acceso { 1. } else { 0.4 };
            ui.t.cerchio(r.x + 34., q.cy(), 5., LIVELLI[i].alfa(velo));
            ui.t.testo(&(i + 1).to_string(), r.x + 50., q.cy() - 13., Stile::Nome, tema.testo.alfa(velo), Allinea::Inizio);
            // "In uso" si scrive solo dove è vero: il livello scelto può essere ancora in attesa.
            let vero = attesa && m.letto.x == u32::from(liv.dpi[i]);
            let detto = if uso && di_partenza { Some(("diPartenza", tema.secondario)) } else if uso && attesa { Some(("inAttesa", tema.ambra)) } else if uso || vero { Some(("inUso", tema.accento.verso(tema.testo, if ui.t.di_vetro(crate::gfx::V_PANNELLI) { 0.35 * (1. - (ui.t.opaco / 0.2).min(1.)) } else { 0. }))) } else { None };
            if let Some((nome, c)) = detto {
                let p = ui.t.impagina(t(nome), Stile::Secondario, Some(corsa.0 - r.x - 70. - 18.), 1);
                ui.t.disegna(&p, r.x + 70., q.cy() - 7., c);
                ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
            }
            ui.anello(k, rett(q.x + 4., q.y + 4., corsa.0 - q.x - 24., q.a - 8.), 12.);
            if e.clic {
                liv.stage = i as u8;
                usa = true;
            }
            // Le azioni rare stanno nel clic destro e nei tre puntini, che escono solo quando si è su questa riga.
            if e.destro {
                self.apri_menu(ui, Menu::Livello(i), rett(q.x, q.y, 0., q.a), None);
            }
            if let Some(tasto) = ui.tasto(k)
                && matches!(tasto.vk, tasti::SU | tasti::GIU)
            {
                let giu = tasto.vk == tasti::GIU;
                let altri: Vec<usize> = if giu { (i + 1..5).collect() } else { (0..i).rev().collect() };
                if let Some(j) = altri.into_iter().find(|&j| liv.enabled[j]) {
                    liv.stage = j as u8;
                    usa = true;
                    ui.s.fuoco = Some(idn("livello", j));
                }
                ui.consuma();
            }

            // Una riga sola guida l'occhio, quella in uso; le altre si accendono quando ci si passa sopra.
            let su = ui.s.mouse;
            let piena = ui.anima(k ^ 5, f32::from(uso || !in_uso_c_e || q.contiene(su.0, su.1) || ui.s.fuoco == Some(idn("cursore dpi", i)) || ui.s.fuoco == Some(idn("leva dpi", i))), 160.);
            let tenue = tema.accento.verso(tema.superficie, 0.5 * (1. - piena));
            let (kp, rp) = (idn("altro livello", i), rett(corsa.1 + 2., q.cy() - 16., 32., 32.));
            let puntini = matches!(self.menu, Some((Menu::Livello(j), r)) if j == i && r.l > 0.);
            let vedo = ui.anima(kp ^ 9, f32::from(puntini || q.contiene(su.0, su.1) || (ui.s.fuoco_visibile && ui.s.fuoco == Some(kp))), 120.);
            ui.t.velo(rp, vedo);
            if ui.icona_pulsante(kp, rp, crate::disegno::Icona::Punti, &con("altro", i + 1), Some(puntini)) {
                self.apri_menu(ui, Menu::Livello(i), rp, None);
            }
            ui.t.fine_velo();
            let kc = idn("cursore dpi", i);
            let dpi = u32::from(liv.dpi[i]);
            let p = posizione(&m.dpis, dpi);
            let c = ui.cursore(kc, rett(corsa.0, q.cy() - 16., corsa.1 - corsa.0, 32.), &format!("{nome}, DPI"), p, (dpi.into(), minimo.into(), massimo.into()), Some(tenue), !acceso);
            let mut nuovo = dpi;
            if let Some(v) = c.mano {
                self.mano = Some((kc, v));
            }
            if let Some(v) = c.lascia {
                self.mano = None;
                nuovo = valore(&m.dpis, v);
            }
            if c.passi != 0 {
                nuovo = sposta(&m.dpis, dpi, c.passi);
            }
            if let Some(v) = c.valore {
                nuovo = vicino(&m.dpis, (v.max(0.) as u32).clamp(minimo, massimo)).unwrap();
            }
            if ui.s.fuoco == Some(kc) && (ui.premuto(tasti::CANC) || ui.premuto(tasti::INDIETRO)) {
                ui.consuma();
                liv.enabled[i] = false;
            }
            let mostra = match self.mano {
                Some((k, v)) if k == kc => valore(&m.dpis, v),
                _ => dpi,
            };
            let hc = (alta - 4.).clamp(32., 40.);
            if let Some(v) = self.casella_dpi(ui, idn("numero dpi", i), rett(x_dpi, q.cy() - hc / 2., 124., hc), &nome, mostra, &m.dpis, !acceso) {
                nuovo = v;
            }
            if nuovo != dpi {
                liv.dpi[i] = nuovo as u16;
            }
            if ui.interruttore(idn("leva dpi", i), x_leva, q.cy() - LEVA.1 / 2., &format!("{nome}, {}", t("attivo").to_lowercase()), acceso, false) {
                liv.enabled[i] = !acceso;
            }
        }
        if liv != prima || usa {
            self.prova_livelli(ui, liv, prima, usa);
        }
    }

    /// Un livello in uso non si spegne: si passa prima a un altro, se esiste.
    pub fn prova_livelli(&mut self, ui: &mut Ui, mut l: Livelli, prima: Livelli, usa: bool) {
        if !l.enabled[l.in_uso()] {
            if l.stage == prima.stage && l.accesi() > 0 {
                let i = l.in_uso();
                let vicini = (0..5).filter(|&j| l.enabled[j]).min_by_key(|&j| j.abs_diff(i)).unwrap();
                l.stage = vicini as u8;
            } else {
                self.avvisa(ui.s.ora, crate::lingue::errore("ultimoLivello"), true);
                return;
            }
        }
        self.metti_livelli(l, usa);
    }

    fn casella_dpi(&mut self, ui: &mut Ui, k: Id, r: Rett, nome: &str, valore: u32, dpis: &[u32], spento: bool) -> Option<u32> {
        self.casella_numero(ui, k, r, nome, "DPI", valore, dpis, spento)
    }
    /// Un numero con la sua unità, da scrivere o da ritoccare con le frecce. Vale quello più vicino fra i possibili.
    #[allow(clippy::too_many_arguments)]
    pub fn casella_numero(&mut self, ui: &mut Ui, k: Id, r: Rett, nome: &str, unita: &str, valore: u32, dpis: &[u32], spento: bool) -> Option<u32> {
        let lungo = unita == "DPI";
        let tema = ui.tema;
        ui.casella(k, r, spento);
        let fuoco = ui.s.fuoco == Some(k);
        ui.t.testo(unita, r.destra() - if lungo { 18. } else { 14. }, r.cy() - 8., Stile::Secondario, tema.secondario.alfa(if spento { 0.45 } else { 1. }), Allinea::Fine);
        let mut testo = match &self.scrive {
            Some((q, t)) if *q == k => t.clone(),
            _ if fuoco => valore.to_string(),
            _ => numero(valore),
        };
        let e = ui.campo(k, r, &mut testo, &Campo { nome: &format!("{nome}, {unita}"), massimo: if lungo { 5 } else { 3 }, solo_cifre: true, bordo_x: if lungo { 18. } else { 14. }, bordo_dx: if lungo { 46. } else { 34. }, spento, stile: Stile::Titolo, colore: spento.then(|| tema.testo.alfa(0.45)), ..Default::default() });
        if e.fuoco {
            self.scrive = Some((k, testo.clone()));
        }
        // Le frecce ritoccano il numero senza uscire dalla casella.
        if let Some(t) = ui.tasto(k)
            && matches!(t.vk, tasti::SU | tasti::GIU)
        {
            ui.consuma();
            let v = sposta(dpis, testo.parse().unwrap_or(valore), if t.vk == tasti::SU { 1 } else { -1 });
            self.scrive = Some((k, v.to_string()));
            return Some(v);
        }
        if e.annulla {
            self.scrive = Some((k, valore.to_string()));
            ui.s.fuoco = None;
            return None;
        }
        if e.invio || e.esce {
            if e.esce {
                self.scrive = None;
            }
            let v = testo.parse::<u32>().ok()?.clamp(dpis[0], *dpis.last().unwrap());
            let v = vicino(dpis, v)?;
            if e.invio {
                self.scrive = Some((k, v.to_string()));
            }
            return Some(v);
        }
        None
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    fn dpis() -> Vec<u32> {
        (0..4391).map(|i| 100 + i * 10).collect()
    }
    #[test]
    fn scala_del_cursore() {
        let d = dpis();
        assert_eq!((posizione(&d, 100), posizione(&d, 44000)), (0., 1.));
        assert!((posizione(&d, 1230) - 0.4123).abs() < 0.001);
        for v in [100, 800, 1230, 3200, 20000, 44000] {
            assert_eq!(valore(&d, posizione(&d, v)), v);
        }
        assert_eq!((sposta(&d, 1230, 1), sposta(&d, 1230, -10), sposta(&d, 100, -1), sposta(&d, 1230, 100_000)), (1240, 1130, 100, 44000));
    }
}
