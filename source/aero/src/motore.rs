//! Il ciclo che segue i mouse: collegamenti, applicazione automatica, memoria.
//! Gira su un suo thread. L'interfaccia manda comandi e legge l'ultimo quadro.

use crate::bozze::{self, Archivi, Bozza, Livelli, Profilo};
use crate::memoria::Slot;
use crate::mouse::{self, Canale, Collegamento, Dispositivo, Letto, Presente, Scritto, Zona};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sessione {
    pub dpi: u32,
    pub frequenza: u8,
    pub lod: u8,
}

/// Dove si trova una modifica in modalità app. Il valore letto resta sempre a parte.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Fase {
    #[default]
    Ferma,
    InAttesa,
    AttesaGhub,
    Applico,
    Confermata,
    Fallita(String),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Scrittura {
    #[default]
    Nessuna,
    InCorso(u8),
    Verificata(u8),
    Inviata(u8),
    Fallita(u8, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assenza {
    Standby,
    Scollegato,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MouseQ {
    pub id: String,
    pub modello: &'static str,
    pub nome: &'static str,
    pub collegamento: Collegamento,
    pub letto: Letto,
    pub dpis: Arc<Vec<u32>>,
    pub frequenze: Vec<u8>,
    pub ha_lod: bool,
    pub ha_memoria: bool,
    pub memoria_ok: bool,
    pub slot: Option<Vec<Slot>>,
    pub errore_memoria: Option<String>,
    pub attivo: u8,
    pub zone: Vec<Zona>,
    pub sessione: Option<Sessione>,
    pub fase: Fase,
    pub livelli: Livelli,
    pub bozze: HashMap<u8, Bozza>,
    pub spenti: HashMap<u8, [u16; 5]>,
    pub scrittura: Scrittura,
    pub assente: Option<Assenza>,
    pub contenitore: String,
    pub tinta: mouse::Tinta,
    pub ha_bhop: bool,
    /// Il tempo scelto per il BHOP; zero è spento.
    pub bhop: u16,
}

impl MouseQ {
    pub fn a_bordo(&self) -> bool {
        self.letto.modalita == 1
    }
    pub fn slot(&self, n: u8) -> Option<&Slot> {
        self.slot.iter().flatten().find(|s| s.settore == n && s.abilitato)
    }
    pub fn bozza(&self, s: &Slot) -> Bozza {
        self.bozze.get(&s.settore).copied().unwrap_or_else(|| Bozza::da_slot(s, self.spenti.get(&s.settore)))
    }
    pub fn da_scrivere(&self, n: u8) -> usize {
        self.slot(n).and_then(|s| Some(self.bozze.get(&n)?.differenze(s))).unwrap_or(0)
    }
}

pub fn nome_modello(m: &str) -> &'static str {
    match m {
        "g502" => "G502 HERO",
        "g305" => "G305 LIGHTSPEED",
        _ => "PRO X SUPERLIGHT 2",
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Quadro {
    pub mouse: Vec<MouseQ>,
    pub profili: Vec<Profilo>,
    pub cercato: bool,
    /// C'è un ricevitore ma nessun mouse risponde.
    pub silenzioso: bool,
    pub ghub: bool,
    pub avviso: Option<String>,
    /// Com'è andata l'ultima importazione da un file: quale, quanti profili nuovi e quanti scartati.
    pub importati: (u32, usize, usize),
    /// Numero dell'ultimo comando già eseguito: dice se il quadro contiene ciò che si è appena chiesto.
    pub visto: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Comando {
    Cerca,
    Avviso,
    Sessione(String, Sessione),
    Riprova(String),
    Livelli(String, Livelli),
    Bozza(String, u8, Option<Bozza>),
    LeggiMemoria(String),
    /// Il tempo del BHOP, zero per spegnerlo.
    Bhop(String, u16),
    Scrivi(String, u8),
    UsaProfilo(String, u8),
    UsaApp(String),
    Luce(String, u8, bool, [u8; 3]),
    SalvaProfilo(String, String),
    ApplicaProfilo(String, usize),
    /// Il profilo va con la sua posizione: se l'elenco è cambiato non si toglie quello sbagliato.
    EliminaProfilo(usize, Profilo),
    RimettiProfilo(usize, Profilo),
    ImportaProfili(String, PathBuf),
    /// Come l'importazione, ma un profilo con lo stesso nome si aggiorna invece di raddoppiare.
    AggiornaProfili(String, PathBuf),
    EsportaProfili(String, PathBuf),
    Visibile(bool),
    Sospendi,
    Riprendi,
    Fine,
}

/// Il mondo fuori da Aero. Le prove ne usano uno finto.
pub trait Mondo {
    type C: Canale;
    fn presenti(&mut self) -> Vec<Presente>;
    fn collega(&mut self, p: &Presente) -> Result<Dispositivo<Self::C>, String>;
    fn ghub(&mut self) -> bool;
}

pub type Posta = (u64, Comando);

pub struct Windows {
    pub avvisa: Sender<Posta>,
}

impl Mondo for Windows {
    type C = mouse::CanaleHid;
    fn presenti(&mut self) -> Vec<Presente> {
        mouse::presenti().unwrap_or_default()
    }
    fn collega(&mut self, p: &Presente) -> Result<Dispositivo<Self::C>, String> {
        let a = self.avvisa.clone();
        mouse::collega(p, move || {
            let _ = a.send((0, Comando::Avviso));
        })
    }
    fn ghub(&mut self) -> bool {
        crate::sistema::ghub_aperto()
    }
}

struct Vivo<C> {
    contenitore: String,
    d: Dispositivo<C>,
}

pub struct Motore<M: Mondo> {
    mondo: M,
    dati: PathBuf,
    sola_lettura: bool,
    vivi: HashMap<String, Vivo<M::C>>,
    pub q: Quadro,
    archivi: Archivi,
    code: HashMap<String, Instant>,
    prossima: Instant,
    prossimo_ghub: Instant,
    visibile: bool,
    sospeso: bool,
    pubblica: Box<dyn FnMut(&Quadro) + Send>,
}

const RITARDO: Duration = Duration::from_millis(900);

impl<M: Mondo> Motore<M> {
    pub fn nuovo(mondo: M, dati: PathBuf, sola_lettura: bool, pubblica: Box<dyn FnMut(&Quadro) + Send>) -> Self {
        let mut q = Quadro::default();
        let archivi = bozze::carica(&dati.join("device-drafts-v2.json")).unwrap_or_else(|e| {
            q.avviso = Some(e);
            Archivi::new()
        });
        q.profili = bozze::carica_profili(&dati.join("profiles.json")).unwrap_or_else(|e| {
            q.avviso = Some(e);
            vec![]
        });
        let ora = Instant::now();
        Self { mondo, dati, sola_lettura, vivi: HashMap::new(), q, archivi, code: HashMap::new(), prossima: ora, prossimo_ghub: ora, visibile: true, sospeso: false, pubblica }
    }

    pub fn ciclo(mut self, posta: Receiver<Posta>) {
        loop {
            self.passo(Instant::now());
            (self.pubblica)(&self.q);
            let attesa = self.sveglia().saturating_duration_since(Instant::now()).max(Duration::from_millis(5));
            match posta.recv_timeout(attesa) {
                Ok((_, Comando::Fine)) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(c) => {
                    let (numeri, coda): (Vec<u64>, Vec<Comando>) = std::iter::once(c).chain(posta.try_iter()).unzip();
                    for (i, c) in coda.iter().enumerate() {
                        if *c == Comando::Fine {
                            return self.saluta();
                        }
                        // Di una raffica dello stesso cursore conta solo l'ultimo valore.
                        let superato = coda[i + 1..].iter().any(|d| match (c, d) {
                            (Comando::Sessione(a, _), Comando::Sessione(b, _)) | (Comando::Livelli(a, _), Comando::Livelli(b, _)) => a == b,
                            (Comando::Bozza(a, n, _), Comando::Bozza(b, m, _)) => a == b && n == m,
                            (Comando::Avviso, Comando::Avviso) | (Comando::Cerca, Comando::Cerca) => true,
                            _ => false,
                        });
                        if !superato {
                            self.esegui(c.clone(), Instant::now());
                        }
                        self.q.visto = self.q.visto.max(numeri[i]);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        self.saluta();
    }

    /// Prima di uscire si applica ciò che era in attesa, salvo che G HUB lo impedisca.
    fn saluta(&mut self) {
        for t in self.code.values_mut() {
            *t = Instant::now();
        }
        self.passo(Instant::now());
    }

    fn sveglia(&self) -> Instant {
        if self.sospeso {
            return Instant::now() + Duration::from_secs(3600);
        }
        let mut t = self.prossima;
        if self.visibile || !self.code.is_empty() {
            t = t.min(self.prossimo_ghub);
        }
        self.code.values().fold(t, |a, &b| a.min(b))
    }

    pub fn passo(&mut self, ora: Instant) {
        if self.sospeso {
            return;
        }
        if ora >= self.prossimo_ghub && (self.visibile || !self.code.is_empty()) {
            self.q.ghub = self.mondo.ghub();
            self.prossimo_ghub = ora + Duration::from_secs(3);
        }
        if ora >= self.prossima {
            self.cerca(ora);
        }
        let pronte: Vec<String> = self.code.iter().filter(|(_, t)| ora >= **t).map(|(k, _)| k.clone()).collect();
        for id in pronte {
            self.applica(&id, ora);
        }
    }

    fn cerca(&mut self, ora: Instant) {
        let presenti = self.mondo.presenti();
        let mut persi = vec![];
        for (id, v) in &mut self.vivi {
            let collegato = presenti.iter().any(|p| p.contenitore == v.contenitore);
            if !collegato {
                persi.push((id.clone(), Assenza::Scollegato));
            } else if v.d.leggi().is_err() {
                persi.push((id.clone(), Assenza::Standby));
            }
        }
        for (id, motivo) in persi {
            self.vivi.remove(&id);
            self.code.remove(&id);
            if let Some(m) = self.q.mouse.iter_mut().find(|m| m.id == id) {
                m.assente = Some(motivo);
                m.letto.batteria = None;
                m.letto.carica = Default::default();
                if m.scrittura == Scrittura::InCorso(0) {
                    m.scrittura = Scrittura::Nessuna;
                }
                m.fase = Fase::Ferma;
            }
        }
        // Un ricevitore staccato trasforma lo standby in scollegato, e viceversa.
        for m in self.q.mouse.iter_mut().filter(|m| m.assente.is_some()) {
            m.assente = Some(if presenti.iter().any(|p| p.contenitore == m.contenitore) { Assenza::Standby } else { Assenza::Scollegato });
        }
        self.q.silenzioso = false;
        for p in &presenti {
            if self.vivi.values().any(|v| v.contenitore == p.contenitore) {
                continue;
            }
            match self.mondo.collega(p) {
                Ok(d) => {
                    let id = d.id.clone();
                    self.vivi.insert(id.clone(), Vivo { contenitore: p.contenitore.clone(), d });
                    self.aggiorna(&id);
                    let vivo = self.vivi.get_mut(&id).unwrap();
                    if vivo.d.memoria_ok {
                        let e = vivo.d.leggi_memoria().err();
                        self.aggiorna(&id);
                        self.q.mouse.iter_mut().find(|m| m.id == id).unwrap().errore_memoria = e;
                    }
                    self.riporta_aero(&id);
                    self.ridici_bhop(&id);
                    self.riprendi_sessione(&id, ora);
                }
                Err(e) => self.q.silenzioso |= e == "nonRisponde",
            }
        }
        for id in self.vivi.keys().cloned().collect::<Vec<_>>() {
            let d = &mut self.vivi.get_mut(&id).unwrap().d;
            let e = if d.memoria_ok && d.memoria.is_none() { Some(d.leggi_memoria().err()) } else { None };
            self.aggiorna(&id);
            if let Some(e) = e {
                self.mio(&id).unwrap().errore_memoria = e;
            }
            // Può aver dormito e essersi svegliato fra un giro e l'altro.
            if self.riporta_aero(&id) {
                self.ridici_bhop(&id);
                self.riprendi_sessione(&id, ora);
            }
        }
        self.q.cercato = true;
        // In attesa di un mouse addormentato si guarda più spesso, ma solo a finestra aperta.
        let presto = self.visibile && (self.q.silenzioso || self.q.mouse.iter().any(|m| m.assente.is_some()));
        self.prossima = ora + Duration::from_secs(if presto { 5 } else { 30 });
    }

    /// Porta nel quadro ciò che il mouse ha detto davvero.
    fn aggiorna(&mut self, id: &str) {
        let Some(v) = self.vivi.get(id) else { return };
        let d = &v.d;
        let a = self.archivi.get(id);
        let slot = d.memoria.clone();
        let bozze = slot.iter().flatten().filter_map(|s| Some((s.settore, a?.bozza(s)?))).collect();
        let sessione = a.and_then(|a| a.session.as_ref()).map(|p| Sessione { dpi: p.dpi as u32, frequenza: p.rate as u8, lod: p.lod as u8 + 1 });
        let livelli = a.and_then(|a| a.levels).unwrap_or_else(|| Livelli::da_mouse(d.letto.x.min(65535) as u16));
        let spenti = a.map(|a| a.off.iter().map(|(k, v)| (*k, *v)).collect()).unwrap_or_default();
        let vecchio = self.q.mouse.iter().find(|m| m.id == id);
        let m = MouseQ {
            id: id.into(), modello: d.modello, nome: nome_modello(d.modello), collegamento: d.collegamento, letto: d.letto.clone(), dpis: d.dpis.clone(),
            frequenze: d.frequenze.clone(), ha_lod: d.ha_lod, ha_memoria: d.ha_memoria, memoria_ok: d.memoria_ok, slot, attivo: d.attivo, zone: d.zone.clone(),
            errore_memoria: vecchio.and_then(|m| m.errore_memoria.clone()), sessione, fase: vecchio.map(|m| m.fase.clone()).unwrap_or_default(), livelli, bozze, spenti,
            scrittura: vecchio.map(|m| m.scrittura.clone()).unwrap_or_default(), assente: None, contenitore: v.contenitore.clone(),
            tinta: d.tinta, ha_bhop: d.ha_bhop, bhop: a.and_then(|a| a.bhop).unwrap_or(0),
        };
        match self.q.mouse.iter_mut().find(|m| m.id == id) {
            Some(x) => *x = m,
            None => self.q.mouse.push(m),
        }
    }

    fn mio(&mut self, id: &str) -> Option<&mut MouseQ> {
        self.q.mouse.iter_mut().find(|m| m.id == id)
    }

    fn salva(&mut self) -> Result<(), String> {
        let f = self.dati.join("device-drafts-v2.json");
        crate::sistema::scrivi_file(&f, &serde_json::to_vec(&self.archivi).unwrap()).map_err(|_| "salvataggio".into())
    }
    fn salva_profili(&mut self) -> Result<(), String> {
        crate::sistema::scrivi_file(&self.dati.join("profiles.json"), &serde_json::to_vec_pretty(&self.q.profili).unwrap()).map_err(|_| "salvataggio".into())
    }

    /// Un mouse che si sveglia torna alla sua memoria: se si era scelto Aero lo si rimette al comando, coi valori di prima.
    fn riporta_aero(&mut self, id: &str) -> bool {
        let voluto = self.archivi.get(id).is_some_and(|a| a.app.unwrap_or(a.session.is_some()));
        let d = &self.vivi[id].d;
        if self.sola_lettura || !voluto || !d.ha_memoria || d.letto.modalita != 1 {
            return false;
        }
        // Con G HUB aperto comanda lui: si riprova al giro dopo.
        self.q.ghub = self.mondo.ghub();
        if self.q.ghub || self.vivi.get_mut(id).unwrap().d.imposta_modalita(2).is_err() {
            return false;
        }
        let ultimi = self.q.profili.iter().find(|p| p.automatic && p.device_id == id).cloned();
        let a = self.archivi.get_mut(id).unwrap();
        if a.session.is_none() {
            a.session = ultimi.map(|p| Profilo { automatic: false, name: "Profilo".into(), ..p });
            let _ = self.salva();
        }
        self.aggiorna(id);
        true
    }
    /// Il mouse ricorda il BHOP solo finché resta sveglio e comanda l'app: a ogni ritorno glielo si ridice, se è acceso.
    fn ridici_bhop(&mut self, id: &str) {
        let Some(ms) = self.archivi.get(id).and_then(|a| a.bhop).filter(|ms| *ms > 0) else { return };
        if self.sola_lettura {
            return;
        }
        if let Some(v) = self.vivi.get_mut(id).filter(|v| v.d.ha_bhop && v.d.letto.modalita != 1) {
            let _ = v.d.imposta_bhop(ms);
        }
    }
    fn comanda_aero(&mut self, id: &str, si: bool) {
        let a = self.archivi.entry(id.into()).or_default();
        if a.app != Some(si) {
            a.app = Some(si);
            let _ = self.salva();
        }
    }

    /// Una modifica rimasta in sospeso riparte da sola, mai verso un altro mouse.
    fn riprendi_sessione(&mut self, id: &str, ora: Instant) {
        let Some(p) = self.archivi.get(id).and_then(|a| a.session.clone()) else { return };
        let d = &self.vivi[id].d;
        if self.sola_lettura || self.code.contains_key(id) || (d.ha_memoria && d.letto.modalita != 2) {
            return;
        }
        if !p.adatto(id, &d.dpis, &d.frequenze) {
            self.mio(id).unwrap().fase = Fase::Fallita("valori".into());
            return;
        }
        let l = &d.letto;
        if l.x == p.dpi as u32 && l.y == l.x && l.frequenza == p.rate as u8 && (!d.ha_lod || l.lod == p.lod as u8 + 1) {
            self.archivi.get_mut(id).unwrap().session = None;
            let _ = self.salva();
            self.aggiorna(id);
            self.mio(id).unwrap().fase = Fase::Confermata;
            return;
        }
        self.code.insert(id.into(), ora + RITARDO);
        self.mio(id).unwrap().fase = Fase::InAttesa;
    }

    fn accoda(&mut self, id: &str, s: Sessione, ora: Instant) -> Result<(), String> {
        let d = &self.vivi.get(id).ok_or("nonRisponde")?.d;
        if d.ha_memoria && d.letto.modalita != 2 {
            return Err("modalita".into());
        }
        let dpi = mouse::vicino(&d.dpis, s.dpi).ok_or("valori")?;
        let p = Profilo { name: "Profilo".into(), dpi: dpi as i32, rate: s.frequenza.into(), lod: if d.ha_lod { i32::from(s.lod) - 1 } else { 0 }, automatic: false, device_id: id.into(), levels: None, wired: None };
        if !p.adatto(id, &d.dpis, &d.frequenze) {
            return Err("valori".into());
        }
        self.archivi.entry(id.into()).or_default().session = Some(p);
        self.salva()?;
        self.aggiorna(id);
        if self.sola_lettura {
            // Nelle prove la scelta resta sul PC di prova e il mouse non riceve nulla.
            self.mio(id).unwrap().fase = Fase::Fallita("solaLettura".into());
            return Ok(());
        }
        self.code.insert(id.into(), ora + RITARDO);
        let ghub = self.q.ghub;
        self.mio(id).unwrap().fase = if ghub { Fase::AttesaGhub } else { Fase::InAttesa };
        Ok(())
    }

    fn applica(&mut self, id: &str, ora: Instant) {
        self.q.ghub = self.mondo.ghub();
        if self.q.ghub {
            self.code.insert(id.into(), ora + Duration::from_secs(2));
            if let Some(m) = self.mio(id) {
                m.fase = Fase::AttesaGhub;
            }
            return;
        }
        self.code.remove(id);
        let Some(p) = self.archivi.get(id).and_then(|a| a.session.clone()) else { return };
        if let Some(m) = self.mio(id) {
            m.fase = Fase::Applico;
        }
        (self.pubblica)(&self.q);
        let Some(v) = self.vivi.get_mut(id) else { return };
        let esito = v.d.applica(p.dpi as u32, p.rate as u8, p.lod as u8 + 1);
        let fase = match esito {
            Ok(()) => {
                let a = self.archivi.get_mut(id).unwrap();
                (a.session, a.app) = (None, Some(true));
                let mut auto = Profilo { automatic: true, name: "Automatico".into(), ..p };
                match self.q.profili.iter_mut().find(|x| x.automatic && x.device_id == id) {
                    Some(x) => {
                        auto.name = x.name.clone();
                        *x = auto;
                    }
                    None => self.q.profili.push(auto),
                }
                match self.salva().and_then(|_| self.salva_profili()) {
                    Ok(()) => Fase::Confermata,
                    Err(e) => Fase::Fallita(e),
                }
            }
            Err(e) => Fase::Fallita(e),
        };
        self.aggiorna(id);
        self.mio(id).unwrap().fase = fase;
    }

    pub fn esegui(&mut self, c: Comando, ora: Instant) {
        let id = match &c {
            Comando::Sessione(i, _) | Comando::Riprova(i) | Comando::Livelli(i, _) | Comando::Bozza(i, ..) | Comando::LeggiMemoria(i) | Comando::Scrivi(i, _)
            | Comando::UsaProfilo(i, _) | Comando::UsaApp(i) | Comando::Luce(i, ..) | Comando::SalvaProfilo(i, _) | Comando::ApplicaProfilo(i, _)
            | Comando::Bhop(i, _) | Comando::ImportaProfili(i, _) | Comando::AggiornaProfili(i, _) | Comando::EsportaProfili(i, _) => i.clone(),
            _ => String::new(),
        };
        self.q.avviso = None;
        if let Err(e) = self.fai(c, &id, ora) {
            self.q.avviso = Some(e);
        }
    }

    fn puo_scrivere(&mut self) -> Result<(), String> {
        if self.sola_lettura {
            return Err("solaLettura".into());
        }
        self.q.ghub = self.mondo.ghub();
        if self.q.ghub { Err("ghub".into()) } else { Ok(()) }
    }

    fn fai(&mut self, c: Comando, id: &str, ora: Instant) -> Result<(), String> {
        match c {
            Comando::Cerca => self.prossima = ora,
            Comando::Avviso => {
                let mut cambiati = vec![];
                for (id, v) in &mut self.vivi {
                    if v.d.leggi().is_ok() {
                        cambiati.push(id.clone());
                    }
                }
                for id in cambiati {
                    self.aggiorna(&id);
                    if self.riporta_aero(&id) {
                        self.ridici_bhop(&id);
                        self.riprendi_sessione(&id, ora);
                    }
                }
            }
            Comando::Sessione(_, s) => self.accoda(id, s, ora)?,
            Comando::Riprova(_) => {
                let s = self.mio(id).and_then(|m| m.sessione).ok_or("valori")?;
                self.accoda(id, s, ora)?;
            }
            Comando::Livelli(_, l) => {
                if l.accesi() == 0 || !l.enabled[l.in_uso()] {
                    return Err("ultimoLivello".into());
                }
                self.archivi.entry(id.into()).or_default().levels = Some(l);
                if let Some(m) = self.mio(id) {
                    m.livelli = l;
                }
                self.salva()?;
            }
            Comando::Bozza(_, n, b) => {
                let s = self.mio(id).and_then(|m| m.slot(n).cloned()).ok_or("nonSupportato")?;
                if b.is_some_and(|b| b.livelli.accesi() == 0 || !b.livelli.enabled[b.livelli.in_uso()]) {
                    return Err("ultimoLivello".into());
                }
                self.archivi.entry(id.into()).or_default().metti(id, &s, b);
                let nuova = self.archivi[id].bozza(&s);
                let m = self.mio(id).unwrap();
                match nuova {
                    Some(b) => m.bozze.insert(n, b),
                    None => m.bozze.remove(&n),
                };
                if matches!(m.scrittura, Scrittura::Fallita(k, _) | Scrittura::Verificata(k) | Scrittura::Inviata(k) if k == n) {
                    m.scrittura = Scrittura::Nessuna;
                }
                self.salva()?;
            }
            Comando::Bhop(_, ms) => {
                if ms > 1000 || !ms.is_multiple_of(100) {
                    return Err("valori".into());
                }
                let prima = self.archivi.entry(id.into()).or_default().bhop.replace(ms);
                self.salva()?;
                self.aggiorna(id);
                if self.sola_lettura {
                    return Ok(());
                }
                let d = &mut self.vivi.get_mut(id).ok_or("nonRisponde")?.d;
                if d.letto.modalita == 1 {
                    // Comanda la memoria del mouse: la scelta resta scritta e vale appena torna Aero.
                    return Ok(());
                }
                let r = d.imposta_bhop(ms);
                if r.is_err() {
                    // Non ha preso: a schermo torna quello che c'era.
                    self.archivi.get_mut(id).unwrap().bhop = prima;
                    self.salva()?;
                    self.aggiorna(id);
                }
                r?;
            }
            Comando::LeggiMemoria(_) => {
                let v = self.vivi.get_mut(id).ok_or("nonRisponde")?;
                let e = v.d.leggi_memoria().err();
                self.aggiorna(id);
                self.mio(id).unwrap().errore_memoria = e;
            }
            Comando::Scrivi(_, n) => self.scrivi(id, n)?,
            Comando::UsaProfilo(_, n) => {
                self.puo_scrivere()?;
                self.code.remove(id);
                let r = self.vivi.get_mut(id).ok_or("nonRisponde")?.d.usa_profilo(n);
                self.aggiorna(id);
                self.mio(id).unwrap().fase = Fase::Ferma;
                r?;
                self.comanda_aero(id, false);
            }
            Comando::UsaApp(_) => {
                self.puo_scrivere()?;
                let r = self.vivi.get_mut(id).ok_or("nonRisponde")?.d.imposta_modalita(2);
                self.aggiorna(id);
                r?;
                self.comanda_aero(id, true);
                self.ridici_bhop(id);
                self.riprendi_sessione(id, ora);
            }
            Comando::Luce(_, zona, acceso, rgb) => {
                self.puo_scrivere()?;
                let r = self.vivi.get_mut(id).ok_or("nonRisponde")?.d.accendi(zona, acceso, rgb);
                self.aggiorna(id);
                r?;
            }
            Comando::SalvaProfilo(_, nome) => {
                let m = self.mio(id).ok_or("nonRisponde")?;
                let s = m.sessione.unwrap_or(Sessione { dpi: m.letto.x, frequenza: m.letto.frequenza, lod: m.letto.lod });
                let p = Profilo { name: nome.trim().into(), dpi: s.dpi as i32, rate: s.frequenza.into(), lod: i32::from(s.lod.max(1)) - 1, automatic: false, device_id: id.into(), levels: None, wired: None };
                if !p.valido(id) || self.q.profili.len() >= 200 {
                    return Err("valori".into());
                }
                self.q.profili.push(p);
                self.salva_profili()?;
            }
            Comando::ApplicaProfilo(_, i) => {
                let p = self.q.profili.get(i).cloned().ok_or("valori")?;
                // Con i suoi livelli, se li ha e se questo mouse li sa usare tutti.
                let sa = |m: &MouseQ, l: &Livelli| (0..5).all(|i| !l.enabled[i] || m.dpis.binary_search(&u32::from(l.dpi[i])).is_ok());
                if let Some(l) = p.levels.filter(|l| !p.automatic && l.buoni() && self.mio(id).is_some_and(|m| sa(m, l))) {
                    self.archivi.entry(id.into()).or_default().levels = Some(l);
                    self.mio(id).unwrap().livelli = l;
                    self.salva()?;
                }
                self.accoda(id, Sessione { dpi: p.dpi as u32, frequenza: p.rate as u8, lod: p.lod as u8 + 1 }, ora)?;
            }
            Comando::EliminaProfilo(i, p) => {
                if self.q.profili.get(i) == Some(&p) {
                    self.q.profili.remove(i);
                    self.salva_profili()?;
                }
            }
            Comando::RimettiProfilo(i, p) => {
                self.q.profili.insert(i.min(self.q.profili.len()), p);
                self.salva_profili()?;
            }
            Comando::ImportaProfili(_, ref f) | Comando::AggiornaProfili(_, ref f) => {
                let b = std::fs::read(f).map_err(|_| "file")?;
                let v: Vec<serde_json::Value> = if b.len() > 1_000_000 { return Err("file".into()) } else { serde_json::from_slice(&b).map_err(|_| "file")? };
                if v.len() > 200 {
                    return Err("file".into());
                }
                // Quelli preparati da Aero dicono già di quale mouse sono; da un file vanno al mouse che si sta guardando.
                let aggiorna = matches!(c, Comando::AggiornaProfili(..));
                let (mut nuovi, mut uguali, mut scartati) = (0, 0, 0);
                for v in v {
                    let Ok(p) = serde_json::from_value::<Profilo>(v) else {
                        scartati += 1;
                        continue;
                    };
                    let suo = if aggiorna && self.q.mouse.iter().any(|m| m.id == p.device_id) { p.device_id.clone() } else { id.to_string() };
                    let mut p = Profilo { device_id: suo.clone(), automatic: false, levels: p.levels.filter(Livelli::buoni), wired: p.wired.filter(|w| *w <= 6), ..p };
                    // Uno sbagliato resta fuori: gli altri arrivano lo stesso.
                    if !p.valido(&suo) || self.q.profili.len() >= 200 {
                        scartati += 1;
                        continue;
                    }
                    if self.q.profili.contains(&p) {
                        uguali += 1;
                        continue;
                    }
                    let c_e = |q: &Quadro, nome: &str| q.profili.iter().position(|x| !x.automatic && x.device_id == suo && x.name == nome);
                    match c_e(&self.q, &p.name) {
                        Some(i) if aggiorna => self.q.profili[i] = p,
                        Some(_) => {
                            // Stesso nome ma valori diversi: entrambi, e si distinguono.
                            let base: String = p.name.chars().take(56).collect();
                            if let Some(nome) = (2..100).map(|n| format!("{base} {n}")).find(|n| c_e(&self.q, n).is_none()) {
                                p.name = nome;
                            }
                            self.q.profili.push(p);
                        }
                        None => self.q.profili.push(p),
                    }
                    nuovi += 1;
                }
                if nuovi + uguali == 0 {
                    return Err("file".into());
                }
                if nuovi > 0 {
                    self.salva_profili()?;
                }
                if !aggiorna {
                    self.q.importati = (self.q.importati.0 + 1, nuovi, scartati);
                }
            }
            Comando::EsportaProfili(_, f) => {
                let v: Vec<&Profilo> = self.q.profili.iter().filter(|p| p.device_id == id).collect();
                crate::sistema::scrivi_file(&f, &serde_json::to_vec_pretty(&v).unwrap()).map_err(|_| "file")?;
            }
            Comando::Visibile(v) => {
                self.visibile = v;
                if v {
                    (self.prossima, self.prossimo_ghub) = (ora, ora);
                }
            }
            Comando::Sospendi => {
                self.sospeso = true;
                self.code.clear();
                for (id, _) in self.vivi.drain().collect::<Vec<_>>() {
                    self.mio(&id).unwrap().assente = Some(Assenza::Standby);
                }
            }
            Comando::Riprendi => {
                self.sospeso = false;
                self.prossima = ora + Duration::from_secs(1);
            }
            Comando::Fine => {}
        }
        Ok(())
    }

    fn scrivi(&mut self, id: &str, n: u8) -> Result<(), String> {
        let m = self.mio(id).ok_or("nonRisponde")?;
        // Una seconda richiesta uguale non consuma un'altra scrittura della memoria.
        if m.da_scrivere(n) == 0 {
            return Ok(());
        }
        let s = m.slot(n).cloned().ok_or("nonSupportato")?;
        let b = m.bozze.get(&n).copied().ok_or("valori")?;
        m.scrittura = Scrittura::InCorso(n);
        (self.pubblica)(&self.q);
        let esito = self.puo_scrivere().and_then(|_| {
            let copie = self.dati.join("backups");
            let v = self.vivi.get_mut(id).ok_or("nonRisponde")?;
            let in_uso = v.d.letto.modalita == 1 && v.d.attivo == n;
            let r = v.d.scrivi_memoria(n, &b.valori(), &s.grezzo, &copie, || true)?.0;
            // Il profilo già in uso si riattiva, altrimenti il mouse terrebbe i valori vecchi.
            if in_uso && r == Scritto::Verificato {
                let _ = v.d.usa_profilo(n);
            }
            Ok(r)
        });
        let stato = match esito {
            Ok(r) => {
                let a = self.archivi.entry(id.into()).or_default();
                a.memory.remove(&n);
                a.off.insert(n, b.livelli.ordinati().dpi);
                let _ = self.salva();
                if r == Scritto::Inviato { Scrittura::Inviata(n) } else { Scrittura::Verificata(n) }
            }
            Err(e) => Scrittura::Fallita(n, e),
        };
        self.aggiorna(id);
        self.mio(id).unwrap().scrittura = stato;
        Ok(())
    }
}

impl Quadro {
    /// Finché il ciclo non ha eseguito l'ultima scelta, a schermo resta la scelta e non il valore di prima.
    pub fn tieni_scelte(&mut self, vecchio: &Quadro) {
        for m in &mut self.mouse {
            if let Some(v) = vecchio.mouse.iter().find(|v| v.id == m.id) {
                (m.livelli, m.sessione, m.bozze, m.bhop) = (v.livelli, v.sessione, v.bozze.clone(), v.bhop);
            }
        }
    }
}

/// Avvia il ciclo vero su un thread. `avvisa` risveglia la finestra a ogni novità.
pub struct Maniglia {
    posta: Sender<Posta>,
    pub inviati: std::cell::Cell<u64>,
    pub quadro: Arc<Mutex<Quadro>>,
    filo: Option<std::thread::JoinHandle<()>>,
}

impl Maniglia {
    pub fn avvia(dati: PathBuf, sola_lettura: bool, avvisa: impl Fn() + Send + 'static) -> Self {
        let (posta, arrivo) = channel();
        let quadro = Arc::new(Mutex::new(Quadro::default()));
        let (q, a) = (quadro.clone(), posta.clone());
        let filo = std::thread::Builder::new()
            .name("Aero mouse".into())
            .spawn(move || {
                let mut ultimo = Quadro::default();
                Motore::nuovo(Windows { avvisa: a }, dati, sola_lettura, Box::new(move |n| {
                    if *n != ultimo {
                        ultimo = n.clone();
                        *q.lock().unwrap() = n.clone();
                        avvisa();
                    }
                }))
                .ciclo(arrivo);
            })
            .ok();
        Self { posta, inviati: Default::default(), quadro, filo }
    }
    pub fn manda(&self, c: Comando) {
        self.inviati.set(self.inviati.get() + 1);
        let _ = self.posta.send((self.inviati.get(), c));
    }
    /// Attende la fine senza restare appeso a un driver bloccato.
    pub fn chiudi(&mut self) {
        self.manda(Comando::Fine);
        if let Some(f) = self.filo.take() {
            let limite = Instant::now() + Duration::from_secs(6);
            while !f.is_finished() && Instant::now() < limite {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::mouse::prove::Finto;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct Scena {
        presente: bool,
        muto: bool,
        ghub: bool,
    }
    /// Un solo mouse finto, che si può staccare, addormentare o contendere con G HUB.
    struct Teatro {
        scena: Rc<RefCell<Scena>>,
        finto: Rc<RefCell<Finto>>,
    }
    struct Filo(Rc<RefCell<Finto>>, Rc<RefCell<Scena>>);
    impl Canale for Filo {
        fn chiama(&mut self, i: u8, f: u8, d: &[u8]) -> Result<Vec<u8>, String> {
            if self.1.borrow().muto { Err("noAck".into()) } else { self.0.borrow_mut().chiama(i, f, d) }
        }
    }
    impl Mondo for Teatro {
        type C = Filo;
        fn presenti(&mut self) -> Vec<Presente> {
            if self.scena.borrow().presente { vec![Presente { prodotto: 0xc54d, contenitore: "c".into(), percorsi: vec![] }] } else { vec![] }
        }
        fn collega(&mut self, p: &Presente) -> Result<Dispositivo<Filo>, String> {
            Dispositivo::apri(Filo(self.finto.clone(), self.scena.clone()), p.prodotto, "c:1").map_err(|_| "nonRisponde".into())
        }
        fn ghub(&mut self) -> bool {
            self.scena.borrow().ghub
        }
    }

    struct Banco {
        m: Motore<Teatro>,
        scena: Rc<RefCell<Scena>>,
        finto: Rc<RefCell<Finto>>,
        ora: Instant,
        dir: PathBuf,
    }
    const ID: &str = "superlight2:D21CABEA";

    impl Banco {
        fn nuovo(nome: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("aero-motore-{}-{nome}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self::su(dir, false)
        }
        fn su(dir: PathBuf, sola: bool) -> Self {
            let scena = Rc::new(RefCell::new(Scena { presente: true, ..Default::default() }));
            let finto = Rc::new(RefCell::new(Finto::nuovo()));
            let m = Motore::nuovo(Teatro { scena: scena.clone(), finto: finto.clone() }, dir.clone(), sola, Box::new(|_| {}));
            let mut b = Self { m, scena, finto, ora: Instant::now(), dir };
            b.avanti(0);
            b
        }
        fn avanti(&mut self, ms: u64) {
            self.ora += Duration::from_millis(ms);
            self.m.passo(self.ora);
        }
        fn fai(&mut self, c: Comando) {
            self.m.esegui(c, self.ora);
        }
        fn q(&self) -> &MouseQ {
            &self.m.q.mouse[0]
        }
    }
    impl Drop for Banco {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn la_modifica_si_applica_da_sola_e_vince_l_ultima() {
        let mut b = Banco::nuovo("auto");
        assert_eq!((b.q().letto.x, b.q().fase.clone()), (1230, Fase::Ferma));
        for dpi in [1000, 1600] {
            b.fai(Comando::Sessione(ID.into(), Sessione { dpi, frequenza: 6, lod: 1 }));
            b.avanti(500);
        }
        assert_eq!((b.finto.borrow().scritture, b.q().fase.clone()), (0, Fase::InAttesa));
        b.avanti(500);
        assert_eq!((b.finto.borrow().scritture, b.q().letto.x, b.q().fase.clone()), (1, 1600, Fase::Confermata));
        assert_eq!(b.q().sessione, None);
        assert!(b.m.q.profili[0].automatic && b.m.q.profili[0].dpi == 1600);
    }

    #[test]
    fn ghub_rimanda_e_poi_si_riprende() {
        let mut b = Banco::nuovo("ghub");
        b.scena.borrow_mut().ghub = true;
        b.fai(Comando::Sessione(ID.into(), Sessione { dpi: 800, frequenza: 3, lod: 2 }));
        b.avanti(1000);
        assert_eq!((b.q().fase.clone(), b.finto.borrow().scritture), (Fase::AttesaGhub, 0));
        b.scena.borrow_mut().ghub = false;
        b.avanti(2100);
        assert_eq!((b.q().fase.clone(), b.q().letto.x), (Fase::Confermata, 800));
    }

    #[test]
    fn scollegato_a_meta_modifica_non_perde_nulla() {
        let mut b = Banco::nuovo("scollega");
        b.fai(Comando::Sessione(ID.into(), Sessione { dpi: 800, frequenza: 3, lod: 2 }));
        let s = b.q().slot(1).unwrap().clone();
        let mut z = b.q().bozza(&s);
        z.livelli.dpi[0] = 850;
        b.fai(Comando::Bozza(ID.into(), 1, Some(z)));
        b.scena.borrow_mut().presente = false;
        b.fai(Comando::Cerca);
        b.avanti(0);
        assert_eq!((b.q().assente, b.q().letto.batteria), (Some(Assenza::Scollegato), None));
        assert_eq!((b.q().da_scrivere(1), b.finto.borrow().scritture), (1, 0));
        b.scena.borrow_mut().presente = true;
        b.avanti(5000);
        assert_eq!((b.q().assente, b.q().fase.clone(), b.q().da_scrivere(1)), (None, Fase::InAttesa, 1));
        b.avanti(1000);
        assert_eq!(b.q().letto.x, 800);
    }

    #[test]
    fn un_quadro_in_ritardo_non_cancella_la_scelta_appena_fatta() {
        let b = Banco::nuovo("ritardo");
        let mut locale = b.m.q.clone();
        locale.mouse[0].livelli.dpi[0] = 1000;
        let mut arrivato = b.m.q.clone();
        arrivato.mouse[0].letto.batteria = Some(50);
        arrivato.tieni_scelte(&locale);
        assert_eq!((arrivato.mouse[0].livelli.dpi[0], arrivato.mouse[0].letto.batteria), (1000, Some(50)));
    }

    /// Un file importato: i livelli restano, uno sbagliato non blocca gli altri, niente doppioni, e applicarlo porta tutto.
    #[test]
    fn importare_tiene_i_livelli_e_scarta_solo_gli_sbagliati() {
        let mut b = Banco::nuovo("importa");
        let livelli = Livelli::da_elenco(&[400, 1200, 3200], 1200).unwrap();
        let p = |nome: &str, dpi: i32, l: Option<Livelli>| Profilo { name: nome.into(), dpi, rate: 3, lod: 1, automatic: false, device_id: "di un altro PC".into(), levels: l, wired: None };
        let f = b.dir.join("miei.json");
        let scrivi = |v: &[Profilo], altro: &str| {
            let mut j = serde_json::to_value(v).unwrap();
            j.as_array_mut().unwrap().extend(serde_json::from_str::<Vec<serde_json::Value>>(altro).unwrap());
            crate::sistema::scrivi_file(&f, j.to_string().as_bytes()).unwrap();
        };
        let miei = |b: &Banco| b.m.q.profili.iter().filter(|p| !p.automatic).cloned().collect::<Vec<_>>();
        scrivi(&[p("Gioco", 1200, Some(livelli)), p("", 800, None)], r#"[{"Name":"rotto"}, 7]"#);
        b.fai(Comando::ImportaProfili(ID.into(), f.clone()));
        assert_eq!((b.m.q.avviso.clone(), b.m.q.importati), (None, (1, 1, 3)));
        assert_eq!((miei(&b).len(), miei(&b)[0].levels, miei(&b)[0].device_id.as_str()), (1, Some(livelli), ID));
        // Lo stesso file un'altra volta non aggiunge niente; un altro con lo stesso nome sì, e si distingue.
        scrivi(&[p("Gioco", 1200, Some(livelli)), p("Gioco", 1600, None)], "[]");
        b.fai(Comando::ImportaProfili(ID.into(), f.clone()));
        assert_eq!((b.m.q.importati, miei(&b).iter().map(|p| (p.name.clone(), p.dpi)).collect::<Vec<_>>()), ((2, 1, 0), vec![("Gioco".into(), 1200), ("Gioco 2".into(), 1600)]));
        // Applicarlo porta il DPI e i suoi livelli, e si ricordano.
        let i = b.m.q.profili.iter().position(|p| p.name == "Gioco").unwrap();
        b.fai(Comando::ApplicaProfilo(ID.into(), i));
        b.avanti(1000);
        assert_eq!((b.q().letto.x, b.q().livelli), (1200, livelli));
        // Quelli preparati da Aero vanno al mouse che dicono, e con lo stesso nome si aggiornano.
        let suo = Profilo { device_id: ID.into(), ..p("Gioco", 800, None) };
        scrivi(&[suo], "[]");
        b.fai(Comando::AggiornaProfili(ID.into(), f.clone()));
        assert_eq!((miei(&b).len(), miei(&b)[0].dpi, b.m.q.importati.0), (2, 800, 2));
        // Niente di buono: lo si dice, e non cambia nulla.
        scrivi(&[], "[1, 2]");
        b.fai(Comando::ImportaProfili(ID.into(), f.clone()));
        assert_eq!((b.m.q.avviso.as_deref(), miei(&b).len()), (Some("file"), 2));
        // Livelli senza senso non entrano.
        assert!(Livelli::da_elenco(&[400, 800], 1600).is_none() && Livelli::da_elenco(&[], 800).is_none() && Livelli::da_elenco(&[800, 90000], 800).is_none());
        assert!(!Livelli { stage: 9, ..livelli }.buoni() && !Livelli { stage: 4, ..livelli }.buoni());
    }

    #[test]
    fn il_bhop_si_ricorda_e_si_ridice_al_risveglio() {
        let mut b = Banco::nuovo("bhop");
        assert!(b.q().ha_bhop && b.q().bhop == 0 && b.finto.borrow().bhop.is_empty(), "spento: al mouse non si dice nulla");
        b.fai(Comando::Bhop(ID.into(), 300));
        assert_eq!((b.q().bhop, b.finto.borrow().bhop.clone()), (300, vec![30]));
        b.fai(Comando::UsaApp(ID.into()));
        b.avanti(1000);
        b.finto.borrow_mut().bhop.clear();
        b.scena.borrow_mut().muto = true;
        b.fai(Comando::Cerca);
        b.avanti(0);
        b.scena.borrow_mut().muto = false;
        b.finto.borrow_mut().risveglia();
        b.avanti(5000);
        b.avanti(1000);
        assert_eq!(b.finto.borrow().bhop.last(), Some(&30), "dopo il sonno glielo si ridice");
        b.fai(Comando::Bhop(ID.into(), 0));
        assert_eq!((b.q().bhop, b.finto.borrow().bhop.last().copied()), (0, Some(0)));
        b.fai(Comando::Bhop(ID.into(), 250));
        assert_eq!(b.q().bhop, 0, "un tempo che il mouse non accetta non resta scritto");
    }
    #[test]
    fn chi_dorme_e_poi_si_stacca_risulta_staccato() {
        let mut b = Banco::nuovo("dorme-stacca");
        b.scena.borrow_mut().muto = true;
        b.avanti(31_000);
        assert_eq!(b.q().assente, Some(Assenza::Standby));
        b.scena.borrow_mut().presente = false;
        b.avanti(31_000);
        assert_eq!(b.q().assente, Some(Assenza::Scollegato), "il ricevitore non c'è più");
        b.scena.borrow_mut().presente = true;
        b.avanti(31_000);
        assert_eq!(b.q().assente, Some(Assenza::Standby), "ricollegato, ma dorme ancora");
        b.scena.borrow_mut().muto = false;
        b.avanti(31_000);
        assert_eq!(b.q().assente, None);
    }
    #[test]
    fn standby_distinto_da_scollegato() {
        let mut b = Banco::nuovo("standby");
        b.scena.borrow_mut().muto = true;
        b.fai(Comando::Cerca);
        b.avanti(0);
        assert_eq!((b.q().assente, b.m.q.silenzioso), (Some(Assenza::Standby), true));
        b.scena.borrow_mut().muto = false;
        b.avanti(5000);
        assert_eq!(b.q().assente, None);
    }

    /// Visto sul mouse vero il 31 dicembre 2026: dopo aver dormito torna alla sua memoria, coi valori di quella.
    #[test]
    fn dopo_aver_dormito_comanda_chi_comandava_prima() {
        let mut b = Banco::nuovo("risveglio");
        let dorme = |b: &mut Banco| {
            b.scena.borrow_mut().muto = true;
            b.fai(Comando::Cerca);
            b.avanti(0);
            b.scena.borrow_mut().muto = false;
            b.finto.borrow_mut().risveglia();
        };
        b.fai(Comando::Sessione(ID.into(), Sessione { dpi: 1600, frequenza: 6, lod: 1 }));
        b.avanti(1000);
        dorme(&mut b);
        b.avanti(5000);
        b.avanti(1000);
        assert_eq!((b.q().letto.modalita, b.q().letto.x, b.q().letto.frequenza, b.q().sessione), (2, 1600, 6, None), "Aero di nuovo al comando, coi valori di prima");
        // Anche se il sonno è passato inosservato fra un giro e l'altro.
        b.finto.borrow_mut().risveglia();
        b.fai(Comando::Avviso);
        b.avanti(1000);
        assert_eq!((b.q().letto.modalita, b.q().letto.x), (2, 1600));
        // Con G HUB aperto non si tocca nulla; chiuso lui, si riprende.
        b.scena.borrow_mut().ghub = true;
        dorme(&mut b);
        b.avanti(5000);
        assert_eq!(b.q().letto.modalita, 1);
        b.scena.borrow_mut().ghub = false;
        b.avanti(31_000);
        b.avanti(1000);
        assert_eq!((b.q().letto.modalita, b.q().letto.x), (2, 1600));
        // Chi ha scelto la memoria del mouse la ritrova accesa.
        b.fai(Comando::UsaProfilo(ID.into(), 1));
        dorme(&mut b);
        b.avanti(5000);
        b.avanti(1000);
        assert_eq!(b.q().letto.modalita, 1);
        b.fai(Comando::UsaApp(ID.into()));
        assert_eq!(b.q().letto.modalita, 2);
    }

    #[test]
    fn scrittura_dei_livelli_nella_memoria() {
        let mut b = Banco::nuovo("memoria");
        let s = b.q().slot(1).unwrap().clone();
        let mut z = b.q().bozza(&s);
        (z.livelli.dpi[0], z.livelli.enabled[1], z.livelli.stage) = (900, false, 2);
        b.fai(Comando::Bozza(ID.into(), 1, Some(z)));
        assert_eq!(b.q().da_scrivere(1), 3);
        b.fai(Comando::Scrivi(ID.into(), 1));
        assert_eq!((b.q().scrittura.clone(), b.q().da_scrivere(1)), (Scrittura::Verificata(1), 0));
        let s = b.q().slot(1).unwrap().clone();
        assert_eq!((s.x, s.predefinito), ([900, 1600, 2400, 3200, 0], 1));
        // Il livello spento ricorda il suo valore, in fondo.
        assert_eq!(b.q().bozza(&s).livelli.dpi, [900, 1600, 2400, 3200, 1200]);
        assert_eq!(std::fs::read_dir(b.dir.join("backups")).unwrap().count(), 1);
        // Senza livelli accesi non si può restare.
        let mut z = b.q().bozza(&s);
        z.livelli.enabled = [false; 5];
        b.fai(Comando::Bozza(ID.into(), 1, Some(z)));
        assert_eq!(b.m.q.avviso.as_deref(), Some("ultimoLivello"));
    }

    #[test]
    fn scrittura_fallita_conserva_la_bozza() {
        let mut b = Banco::nuovo("fallita");
        let s = b.q().slot(1).unwrap().clone();
        let z = Bozza { frequenza: 6, ..b.q().bozza(&s) };
        b.fai(Comando::Bozza(ID.into(), 1, Some(z)));
        b.scena.borrow_mut().ghub = true;
        b.fai(Comando::Scrivi(ID.into(), 1));
        assert_eq!((b.q().scrittura.clone(), b.q().da_scrivere(1), b.finto.borrow().scritture), (Scrittura::Fallita(1, "ghub".into()), 1, 0));
    }

    #[test]
    fn in_sola_lettura_il_mouse_non_riceve_nulla() {
        let dir = std::env::temp_dir().join(format!("aero-motore-{}-sola", std::process::id()));
        let mut b = Banco::su(dir, true);
        b.fai(Comando::Sessione(ID.into(), Sessione { dpi: 800, frequenza: 3, lod: 2 }));
        b.avanti(2000);
        for c in [Comando::UsaProfilo(ID.into(), 1), Comando::UsaApp(ID.into()), Comando::Scrivi(ID.into(), 1)] {
            b.fai(c);
        }
        assert_eq!((b.finto.borrow().scritture, b.finto.borrow().modo, b.q().letto.x), (0, 2, 1230));
    }

    #[test]
    fn dopo_un_riavvio_riprende_solo_se_serve() {
        let dir = std::env::temp_dir().join(format!("aero-motore-{}-riavvio", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let scrivi = |dpi: u32| std::fs::write(dir.join("device-drafts-v2.json"), format!(r#"{{"{ID}":{{"Session":{{"Name":"P","Dpi":{dpi},"Rate":5,"Lod":1,"Automatic":false,"DeviceId":"{ID}"}},"Memory":{{}}}}}}"#)).unwrap();
        scrivi(1230);
        let b = Banco::su(dir.clone(), false);
        assert_eq!((b.q().fase.clone(), b.q().sessione, b.finto.borrow().scritture), (Fase::Confermata, None, 0));
        drop(b);
        std::fs::create_dir_all(&dir).unwrap();
        scrivi(1600);
        let mut b = Banco::su(dir, false);
        b.avanti(1000);
        assert_eq!((b.q().letto.x, b.finto.borrow().scritture), (1600, 1));
    }
}
