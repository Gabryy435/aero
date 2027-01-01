//! La scheda madre ASUS: com'è, l'energia di Windows e le ventole.

use crate::app::{App, Effetto, Sezione};
use crate::componenti::Peso;
use crate::disegno::Icona;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{con, t};
use crate::sistema::testo_di_registro;
use crate::tema::{Colore, Stile, TONDO, TONDO_GRUPPO, concentrico};
use crate::ui::*;
use crate::ventole::{Curva, GRADI, Lavoro, MINIMO, adatta, curva_da, e_fissa, fissa, sicura, sposta_punto};
use windows::core::GUID;

#[derive(Clone, Debug, PartialEq)]
pub struct Scheda {
    pub nome: String,
    pub bios: String,
}
impl Scheda {
    /// Solo le schede ASUS: per le altre Aero non ha niente da mostrare.
    pub fn di_questo_pc() -> Option<Self> {
        let leggi = |n: &str| testo_di_registro(r"HARDWARE\DESCRIPTION\System\BIOS", n).map(|t| t.trim().to_string());
        Self::da(&leggi("BaseBoardManufacturer")?, leggi("BaseBoardProduct")?, &leggi("BIOSVersion")?, &leggi("BIOSReleaseDate").unwrap_or_default())
    }
    fn da(chi: &str, nome: String, versione: &str, data: &str) -> Option<Self> {
        if !chi.to_uppercase().contains("ASUS") || nome.is_empty() {
            return None;
        }
        // Il BIOS scrive mese/giorno/anno: così si legge uguale in ogni lingua.
        let p: Vec<&str> = data.split('/').collect();
        let data = if let [m, g, a] = p[..] { format!(" · {a}-{m}-{g}") } else { String::new() };
        Some(Self { nome, bios: format!("BIOS {versione}{data}") })
    }
    /// La pagina di assistenza di questa scheda. Nel nome restano solo lettere, numeri e trattini.
    pub fn sito(&self) -> String {
        let n: String = self.nome.to_lowercase().chars().map(|c| match c { ' ' => "%20".into(), c if c.is_ascii_alphanumeric() || c == '-' => c.to_string(), _ => String::new() }).collect();
        format!("https://www.asus.com/supportonly/{n}/helpdesk_bios/")
    }
}

/// Le tre combinazioni di Windows, uguali su ogni PC.
pub const ENERGIA: [(GUID, &str); 3] = [
    (GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a), "eRisparmio"),
    (GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e), "eBilanciata"),
    (GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c), "ePrestazioni"),
];
/// Quali ci sono qui, e quale è accesa (nessuna se ne è accesa un'altra, fatta da chi usa il PC).
pub fn energia() -> (Vec<usize>, Option<usize>) {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::System::Power::{PowerGetActiveScheme, PowerReadFriendlyName};
    unsafe {
        let ci_sono = (0..ENERGIA.len()).filter(|i| {
            let mut n = 0;
            PowerReadFriendlyName(None, Some(&ENERGIA[*i].0), None, None, None, &mut n).is_ok() && n > 2
        }).collect();
        let mut p = std::ptr::null_mut();
        let ora = (PowerGetActiveScheme(None, &mut p).is_ok() && !p.is_null()).then(|| {
            let g = *p;
            let _ = LocalFree(Some(HLOCAL(p.cast())));
            g
        });
        (ci_sono, ENERGIA.iter().position(|e| Some(e.0) == ora))
    }
}
pub fn metti_energia(i: usize) -> bool {
    unsafe { windows::Win32::System::Power::PowerSetActiveScheme(None, Some(&ENERGIA[i].0)) }.is_ok()
}

const RIGA: f32 = 64.;
/// I gradi e le velocità che il grafico mostra: un po' più in là di dove arrivano i punti.
const ASSE_X: (f32, f32) = (15., 80.);
const ASSE_Y: (f32, f32) = (0., 100.);

impl App {
    fn guarda_energia(&mut self, ora: f64) {
        if ora - self.energia.2 > 3000. {
            let (ci_sono, adesso) = energia();
            self.energia = (ci_sono, adesso, ora);
        }
    }

    /// La scheda nella Home, come ogni altro dispositivo.
    pub fn scheda_asus(&mut self, ui: &mut Ui, r: Rett) {
        let Some(s) = self.scheda.clone() else { return };
        self.guarda_energia(ui.s.ora);
        let tema = ui.tema;
        let q = rett(r.x + 12., r.y + 12., self.largo_quadro, r.a - 24.);
        let (q, x, y) = self.scheda(ui, r, q, "ASUS", &s.nome, t("connessa"), true);
        disegno_scheda(ui, q.cx(), q.cy(), (q.a - 24.) / 124.);
        let lp = ui.larghezza_pulsante(t("ventole")) + 26.;
        if ui.pulsante_con(id("apri scheda"), rett(x, y, lp, 40.), t("ventole"), Some(Icona::Matita), Peso::Primario, false) {
            self.vai(Sezione::Scheda);
        }
        let dati = self.largo_dati(r);
        let ls = ui.larghezza_pulsante(t("paginaAsus"));
        if x + lp + 8. + ls < r.destra() - 12. - dati && ui.pulsante(id("pagina asus"), rett(x + lp + 8., y, ls, 40.), t("paginaAsus"), Peso::Secondario, false) {
            self.effetti.push(Effetto::SitoAsus);
        }
        if dati == 0. {
            return;
        }
        let d = rett(r.destra() - 12. - dati, r.y + 12., dati, r.a - 24.);
        ui.t.lastrina(d, concentrico(TONDO, 12.), &tema);
        let (c1, c2) = (d.y + d.a * 0.27, d.y + d.a * 0.75);
        let (versione, data) = s.bios.strip_prefix("BIOS ").unwrap_or(&s.bios).split_once(" · ").unwrap_or((&s.bios, ""));
        Self::dato(ui, d.x + 18., c1, "BIOS", versione, tema.testo);
        if !data.is_empty() {
            ui.testo(d.destra() - 18., c1 - 1., data, Stile::Secondario, tema.secondario, Allinea::Fine);
        }
        ui.filo(d.x + 18., d.cy(), d.l - 36.);
        Self::dato(ui, d.x + 18., c2, t("energia"), self.energia.1.map_or(t("energiaMia"), |i| t(ENERGIA[i].1)), tema.testo);
    }

    pub fn vista_scheda(&mut self, ui: &mut Ui, l: f32, a: f32) {
        self.guarda_energia(ui.s.ora);
        let r = self.area(l, a);
        let largo = r.l.min(1120.);
        let area = rett(((l - largo) / 2.).round(), r.y, largo, r.a);
        self.scorrevole(ui, area, |io, ui, q| {
            let tema = ui.tema;
            let piani = io.energia.0.clone();
            let sotto = if piani.len() > 1 { RIGA + 12. + 16. } else { 0. };
            let g = rett(q.x, q.y, q.l, (area.a - sotto).max(430.));
            ui.t.lastra(g, TONDO, &tema);
            io.riquadro_ventole(ui, rett(g.x + 24., g.y + 20., g.l - 48., g.a - 36.));
            if sotto == 0. {
                return g.basso();
            }
            let r = rett(q.x, g.basso() + 16., q.l, RIGA + 12.);
            ui.t.lastra(r, TONDO, &tema);
            let q = rett(r.x + 24., r.y + 6., r.l - 48., RIGA);
            let voci: Vec<String> = piani.iter().map(|&i| t(ENERGIA[i].1).into()).collect();
            let ls = ui.larghezza_segmenti(&voci, 40.);
            ui.etichetta(rett(q.x, q.y, q.l - ls - 16., q.a), t("energia"), t(if io.energia.1.is_some() { "energiaNota" } else { "energiaAltra" }), 1.);
            if let Some(i) = ui.segmenti(id("energia"), rett(q.destra() - ls, q.cy() - 20., ls, 40.), &voci, piani.iter().position(|p| Some(*p) == io.energia.1), t("energia"), false) {
                io.energia.1 = Some(piani[i]);
                io.effetti.push(Effetto::Energia(piani[i]));
            }
            r.basso()
        });
    }

    fn nome_ventola(tipo: u8) -> String {
        if tipo == 0 { t("vProcessore").into() } else { con("vCase", tipo) }
    }

    /// Le ventole, una alla volta: chi decide, la curva da trascinare e gli stessi numeri da scrivere.
    fn riquadro_ventole(&mut self, ui: &mut Ui, r: Rett) {
        let tema = ui.tema;
        let v = self.ventole.clone();
        let occupata = v.in_corso.is_some();
        // Il grafico: a sinistra le velocità, sotto i gradi.
        let g = rett(r.x + 44., r.y + 64., r.l - 52., r.a - 64. - 30. - 62. - 30.);
        let px = |t: f32| g.x + (t - ASSE_X.0) / (ASSE_X.1 - ASSE_X.0) * g.l;
        let py = |d: f32| g.basso() - (d - ASSE_Y.0) / (ASSE_Y.1 - ASSE_Y.0) * g.a;
        let Some(f) = v.ventole.iter().find(|f| f.tipo == self.ventola_qui).or(v.ventole.first()).cloned() else {
            // Prima del permesso si vede già che cosa si potrà fare, spento.
            ui.t.velo(r.stringi(-8.), 0.4);
            griglia(ui, g, px, py);
            linea_curva(ui, &curva_da(35), px, py, tema.secondario);
            ui.t.fine_velo();
            let lp = ui.larghezza_alto(t("ventoleApri"), 48.) + 24.;
            let nota = if occupata { t("attesaPermesso") } else { v.errore.as_deref().map_or(t("ventoleNota"), t) };
            let p = ui.t.impagina(nota, Stile::Testo, Some((r.l - 80.).min(460.)), 3);
            // Una scheda mai vista: ciò che ha risposto si può copiare e mandare a chi fa Aero.
            let dettagli = if occupata { "" } else { v.dettagli.trim() };
            let sotto = if dettagli.is_empty() { 0. } else { 16. + 40. };
            let alto = 48. + 16. + p.a + sotto + 48.;
            let m = rett(r.cx() - (p.l.max(lp) + 64.) / 2., g.cy() - alto / 2., p.l.max(lp) + 64., alto);
            ui.t.riempi(m, TONDO_GRUPPO, tema.superficie);
            ui.t.bordo(m, TONDO_GRUPPO, 1., ui.velina(0.12));
            if ui.pulsante(id("apri ventole"), rett((r.cx() - lp / 2.).round(), m.y + 24., lp, 48.), t("ventoleApri"), Peso::Primario, occupata) {
                self.chiedi_ventole(Lavoro::Apri);
            }
            ui.paragrafo(rett(r.cx() - p.l / 2. - 2., m.y + 24. + 48. + 16., p.l + 4., 0.), nota, Stile::Testo, tema.secondario, 3, Allinea::Centro);
            if sotto > 0. {
                let lc = ui.larghezza_pulsante(t("vDettagli"));
                if ui.pulsante(id("dettagli ventole"), rett((r.cx() - lc / 2.).round(), m.basso() - 24. - 40., lc, 40.), t("vDettagli"), Peso::Secondario, false) {
                    self.copia_dettagli(dettagli);
                }
            }
            return;
        };
        self.ventola_qui = f.tipo;
        let voci: Vec<String> = v.ventole.iter().map(|f| Self::nome_ventola(f.tipo)).collect();
        let lv = ui.larghezza_segmenti(&voci, 40.);
        if let Some(i) = ui.segmenti(id("quale ventola"), rett(r.x, r.y, lv, 40.), &voci, v.ventole.iter().position(|x| x.tipo == f.tipo), t("ventole"), false) {
            self.ventola_qui = v.ventole[i].tipo;
            self.curva_mano = None;
        }
        let ferma = f.nostra && f.curva.is_some_and(|c| e_fissa(f.tipo, &c));
        let modi: Vec<String> = ["BIOS", t("vCurva"), t("vFissa")].map(String::from).into();
        let lm = ui.larghezza_segmenti(&modi, 40.);
        let modo = if !f.nostra { 0 } else if ferma { 2 } else { 1 };
        if let Some(i) = ui.segmenti(id("modo ventola"), rett(r.destra() - lm, r.y, lm, 40.), &modi, Some(modo), t("vChi"), occupata) {
            let ora = f.curva.filter(|c| sicura(f.tipo, c));
            match i {
                0 => self.chiedi_ventole(Lavoro::Rimetti(f.tipo)),
                // Torna la curva disegnata l'ultima volta; se non c'è, una da cui partire.
                1 => self.metti_curva(f.tipo, self.pref.fan_curve.get(&f.tipo).copied().filter(|c| sicura(f.tipo, c) && !e_fissa(f.tipo, c)).unwrap_or(curva_da(40))),
                _ => self.metti_curva(f.tipo, fissa(f.tipo, ora.map_or(50, |c| c[3]))),
            }
            return;
        }

        griglia(ui, g, px, py);
        let in_mano = self.curva_mano.filter(|m| m.0 == f.tipo);
        let curva = in_mano.map(|m| m.2).or(f.curva).filter(|_| f.nostra);
        let Some(c) = curva else {
            // La scheda non dice che curva usa il BIOS: disegnarne una sarebbe inventarla.
            ui.testo(g.cx(), g.cy() - 24., &con("vBios", &f.profilo), Stile::Titolo, tema.testo, Allinea::Centro);
            ui.testo(g.cx(), g.cy() + 4., t("vBiosNota"), Stile::Testo, tema.secondario, Allinea::Centro);
            self.nota_ventole(ui, r, &v, &f);
            return;
        };
        // Lo spostamento si vede scivolare solo quando non c'è una mano: sotto la mano segue uno a uno.
        let mut vista = c.map(f32::from);
        for (i, x) in vista.iter_mut().enumerate() {
            let k = idn("curva ventola", i);
            if in_mano.is_some() { ui.ferma(k, *x) } else { *x = ui.sposta(k, *x, 220.) }
        }
        linea_vista(ui, &vista, px, py, tema.accento);
        let mut nuova = None;
        // I punti.
        for i in 0..3 {
            if ferma && i != 1 {
                continue;
            }
            let (gradi, velocita) = (c[2 * i], c[2 * i + 1]);
            let (x, y) = (if ferma { g.cx() } else { px(vista[2 * i]) }, py(vista[2 * i + 1]));
            let k = idn("punto ventola", i);
            let bloccato = f.tipo == 0 && i == 2;
            let nome = if ferma { t("vFissa").to_string() } else { con("vPunto", i + 1) };
            let e = ui.tocca(k, rett(x - 20., y - 20., 40., 40.), Ruolo::Cursore, &nome, Extra { numero: Some((velocita.into(), MINIMO.into(), 100.)), valore: Some(format!("{velocita}%, {gradi} °C")), spento: occupata, ..Default::default() });
            let (mx, my) = ui.s.mouse;
            if e.premuto {
                self.presa_punto = (mx - x, my - y);
                self.curva_mano = Some((f.tipo, c, c));
            }
            if (e.trascina || e.rilascio) && let Some((_, base, mano)) = &mut self.curva_mano {
                let (x, y) = (mx - self.presa_punto.0, my - self.presa_punto.1);
                let gr = (ASSE_X.0 + (x - g.x) / g.l * (ASSE_X.1 - ASSE_X.0)).round() as i32;
                let ve = (ASSE_Y.0 + (g.basso() - y) / g.a * (ASSE_Y.1 - ASSE_Y.0)).round() as i32;
                *mano = if ferma { fissa(f.tipo, ve.clamp(MINIMO.into(), 100) as u8) } else { sposta_punto(f.tipo, base, i, gr, ve) };
                ui.s.ridisegna = true;
            }
            if e.rilascio && let Some((_, base, mano)) = self.curva_mano.take() {
                nuova = (mano != base).then_some(mano);
            }
            // Dalla tastiera: su e giù la velocità, destra e sinistra i gradi. Con Maiusc di cinque in cinque.
            if let Some(t) = ui.tasto(k) {
                let n = if t.maiusc { 5 } else { 1 };
                let (dg, dv) = match t.vk { tasti::SU => (0, n), tasti::GIU => (0, -n), tasti::DESTRA => (n, 0), tasti::SINISTRA => (-n, 0), _ => (0, 0) };
                if (dg, dv) != (0, 0) {
                    ui.consuma();
                    let (gr, ve) = (i32::from(gradi) + dg, i32::from(velocita) + dv);
                    nuova = Some(if ferma { fissa(f.tipo, ve.clamp(MINIMO.into(), 100) as u8) } else { sposta_punto(f.tipo, &c, i, gr, ve) });
                }
            }
            let caldo = ui.anima(k ^ 1, f32::from(e.sopra || e.trascina), 120.);
            let (giu, _) = ui.molla(k ^ 2, f32::from(ui.s.attivo == Some(k)), 460., 26.);
            ui.t.cerchio(x, y, 11. + 1.5 * caldo + 2. * giu, tema.superficie);
            ui.t.cerchio(x, y, 8. + 1.5 * caldo + 2. * giu, tema.accento.alfa(if occupata { 0.5 } else { 1. }));
            if bloccato {
                // Questo si muove solo di lato: la velocità è fissa.
                ui.t.cerchio(x, y, 3., tema.superficie);
            }
            ui.anello(k, rett(x - 16., y - 16., 32., 32.), 16.);
            let scritta = if ferma { format!("{velocita}%") } else { format!("{velocita}%  {gradi} °C") };
            // Sopra il punto; in cima al grafico passa sotto.
            let largo = ui.t.largo(&scritta, Stile::Secondario);
            let (xs, ys) = (x.clamp(g.x + largo / 2. + 4., g.destra() - largo / 2. - 4.), if y - 38. < g.y { y + 18. } else { y - 36. });
            ui.t.testo(&scritta, xs, ys, Stile::Secondario, tema.testo, Allinea::Centro);
        }

        // Gli stessi numeri, da scrivere.
        let y = g.basso() + 30.;
        {
            let (percento, gradi_ok): (Vec<u32>, Vec<u32>) = ((MINIMO.into()..=100).collect(), (GRADI.0.into()..=GRADI.1.into()).collect());
            let lc = ui.larghezza_pulsante(t("vCopia"));
            let posto = (r.l - if v.ventole.len() > 1 { lc + 24. } else { 0. }) / 3.;
            for i in 0..if ferma { 1 } else { 3 } {
                let x = r.x + i as f32 * posto;
                let nome = if ferma { t("vFissa").to_string() } else { con("vPunto", i + 1) };
                ui.testo(x, y, &nome, Stile::Secondario, tema.secondario, Allinea::Inizio);
                let (gr, ve) = (u32::from(c[2 * i]), u32::from(c[2 * i + 1]));
                let lb = ((posto - 24.) / 2.).min(92.);
                let mut xb = x;
                if !ferma {
                    if let Some(n) = self.casella_numero(ui, idn("gradi ventola", i), rett(xb, y + 22., lb, 36.), &nome, "°C", gr, &gradi_ok, occupata) && n != gr {
                        nuova = Some(sposta_punto(f.tipo, &c, i, n as i32, ve as i32));
                    }
                    xb += lb + 8.;
                }
                if let Some(n) = self.casella_numero(ui, idn("percento ventola", i), rett(xb, y + 22., lb, 36.), &nome, "%", ve, &percento, occupata || (f.tipo == 0 && i == 2)) && n != ve {
                    nuova = Some(if ferma { fissa(f.tipo, n as u8) } else { sposta_punto(f.tipo, &c, i, gr as i32, n as i32) });
                }
            }
            if v.ventole.len() > 1 && ui.pulsante(id("copia ventole"), rett(r.destra() - lc, y + 20., lc, 40.), t("vCopia"), Peso::Secondario, occupata) {
                for altra in v.ventole.iter().filter(|x| x.tipo != f.tipo) {
                    self.metti_curva(altra.tipo, if ferma { fissa(altra.tipo, c[1]) } else { adatta(altra.tipo, &c) });
                }
            }
        }
        if let Some(c) = nuova.filter(|n| Some(*n) != f.curva) {
            self.metti_curva(f.tipo, c);
        }
        self.nota_ventole(ui, r, &v, &f);
    }
    fn nota_ventole(&mut self, ui: &mut Ui, r: Rett, v: &crate::ventole::Quadro, f: &crate::ventole::Ventola) {
        let tema = ui.tema;
        // In fondo ciò che va saputo: cosa ha risposto la scheda, il limite del processore, perché non si vedono i giri.
        let (frase, colore) = match &v.errore {
            Some(e) => (t(e), tema.ambra),
            None if f.tipo == 0 && f.nostra => (t("vProtetto"), tema.secondario),
            None => (t("ventoleGiri"), tema.secondario),
        };
        // Se la scheda ha rifiutato, le sue risposte si possono copiare da qui.
        let dettagli = if v.errore.is_some() && v.in_corso.is_none() { v.dettagli.trim() } else { "" };
        let lc = if dettagli.is_empty() { 0. } else { ui.larghezza_pulsante(t("vDettagli")) };
        if lc > 0. && ui.pulsante(id("dettagli ventole"), rett(r.destra() - lc, r.basso() - 32., lc, 36.), t("vDettagli"), Peso::Secondario, false) {
            self.copia_dettagli(dettagli);
        }
        let p = ui.t.impagina(frase, Stile::Secondario, Some(r.l - if lc > 0. { lc + 16. } else { 0. }), 2);
        ui.t.disegna(&p, r.x, r.basso() - p.a, colore);
        ui.nodo(id("nota ventole"), rett(r.x, r.basso() - p.a, p.l.min(r.l), p.a), Ruolo::Stato, frase, Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
    }

    fn copia_dettagli(&mut self, dettagli: &str) {
        let s = self.scheda.as_ref().map_or(String::new(), |s| format!("{}, {}", s.nome, s.bios));
        self.effetti.push(Effetto::Copia(format!("Aero {}\n{s}\n{dettagli}", env!("CARGO_PKG_VERSION"))));
    }
    fn metti_curva(&mut self, tipo: u8, c: Curva) {
        // A schermo è già dove l'ha lasciata la mano; se la scheda dice altro vale ciò che dice lei.
        if let Some(f) = self.ventole.ventole.iter_mut().find(|f| f.tipo == tipo) {
            (f.curva, f.nostra) = (Some(c), true);
        }
        if !e_fissa(tipo, &c) {
            self.cambia_pref(|p| { p.fan_curve.insert(tipo, c); });
        }
        self.chiedi_ventole(Lavoro::Metti(tipo, c));
    }
    fn chiedi_ventole(&mut self, l: Lavoro) {
        self.ventole.in_corso = Some(l.clone());
        self.ventole.errore = None;
        self.effetti.push(Effetto::Ventole(l));
    }
}

fn griglia(ui: &mut Ui, g: Rett, px: impl Fn(f32) -> f32, py: impl Fn(f32) -> f32) {
    let tema = ui.tema;
    let (filo, forte) = (ui.velina(0.08), ui.velina(0.18));
    for d in [0., 25., 50., 75., 100.] {
        ui.t.linea((g.x, py(d)), (g.destra(), py(d)), 1., if d == 0. { forte } else { filo });
        ui.t.testo(&format!("{d}%"), g.x - 10., py(d) - 8., Stile::Secondario, tema.secondario, Allinea::Fine);
    }
    for t in [20., 30., 40., 50., 60., 70., 80.] {
        ui.t.linea((px(t), g.y), (px(t), g.basso()), 1., filo);
        ui.t.testo(&format!("{t} °C"), px(t).min(g.destra() - 16.), g.basso() + 6., Stile::Secondario, tema.secondario, Allinea::Centro);
    }
}
fn linea_curva(ui: &mut Ui, c: &Curva, px: impl Fn(f32) -> f32, py: impl Fn(f32) -> f32, colore: Colore) {
    linea_vista(ui, &c.map(f32::from), px, py, colore);
}
/// Prima del primo punto e dopo l'ultimo la velocità resta quella.
fn linea_vista(ui: &mut Ui, c: &[f32; 6], px: impl Fn(f32) -> f32, py: impl Fn(f32) -> f32, colore: Colore) {
    let p = [(px(ASSE_X.0), py(c[1])), (px(c[0]), py(c[1])), (px(c[2]), py(c[3])), (px(c[4]), py(c[5])), (px(ASSE_X.1), py(c[5]))];
    for w in p.windows(2) {
        ui.t.linea(w[0], w[1], 3., colore);
    }
    for q in &p[1..4] {
        ui.t.cerchio(q.0, q.1, 1.5, colore);
    }
}

/// Una scheda madre ATX vista dall'alto, con lo stesso tratto dei mouse: processore, memorie, dissipatori, connettori.
fn disegno_scheda(ui: &mut Ui, cx: f32, cy: f32, s: f32) {
    let tema = ui.tema;
    let (x0, y0) = (cx - 50. * s, cy - 62. * s);
    let pezzo = |ui: &mut Ui, r: [f32; 4], tondo: f32, c: Colore| {
        let q = rett(x0 + r[0] * s, y0 + r[1] * s, r[2] * s, r[3] * s);
        ui.t.riempi(q, tondo * s, c);
        ui.t.bordo(q, tondo * s, 1., tema.bordo);
    };
    pezzo(ui, [0., 0., 100., 124.], 5., tema.superficie);
    // Porte dietro, dissipatori, processore.
    pezzo(ui, [-2., 7., 13., 46.], 2., tema.attiva);
    pezzo(ui, [16., 14., 9., 36.], 2., tema.attiva);
    pezzo(ui, [29., 5., 33., 8.], 2., tema.attiva);
    pezzo(ui, [31., 19., 29., 29.], 2., tema.attiva);
    pezzo(ui, [37., 25., 17., 17.], 1.5, tema.accento.verso(tema.superficie, 0.25));
    for i in 0..4 {
        pezzo(ui, [68. + 6.2 * i as f32, 9., 3.6, 46.], 1., tema.attiva);
    }
    // Schede aggiuntive, chipset, alimentazione.
    for (i, l) in [46., 24., 46., 24.].into_iter().enumerate() {
        pezzo(ui, [13., 66. + 13. * i as f32, l, 4.6], 1., tema.attiva);
    }
    pezzo(ui, [67., 76., 23., 23.], 3., tema.attiva);
    pezzo(ui, [94.5, 24., 4., 21.], 1., tema.attiva);
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn solo_le_schede_asus() {
        let s = |chi: &str, nome: &str| Scheda::da(chi, nome.into(), "3004", "07/12/2021");
        let z = s("ASUSTeK COMPUTER INC.", "PRIME Z370-P").unwrap();
        assert_eq!((z.bios.as_str(), z.sito().as_str()), ("BIOS 3004 · 2021-07-12", "https://www.asus.com/supportonly/prime%20z370-p/helpdesk_bios/"));
        assert_eq!(s("ASUSTeK COMPUTER INC.", "TUF GAMING B650-PLUS").unwrap().sito(), "https://www.asus.com/supportonly/tuf%20gaming%20b650-plus/helpdesk_bios/");
        assert_eq!(s("ASUS", "X & calc.exe/..").unwrap().sito(), "https://www.asus.com/supportonly/x%20%20calcexe/helpdesk_bios/");
        assert!(s("Gigabyte", "B650").is_none() && s("ASUS", "").is_none());
    }
    /// Su questo PC, in sola lettura.
    #[test]
    #[ignore]
    fn dal_vivo() {
        println!("{:?} {:?}", Scheda::di_questo_pc(), energia());
    }
}
