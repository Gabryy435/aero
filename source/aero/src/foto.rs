//! L'aspetto realistico di mouse e tastiera. Le foto dei produttori non stanno dentro Aero: si leggono
//! dai loro programmi, se sono installati su questo PC. Dove una foto non c'è, il mouse lo disegna Aero
//! con luci e materiali veri, oppure si usa una foto scelta da chi ha il mouse.

use crate::app::App;
use crate::gfx::{Rett, rett};
use crate::mouse::Tinta;
use crate::ui::Ui;
use std::path::{Path, PathBuf};

/// Quanto è alta la foto intera della Falchion, in punti suoi.
pub const ALTA_FALCHION: f32 = 1152.;
/// Dove comincia la pianta dei tasti nella foto di Armoury Crate, e quanto è largo un tasto, in pixel.
pub const FALCHION: (f32, f32, f32) = (224., 242., 136.);

fn programmi() -> PathBuf {
    std::env::var_os("ProgramData").map_or_else(|| "C:/ProgramData".into(), PathBuf::from)
}

/// La foto della Falchion Ace con la disposizione europea, quella che Aero conosce.
pub fn falchion(radice: &Path) -> Option<PathBuf> {
    let p = radice.join("ASUS/ROG Live Service/DeviceContent/ROG FALCHION ACE/ROG FALCHION ACE_EU.png");
    p.is_file().then_some(p)
}

/// La foto di un mouse fra i file di G HUB. Alcune, come quella del PRO X SUPERLIGHT 2, Logitech le
/// tiene cifrate: quelle si lasciano stare.
pub fn mouse(radice: &Path, modello: &str) -> Option<PathBuf> {
    let dove = match modello {
        "g502" => "g502_hero/images/device/front_hero.png",
        _ => return None,
    };
    let mut v: Vec<PathBuf> = std::fs::read_dir(radice.join("LGHUB/depots")).ok()?.flatten().map(|d| d.path().join(dove)).filter(|p| e_png(p)).collect();
    v.sort();
    v.pop()
}

/// Una foto vera comincia come tale: il nome del file non basta.
pub fn e_png(p: &Path) -> bool {
    use std::io::Read;
    let mut b = [0; 8];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut b)).is_ok() && b == *b"\x89PNG\r\n\x1a\n"
}

/// Le foto trovate su questo PC, cercate una volta sola.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trovate {
    pub tastiera: Option<PathBuf>,
    pub mouse: std::collections::HashMap<String, Option<PathBuf>>,
    cercato: bool,
}

impl App {
    /// Il colore da mostrare: quello scelto a mano, se no quello che dice il mouse.
    pub fn tinta_mouse(&self, modello: &str) -> Tinta {
        match self.pref.mouse_color.as_str() {
            "black" => return Tinta::Nero,
            "white" => return Tinta::Bianco,
            "magenta" => return Tinta::Magenta,
            _ => {}
        }
        self.mouse().filter(|m| m.modello == modello).or_else(|| self.q.mouse.iter().find(|m| m.modello == modello)).map_or(Tinta::Ignota, |m| m.tinta)
    }
    /// Se il guscio che si vede è chiaro: dice di che colore scriverci sopra. Nulla quando segue lo stile.
    pub fn guscio_chiaro(&self, modello: &str) -> Option<bool> {
        match self.tinta_mouse(modello) {
            Tinta::Ignota => None,
            t => Some(matches!(t, Tinta::Bianco | Tinta::Lilla | Tinta::Menta)),
        }
    }
    /// La foto di un mouse: prima nelle cartelle `foto` accanto ad Aero e fra i suoi dati, poi fra i file di G HUB.
    pub fn foto_mouse(&mut self, modello: &str) -> Option<PathBuf> {
        if !self.pref.real_images || self.senza_foto {
            return None;
        }
        // Una foto vale per il suo colore: `superlight2-white.png` per il bianco, senza altro nel nome per il nero.
        let colore = match self.tinta_mouse(modello) { Tinta::Ignota | Tinta::Nero => "", Tinta::Bianco => "-white", Tinta::Magenta => "-magenta", Tinta::Blu => "-blue", Tinta::Lilla => "-lilac", Tinta::Menta => "-mint" };
        let chi = format!("{modello}{colore}");
        if !self.foto.mouse.contains_key(&chi) {
            let f = self.cartelle_foto.iter().map(|c| c.join(format!("{chi}.png"))).find(|p| e_png(p)).or_else(|| mouse(&programmi(), &chi));
            self.foto.mouse.insert(chi.clone(), f);
        }
        self.foto.mouse[&chi].clone()
    }
    /// In un riquadro piccolo basta una foto piccola: quelle grandi si leggono solo dove servono.
    pub fn alta_foto(&self, piena: u32) -> u32 {
        if self.foto_piccole { piena / 4 } else { piena }
    }
    pub fn foto_tastiera(&mut self) -> Option<PathBuf> {
        if !self.pref.real_images || self.senza_foto {
            return None;
        }
        if !std::mem::replace(&mut self.foto.cercato, true) {
            self.foto.tastiera = falchion(&programmi());
        }
        self.foto.tastiera.clone()
    }

    /// L'ombra sotto il mouse nella sua scheda. Le foto hanno già la loro.
    pub fn ombra_mouse(&mut self, ui: &mut Ui, modello: &str, x: f32, y: f32, s: f32, forza: f32) {
        if forza > 0.01 && self.foto_mouse(modello).is_none() {
            let tema = ui.tema;
            ui.t.ombra_mouse(x, y, s, &tema, modello == "superlight2", (forza * 32.).round() / 32.);
        }
    }

    /// Il mouse, nell'aspetto scelto: foto, disegno realistico o disegno di Aero. `y` è la cima, `s` i
    /// punti per millimetro.
    #[allow(clippy::too_many_arguments)]
    pub fn figura_mouse(&mut self, ui: &mut Ui, modello: &str, x: f32, y: f32, s: f32, luci: [f32; 5], o: f32) {
        let tema = ui.tema;
        let conosciuto = modello == "superlight2";
        let (tinta, giro) = (self.tinta_mouse(modello), self.giro_rotella);
        let altro = match modello { "g305" => Some(0), "g502" => Some(1), _ => None };
        if let Some(f) = self.foto_mouse(modello)
            && let Some((l, a)) = ui.t.misure_foto(&f, self.alta_foto(1500))
        {
            let alto = 125. * s;
            let largo = alto * l / a;
            let r = rett(x - largo / 2., y, largo, alto);
            ui.t.foto(&f, self.alta_foto(1500), r, o);
            if conosciuto {
                ui.t.luci_mouse(x, y, s, &tema, luci, 0.45 * o);
                ui.t.rotella_in_foto(altro, x, y, s, giro.0, (giro.1.abs() / 3.).min(1.) * o);
            }
        } else if let Some(n) = altro {
            if self.pref.real_images { ui.t.mouse_altro_vero(n, x, y, s, &tema, luci, o, tinta, giro.0) } else { ui.t.mouse_altro(n, x, y, s, &tema, luci, o, tinta, giro.0) }
        } else if !conosciuto {
            ui.t.sagoma(x, y, s, &tema, o);
        } else if self.pref.real_images {
            ui.t.mouse_vero(x, y, s, &tema, luci, o, tinta, giro.0);
        } else {
            ui.t.mouse(x, y, s, &tema, luci, o, tinta, giro.0);
        }
    }

    /// Dove cade la foto della tastiera perché i suoi tasti stiano sopra quelli veri.
    pub fn sede_foto(bx: f32, by: f32, u: f32, (l, a): (f32, f32)) -> Rett {
        let k = u / FALCHION.2;
        // Le misure valgono per la foto intera; per le miniature se ne legge una copia più piccola, che va comunque
        // stesa sullo stesso posto.
        let z = k * ALTA_FALCHION / a;
        rett(bx - FALCHION.0 * k, by - FALCHION.1 * k, l * z, a * z)
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn la_foto_piccola_sta_dove_sta_quella_intera() {
        let intera = App::sede_foto(100., 50., 12., (2048., 1152.));
        let piccola = App::sede_foto(100., 50., 12., (512., 288.));
        for (a, b) in [(intera.x, piccola.x), (intera.y, piccola.y), (intera.l, piccola.l), (intera.a, piccola.a)] {
            assert!((a - b).abs() < 0.01, "{a} {b}");
        }
    }
    #[test]
    fn si_usano_solo_foto_leggibili() {
        let d = std::env::temp_dir().join(format!("aero-foto-{}", std::process::id()));
        let g = d.join("LGHUB/depots/900/g502_hero/images/device");
        std::fs::create_dir_all(&g).unwrap();
        assert!(mouse(&d, "g502").is_none() && falchion(&d).is_none());
        // Un file cifrato, anche col nome giusto, non è una foto.
        std::fs::write(g.join("front_hero.png"), b"!\x05! \x82\0\0\0{\"key-id\"").unwrap();
        assert!(mouse(&d, "g502").is_none());
        std::fs::write(g.join("front_hero.png"), b"\x89PNG\r\n\x1a\nresto").unwrap();
        assert!(mouse(&d, "g502").is_some());
        assert!(mouse(&d, "superlight2").is_none());
        std::fs::remove_dir_all(d).unwrap();
    }
}
