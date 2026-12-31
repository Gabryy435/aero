//! Testi in cinque lingue, un file per lingua.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

const FILE: [(&str, &str); 5] = [
    ("it", include_str!("../lingue/it.json")),
    ("en", include_str!("../lingue/en.json")),
    ("ro", include_str!("../lingue/ro.json")),
    ("fr", include_str!("../lingue/fr.json")),
    ("de", include_str!("../lingue/de.json")),
];
pub const NOMI: [&str; 5] = ["Italiano", "English", "Română", "Français", "Deutsch"];

thread_local!(static QUALE: Cell<usize> = const { Cell::new(0) });

fn testi() -> &'static [HashMap<String, String>] {
    static T: OnceLock<Vec<HashMap<String, String>>> = OnceLock::new();
    T.get_or_init(|| FILE.iter().map(|(_, f)| serde_json::from_str(f).expect("lingua")).collect())
}
pub fn scegli(l: &str) {
    QUALE.set(FILE.iter().position(|(n, _)| *n == l).unwrap_or(0));
}
pub fn corrente() -> &'static str {
    FILE[QUALE.get()].0
}

/// Una chiave che manca si vede subito: le prove la cercano.
pub fn t(k: &str) -> &'static str {
    let v = testi();
    match v[QUALE.get()].get(k).or_else(|| v[0].get(k)) {
        Some(s) => s,
        None => {
            debug_assert!(false, "testo mancante: {k}");
            "?"
        }
    }
}
pub fn c_e(k: &str) -> bool {
    testi()[0].contains_key(k)
}
pub fn con(k: &str, n: impl std::fmt::Display) -> String {
    t(k).replace("{n}", &n.to_string()).replace("{p}", &n.to_string())
}
/// I codici d'errore dei moduli diventano una frase: cosa è successo e cosa fare.
pub fn errore(codice: &str) -> &'static str {
    for k in [format!("e_{codice}"), format!("m.{codice}"), format!("keyboard.{codice}")] {
        if c_e(&k) {
            return t(&k);
        }
    }
    t(if codice == "noAck" || codice == "disconnected" { "e_nonRisponde" } else { "e_generico" })
}
/// Migliaia separate come nella lingua scelta, da cinque cifre in su.
/// Un numero con una cifra dopo la virgola, scritta come si usa nella lingua scelta.
pub fn decimale(x: f32) -> String {
    let s = format!("{x:.1}");
    if corrente() == "en" { s } else { s.replace('.', ",") }
}

pub fn numero(n: u32) -> String {
    if n < 10_000 {
        return n.to_string();
    }
    let s = match corrente() {
        "en" => ",",
        "fr" => "\u{202f}",
        _ => ".",
    };
    format!("{}{s}{:03}", n / 1000, n % 1000)
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn le_cinque_lingue_hanno_gli_stessi_testi() {
        let v = testi();
        for (i, m) in v.iter().enumerate() {
            assert_eq!(m.len(), v[0].len(), "{}", FILE[i].0);
            for (k, s) in m {
                assert!(v[0].contains_key(k) && !s.trim().is_empty(), "{k}");
                assert_eq!(s.contains("{n}"), v[0][k].contains("{n}"), "{k}");
                assert!(!s.contains('\u{2014}') && !s.contains('\u{2013}'), "{k}: trattino lungo");
            }
        }
    }
    #[test]
    fn numeri() {
        assert_eq!((numero(1230), numero(44000)), ("1230".into(), "44.000".into()));
    }
}
