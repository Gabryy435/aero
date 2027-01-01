//! Ciò che resta sul PC per ogni mouse: valori di sessione, bozze dei profili, livelli.
//! Stessi file della 0.6.2: i campi nuovi sono facoltativi e la versione vecchia li ignora.

use crate::memoria::{Slot, Valori};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub const SCALA: [u16; 5] = [800, 1200, 1600, 2400, 3200];

/// Le cinque righe della schermata DPI. Un livello spento conserva il suo valore.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Livelli {
    pub dpi: [u16; 5],
    pub enabled: [bool; 5],
    pub stage: u8,
}

impl Livelli {
    pub fn accesi(&self) -> usize {
        self.enabled.iter().filter(|&&a| a).count()
    }
    pub fn in_uso(&self) -> usize {
        self.stage as usize % 5
    }
    /// Un elenco che ha senso: qualcosa è acceso, quello in uso anche, e sono tutti DPI da mouse.
    pub fn buoni(&self) -> bool {
        self.stage < 5 && self.enabled[self.in_uso()] && self.dpi.iter().all(|d| (50..=32000).contains(d))
    }
    /// Da un elenco di un altro programma, al massimo cinque: quelli che mancano restano spenti coi valori di partenza.
    /// Nulla se il DPI in uso non è fra loro.
    pub fn da_elenco(v: &[u32], dpi: u32) -> Option<Self> {
        let mut l = Self { dpi: SCALA, enabled: [false; 5], stage: v.iter().take(5).position(|x| *x == dpi)? as u8 };
        for (i, x) in v.iter().take(5).enumerate() {
            (l.dpi[i], l.enabled[i]) = (u16::try_from(*x).ok()?, true);
        }
        l.buoni().then_some(l)
    }
    pub fn da_slot(s: &Slot, spenti: Option<&[u16; 5]>) -> Self {
        Self {
            dpi: std::array::from_fn(|i| if s.x[i] != 0 { s.x[i] } else { spenti.map_or(SCALA[i], |v| if v[i] != 0 { v[i] } else { SCALA[i] }) }),
            enabled: s.x.map(|v| v != 0),
            stage: s.predefinito,
        }
    }
    /// Senza livelli salvati sul PC si parte dal valore che il mouse sta usando.
    pub fn da_mouse(dpi: u16) -> Self {
        let mut l = Self { dpi: SCALA, enabled: [true; 5], stage: 0 };
        let i = (0..5).min_by_key(|&i| SCALA[i].abs_diff(dpi)).unwrap();
        (l.dpi[i], l.stage) = (dpi, i as u8);
        l
    }
    /// Nel mouse i livelli accesi stanno in testa, nell'ordine delle righe.
    pub fn valori(&self, frequenza: u8, cavo: u8, lod: u8) -> Valori {
        let (mut livelli, mut n, mut predefinito) = ([0; 5], 0, 0);
        for i in (0..5).filter(|&i| self.enabled[i]) {
            if i == self.in_uso() {
                predefinito = n as u8;
            }
            livelli[n] = self.dpi[i];
            n += 1;
        }
        Valori { livelli, predefinito, frequenza, cavo, lod }
    }
    /// Dopo la scrittura le righe seguono l'ordine del mouse: gli spenti vanno in fondo.
    pub fn ordinati(&self) -> Self {
        let ordine: Vec<usize> = (0..5).filter(|&i| self.enabled[i]).chain((0..5).filter(|&i| !self.enabled[i])).collect();
        Self {
            dpi: std::array::from_fn(|i| self.dpi[ordine[i]]),
            enabled: std::array::from_fn(|i| self.enabled[ordine[i]]),
            stage: ordine.iter().position(|&i| i == self.in_uso()).unwrap() as u8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bozza {
    pub livelli: Livelli,
    pub frequenza: u8,
    pub cavo: u8,
    pub lod: u8,
}

impl Bozza {
    pub fn da_slot(s: &Slot, spenti: Option<&[u16; 5]>) -> Self {
        Self { livelli: Livelli::da_slot(s, spenti), frequenza: s.frequenza, cavo: s.frequenza_cavo, lod: s.lod[s.predefinito as usize] }
    }
    pub fn valori(&self) -> Valori {
        self.livelli.valori(self.frequenza, self.cavo, self.lod)
    }
    /// Le modifiche come le ha fatte l'utente, una per comando toccato.
    pub fn differenze(&self, s: &Slot) -> usize {
        let o = Self::da_slot(s, None);
        (0..5).filter(|&i| o.livelli.enabled[i] != self.livelli.enabled[i] || (self.livelli.enabled[i] && o.livelli.dpi[i] != self.livelli.dpi[i])).count()
            + usize::from(o.livelli.stage != self.livelli.stage)
            + usize::from(o.frequenza != self.frequenza)
            + usize::from(o.cavo != self.cavo)
            + usize::from(o.lod != self.lod)
    }
}

/// Un insieme di valori salvato sul PC. `lod` parte da zero, come nei file esistenti.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Profilo {
    pub name: String,
    pub dpi: i32,
    pub rate: i32,
    pub lod: i32,
    #[serde(default)]
    pub automatic: bool,
    #[serde(default)]
    pub device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<Livelli>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wired: Option<u8>,
}

impl Profilo {
    pub fn valido(&self, id: &str) -> bool {
        !id.trim().is_empty() && id.len() <= 256 && self.device_id == id && !self.name.trim().is_empty() && self.name.encode_utf16().count() <= 60
            && (1..=65535).contains(&self.dpi) && (0..=6).contains(&self.rate) && (0..=2).contains(&self.lod)
    }
    pub fn adatto(&self, id: &str, dpis: &[u32], frequenze: &[u8]) -> bool {
        self.valido(id) && dpis.binary_search(&(self.dpi as u32)).is_ok() && frequenze.contains(&(self.rate as u8))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Archivio {
    #[serde(default)]
    pub session: Option<Profilo>,
    #[serde(default)]
    pub memory: BTreeMap<u8, Profilo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<Livelli>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub off: BTreeMap<u8, [u16; 5]>,
    /// Chi comanda, per scelta di una persona: vero è Aero, falso la memoria del mouse. Il mouse da solo non lo
    /// ricorda: dopo aver dormito torna sempre alla sua memoria.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<bool>,
    /// Il tempo del BHOP in millisecondi. Il mouse lo dimentica a ogni sonno: lo ricorda Aero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bhop: Option<u16>,
}

impl Archivio {
    pub fn bozza(&self, s: &Slot) -> Option<Bozza> {
        let p = self.memory.get(&s.settore)?;
        let livelli = p.levels.unwrap_or_else(|| {
            // Bozza della 0.6.2: riguardava solo il livello predefinito.
            let mut l = Livelli::da_slot(s, self.off.get(&s.settore));
            l.dpi[l.in_uso()] = p.dpi as u16;
            l
        });
        Some(Bozza { livelli, frequenza: p.rate as u8, cavo: p.wired.unwrap_or(s.frequenza_cavo), lod: p.lod as u8 + 1 })
    }
    pub fn metti(&mut self, id: &str, s: &Slot, b: Option<Bozza>) {
        match b.filter(|b| b.differenze(s) > 0) {
            None => {
                self.memory.remove(&s.settore);
            }
            Some(b) => {
                let nome = if s.nome.is_empty() { format!("Profilo {}", s.settore) } else { s.nome.clone() };
                self.memory.insert(s.settore, Profilo {
                    name: nome, dpi: b.livelli.dpi[b.livelli.in_uso()].into(), rate: b.frequenza.into(), lod: i32::from(b.lod) - 1,
                    automatic: false, device_id: id.into(), levels: Some(b.livelli), wired: Some(b.cavo),
                });
            }
        }
    }
    fn valido(&self, id: &str) -> bool {
        self.memory.len() <= 64 && self.session.iter().all(|p| p.valido(id)) && self.memory.iter().all(|(k, p)| *k >= 1 && p.valido(id) && p.wired.is_none_or(|w| w <= 6) && p.levels.is_none_or(|l| l.stage < 5 && l.enabled[l.stage as usize]))
    }
}

pub type Archivi = HashMap<String, Archivio>;

pub fn carica(f: &Path) -> Result<Archivi, String> {
    let Ok(m) = std::fs::metadata(f) else { return Ok(Archivi::new()) };
    if m.len() > 2_000_000 {
        return Err("bozze".into());
    }
    let a: Archivi = std::fs::read(f).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or("bozze")?;
    if a.len() > 100 || a.iter().any(|(id, d)| !d.valido(id)) {
        return Err("bozze".into());
    }
    Ok(a)
}

pub fn carica_profili(f: &Path) -> Result<Vec<Profilo>, String> {
    let Ok(b) = std::fs::read(f) else { return Ok(vec![]) };
    serde_json::from_slice(&b).map_err(|_| "profili".into())
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::memoria::{decodifica, prove::settore};

    fn slot() -> Slot {
        decodifica(1, true, settore([800, 1200, 1600, 2400, 3200], 0, 3, "Profilo 1")).unwrap()
    }
    fn profilo() -> Profilo {
        Profilo { name: "Local".into(), dpi: 800, rate: 3, lod: 0, automatic: false, device_id: "A".into(), levels: None, wired: None }
    }

    #[test]
    fn regole_delle_bozze_come_nel_csharp() {
        let (p, d, f) = (profilo(), [400, 800, 1600], [0, 1, 2, 3]);
        assert!(p.valido("A") && p.adatto("A", &d, &f));
        assert!(!p.valido("B") && !p.valido(""));
        for q in [
            Profilo { dpi: -1, ..p.clone() }, Profilo { name: "a".repeat(61), ..p.clone() }, Profilo { rate: 99, ..p.clone() },
            Profilo { device_id: String::new(), ..p.clone() }, Profilo { lod: 3, ..p.clone() },
        ] {
            assert!(!q.valido("A"), "{q:?}");
        }
        assert!(!Profilo { dpi: 810, ..p.clone() }.adatto("A", &d, &f) && !Profilo { rate: 6, ..p }.adatto("A", &d, &f));
    }

    #[test]
    fn legge_il_file_della_062_e_non_lo_rompe() {
        let testo = r#"{"superlight2:X":{"Session":{"Name":"Profilo","Dpi":1440,"Rate":6,"Lod":1,"Automatic":false,"DeviceId":"superlight2:X"},"Memory":{"1":{"Name":"P","Dpi":900,"Rate":4,"Lod":1,"Automatic":false,"DeviceId":"superlight2:X"}}}}"#;
        let a: Archivi = serde_json::from_str(testo).unwrap();
        let d = &a["superlight2:X"];
        assert!(d.valido("superlight2:X"));
        let b = d.bozza(&slot()).unwrap();
        assert_eq!((b.livelli.dpi, b.frequenza, b.lod), ([900, 1200, 1600, 2400, 3200], 4, 2));
        // Senza campi nuovi il file riscritto è identico nei contenuti.
        assert_eq!(serde_json::to_value(&a).unwrap(), serde_json::from_str::<serde_json::Value>(testo).unwrap());
    }

    #[test]
    fn spegnere_un_livello_compatta_gli_altri() {
        let mut b = Bozza::da_slot(&slot(), None);
        b.livelli.enabled[1] = false;
        b.livelli.stage = 3;
        assert_eq!(b.valori(), Valori { livelli: [800, 1600, 2400, 3200, 0], predefinito: 2, frequenza: 3, cavo: 3, lod: 2 });
        assert_eq!(b.differenze(&slot()), 2);
        let o = b.livelli.ordinati();
        assert_eq!((o.dpi, o.enabled, o.stage), ([800, 1600, 2400, 3200, 1200], [true, true, true, true, false], 2));
        // Cambiare il numero di un livello spento non è una modifica del mouse.
        b.livelli.dpi[1] = 5000;
        assert_eq!(b.differenze(&slot()), 2);
    }

    #[test]
    fn la_bozza_uguale_al_mouse_sparisce() {
        let (s, mut a) = (slot(), Archivio::default());
        let mut b = Bozza::da_slot(&s, None);
        b.livelli.dpi[0] = 850;
        a.metti("A", &s, Some(b));
        assert_eq!(a.bozza(&s), Some(b));
        a.metti("A", &s, Some(Bozza::da_slot(&s, None)));
        assert!(a.memory.is_empty());
    }

    #[test]
    fn livelli_dal_valore_in_uso() {
        let l = Livelli::da_mouse(1230);
        assert_eq!((l.dpi, l.stage), ([800, 1230, 1600, 2400, 3200], 1));
    }
}
