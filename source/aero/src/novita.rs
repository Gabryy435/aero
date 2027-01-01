//! Le novità, una volta sola: alla prima apertura dopo un aggiornamento, e poi quando le si cerca.

use crate::app::App;
use crate::componenti::Peso;
use crate::gfx::{Allinea, rett};
use crate::lingue::{con, t};
use crate::tema::{MARGINE, Stile};
use crate::ui::*;

/// La versione di cui parlano le note. Una prova la confronta con quella del programma: chi alza la versione le riscrive.
pub const DI: &str = "2.0.0-beta";
/// Una voce per riga: nei testi il titolo e la spiegazione sono separati da una barra.
const VOCI: [&str; 3] = ["nvG502", "nvProfili", "nvInfo"];

/// Titolo e spiegazione di ogni nota, nella lingua in uso: le stesse nella finestra delle novità e nelle Informazioni.
pub fn voci() -> impl Iterator<Item = (&'static str, &'static str)> {
    VOCI.iter().map(|v| t(v).split_once('|').unwrap_or((t(v), "")))
}

impl App {
    pub fn vista_novita(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let o = ui.anima(id("novita"), f32::from(self.novita), if self.novita { 300. } else { 160. });
        if o <= 0.001 {
            return;
        }
        let tema = ui.tema;
        let aperta = self.novita;
        if aperta {
            ui.s.modale = true;
        }
        ui.t.sopra();
        ui.t.riempi(rett(0., 0., l, a), 0., tema.sfondo.alfa(0.5 * o));
        let largo = (l - 2. * MARGINE).min(600.);
        let lc = largo - 64.;
        let voci: Vec<_> = voci().map(|(titolo, testo)| (titolo, ui.t.impagina(testo, Stile::Secondario, Some(lc), 3), testo)).collect();
        let lungo = voci.iter().map(|v| 22. + v.1.a + 16.).sum::<f32>() - 16.;
        let (cima, fondo) = (100., 24. + 44. + 24.);
        let alto = (cima + lungo + fondo).min(a - 2. * MARGINE);
        let r = rett(((l - largo) / 2.).round(), ((a - alto) / 2.).round() + if ui.s.riduci { 0. } else { 12. * (1. - o) }, largo, alto);
        ui.t.vetro(r, 28., &tema, o);
        ui.t.velo(r, o);
        let nome = con("novitaDi", crate::aggiorna::questa());
        ui.nodo(id("novita"), r, Ruolo::Finestra, &nome, Extra::default());
        let x = r.x + 32.;
        let lm = ui.t.testo("aero", x, r.y + 24., Stile::Marchio, tema.testo, Allinea::Inizio);
        ui.t.testo(".", x + lm, r.y + 24., Stile::Marchio, tema.accento, Allinea::Inizio);
        ui.testo(x, r.y + 62., &nome, Stile::Titolo, tema.testo, Allinea::Inizio);
        // In una finestra bassa l'elenco scorre, e dove continua svanisce.
        let area = rett(r.x, r.y + cima - 4., r.l, alto - cima - fondo + 8.);
        let massimo = (lungo + 8. - area.a).max(0.);
        if aperta && let Evento::Rotella(d, _) = ui.evento {
            self.scorri_novita -= d * 64.;
            ui.consuma();
        }
        if aperta && let Evento::Tasto(k) = ui.evento && matches!(k.vk, tasti::GIU | tasti::SU) {
            self.scorri_novita += if k.vk == tasti::GIU { 48. } else { -48. };
            ui.consuma();
        }
        self.scorri_novita = self.scorri_novita.clamp(0., massimo);
        ui.t.ritaglia_sfumato(area, (self.scorri_novita / 24.).clamp(0., 1.), ((massimo - self.scorri_novita) / 24.).clamp(0., 1.));
        let mut y = area.y + 4. - self.scorri_novita;
        for (i, (titolo, p, testo)) in voci.iter().enumerate() {
            ui.t.testo(titolo, x, y, Stile::Testo, tema.testo, Allinea::Inizio);
            ui.t.disegna(p, x, y + 22., tema.secondario);
            if y + 22. + p.a > area.y && y < area.basso() {
                ui.nodo(idn("voce novita", i), rett(x, y, lc, 22. + p.a), Ruolo::Testo, &format!("{titolo}. {testo}"), Extra::default());
                ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
            }
            y += 22. + p.a + 16.;
        }
        ui.t.fine_ritaglio_sfumato();
        if massimo > 0. {
            let h = (area.a * area.a / (lungo + 8.)).max(24.);
            ui.t.riempi(rett(r.destra() - 8., area.y + (area.a - h) * self.scorri_novita / massimo, 3., h), 1.5, tema.bordo.alfa(0.7));
        }
        let lp = ui.larghezza_alto(t("continua"), 44.);
        let chiudi = ui.pulsante(id("novita fatto"), rett(r.destra() - 32. - lp, r.basso() - 24. - 44., lp, 44.), t("continua"), Peso::Primario, false);
        if aperta && (chiudi || ui.premuto(tasti::ESC) || ui.premuto(tasti::INVIO)) {
            ui.consuma();
            self.novita = false;
            ui.s.chiudi();
            if self.pref.seen_version != DI {
                self.cambia_pref(|p| p.seen_version = DI.into());
            }
        }
        ui.t.fine_velo();
    }
    pub fn apri_novita(&mut self, ui: &mut Ui) {
        (self.novita, self.scorri_novita) = (true, 0.);
        ui.s.apri(Some(id("novita fatto")));
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    /// Una versione nuova senza le sue note non si compila in pace: qui si vede subito.
    #[test]
    fn le_note_parlano_di_questa_versione_in_ogni_lingua() {
        assert_eq!(DI, env!("CARGO_PKG_VERSION"), "versione nuova: riscrivere le voci delle novità");
        for l in crate::preferenze::LINGUE {
            crate::lingue::scegli(l);
            for v in VOCI {
                let (titolo, testo) = t(v).split_once('|').unwrap_or_else(|| panic!("{l}: {v}"));
                assert!(titolo.chars().count() > 2 && testo.chars().count() > 12, "{l}: {v}");
            }
        }
        crate::lingue::scegli("it");
    }
}
