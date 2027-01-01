//! La scheda madre ASUS: com'è, l'energia di Windows e le ventole.

use crate::app::{App, Effetto};
use crate::componenti::{LEVA, Peso};
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{con, t};
use crate::sistema::testo_di_registro;
use crate::tema::{Stile, TONDO};
use crate::ui::*;
use crate::ventole::{Lavoro, Ventola, curva_da, minimo};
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

impl App {
    /// La velocità a riposo da mostrare: quella della curva che c'è, oppure quella usata l'ultima volta.
    fn riposo(&self, v: &Ventola) -> u8 {
        let scelta = self.pref.fan_speed.get(&v.tipo).copied();
        v.curva.filter(|_| v.nostra).map(|c| c[1]).or(scelta).unwrap_or(if v.tipo == 0 { 40 } else { 70 }).clamp(minimo(v.tipo), 100)
    }

    pub fn pagina_scheda(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        let tema = ui.tema;
        let Some(s) = self.scheda.clone() else { return x.y };
        if ui.s.ora - self.energia.2 > 2000. {
            let (ci_sono, ora) = energia();
            self.energia = (ci_sono, ora, ui.s.ora);
        }
        let piani = self.energia.0.clone();
        let righe = 1 + usize::from(piani.len() > 1);
        let r = rett(x.x, x.y, x.l, righe as f32 * RIGA + 12.);
        ui.t.lastra(r, TONDO, &tema);
        let q = rett(r.x + 24., r.y + 6., r.l - 48., RIGA);
        let lp = ui.larghezza_pulsante(t("paginaAsus"));
        ui.etichetta(rett(q.x, q.y, q.l - lp - 16., q.a), &s.nome, &s.bios, 1.);
        ui.nodo(id("scheda madre"), rett(q.x, q.y, q.l - lp - 16., q.a), Ruolo::Stato, &format!("{}, {}", s.nome, s.bios), Extra::default());
        if ui.pulsante(id("pagina asus"), rett(q.destra() - lp, q.cy() - 20., lp, 40.), t("paginaAsus"), Peso::Secondario, false) {
            self.effetti.push(Effetto::SitoAsus);
        }
        if piani.len() > 1 {
            let q = q.sposta(0., RIGA);
            ui.filo(q.x, q.y, q.l);
            let voci: Vec<String> = piani.iter().map(|&i| t(ENERGIA[i].1).into()).collect();
            let ls = ui.larghezza_segmenti(&voci, 40.);
            let nota = if self.energia.1.is_some() { "energiaNota" } else { "energiaAltra" };
            ui.etichetta(rett(q.x, q.y, q.l - ls - 16., q.a), t("energia"), t(nota), 1.);
            if let Some(i) = ui.segmenti(id("energia"), rett(q.destra() - ls, q.cy() - 20., ls, 40.), &voci, piani.iter().position(|p| Some(*p) == self.energia.1), t("energia"), false) {
                self.energia.1 = Some(piani[i]);
                self.effetti.push(Effetto::Energia(piani[i]));
            }
        }
        let mut y = r.basso() + 24.;
        ui.testo(x.x + 24., y, t("ventole"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        y += 24.;
        let v = self.ventole.clone();
        if !v.aperta {
            let r = rett(x.x, y, x.l, RIGA + 12.);
            ui.t.lastra(r, TONDO, &tema);
            let q = rett(r.x + 24., r.y + 6., r.l - 48., RIGA);
            let lp = ui.larghezza_pulsante(t("ventoleApri"));
            let nota = if v.in_corso.is_some() { t("attesaPermesso") } else { v.errore.as_deref().map_or(t("ventoleNota"), t) };
            ui.etichetta(rett(q.x, q.y, q.l - lp - 16., q.a), t("ventoleTitolo"), nota, 1.);
            ui.nodo(id("stato ventole"), rett(q.x, q.cy(), q.l - lp - 16., 20.), Ruolo::Stato, nota, Extra::default());
            if ui.pulsante(id("apri ventole"), rett(q.destra() - lp, q.cy() - 20., lp, 40.), t("ventoleApri"), Peso::Primario, v.in_corso.is_some()) {
                self.chiedi_ventole(Lavoro::Apri);
            }
            return r.basso();
        }
        if !v.ventole.is_empty() {
            let r = rett(x.x, y, x.l, v.ventole.len() as f32 * RIGA + 12.);
            ui.t.lastra(r, TONDO, &tema);
            for (i, f) in v.ventole.iter().enumerate() {
                let q = rett(r.x + 24., r.y + 6. + i as f32 * RIGA, r.l - 48., RIGA);
                if i > 0 {
                    ui.filo(q.x, q.y, q.l);
                }
                self.riga_ventola(ui, f, q, v.in_corso.is_some());
            }
            y = r.basso() + 16.;
        }
        // In fondo ciò che va saputo: un rifiuto della scheda, oppure perché non si vedono i giri.
        let (frase, colore) = match &v.errore {
            Some(e) => (t(e), tema.ambra),
            None => (t("ventoleGiri"), tema.secondario),
        };
        let p = ui.t.impagina(frase, Stile::Secondario, Some(x.l - 48.), 3);
        ui.t.disegna(&p, x.x + 24., y, colore);
        ui.nodo(id("nota ventole"), rett(x.x + 24., y, x.l - 48., p.a), Ruolo::Stato, frase, Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
        y + p.a
    }

    fn riga_ventola(&mut self, ui: &mut Ui, f: &Ventola, r: Rett, occupata: bool) {
        let nome = if f.tipo == 0 { t("vProcessore").to_string() } else { con("vCase", f.tipo) };
        let (min, su) = (minimo(f.tipo), f.nostra);
        let k = idn("ventola", usize::from(f.tipo));
        let da = |v: f32| (f32::from(min) + f32::from(100 - min) * v.clamp(0., 1.)).round() as u8;
        let mostra = match self.mano { Some((h, v)) if h == k => da(v), _ => self.riposo(f) };
        let corsa = (r.l * 0.26).clamp(150., 260.);
        let x_leva = r.destra() - LEVA.0;
        let (x_testo, x_corsa) = (x_leva - 24., x_leva - 24. - 60. - corsa);
        let nota = if su { con("vCurva", curva_da(f.tipo, mostra)[1]) } else { con("vBios", &f.profilo) };
        let tagliato = ui.etichetta(rett(r.x, r.y, x_corsa - 20. - r.x, r.a), &nome, &nota, 1.);
        let p = |v: u8| f32::from(v - min) / f32::from(100 - min);
        let c = ui.cursore(k, rett(x_corsa, r.cy() - 16., corsa, 32.), &format!("{nome}, {}", t("vRiposo")), p(mostra), (mostra.into(), min.into(), 100.), None, !su || occupata);
        ui.testo(x_testo, r.cy() - 10., &format!("{mostra}%"), Stile::Testo, ui.tema.secondario.alfa(if su { 1. } else { 0.5 }), Allinea::Fine);
        if let Some(v) = c.mano {
            self.mano = Some((k, v));
        }
        let nuova = c.lascia.map(da).or(c.valore.map(|v| v.clamp(min.into(), 100.) as u8)).or((c.passi != 0).then(|| (i32::from(mostra) + 5 * c.passi.clamp(-20, 20)).clamp(min.into(), 100) as u8));
        if c.lascia.is_some() {
            self.mano = None;
        }
        let mut lavoro = nuova.filter(|n| su && *n != self.riposo(f)).map(|n| Lavoro::Metti(f.tipo, n));
        if ui.interruttore(k ^ 0x51, x_leva, r.cy() - LEVA.1 / 2., &nome, su, occupata) {
            lavoro = Some(if su { Lavoro::Rimetti(f.tipo) } else { Lavoro::Metti(f.tipo, mostra) });
        }
        ui.s.nodi.last_mut().unwrap().tagliato = tagliato;
        if let Some(l) = lavoro {
            if let Lavoro::Metti(tipo, v) = l {
                // Anche a schermo resta dove l'ha lasciata la mano, mentre la scheda risponde.
                if let Some(c) = self.ventole.ventole.iter_mut().find(|x| x.tipo == tipo && x.nostra) {
                    c.curva = Some(curva_da(tipo, v));
                }
                self.cambia_pref(|p| { p.fan_speed.insert(tipo, v); });
            }
            self.chiedi_ventole(l);
        }
    }
    fn chiedi_ventole(&mut self, l: Lavoro) {
        self.ventole.in_corso = Some(l.clone());
        self.ventole.errore = None;
        self.effetti.push(Effetto::Ventole(l));
    }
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
