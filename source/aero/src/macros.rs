//! Macro e assegnazioni: modello, regole, archivio ed esecuzione. Porta MacroModel.cs,
//! AssignmentActions.cs e MacroRuntime.cs. Una macro alla volta, 30 secondi al massimo,
//! nessun tasto resta premuto nemmeno se Aero si chiude male.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "u8", try_from = "u8")]
pub enum Tipo {
    TastoGiu,
    TastoSu,
    ClicGiu,
    ClicSu,
    Pausa,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "u8", try_from = "u8")]
pub enum Modo {
    UnaVolta,
    Tieni,
    Alterna,
    Coda,
}
pub const MODI: [Modo; 4] = [Modo::UnaVolta, Modo::Tieni, Modo::Alterna, Modo::Coda];
const TIPI: [Tipo; 5] = [Tipo::TastoGiu, Tipo::TastoSu, Tipo::ClicGiu, Tipo::ClicSu, Tipo::Pausa];

impl From<Tipo> for u8 {
    fn from(t: Tipo) -> u8 {
        t as u8
    }
}
impl TryFrom<u8> for Tipo {
    type Error = String;
    fn try_from(v: u8) -> Result<Self, String> {
        TIPI.get(v as usize).copied().ok_or("InvalidEvent".into())
    }
}
impl From<Modo> for u8 {
    fn from(t: Modo) -> u8 {
        t as u8
    }
}
impl TryFrom<u8> for Modo {
    type Error = String;
    fn try_from(v: u8) -> Result<Self, String> {
        MODI.get(v as usize).copied().ok_or("InvalidName".into())
    }
}
impl Tipo {
    pub fn giu(self) -> bool {
        matches!(self, Tipo::TastoGiu | Tipo::ClicGiu)
    }
    pub fn clic(self) -> bool {
        matches!(self, Tipo::ClicGiu | Tipo::ClicSu)
    }
    pub fn opposto(self) -> Tipo {
        match self {
            Tipo::TastoGiu => Tipo::TastoSu,
            Tipo::TastoSu => Tipo::TastoGiu,
            Tipo::ClicGiu => Tipo::ClicSu,
            Tipo::ClicSu => Tipo::ClicGiu,
            Tipo::Pausa => Tipo::Pausa,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Passo {
    pub kind: Tipo,
    pub value: i32,
}
pub const fn passo(kind: Tipo, value: i32) -> Passo {
    Passo { kind, value }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Macro {
    pub id: String,
    pub name: String,
    pub mode: Modo,
    pub events: Vec<Passo>,
    #[serde(default)]
    pub action_key: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Legame {
    pub device_id: String,
    pub profile: String,
    pub button: String,
    pub macro_id: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ProfiloSoftware {
    pub device_id: String,
    pub id: String,
    pub name: String,
    /// Il programma che lo accende da solo quando viene in primo piano: il file, in minuscolo, e il suo nome.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<Programma>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Programma {
    pub file: String,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Documento {
    pub version: i32,
    #[serde(default)]
    pub macros: Vec<Macro>,
    #[serde(default)]
    pub bindings: Vec<Legame>,
    #[serde(default)]
    pub profiles: Vec<ProfiloSoftware>,
    #[serde(default)]
    pub active_profiles: BTreeMap<String, String>,
}
impl Default for Documento {
    fn default() -> Self {
        Self { version: 1, macros: vec![], bindings: vec![], profiles: vec![], active_profiles: BTreeMap::new() }
    }
}

/// I cinque pulsanti che Windows distingue.
pub const PULSANTI: [&str; 5] = ["left", "right", "middle", "back", "forward"];

/// Il primo motivo per cui la macro non va bene, come codice da tradurre.
pub fn errore(m: &Macro, eseguibile: bool) -> Option<&'static str> {
    let lungo = m.name.encode_utf16().count();
    if m.id.is_empty() || m.name.trim().is_empty() || lungo > 64 {
        return Some("InvalidName");
    }
    if m.events.len() > 1000 {
        return Some("TooManyEvents");
    }
    if let Some(k) = &m.action_key
        && !(m.mode == Modo::UnaVolta && azione(k).is_some_and(|a| a.passi == m.events))
    {
        return Some("InvalidEvent");
    }
    let (mut premuti, mut durata, mut qualcosa) = (HashSet::new(), 0i64, false);
    for p in &m.events {
        if p.kind == Tipo::Pausa {
            if !(0..=10000).contains(&p.value) {
                return Some("InvalidDelay");
            }
            durata += i64::from(p.value);
            if durata > 25000 {
                return Some("TooLong");
            }
            continue;
        }
        let clic = p.kind.clic();
        if !(if clic { 1..=5 } else { 8..=254 }).contains(&p.value) {
            return Some("InvalidEvent");
        }
        qualcosa = true;
        let giusto = if p.kind.giu() { premuti.insert((clic, p.value)) } else { premuti.remove(&(clic, p.value)) };
        if !giusto && eseguibile {
            return Some("Unbalanced");
        }
    }
    if eseguibile && !qualcosa {
        return Some("Empty");
    }
    (eseguibile && !premuti.is_empty()).then_some("Unbalanced")
}

fn unici<T: std::hash::Hash + Eq>(v: impl Iterator<Item = T>) -> bool {
    let mut s = HashSet::new();
    let mut v = v;
    v.all(|x| s.insert(x))
}

pub fn valida(d: &Documento) -> Result<(), String> {
    let nome = |n: &str| !n.trim().is_empty() && n.encode_utf16().count() <= 64;
    let ok = d.version == 1
        && d.macros.len() <= 200
        && d.bindings.len() <= 2000
        && d.profiles.len() <= 200
        && d.macros.iter().all(|m| errore(m, false).is_none())
        && unici(d.macros.iter().map(|m| &m.id))
        && d.profiles.iter().all(|p| !p.device_id.is_empty() && p.device_id.len() <= 1000 && !p.id.is_empty() && p.id.len() <= 80 && nome(&p.name)
            && p.program.as_ref().is_none_or(|x| !x.file.trim().is_empty() && x.file.len() <= 260 && !x.name.trim().is_empty() && x.name.len() <= 260))
        && unici(d.profiles.iter().map(|p| (&p.device_id, &p.id)))
        && d.bindings.iter().all(|b| {
            PULSANTI.contains(&b.button.as_str()) && d.macros.iter().any(|m| m.id == b.macro_id) && d.profiles.iter().any(|p| p.device_id == b.device_id && p.id == b.profile)
        })
        && unici(d.bindings.iter().map(|b| (&b.device_id, &b.profile, &b.button)))
        && d.active_profiles.iter().all(|(k, v)| d.profiles.iter().any(|p| p.device_id == *k && p.id == *v));
    if ok { Ok(()) } else { Err("InvalidFile".into()) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Categoria {
    Clic,
    Tastiera,
    Multimedia,
}
#[derive(Clone, Debug)]
pub struct Azione {
    pub chiave: String,
    pub categoria: Categoria,
    pub nome: String,
    pub aiuto: String,
    pub passi: Vec<Passo>,
}

/// Il catalogo delle azioni rapide. Stesse chiavi e stessi eventi della versione C#.
pub fn azioni() -> &'static [Azione] {
    static A: std::sync::OnceLock<Vec<Azione>> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        let mut v = Vec::new();
        let mut tasti = |k: String, c, n: &str, h: String, codici: &[i32]| {
            let passi = codici.iter().map(|&c| passo(Tipo::TastoGiu, c)).chain(codici.iter().rev().map(|&c| passo(Tipo::TastoSu, c))).collect();
            v.push(Azione { chiave: k, categoria: c, nome: n.into(), aiuto: h, passi });
        };
        for (k, n, c) in [("copy", "Copy", 67), ("paste", "Paste", 86), ("cut", "Cut", 88), ("undo", "Undo", 90), ("redo", "Redo", 89), ("selectAll", "Select all", 65), ("find", "Find", 70), ("save", "Save", 83)] {
            tasti(k.into(), Categoria::Tastiera, n, format!("Ctrl + {}", c as u8 as char), &[17, c]);
        }
        for (k, n, c, h) in [
            ("space", "Space", 32, "Space"), ("enter", "Enter", 13, "Enter"), ("escape", "Escape", 27, "Esc"), ("tab", "Tab", 9, "Tab"), ("backspace", "Backspace", 8, "⌫"),
            ("delete", "Delete", 46, "Del"), ("shift", "Shift", 16, "Shift"), ("control", "Control", 17, "Ctrl"), ("alt", "Alt", 18, "Alt"), ("arrowLeft", "Left arrow", 37, "←"),
            ("arrowUp", "Up arrow", 38, "↑"), ("arrowRight", "Right arrow", 39, "→"), ("arrowDown", "Down arrow", 40, "↓"),
        ] {
            tasti(k.into(), Categoria::Tastiera, n, h.into(), &[c]);
        }
        for c in (65..=90).chain(48..=57) {
            let l = (c as u8 as char).to_string();
            tasti(format!("key{l}"), Categoria::Tastiera, &l, l.clone(), &[c]);
        }
        for n in 1..=12 {
            tasti(format!("f{n}"), Categoria::Tastiera, &format!("F{n}"), format!("F{n}"), &[111 + n]);
        }
        for (k, n, c) in [
            ("playPause", "Play / pause", 179), ("nextTrack", "Next track", 176), ("previousTrack", "Previous track", 177), ("stopMedia", "Stop playback", 178),
            ("volumeUp", "Volume up", 175), ("volumeDown", "Volume down", 174), ("mute", "Mute", 173),
        ] {
            tasti(k.into(), Categoria::Multimedia, n, String::new(), &[c]);
        }
        for (k, n, c) in [("leftClick", "Left click", 1), ("rightClick", "Right click", 2), ("middleClick", "Middle click", 3), ("back", "Back", 4), ("forward", "Forward", 5)] {
            v.push(Azione { chiave: k.into(), categoria: Categoria::Clic, nome: n.into(), aiuto: String::new(), passi: vec![passo(Tipo::ClicGiu, c), passo(Tipo::ClicSu, c)] });
        }
        v
    })
}
pub fn azione(k: &str) -> Option<&'static Azione> {
    azioni().iter().find(|a| a.chiave == k)
}

pub fn nuovo_id() -> String {
    let g = unsafe { windows::Win32::System::Com::CoCreateGuid() }.unwrap_or_default();
    let d = g.data4;
    format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{}", g.data1, g.data2, g.data3, d[0], d[1], d[2..].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Archivio con annulla e ripeti. Una modifica non valida non tocca né il file né la memoria.
pub struct Archivio {
    file: PathBuf,
    pub doc: Documento,
    indietro: Vec<Documento>,
    avanti: Vec<Documento>,
    pub guasto: Option<String>,
    /// Il mouse e il gruppo acceso da un programma in primo piano. Non si scrive: finito il gioco torna quello scelto.
    pub dal_programma: Option<(String, String)>,
}

impl Archivio {
    pub fn apri(file: PathBuf) -> Self {
        let mut a = Self { file, doc: Documento::default(), indietro: vec![], avanti: vec![], guasto: None, dal_programma: None };
        if let Ok(b) = std::fs::read(&a.file) {
            match Self::leggi(&b) {
                Ok(d) => a.doc = d,
                Err(e) => a.guasto = Some(e),
            }
        }
        a
    }
    pub fn leggi(b: &[u8]) -> Result<Documento, String> {
        if b.len() > 2_000_000 {
            return Err("InvalidFile".into());
        }
        let b = b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b);
        let d: Documento = serde_json::from_slice(b).map_err(|_| "InvalidFile")?;
        valida(&d)?;
        Ok(d)
    }
    pub fn esporta(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(&self.doc).unwrap()
    }
    fn scrivi(&self, d: &Documento) -> Result<(), String> {
        // Un archivio illeggibile non si sovrascrive: potrebbe essere recuperabile.
        if let Some(e) = &self.guasto {
            return Err(e.clone());
        }
        crate::sistema::scrivi_file(&self.file, &serde_json::to_vec_pretty(d).unwrap()).map_err(|_| "salvataggio".into())
    }
    pub fn cambia(&mut self, f: impl FnOnce(&mut Documento)) -> Result<(), String> {
        let mut nuovo = self.doc.clone();
        f(&mut nuovo);
        valida(&nuovo)?;
        self.scrivi(&nuovo)?;
        self.indietro.push(std::mem::replace(&mut self.doc, nuovo));
        if self.indietro.len() > 40 {
            self.indietro.remove(0);
        }
        self.avanti.clear();
        Ok(())
    }
    pub fn puo_annullare(&self) -> bool {
        !self.indietro.is_empty()
    }
    pub fn puo_ripetere(&self) -> bool {
        !self.avanti.is_empty()
    }
    pub fn annulla(&mut self, ripeti: bool) -> Result<(), String> {
        let Some(d) = (if ripeti { &self.avanti } else { &self.indietro }).last().cloned() else { return Ok(()) };
        self.scrivi(&d)?;
        let (da, a) = if ripeti { (&mut self.avanti, &mut self.indietro) } else { (&mut self.indietro, &mut self.avanti) };
        da.pop();
        a.push(std::mem::replace(&mut self.doc, d));
        Ok(())
    }
    /// Le assegnazioni di un altro PC non si attivano mai da sole.
    pub fn importa(&mut self, f: &Path) -> Result<(), String> {
        let d = Self::leggi(&std::fs::read(f).map_err(|_| "InvalidFile")?)?;
        self.importa_doc(d)
    }
    fn importa_doc(&mut self, d: Documento) -> Result<(), String> {
        self.cambia(|x| x.macros.extend(d.macros.into_iter().map(|m| Macro { id: nuovo_id(), action_key: None, ..m })))
    }

    /// Il profilo di assegnazioni in uso per un mouse; la prima volta lo crea.
    /// Il gruppo che vale adesso: quello del gioco in primo piano, se ne ha uno, altrimenti quello scelto.
    pub fn gruppo_ora(&self, mouse: &str) -> Option<&String> {
        let suo = self.dal_programma.as_ref().filter(|(m, g)| m == mouse && self.doc.profiles.iter().any(|p| p.device_id == *m && p.id == *g));
        suo.map(|x| &x.1).or_else(|| self.doc.active_profiles.get(mouse))
    }
    /// È venuto in primo piano un programma. Dice se il gruppo in uso è cambiato.
    pub fn davanti(&mut self, mouse: &str, file: &str) -> bool {
        let nuovo = self.doc.profiles.iter().find(|p| p.device_id == mouse && p.program.as_ref().is_some_and(|x| x.file == file)).map(|p| (mouse.to_string(), p.id.clone()));
        let prima = self.gruppo_ora(mouse).cloned();
        self.dal_programma = nuovo;
        prima.as_ref() != self.gruppo_ora(mouse)
    }
    /// Una macro mai riempita non resta in elenco, e non occupa un posto fra le cose da annullare.
    pub fn dimentica_vuota(&mut self, id: &str) {
        let mut d = self.doc.clone();
        d.macros.retain(|m| m.id != id || !m.events.is_empty());
        if d != self.doc && valida(&d).is_ok() && self.scrivi(&d).is_ok() {
            self.doc = d;
        }
    }
    pub fn profilo(&mut self, mouse: &str) -> Result<String, String> {
        if let Some(p) = self.gruppo_ora(mouse) {
            return Ok(p.clone());
        }
        let esistente = self.doc.profiles.iter().find(|p| p.device_id == mouse).cloned();
        let p = esistente.clone().unwrap_or_else(|| ProfiloSoftware { device_id: mouse.into(), id: nuovo_id().replace('-', ""), name: "Default".into(), program: None });
        let id = p.id.clone();
        self.cambia(|d| {
            d.active_profiles.insert(mouse.into(), p.id.clone());
            if esistente.is_none() {
                d.profiles.push(p);
            }
        })?;
        Ok(id)
    }
    pub fn assegnata(&self, mouse: &str, pulsante: &str) -> Option<&Macro> {
        let p = self.gruppo_ora(mouse)?;
        let b = self.doc.bindings.iter().find(|b| b.device_id == mouse && b.profile == *p && b.button == pulsante)?;
        self.doc.macros.iter().find(|m| m.id == b.macro_id)
    }
    pub fn quante(&self, mouse: &str) -> usize {
        PULSANTI.iter().filter(|p| self.assegnata(mouse, p).is_some()).count()
    }
    pub fn assegna(&mut self, mouse: &str, pulsante: &str, cosa: Option<Scelta>) -> Result<(), String> {
        if !PULSANTI.contains(&pulsante) {
            return Err("UnsupportedButton".into());
        }
        let profilo = self.profilo(mouse)?;
        let mut aggiungi = None;
        let macro_id = match cosa {
            None => None,
            Some(Scelta::Macro(id)) => {
                let m = self.doc.macros.iter().find(|m| m.id == id).ok_or("InvalidFile")?;
                if let Some(e) = errore(m, true) {
                    return Err(e.into());
                }
                Some(id)
            }
            Some(Scelta::Azione(k)) => {
                let a = azione(&k).ok_or("InvalidEvent")?;
                Some(match self.doc.macros.iter().find(|m| m.action_key.as_deref() == Some(&k)) {
                    Some(m) => m.id.clone(),
                    None => {
                        let m = Macro { id: nuovo_id(), name: a.nome.clone(), mode: Modo::UnaVolta, events: a.passi.clone(), action_key: Some(k) };
                        aggiungi = Some(m.clone());
                        m.id
                    }
                })
            }
        };
        self.cambia(|d| {
            d.macros.extend(aggiungi);
            d.bindings.retain(|b| !(b.device_id == mouse && b.profile == profilo && b.button == pulsante));
            if let Some(macro_id) = macro_id {
                d.bindings.push(Legame { device_id: mouse.into(), profile: profilo, button: pulsante.into(), macro_id });
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Scelta {
    Azione(String),
    Macro(String),
}

/// Dove finiscono i tasti: Windows, oppure un registro per le prove.
pub trait Uscita: Send + 'static {
    fn applica(&mut self, p: Passo) -> Result<(), String>;
    fn rilascia(&mut self);
}

struct Corsa {
    origine: String,
    modo: Modo,
    ferma: bool,
    coda: u32,
}
struct Interno<O> {
    uscita: O,
    premuti: HashSet<String>,
    corsa: Option<Corsa>,
}
pub struct Esecutore<O: Uscita> {
    s: Arc<(Mutex<Interno<O>>, Condvar)>,
    guasto: Arc<dyn Fn(String) + Send + Sync>,
}

impl<O: Uscita> Esecutore<O> {
    pub fn nuovo(uscita: O, guasto: impl Fn(String) + Send + Sync + 'static) -> Self {
        Self { s: Arc::new((Mutex::new(Interno { uscita, premuti: HashSet::new(), corsa: None }), Condvar::new())), guasto: Arc::new(guasto) }
    }
    pub fn in_corsa(&self) -> bool {
        self.s.0.lock().unwrap().corsa.is_some()
    }
    pub fn ferma(&self) {
        let mut i = self.s.0.lock().unwrap();
        i.premuti.clear();
        i.uscita.rilascia();
        if let Some(c) = &mut i.corsa {
            c.ferma = true;
        }
        self.s.1.notify_all();
    }
    pub fn scatta(&self, origine: &str, m: &Macro, giu: bool) {
        let mut i = self.s.0.lock().unwrap();
        let mia = i.corsa.as_ref().filter(|c| c.origine == origine).map(|c| c.modo);
        let ferma = |i: &mut Interno<O>| {
            i.uscita.rilascia();
            i.corsa.as_mut().unwrap().ferma = true;
            self.s.1.notify_all();
        };
        if !giu {
            i.premuti.remove(origine);
            if mia == Some(Modo::Tieni) {
                ferma(&mut i);
            }
            return;
        }
        if !i.premuti.insert(origine.into()) {
            return;
        }
        if i.corsa.is_some() {
            match mia {
                Some(Modo::Alterna) => ferma(&mut i),
                Some(Modo::Coda) => {
                    let c = i.corsa.as_mut().unwrap();
                    c.coda = (c.coda + 1).min(8);
                }
                _ => {}
            }
            return;
        }
        if let Some(e) = errore(m, true) {
            drop(i);
            return (self.guasto)(e.into());
        }
        i.corsa = Some(Corsa { origine: origine.into(), modo: m.mode, ferma: false, coda: 0 });
        drop(i);
        let (s, m, guasto) = (self.s.clone(), m.clone(), self.guasto.clone());
        std::thread::spawn(move || {
            let limite = Instant::now() + Duration::from_secs(30);
            if let Err(e) = Self::corri(&s, &m, limite) {
                guasto(e);
            }
            let mut i = s.0.lock().unwrap();
            i.uscita.rilascia();
            i.corsa = None;
            s.1.notify_all();
        });
    }
    fn dormi<'a>(s: &'a (Mutex<Interno<O>>, Condvar), ms: u64, limite: Instant) -> Option<std::sync::MutexGuard<'a, Interno<O>>> {
        let fine = (Instant::now() + Duration::from_millis(ms)).min(limite);
        let mut i = s.0.lock().unwrap();
        loop {
            if i.corsa.as_ref().is_none_or(|c| c.ferma) || Instant::now() >= limite {
                return None;
            }
            let manca = fine.saturating_duration_since(Instant::now());
            if manca.is_zero() {
                return Some(i);
            }
            i = s.1.wait_timeout(i, manca).unwrap().0;
        }
    }
    fn corri(s: &(Mutex<Interno<O>>, Condvar), m: &Macro, limite: Instant) -> Result<(), String> {
        loop {
            for p in &m.events {
                let pausa = if p.kind == Tipo::Pausa { p.value as u64 } else { 0 };
                let Some(mut i) = Self::dormi(s, pausa, limite) else { return Ok(()) };
                if p.kind != Tipo::Pausa {
                    i.uscita.applica(*p)?;
                }
            }
            {
                let mut i = s.0.lock().unwrap();
                i.uscita.rilascia();
                match m.mode {
                    Modo::UnaVolta => return Ok(()),
                    Modo::Coda => {
                        let c = i.corsa.as_mut().unwrap();
                        if c.coda == 0 {
                            return Ok(());
                        }
                        c.coda -= 1;
                    }
                    _ => {}
                }
            }
            // Un ritmo massimo anche per le sequenze senza pause.
            if Self::dormi(s, 20, limite).is_none() {
                return Ok(());
            }
        }
    }
    #[cfg(test)]
    pub fn attendi(&self) {
        let mut i = self.s.0.lock().unwrap();
        while i.corsa.is_some() {
            i = self.s.1.wait_timeout(i, Duration::from_millis(50)).unwrap().0;
        }
    }
}
impl<O: Uscita> Drop for Esecutore<O> {
    fn drop(&mut self) {
        self.ferma();
        let limite = Instant::now() + Duration::from_secs(1);
        while self.in_corsa() && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use Tipo::*;

    #[derive(Default, Clone)]
    struct Registro(Arc<Mutex<(HashSet<i32>, usize, usize)>>);
    impl Uscita for Registro {
        fn applica(&mut self, p: Passo) -> Result<(), String> {
            let mut r = self.0.lock().unwrap();
            if p.kind == TastoGiu {
                r.0.insert(p.value);
                r.1 += 1;
            } else {
                r.0.remove(&p.value);
            }
            Ok(())
        }
        fn rilascia(&mut self) {
            let mut r = self.0.lock().unwrap();
            r.0.clear();
            r.2 += 1;
        }
    }
    impl Registro {
        fn giu(&self) -> usize {
            self.0.lock().unwrap().1
        }
        fn tenuti(&self) -> usize {
            self.0.lock().unwrap().0.len()
        }
    }
    fn m(mode: Modo, pausa: i32) -> Macro {
        Macro { id: nuovo_id(), name: "Test".into(), mode, events: vec![passo(TastoGiu, 65), passo(Pausa, pausa), passo(TastoSu, 65)], action_key: None }
    }
    fn con(e: Vec<Passo>) -> Macro {
        Macro { events: e, ..m(Modo::UnaVolta, 5) }
    }
    fn finche(f: impl Fn() -> bool) {
        let t = Instant::now() + Duration::from_secs(3);
        while !f() {
            assert!(Instant::now() < t, "tempo scaduto");
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    #[test]
    fn regole_della_sequenza() {
        assert_eq!(errore(&m(Modo::UnaVolta, 5), true), None);
        for (e, atteso) in [
            (vec![passo(TastoGiu, 65)], "Unbalanced"), (vec![passo(TastoSu, 65)], "Unbalanced"), (vec![], "Empty"), (vec![passo(Pausa, 5)], "Empty"),
        ] {
            assert_eq!(errore(&con(e), true), Some(atteso));
        }
        for (e, atteso) in [
            (vec![passo(Pausa, -1)], "InvalidDelay"), (vec![passo(Pausa, 10001)], "InvalidDelay"),
            (vec![passo(Pausa, 10000), passo(Pausa, 10000), passo(Pausa, 6000)], "TooLong"), (vec![passo(ClicGiu, 6)], "InvalidEvent"), (vec![passo(TastoGiu, 7)], "InvalidEvent"),
        ] {
            assert_eq!(errore(&con(e), false), Some(atteso));
        }
        // Una bozza incompleta si può salvare, non eseguire.
        assert_eq!(errore(&con(vec![passo(TastoGiu, 65)]), false), None);
        assert_eq!(errore(&Macro { name: " ".into(), ..m(Modo::UnaVolta, 5) }, false), Some("InvalidName"));
        assert_eq!(errore(&con(vec![passo(Pausa, 0); 1001]), false), Some("TooManyEvents"));
        assert!(serde_json::from_str::<Passo>(r#"{"Kind":9,"Value":65}"#).is_err());
    }

    #[test]
    fn catalogo_delle_azioni() {
        assert!(unici(azioni().iter().map(|a| &a.chiave)));
        assert_eq!(azioni().len(), 81);
        for a in azioni() {
            let q = Macro { id: "x".into(), name: a.nome.clone(), mode: Modo::UnaVolta, events: a.passi.clone(), action_key: Some(a.chiave.clone()) };
            assert_eq!(errore(&q, true), None, "{}", a.chiave);
        }
        let falsa = Macro { action_key: Some("copy".into()), ..m(Modo::UnaVolta, 5) };
        assert_eq!(errore(&falsa, true), Some("InvalidEvent"));
    }

    /// Il gruppo di un gioco vale finché il gioco è davanti, e quello scelto a mano non si tocca.
    #[test]
    fn il_programma_davanti_accende_il_suo_gruppo() {
        let dir = std::env::temp_dir().join(format!("aero-gruppi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("macros.json");
        let mut a = Archivio::apri(f.clone());
        let base = a.profilo("uno").unwrap();
        a.cambia(|d| d.profiles.push(ProfiloSoftware { device_id: "uno".into(), id: "g".into(), name: "Gioco".into(), program: Some(Programma { file: "gioco.exe".into(), name: "Gioco".into() }) })).unwrap();
        let su_disco = std::fs::read(&f).unwrap();
        assert!(!a.davanti("uno", "altro.exe") && a.gruppo_ora("uno") == Some(&base));
        assert!(a.davanti("uno", "gioco.exe") && !a.davanti("uno", "gioco.exe"));
        assert_eq!(a.gruppo_ora("uno").unwrap(), "g");
        assert_eq!(a.gruppo_ora("due"), None, "vale solo per quel mouse");
        assert!(a.davanti("uno", "altro.exe") && a.gruppo_ora("uno") == Some(&base));
        assert_eq!(std::fs::read(&f).unwrap(), su_disco, "passare da un programma all'altro non scrive nulla");
        // Un gruppo tolto mentre il gioco è davanti non lascia il mouse senza.
        a.davanti("uno", "gioco.exe");
        a.cambia(|d| d.profiles.retain(|p| p.id != "g")).unwrap();
        assert_eq!(a.gruppo_ora("uno"), Some(&base));
        // I file di prima, senza programma, si leggono e si riscrivono uguali.
        assert!(!String::from_utf8(a.esporta()).unwrap().contains("Program\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn archivio_annulla_e_riavvio() {
        let dir = std::env::temp_dir().join(format!("aero-macro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("macros.json");
        let mut a = Archivio::apri(f.clone());
        let x = m(Modo::Tieni, 5);
        a.cambia(|d| d.macros.push(x.clone())).unwrap();
        a.assegna("uno", "back", Some(Scelta::Macro(x.id.clone()))).unwrap();
        assert_eq!(Archivio::apri(f.clone()).assegnata("uno", "back"), Some(&x));
        a.cambia(|d| d.macros[0].name = "Rinominata".into()).unwrap();
        a.annulla(false).unwrap();
        assert_eq!(a.doc.macros[0].name, "Test");
        a.annulla(true).unwrap();
        assert_eq!(a.doc.macros[0].name, "Rinominata");
        // Le azioni rapide si riusano fra i pulsanti e se ne sostituisce una per volta.
        a.assegna("uno", "back", Some(Scelta::Azione("copy".into()))).unwrap();
        a.assegna("uno", "forward", Some(Scelta::Azione("copy".into()))).unwrap();
        assert_eq!(a.doc.macros.iter().filter(|m| m.action_key.is_some()).count(), 1);
        a.assegna("uno", "back", Some(Scelta::Azione("paste".into()))).unwrap();
        assert_eq!((a.quante("uno"), a.quante("due")), (2, 0));
        assert_eq!(a.assegnata("uno", "forward").unwrap().action_key.as_deref(), Some("copy"));
        let prima = a.doc.clone();
        assert!(a.assegna("uno", "back", Some(Scelta::Azione("ignota".into()))).is_err());
        assert!(a.assegna("uno", "dpi", Some(Scelta::Azione("copy".into()))).is_err());
        assert!(a.cambia(|d| d.bindings.push(Legame { device_id: "no".into(), profile: "no".into(), button: "back".into(), macro_id: "no".into() })).is_err());
        assert_eq!((&a.doc, &Archivio::apri(f.clone()).doc), (&prima, &prima));
        // L'importazione copia le macro, mai le assegnazioni.
        let copia = Archivio::leggi(&a.esporta()).unwrap();
        a.importa_doc(copia).unwrap();
        assert_eq!((a.doc.macros.len(), a.doc.bindings.len()), (prima.macros.len() * 2, 2));
        assert_eq!(a.doc.macros.iter().filter(|m| m.action_key.is_some()).count(), 2);
        a.assegna("uno", "back", None).unwrap();
        assert_eq!(a.quante("uno"), 1);
        assert!(Archivio::leggi(br#"{"Version":999}"#).is_err());
        // Un file rovinato resta dov'è.
        std::fs::write(&f, "{rotto").unwrap();
        let mut g = Archivio::apri(f.clone());
        assert!(g.cambia(|d| d.macros.clear()).is_err());
        assert_eq!(std::fs::read(&f).unwrap(), b"{rotto");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn legge_il_file_del_csharp() {
        let t = r#"{"Version":1,"Macros":[{"Id":"0f8fad5b-d9cb-469f-a165-70867728950e","Name":"Copy","Mode":0,"Events":[{"Kind":0,"Value":17},{"Kind":0,"Value":67},{"Kind":1,"Value":67},{"Kind":1,"Value":17}],"ActionKey":"copy"}],"Bindings":[],"Profiles":[{"DeviceId":"m","Id":"p","Name":"Default"}],"ActiveProfiles":{"m":"p"}}"#;
        let d = Archivio::leggi(t.as_bytes()).unwrap();
        assert_eq!(serde_json::to_value(&d).unwrap(), serde_json::from_str::<serde_json::Value>(t).unwrap());
    }

    #[test]
    fn i_quattro_modi() {
        let banco = || {
            let r = Registro::default();
            (Esecutore::nuovo(r.clone(), |e| panic!("{e}")), r)
        };
        let (e, r) = banco();
        let x = m(Modo::UnaVolta, 5);
        e.scatta("a", &x, true);
        e.scatta("a", &x, true);
        e.attendi();
        assert_eq!((r.giu(), r.tenuti()), (1, 0));

        let (e, r) = banco();
        let x = m(Modo::Tieni, 1000);
        e.scatta("a", &x, true);
        finche(|| r.giu() > 0);
        let t = Instant::now();
        e.scatta("a", &x, false);
        e.attendi();
        assert!(r.tenuti() == 0 && t.elapsed() < Duration::from_millis(500));

        let (e, r) = banco();
        let x = m(Modo::Alterna, 5);
        e.scatta("a", &x, true);
        e.scatta("a", &x, false);
        finche(|| r.giu() >= 2);
        e.scatta("a", &x, true);
        e.attendi();
        assert_eq!(r.tenuti(), 0);

        let (e, r) = banco();
        let x = m(Modo::Coda, 20);
        for _ in 0..3 {
            e.scatta("a", &x, true);
            e.scatta("a", &x, false);
        }
        e.attendi();
        assert_eq!((r.giu(), r.tenuti()), (3, 0));
    }

    #[test]
    fn arresto_e_sequenza_non_valida() {
        let r = Registro::default();
        let e = Esecutore::nuovo(r.clone(), |_| {});
        e.scatta("a", &m(Modo::Alterna, 1000), true);
        finche(|| r.giu() > 0);
        e.ferma();
        e.attendi();
        assert_eq!(r.tenuti(), 0);
        let guasto = Arc::new(Mutex::new(None));
        let g = guasto.clone();
        let r = Registro::default();
        let e = Esecutore::nuovo(r.clone(), move |e| *g.lock().unwrap() = Some(e));
        e.scatta("a", &con(vec![passo(TastoGiu, 65)]), true);
        assert_eq!((guasto.lock().unwrap().as_deref(), r.giu(), e.in_corsa()), (Some("Unbalanced"), 0, false));
    }
}
