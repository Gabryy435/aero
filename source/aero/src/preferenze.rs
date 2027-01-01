//! Preferenze di Aero, nello stesso settings.json delle versioni precedenti.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const LINGUE: [&str; 5] = ["it", "en", "ro", "fr", "de"];
pub const MODI: [&str; 3] = ["dark", "light", "system"];
/// Il tono del vetro: come il tema, più chiaro o più scuro.
pub const TONI: [&str; 3] = ["auto", "light", "dark"];

pub const NOME_MASSIMO: usize = 24;

fn si() -> bool {
    true
}
fn it() -> String {
    "it".into()
}
/// Fuori dalla ruota: vuol dire che non è mai stata scelta.
fn mai() -> u16 {
    999
}
fn forza() -> u8 {
    70
}
fn sfoca() -> u8 {
    0
}
fn opaco() -> u8 {
    20
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Preferenze {
    #[serde(default = "it")]
    pub language: String,
    /// Carbon, Ice, BlackIce o Rose. Le stesse voci della 0.6.2, più Carbon.
    #[serde(default)]
    pub edition: String,
    #[serde(default)]
    pub mode: String,
    /// Lo stile personale: due tinte da 0 a 359 e quanto sono intense.
    #[serde(default = "mai", rename = "CustomTint")]
    pub custom_hue: u16,
    #[serde(default = "mai", rename = "CustomSecondTint")]
    pub custom_second_hue: u16,
    /// Le tinte della prima 0.7.2, su una scala diversa: si leggono una volta e si convertono.
    #[serde(default, rename = "CustomHue", skip_serializing)]
    pub vecchia_tinta: Option<u16>,
    #[serde(default, rename = "CustomSecondHue", skip_serializing)]
    pub vecchia_seconda: Option<u16>,
    #[serde(default = "forza")]
    pub custom_strength: u8,
    /// Come si chiama lo stile personale. Vuoto vale il nome normale.
    #[serde(default)]
    pub custom_name: String,
    /// L'icona dello stile personale, fra quelle di `tema::ICONE_MIE`. Vuota: la tavolozza.
    #[serde(default)]
    pub custom_icon: String,
    /// Lo sfondo scelto per ogni colore, solo se diverso dal suo.
    #[serde(default)]
    pub backgrounds: std::collections::BTreeMap<String, String>,
    /// Ciò che si è portato da G HUB e da Armoury Crate, come impronta: dice se da allora là è cambiato qualcosa.
    #[serde(default)]
    pub transferred: std::collections::BTreeMap<String, String>,
    /// La foto dello stile personale: il nome della copia che Aero tiene fra i suoi dati.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub custom_image: String,
    #[serde(default)]
    pub reduced_motion: bool,
    #[serde(default)]
    pub run_background: bool,
    #[serde(default)]
    pub start_windows: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default)]
    pub minimize_tray: bool,
    /// Liquid Glass.
    #[serde(default = "si")]
    pub transparency: bool,
    #[serde(default = "sfoca")]
    pub glass_blur: u8,
    #[serde(default = "opaco")]
    pub glass_opacity: u8,
    #[serde(default)]
    pub moving_background: bool,
    /// Vetro chiaro o vetro scuro, a parte dal tema: una voce di `TONI`.
    #[serde(default)]
    pub glass_tone: String,
    /// Le parti che non devono essere di vetro, fra quelle di `gfx::VETRI`.
    #[serde(default)]
    pub glass_off: Vec<String>,
    /// Il vetro sta dove lo mette Apple: barre, menu e comandi, non i riquadri con il contenuto.
    /// Vale una volta sola: chi riaccende i riquadri da "Cosa è di vetro" li ritrova accesi.
    #[serde(default)]
    pub glass_as_apple: bool,
    /// Dove e quanto grande era la finestra l'ultima volta: x, y, larghezza, altezza, e se era a tutto schermo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<[i32; 5]>,
    /// Mouse e tastiera realistici invece dei disegni di Aero.
    #[serde(default)]
    pub real_images: bool,
    /// La barra touch della tastiera risponde solo tenendo premuto Fn. Nulla: non si è ancora scelto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touch_bar_fn: Option<bool>,
    /// I tre tocchi della barra in ogni profilo, e come si chiamano i profili: portati da Armoury Crate una volta sola.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub touch_bar_taps: std::collections::BTreeMap<u8, [u8; 3]>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub profile_names: std::collections::BTreeMap<u8, String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub armoury_read: bool,
    /// Di quale versione si sono già viste le novità.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub seen_version: String,
    /// L'ultima curva disegnata per ogni ventola: torna quando la si rimette.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub fan_curve: std::collections::BTreeMap<u8, [u8; 6]>,
    /// Il colore del mouse scelto a mano: `black`, `white`, `magenta`. Vuoto: quello che dice il mouse.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mouse_color: String,
    /// Cerca da sola le versioni nuove e le installa alla chiusura.
    #[serde(default = "si")]
    pub auto_update: bool,
    /// I primi passi nella Home: li vede chi apre Aero la prima volta, finché non li ha fatti o nascosti.
    #[serde(default)]
    pub first_steps: bool,
    /// Quelli già fatti che non si leggono altrove.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps_done: Vec<String>,
    #[serde(default)]
    pub layout: crate::layout::Layout,
    /// Le assegnazioni dei pulsanti: restano accese finché non le spegne una persona.
    #[serde(default = "si")]
    pub assignments_on: bool,
    /// Combinazioni che Aero ferma mentre è aperto, per non uscire da un gioco per sbaglio.
    #[serde(default)]
    pub block_win: bool,
    #[serde(default)]
    pub block_alt_tab: bool,
    #[serde(default)]
    pub block_alt_f4: bool,
    #[serde(default)]
    pub block_shift_tab: bool,
    /// Voci delle versioni precedenti: si conservano perché la 0.6.2 usa lo stesso file.
    #[serde(flatten)]
    pub altro: serde_json::Map<String, serde_json::Value>,
}

impl Default for Preferenze {
    fn default() -> Self {
        serde_json::from_str("{}").map(|p: Self| p.sana()).unwrap()
    }
}

impl Preferenze {
    fn sana(mut self) -> Self {
        if !LINGUE.contains(&self.language.as_str()) {
            self.language = it();
        }
        // Per un'ora Midas si è chiamato Gold: chi l'aveva scelto lo ritrova, col suo sfondo.
        if self.edition == "Gold" {
            self.edition = "Midas".into();
        }
        if let Some(v) = self.backgrounds.remove("Gold") {
            self.backgrounds.entry("Midas".into()).or_insert(v);
        }
        if !crate::tema::EDIZIONI.contains(&self.edition.as_str()) {
            self.edition = "Carbon".into();
        }
        if !MODI.contains(&self.mode.as_str()) {
            self.mode = "dark".into();
        }
        for (nuova, vecchia, base) in [(&mut self.custom_hue, self.vecchia_tinta.take(), 185), (&mut self.custom_second_hue, self.vecchia_seconda.take(), 130)] {
            if *nuova >= 360 {
                *nuova = vecchia.map_or(base, |v| crate::tema::tinta_piena(v % 360));
            }
        }
        self.custom_strength = self.custom_strength.min(100);
        self.custom_name = self.custom_name.chars().filter(|c| !c.is_control()).take(NOME_MASSIMO).collect();
        // Solo un nome, mai un percorso: la foto sta sempre nella cartella di Aero.
        if !self.custom_image.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.')) || self.custom_image.contains("..") {
            self.custom_image.clear();
        }
        self.glass_blur = self.glass_blur.min(100);
        self.glass_opacity = self.glass_opacity.min(100);
        if !TONI.contains(&self.glass_tone.as_str()) {
            self.glass_tone = "auto".into();
        }
        self.glass_off.retain(|v| crate::gfx::VETRI.contains(&v.as_str()));
        if !std::mem::replace(&mut self.glass_as_apple, true) && !self.glass_off.iter().any(|v| v == "vPannelli") {
            self.glass_off.push("vPannelli".into());
        }
        // Se nulla è di vetro, il Liquid Glass è spento.
        self.transparency &= !self.niente_vetro();
        self.layout.sana();
        // Il primo tentativo della 0.7.0 mescolava colore e chiaro o scuro in una voce sola.
        self.altro.remove("Theme");
        self
    }
    /// Il tono del vetro come numero: 0 come il tema, 1 chiaro, 2 scuro.
    pub fn tono_vetro(&self) -> u8 {
        TONI.iter().position(|v| *v == self.glass_tone).unwrap_or(0) as u8
    }
    /// Vero se tutte le parti sono spente.
    pub fn niente_vetro(&self) -> bool {
        crate::gfx::VETRI.iter().all(|v| self.glass_off.iter().any(|x| x == v))
    }
    /// L'interruttore generale. Riaccenderlo con tutte le parti spente rimette quelle di fabbrica, o non cambierebbe nulla.
    pub fn commuta_vetro(&mut self) {
        self.transparency ^= true;
        if self.transparency && self.niente_vetro() {
            self.glass_off = Self::default().glass_off;
        }
    }
    /// Una parte sola. Spenta l'ultima si spegne anche il generale; accesa la prima si riaccende.
    pub fn commuta_parte(&mut self, k: &str) {
        if self.glass_off.iter().any(|v| v == k) {
            self.glass_off.retain(|v| v != k);
            self.transparency = true;
        } else {
            self.glass_off.push(k.into());
            self.transparency &= !self.niente_vetro();
        }
    }
    /// Le parti senza vetro, un bit per ognuna.
    pub fn senza_vetro(&self) -> u8 {
        crate::gfx::VETRI.iter().enumerate().filter(|(_, v)| self.glass_off.iter().any(|x| x == *v)).fold(0, |n, (i, _)| n | 1 << i)
    }
    pub fn tema(&self, scuro: bool) -> crate::tema::Tema {
        let mut t = self.edizione(&self.edition, scuro);
        t.segno = self.sfondo(&self.edition);
        t
    }
    /// Il nome di uno stile, che cambia fra scuro e chiaro; quello dello stile personale lo sceglie chi lo usa.
    pub fn nome_edizione(&self, e: &str, scuro: bool) -> String {
        match crate::tema::nomi(e) {
            Some(n) => n[usize::from(!scuro)].into(),
            None if !self.custom_name.trim().is_empty() => self.custom_name.trim().into(),
            None => crate::lingue::t("stileMio").into(),
        }
    }
    /// "Rose Edition"; lo stile personale si mostra così com'è stato scritto.
    pub fn nome_intero(&self, e: &str, scuro: bool) -> String {
        let n = self.nome_edizione(e, scuro);
        if e == "Custom" { n } else { crate::lingue::con("edizioneNome", n) }
    }
    pub fn misura(&self) -> crate::tema::Misura {
        crate::tema::Misura { tinta: self.custom_hue, seconda: self.custom_second_hue, forza: self.custom_strength }
    }
    pub fn edizione(&self, nome: &str, scuro: bool) -> crate::tema::Tema {
        if nome == "Custom" { crate::tema::su_misura(self.misura(), scuro) } else { crate::tema::scegli(nome, scuro) }
    }
    pub fn sfondo(&self, edizione: &str) -> crate::tema::Segno {
        let scelto = self.backgrounds.get(edizione).and_then(|n| crate::tema::SFONDI.iter().find(|s| s.1 == n)).filter(|s| s.0 != crate::tema::Segno::Immagine || edizione == "Custom");
        scelto.map_or(self.edizione(edizione, true).segno, |s| s.0)
    }
    pub fn carica(f: &Path) -> Self {
        std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<Self>(b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&b)).ok()).map(Self::sana).unwrap_or_default()
    }
    pub fn salva(&self, f: &Path) -> Result<(), String> {
        crate::sistema::scrivi_file(f, &serde_json::to_vec_pretty(self).unwrap()).map_err(|_| "salvataggio".into())
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn la_foto_e_solo_un_nome_e_solo_dello_stile_personale() {
        assert_eq!(leggi(r#"{"CustomImage": "sfondo-17.png"}"#).custom_image, "sfondo-17.png");
        for cattivo in ["C:\\\\foto.png", "../foto.png", "a/b.png", "..png.."] {
            assert_eq!(leggi(&format!(r#"{{"CustomImage": "{cattivo}"}}"#)).custom_image, "", "{cattivo}");
        }
        let p = leggi(r#"{"Backgrounds": {"Custom": "Image", "Ice": "Image"}}"#);
        assert_eq!(p.sfondo("Custom"), crate::tema::Segno::Immagine);
        assert_ne!(p.sfondo("Ice"), crate::tema::Segno::Immagine);
    }
    #[test]
    fn il_vetro_parte_come_apple_ma_la_scelta_resta() {
        // Nuova o di una versione prima: i riquadri col contenuto non sono di vetro.
        assert_eq!(Preferenze::default().glass_off, ["vPannelli"]);
        let vecchie = leggi(r#"{"GlassOff": ["vMenu"], "GlassOpacity": 0}"#);
        assert_eq!((vecchie.glass_off.clone(), vecchie.glass_opacity), (vec!["vMenu".to_string(), "vPannelli".into()], 0));
        // Chi li riaccende li ritrova accesi, e il posto della finestra torna uguale.
        let mie = Preferenze { glass_off: vec![], window: Some([-1080, 24, 1200, 800, 1]), ..vecchie };
        let dopo = leggi(&serde_json::to_string(&mie).unwrap());
        assert!(dopo.glass_off.is_empty() && dopo.window == mie.window);
    }
    fn leggi(j: &str) -> Preferenze {
        serde_json::from_str::<Preferenze>(j).unwrap().sana()
    }
    #[test]
    fn edizione_e_modalita_della_062_restano() {
        for (j, e, m) in [
            (r#"{"Edition":"Ice","Mode":"dark","Theme":"sistema"}"#, "Ice", "dark"), (r#"{"Edition":"BlackIce","Mode":"light"}"#, "BlackIce", "light"), (r#"{"Edition":"Rose","Mode":"system"}"#, "Rose", "system"),
            (r#"{"Edition":"Violet","Mode":"dark"}"#, "Carbon", "dark"), ("{}", "Carbon", "dark"),
        ] {
            let p = leggi(j);
            assert_eq!((p.edition.as_str(), p.mode.as_str()), (e, m), "{j}");
        }
    }
    #[test]
    fn il_nome_vale_solo_per_lo_stile_personale() {
        let mut p = leggi(r#"{"Edition":"Custom","CustomName":"  Notte\tviola e un nome davvero troppo lungo"}"#);
        assert_eq!(p.custom_name.chars().count(), NOME_MASSIMO);
        assert!(p.nome_intero("Custom", true).starts_with("Notteviola"));
        assert_eq!((p.nome_edizione("Rose", false).as_str(), p.nome_intero("Rose", true).as_str()), ("Rose", "Crimson Edition"));
        // Diciotto nomi, tutti diversi: nessuno stile si confonde con un altro, nemmeno passando dallo scuro al chiaro.
        let nomi: std::collections::HashSet<&str> = crate::tema::EDIZIONI.iter().filter_map(|e| crate::tema::nomi(e)).flatten().collect();
        assert_eq!(nomi.len(), 18);
        p.custom_name = "   ".into();
        assert_eq!(p.nome_intero("Custom", false), "Il mio stile");
    }
    #[test]
    fn le_voci_vecchie_restano() {
        let p = leggi(r#"{"Edition":"Ice","Mode":"dark","Tone":"deep","Language":"xx","RunBackground":true,"GlassBlur":250}"#);
        let j = serde_json::to_value(&p).unwrap();
        assert_eq!((&j["Edition"], &j["Tone"], &j["Language"], &j["RunBackground"], &j["Transparency"], &j["GlassBlur"]), (&"Ice".into(), &"deep".into(), &"it".into(), &true.into(), &true.into(), &100.into()));
        assert!(j.get("Theme").is_none());
    }

    #[test]
    fn chi_aveva_gold_ritrova_midas() {
        let mut p = Preferenze { edition: "Gold".into(), ..Default::default() };
        p.backgrounds.insert("Gold".into(), "Stars".into());
        let p = p.sana();
        assert_eq!((p.edition.as_str(), p.backgrounds.get("Midas").map(String::as_str), p.backgrounds.contains_key("Gold")), ("Midas", Some("Stars"), false));
    }
    #[test]
    fn il_vetro_e_le_sue_parti_si_seguono() {
        let mut p = Preferenze::default();
        p.glass_off.clear();
        for (i, k) in crate::gfx::VETRI.iter().enumerate() {
            assert!(p.transparency, "{i} spente: il generale resta acceso");
            p.commuta_parte(k);
        }
        assert!(!p.transparency && p.niente_vetro(), "spenta l'ultima si spegne anche il generale");
        // Riaccesa una, torna solo quella.
        let mut una = p.clone();
        una.commuta_parte("vBarra");
        assert!(una.transparency && una.senza_vetro() == 0b11110);
        // Riacceso il generale, tornano quelle di fabbrica.
        p.commuta_vetro();
        assert!(p.transparency && p.glass_off == Preferenze::default().glass_off);
        // Spento a mano, le parti restano quelle scelte.
        una.commuta_vetro();
        una.commuta_vetro();
        assert!(una.transparency && una.senza_vetro() == 0b11110);
    }
}
