//! Mouse Logitech via HID++ 2.0: lettura, scrittura di sessione, memoria integrata, LED.
//! Ogni scrittura rilegge il mouse e confronta. Porta in Rust Hid.cs e Memory.cs.

use crate::hid;
use crate::memoria::{self, Slot, Valori};
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const LUNGO: u8 = 0x11;
const NOME: u16 = 0x0005;
const IDENTITA: u16 = 0x0003;
const BATTERIA: u16 = 0x1000;
const BATTERIA_UNICA: u16 = 0x1004;
const DPI: u16 = 0x2201;
const DPI_ESTESO: u16 = 0x2202;
const FREQUENZA: u16 = 0x8060;
const FREQUENZA_ESTESA: u16 = 0x8061;
const LUCI: u16 = 0x8070;
const PROFILI: u16 = 0x8100;
/// Il primo scatto della rotella non conta, se non ne segue un altro entro un tempo scelto.
const BHOP: u16 = 0x80e0;
/// Il tempo del BHOP in millisecondi, a passi di cento. Zero vuol dire spento.
pub const BHOP_TEMPI: (u16, u16) = (100, 1000);

pub type Esito<T> = Result<T, String>;

/// Una richiesta e la sua risposta, fino a 16 byte dopo l'intestazione.
pub trait Canale {
    fn chiama(&mut self, indice: u8, funzione: u8, dati: &[u8]) -> Esito<Vec<u8>>;
}

pub struct CanaleHid {
    file: Arc<File>,
    caps: hid::Caps,
    indirizzo: u8,
    sequenza: u8,
}

impl Canale for CanaleHid {
    fn chiama(&mut self, indice: u8, funzione: u8, dati: &[u8]) -> Esito<Vec<u8>> {
        if dati.len() > 16 {
            return Err("valori".into());
        }
        // La scrittura della memoria richiede più tempo di una lettura.
        let attesa = if matches!(funzione, 0x60 | 0x70 | 0x80) { 5 } else { 1 };
        let limite = Instant::now() + Duration::from_secs(attesa);
        // Il numero nei quattro bit bassi distingue le nostre risposte da quelle di G HUB.
        self.sequenza = if self.sequenza == 15 { 2 } else { self.sequenza + 1 };
        let segno = funzione | self.sequenza;
        let mut p = vec![0; self.caps.output];
        p[..4].copy_from_slice(&[LUNGO, self.indirizzo, indice, segno]);
        p[4..4 + dati.len()].copy_from_slice(dati);
        hid::transfer(&self.file, &mut p, true, limite)?;
        loop {
            let mut r = vec![0; self.caps.input];
            let n = hid::transfer(&self.file, &mut r, false, limite)?;
            if n < 7 || r[1] != self.indirizzo {
                continue;
            }
            if r[2..5] == [0xff, indice, segno] {
                return Err(format!("HID++ {:02X}", r[5]));
            }
            if r[2..4] == [indice, segno] {
                return Ok(r[4..n.min(20)].to_vec());
            }
        }
    }
}

/// I ricevitori condividono i codici prodotto: decide il nome comunicato dal mouse.
pub fn riconosci(prodotto: u16, nome: &str) -> Option<&'static str> {
    let nome = nome.to_uppercase();
    let parola = |t: &str| nome.split(|c: char| !c.is_alphanumeric() && c != '_').any(|p| p == t);
    match prodotto {
        0xc08b => Some("g502"),
        0xc54d | 0xc09b if !parola("DEX") && !parola("SE") && (nome.contains("PRO X 2") || nome.contains("PRO X SUPERLIGHT 2")) => Some("superlight2"),
        0xc53f | 0x4074 if nome.contains("G305") && !nome.contains("G305 X") => Some("g305"),
        _ => None,
    }
}

const DPI_BYTE: usize = 16 * 13;

/// Elenco big-endian: 0xE000 | passo significa "fino al valore dopo, a passi".
pub fn leggi_dpi(raw: &[u8]) -> Esito<Vec<u32>> {
    let no = || Err("dpi".to_string());
    if !(2..=DPI_BYTE).contains(&raw.len()) || (!raw.len().is_multiple_of(2) && raw.last() != Some(&0)) {
        return no();
    }
    let mut v: Vec<u32> = Vec::new();
    let mut parole = raw.as_chunks::<2>().0.iter().map(|w| u32::from(w[0]) << 8 | u32::from(w[1]));
    while let Some(n) = parole.next() {
        if n == 0 {
            if parole.any(|p| p != 0) {
                return no();
            }
            break;
        }
        if n & 0xe000 != 0xe000 {
            if v.last().is_some_and(|&u| n <= u) {
                return no();
            }
            v.push(n);
            continue;
        }
        let passo = n & 0x1fff;
        let (Some(&da), Some(a)) = (v.last(), parole.next()) else {
            return no();
        };
        if passo == 0 || a <= da || a >= 0xe000 || !(a - da).is_multiple_of(passo) {
            return no();
        }
        v.extend((da + passo..=a).step_by(passo as usize));
    }
    if v.is_empty() { no() } else { Ok(v) }
}

/// Il valore ammesso più vicino. A parità vince il più basso, come nel C#.
pub fn vicino(ammessi: &[u32], n: u32) -> Option<u32> {
    let (&primo, &ultimo) = (ammessi.first()?, ammessi.last()?);
    if n < primo || n > ultimo {
        return None;
    }
    let i = ammessi.partition_point(|&v| v < n);
    if i > 0 && n - ammessi[i - 1] <= ammessi[i] - n { Some(ammessi[i - 1]) } else { Some(ammessi[i]) }
}

fn frequenze_vecchie(maschera: u8) -> Vec<u8> {
    (0..4).filter(|c| maschera & (1 << ((8 >> c) - 1)) != 0).collect()
}
fn codice_vecchio(ms: u8) -> Esito<u8> {
    match ms {
        8 => Ok(0),
        4 => Ok(1),
        2 => Ok(2),
        1 => Ok(3),
        _ => Err("frequenza".into()),
    }
}
fn byte(r: &[u8], i: usize) -> Esito<u8> {
    r.get(i).copied().ok_or_else(|| "incompleta".into())
}
fn parola(r: &[u8], i: usize) -> Esito<u32> {
    Ok(u32::from(byte(r, i)?) << 8 | u32::from(byte(r, i + 1)?))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Carica {
    #[default]
    Ignota,
    No,
    Attiva,
    Completa,
    Errore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Collegamento {
    #[default]
    Ricevitore,
    Cavo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zona {
    pub indice: u8,
    pub posto: u32,
    pub fisso: bool,
    pub spegnibile: bool,
    pub effetto: u8,
    pub rgb: [u8; 3],
}

/// Di che colore è il guscio, come lo dice il mouse stesso. `Ignota`: non lo dice, o dice un colore che Aero non conosce.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tinta {
    #[default]
    Ignota,
    Nero,
    Bianco,
    Magenta,
    Blu,
    Lilla,
    Menta,
}
impl Tinta {
    /// La variante dello stesso modello: un numero che il mouse dà insieme alla sua identità.
    fn da(modello: &str, variante: u8) -> Self {
        match (modello, variante) {
            ("superlight2", 0 | 3) | ("g305", 0 | 1) | ("g502", 0) => Self::Nero,
            ("superlight2", 1 | 5) | ("g305", 2 | 3 | 12 | 13) => Self::Bianco,
            ("superlight2", 2 | 7) => Self::Magenta,
            ("g305", 4 | 5) => Self::Blu,
            ("g305", 6 | 7) => Self::Lilla,
            ("g305", 10 | 11) => Self::Menta,
            _ => Self::Ignota,
        }
    }
}

/// Quante ore restano, coi consumi che Logitech dichiara per ogni frequenza. Solo per chi li dichiara.
pub fn ore_rimaste(modello: &str, batteria: u8, frequenza: u8) -> Option<u32> {
    const MILLIWATT: [f32; 7] = [7.524, 8.157, 9.424, 11.490, 19.744, 30.081, 56.012];
    const MILLIWATTORA: f32 = 1060.;
    if modello != "superlight2" {
        return None;
    }
    Some((f32::from(batteria) / 100. * MILLIWATTORA / MILLIWATT.get(usize::from(frequenza))?).round() as u32)
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Letto {
    pub nome: String,
    pub batteria: Option<u8>,
    pub carica: Carica,
    pub x: u32,
    pub y: u32,
    pub lod: u8,
    pub frequenza: u8,
    /// 0 non esposta, 1 memoria integrata, 2 controllo dall'app.
    pub modalita: u8,
}

pub struct Dispositivo<C> {
    c: C,
    funzioni: HashMap<u16, u8>,
    pub id: String,
    pub modello: &'static str,
    pub collegamento: Collegamento,
    pub dpis: Arc<Vec<u32>>,
    pub frequenze: Vec<u8>,
    pub ha_lod: bool,
    y_separato: bool,
    dpi: u16,
    freq: u16,
    batt: u16,
    pub ha_memoria: bool,
    pub ha_bhop: bool,
    pub tinta: Tinta,
    pub memoria_ok: bool,
    pub posti: u8,
    pub letto: Letto,
    pub memoria: Option<Vec<Slot>>,
    pub attivo: u8,
    pub zone: Vec<Zona>,
    ultima_scrittura: Option<Instant>,
    pub ascolto: Option<Ascolto>,
}

#[derive(Debug, PartialEq)]
pub enum Scritto {
    /// Riletto e uguale a ciò che è stato inviato.
    Verificato,
    /// Il mouse ha accettato i dati ma non si è lasciato rileggere.
    Inviato,
    Invariato,
}

impl<C: Canale> Dispositivo<C> {
    fn vuoto(c: C) -> Self {
        Self {
            c, funzioni: HashMap::new(), id: String::new(), modello: "", collegamento: Collegamento::Ricevitore, dpis: Arc::default(),
            frequenze: vec![], ha_lod: false, y_separato: false, dpi: 0, freq: 0, batt: 0, ha_memoria: false, ha_bhop: false, tinta: Tinta::Ignota, memoria_ok: false, posti: 0,
            letto: Letto::default(), memoria: None, attivo: 0, zone: vec![], ultima_scrittura: None, ascolto: None,
        }
    }

    fn indice(&mut self, f: u16) -> Esito<u8> {
        if let Some(&i) = self.funzioni.get(&f) {
            return Ok(i);
        }
        let i = byte(&self.c.chiama(0, 0, &f.to_be_bytes())?, 0)?;
        self.funzioni.insert(f, i);
        Ok(i)
    }
    fn ha(&mut self, f: u16) -> Esito<bool> {
        Ok(self.indice(f)? != 0)
    }
    fn chiama(&mut self, f: u16, funzione: u8, dati: &[u8]) -> Esito<Vec<u8>> {
        match self.indice(f)? {
            0 => Err("nonSupportato".into()),
            i => self.c.chiama(i, funzione, dati),
        }
    }
    fn una(&mut self, a: u16, b: u16) -> Esito<u16> {
        for f in [a, b] {
            if self.ha(f)? {
                return Ok(f);
            }
        }
        Ok(0)
    }

    /// Riconosce il mouse e legge ciò che non cambia finché resta collegato.
    pub fn apri(c: C, prodotto: u16, connessione: &str) -> Esito<Self> {
        let mut d = Self::vuoto(c);
        let n = usize::from(byte(&d.chiama(NOME, 0, &[])?, 0)?);
        if !(1..=128).contains(&n) {
            return Err("nome".into());
        }
        let mut b = Vec::new();
        while b.len() < n {
            let p = d.chiama(NOME, 0x10, &[b.len() as u8])?;
            if p.is_empty() {
                return Err("incompleta".into());
            }
            b.extend(p.iter().take(n - b.len()));
        }
        let nome: String = String::from_utf8_lossy(&b).trim_end_matches('\0').into();
        d.modello = riconosci(prodotto, &nome).ok_or("modello")?;
        d.letto.nome = nome;
        d.collegamento = if matches!(prodotto, 0xc08b | 0xc09b) { Collegamento::Cavo } else { Collegamento::Ricevitore };
        d.id = connessione.into();
        if d.ha(IDENTITA)? {
            let r = d.chiama(IDENTITA, 0, &[])?;
            d.tinta = r.get(13).map_or(Tinta::Ignota, |&v| Tinta::da(d.modello, v));
            if let Some(u) = r.get(1..5).filter(|u| u.iter().any(|&b| b != 0) && u.iter().any(|&b| b != 255)) {
                d.id = format!("{}:{}", d.modello, u.iter().map(|b| format!("{b:02X}")).collect::<String>());
            }
        }
        d.dpi = d.una(DPI_ESTESO, DPI)?;
        d.freq = d.una(FREQUENZA_ESTESA, FREQUENZA)?;
        if d.dpi == 0 || d.freq == 0 {
            return Err("nonSupportato".into());
        }
        d.ha_memoria = d.ha(PROFILI)?;
        // Arrivato con un aggiornamento del mouse: chi non ce l'ha non vede l'opzione.
        d.ha_bhop = d.ha(BHOP)?;
        if d.ha_memoria {
            let i = d.chiama(PROFILI, 0, &[])?;
            d.posti = byte(&i, 3)?;
            d.memoria_ok = Self::formato_noto(&i)?;
        }
        let dpis = if d.dpi == DPI_ESTESO {
            let f = byte(&d.chiama(DPI_ESTESO, 0x10, &[0])?, 2)?;
            (d.y_separato, d.ha_lod) = (f & 1 != 0, f & 2 != 0);
            let mut v = Vec::new();
            for pagina in 0..16 {
                let p = d.chiama(DPI_ESTESO, 0x20, &[0, 0, pagina])?;
                v.extend(p.iter().skip(3));
                if p.ends_with(&[0, 0]) {
                    break;
                }
            }
            leggi_dpi(&v)?
        } else {
            if byte(&d.chiama(DPI, 0, &[])?, 0)? < 1 {
                return Err("nonSupportato".into());
            }
            leggi_dpi(d.chiama(DPI, 0x10, &[0])?.get(1..).unwrap_or_default())?
        };
        d.dpis = Arc::new(dpis);
        d.frequenze = if d.freq == FREQUENZA_ESTESA {
            let m = parola(&d.chiama(FREQUENZA_ESTESA, 0x10, &[])?, 0)?;
            (0..7).filter(|c| m & (1 << c) != 0).collect()
        } else {
            frequenze_vecchie(byte(&d.chiama(FREQUENZA, 0, &[])?, 0)?)
        };
        if d.modello != "superlight2" {
            d.frequenze.retain(|&c| c <= 3);
        }
        if d.frequenze.is_empty() {
            return Err("frequenza".into());
        }
        if d.modello == "g502" {
            // Senza rilettura affidabile i comandi dei LED restano spenti.
            d.zone = d.leggi_zone().unwrap_or_default();
        } else {
            d.batt = d.una(BATTERIA_UNICA, BATTERIA)?;
        }
        d.leggi()?;
        Ok(d)
    }

    fn formato_noto(i: &[u8]) -> Esito<bool> {
        let posti = byte(i, 3)?;
        Ok(byte(i, 0)? == 1 && byte(i, 1)? == 7 && parola(i, 7)? == 255 && (1..=63).contains(&posti) && byte(i, 6)? > 1)
    }

    pub fn leggi(&mut self) -> Esito<()> {
        let esteso = self.dpi == DPI_ESTESO;
        let r = self.chiama(self.dpi, if esteso { 0x50 } else { 0x20 }, &[0])?;
        // Uno zero significa "il valore di fabbrica", scritto subito dopo.
        let valore = |i| match parola(&r, i)? {
            0 => parola(&r, i + 2),
            v => Ok::<u32, String>(v),
        };
        let x = valore(1)?;
        let (mut y, mut lod) = (x, 1);
        if esteso {
            let v = valore(5)?;
            if self.y_separato && v != 0 {
                y = v;
            }
            lod = byte(&r, 9)?;
        }
        let modalita = if self.ha_memoria { byte(&self.chiama(PROFILI, 0x20, &[])?, 0)? } else { 0 };
        let frequenza = if self.freq == FREQUENZA_ESTESA {
            // Il mouse tiene due frequenze, una col cavo (0) e una senza fili (1): si legge quella che sta usando.
            byte(&self.chiama(FREQUENZA_ESTESA, 0x20, &[u8::from(self.collegamento == Collegamento::Ricevitore)])?, 0)?
        } else {
            codice_vecchio(byte(&self.chiama(FREQUENZA, 0x10, &[])?, 0)?)?
        };
        let (mut batteria, mut carica) = (None, Carica::Ignota);
        if self.batt != 0 {
            let unica = self.batt == BATTERIA_UNICA;
            let r = self.chiama(self.batt, if unica { 0x10 } else { 0 }, &[])?;
            batteria = Some(byte(&r, 0)?).filter(|&b| b <= 100);
            carica = match (unica, r.get(2)) {
                (_, Some(0)) => Carica::No,
                (true, Some(1 | 2)) | (false, Some(1 | 2 | 4)) => Carica::Attiva,
                (_, Some(3)) => Carica::Completa,
                (true, Some(4)) | (false, Some(5 | 6)) => Carica::Errore,
                _ => Carica::Ignota,
            };
        }
        // Il G502 HERO è solo col filo: una batteria non ce l'ha, qualunque cosa dica.
        if self.modello == "g502" {
            (batteria, carica) = (None, Carica::Ignota);
        }
        self.letto = Letto { nome: std::mem::take(&mut self.letto.nome), batteria, carica, x, y, lod, frequenza, modalita };
        Ok(())
    }

    /// DPI, frequenza e sollevamento in modalità app: scrive, rilegge, confronta.
    pub fn applica(&mut self, dpi: u32, frequenza: u8, lod: u8) -> Esito<()> {
        self.leggi()?;
        if !self.dpis.contains(&dpi) || !self.frequenze.contains(&frequenza) || (self.ha_lod && !(1..=3).contains(&lod)) {
            return Err("valori".into());
        }
        if self.ha_memoria && self.letto.modalita != 2 {
            return Err("modalita".into());
        }
        let esito = (|| {
            let [a, b] = (dpi as u16).to_be_bytes();
            if self.dpi == DPI_ESTESO {
                let y = if self.y_separato { [a, b] } else { [0, 0] };
                self.chiama(DPI_ESTESO, 0x60, &[0, a, b, y[0], y[1], if self.ha_lod { lod } else { 0 }])?;
            } else {
                self.chiama(DPI, 0x30, &[0, a, b])?;
            }
            if self.freq == FREQUENZA_ESTESA {
                self.chiama(FREQUENZA_ESTESA, 0x30, &[frequenza])?;
            } else {
                self.chiama(FREQUENZA, 0x20, &[8 >> frequenza])?;
            }
            // Un cambio di frequenza può volere un attimo: si rilegge finché torna, per poco più di un quarto di secondo.
            for giro in 0.. {
                self.leggi()?;
                let l = &self.letto;
                let (dpi_ok, frequenza_ok, lod_ok) = (l.x == dpi, l.frequenza == frequenza, !self.ha_lod || l.lod == lod);
                if dpi_ok && frequenza_ok && lod_ok {
                    return Ok(());
                }
                if giro == 4 {
                    // Se il mouse ha preso solo una parte si dice quale.
                    return Err(match (dpi_ok, frequenza_ok) { (true, false) => "frequenzaRifiutata", (false, true) => "dpiRifiutato", _ => "nonConfermata" }.to_string());
                }
                if !cfg!(test) {
                    std::thread::sleep(Duration::from_millis(70));
                }
            }
            unreachable!()
        })();
        if esito.is_err() {
            let _ = self.leggi();
        }
        esito
    }

    /// Vale finché comanda l'app e non tocca la memoria del mouse. Zero lo spegne.
    pub fn imposta_bhop(&mut self, ms: u16) -> Esito<()> {
        if !self.ha_bhop || (ms != 0 && (!(BHOP_TEMPI.0..=BHOP_TEMPI.1).contains(&ms) || !ms.is_multiple_of(100))) {
            return Err("valori".into());
        }
        if self.ha_memoria && self.letto.modalita != 2 {
            return Err("modalita".into());
        }
        self.chiama(BHOP, 0x20, &[(ms / 10) as u8]).map(|_| ())
    }
    pub fn imposta_modalita(&mut self, modalita: u8) -> Esito<()> {
        if !self.ha_memoria {
            return Err("nonSupportato".into());
        }
        if !matches!(modalita, 1 | 2) {
            return Err("valori".into());
        }
        self.chiama(PROFILI, 0x10, &[modalita])?;
        self.leggi()?;
        if self.letto.modalita != modalita { Err("nonConfermata".into()) } else { Ok(()) }
    }

    fn settore(&mut self, s: u32) -> Esito<Vec<u8>> {
        let mut d = vec![0; memoria::MISURA];
        for da in (0..memoria::MISURA).step_by(16) {
            let da = da.min(memoria::MISURA - 16);
            let r = self.chiama(PROFILI, 0x50, &[(s >> 8) as u8, s as u8, 0, da as u8])?;
            if r.len() != 16 {
                return Err("incompleta".into());
            }
            d[da..da + 16].copy_from_slice(&r);
        }
        Ok(d)
    }

    pub fn leggi_memoria(&mut self) -> Esito<()> {
        if !self.ha_memoria {
            return Err("nonSupportato".into());
        }
        let i = self.chiama(PROFILI, 0, &[])?;
        self.memoria_ok = Self::formato_noto(&i)?;
        if !self.memoria_ok {
            return Err("formato".into());
        }
        let (posti, settori) = (byte(&i, 3)?, u32::from(byte(&i, 6)?));
        let indice = self.settore(0)?;
        memoria::controlla(&indice)?;
        let attivo = parola(&self.chiama(PROFILI, 0x40, &[])?, 0)?;
        let mut v: Vec<Slot> = Vec::new();
        for p in 0..usize::from(posti) {
            let s = parola(&indice, p * 4)?;
            if s == 65535 {
                break;
            }
            if s < 1 || s >= settori || s > 255 || v.iter().any(|x| u32::from(x.settore) == s) {
                return Err("struttura".into());
            }
            let b = self.settore(s)?;
            v.push(memoria::decodifica(s as u8, indice[p * 4 + 2] == 1, b)?);
        }
        self.attivo = attivo.min(255) as u8;
        self.memoria = Some(v);
        Ok(())
    }

    /// Scrive un profilo. `atteso` è il settore che l'utente stava modificando.
    pub fn scrivi_memoria(&mut self, settore: u8, v: &Valori, atteso: &[u8], copie: &Path, libero: impl Fn() -> bool) -> Esito<(Scritto, Option<PathBuf>)> {
        self.leggi()?;
        // Una lettura fresca evita di cancellare modifiche fatte da un altro programma.
        self.leggi_memoria()?;
        let slot = self.memoria.iter().flatten().find(|s| s.settore == settore).cloned().ok_or("nonSupportato")?;
        if !slot.abilitato || !(1..16).contains(&settore) {
            return Err("nonSupportato".into());
        }
        if slot.grezzo != atteso {
            return Err("profiloCambiato".into());
        }
        if v.livelli.iter().any(|&l| l != 0 && !self.dpis.contains(&u32::from(l))) || !self.frequenze.contains(&v.frequenza) {
            return Err("valori".into());
        }
        let nuovo = memoria::modifica(&slot, v)?;
        if nuovo == slot.grezzo {
            return Ok((Scritto::Invariato, None));
        }
        if !libero() {
            return Err("ghub".into());
        }
        if self.letto.batteria.is_some_and(|b| b < 20) {
            return Err("batteriaBassa".into());
        }
        if self.ultima_scrittura.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return Err("attesa".into());
        }
        let copia = copie.join(format!("profilo-{settore}-{}.json", crate::sistema::data_file()));
        let testo = serde_json::json!({"Schema": 1, "Device": self.letto.nome, "DeviceId": self.id, "Format": 7, "Sector": settore,
            "Original": crate::sistema::base64(&slot.grezzo), "Written": crate::sistema::base64(&nuovo)});
        std::fs::create_dir_all(copie).and_then(|_| std::fs::write(&copia, serde_json::to_vec_pretty(&testo).unwrap())).map_err(|_| "copia")?;
        self.ultima_scrittura = Some(Instant::now());
        self.trasferisci(settore, &nuovo).map_err(|_| "nonConfermata")?;
        // Da qui il mouse ha accettato tutto: se non si rilegge lo si dice, non si finge.
        let Ok(riletto) = self.settore(settore.into()) else {
            return Ok((Scritto::Inviato, Some(copia)));
        };
        if riletto != nuovo {
            let _ = self.leggi_memoria();
            return Err("nonConfermata".into());
        }
        if self.leggi_memoria().is_err() {
            return Ok((Scritto::Inviato, Some(copia)));
        }
        Ok((Scritto::Verificato, Some(copia)))
    }

    fn trasferisci(&mut self, settore: u8, b: &[u8]) -> Esito<()> {
        memoria::controlla(b)?;
        self.chiama(PROFILI, 0x60, &[0, settore, 0, 0, 0, 255])?;
        for pezzo in b.chunks(16) {
            let mut p = [255; 16];
            p[..pezzo.len()].copy_from_slice(pezzo);
            self.chiama(PROFILI, 0x70, &p)?;
        }
        self.chiama(PROFILI, 0x80, &[])?;
        Ok(())
    }

    pub fn usa_profilo(&mut self, settore: u8) -> Esito<()> {
        self.leggi_memoria()?;
        if !self.memoria.iter().flatten().any(|s| s.settore == settore && s.abilitato) {
            return Err("nonSupportato".into());
        }
        self.chiama(PROFILI, 0x10, &[1])?;
        self.chiama(PROFILI, 0x30, &[0, settore])?;
        self.leggi()?;
        self.leggi_memoria()?;
        if self.letto.modalita != 1 || self.attivo != settore { Err("nonConfermata".into()) } else { Ok(()) }
    }

    fn leggi_zone(&mut self) -> Esito<Vec<Zona>> {
        if !self.ha(LUCI)? {
            return Err("nonSupportato".into());
        }
        let i = self.chiama(LUCI, 0, &[])?;
        let caps = u16::from(byte(&i, 3)?) | u16::from(byte(&i, 4)?) << 8;
        // Serve la rilettura dell'effetto e del colore applicati.
        if caps & 1 == 0 || caps & 2 != 0 || caps & 8 != 0 || !(1..=16).contains(&byte(&i, 0)?) {
            return Err("nonSupportato".into());
        }
        let mut v = Vec::new();
        for n in 0..i[0] {
            let z = self.chiama(LUCI, 0x10, &[n])?;
            if byte(&z, 0)? != n || byte(&z, 3)? > 32 {
                return Err("struttura".into());
            }
            let (mut fisso, mut spegnibile) = (false, false);
            for e in 0..z[3] {
                match parola(&self.chiama(LUCI, 0x20, &[n, e])?, 2)? {
                    0 => spegnibile = true,
                    1 => fisso = true,
                    _ => {}
                }
            }
            let a = self.chiama(LUCI, 0xe0, &[n])?;
            if a.len() < 5 || a[0] != n {
                return Err("struttura".into());
            }
            v.push(Zona { indice: n, posto: parola(&z, 1)?, fisso, spegnibile, effetto: a[1], rgb: [a[2], a[3], a[4]] });
        }
        if v.iter().any(|z| z.fisso && z.spegnibile) { Ok(v) } else { Err("nonSupportato".into()) }
    }

    /// Solo per la sessione: la memoria del mouse non si consuma muovendo un colore.
    pub fn accendi(&mut self, zona: u8, acceso: bool, rgb: [u8; 3]) -> Esito<()> {
        let z = self.zone.iter().find(|z| z.indice == zona).copied().ok_or("valori")?;
        if !(if acceso { z.fisso } else { z.spegnibile }) {
            return Err("nonSupportato".into());
        }
        let mut p = [0u8; 13];
        (p[0], p[1]) = (zona, u8::from(acceso));
        if acceso {
            p[2..5].copy_from_slice(&rgb);
        }
        let esito = (|| {
            self.chiama(LUCI, 0x30, &p)?;
            let a = self.chiama(LUCI, 0xe0, &[zona])?;
            if a.len() < 5 || a[0] != zona || a[1] != p[1] || (acceso && a[2..5] != rgb) {
                return Err("nonConfermata".to_string());
            }
            Ok(())
        })();
        self.zone = self.leggi_zone().unwrap_or_default();
        esito
    }
}

const PRODOTTI: [u16; 5] = [0xc54d, 0xc09b, 0xc08b, 0xc53f, 0x4074];

/// Un canale presente su Windows, prima di sapere se il mouse risponde.
#[derive(Clone, Debug, PartialEq)]
pub struct Presente {
    pub prodotto: u16,
    pub contenitore: String,
    pub percorsi: Vec<String>,
}

pub fn presenti() -> Esito<Vec<Presente>> {
    let mut v: Vec<Presente> = Vec::new();
    for prodotto in PRODOTTI {
        for istanza in hid::instances("HID", &format!(r"HID\VID_046D&PID_{prodotto:04X}"))? {
            let contenitore = hid::container_id(&istanza).unwrap_or_else(|| istanza.clone());
            let percorsi = hid::interface_paths(&istanza)?;
            match v.iter_mut().find(|p| p.contenitore == contenitore) {
                Some(p) => p.percorsi.extend(percorsi),
                None => v.push(Presente { prodotto, contenitore, percorsi }),
            }
        }
    }
    Ok(v)
}

/// `Err("silenzioso")`: il ricevitore c'è ma il mouse è spento o in standby.
pub fn collega(p: &Presente, evento: impl Fn() + Send + Clone + 'static) -> Esito<Dispositivo<CanaleHid>> {
    let mut errore = "nonRisponde".to_string();
    for percorso in &p.percorsi {
        for indirizzo in if matches!(p.prodotto, 0xc08b | 0xc09b) { [255, 1] } else { [1, 255] } {
            let Ok(file) = hid::open(percorso) else { continue };
            let Some(caps) = hid::caps(&file) else { continue };
            if caps.page < 0xff00 || caps.input < 20 || caps.output < 20 {
                continue;
            }
            let c = CanaleHid { file: Arc::new(file), caps, indirizzo, sequenza: 8 };
            match Dispositivo::apri(c, p.prodotto, &format!("{}:{indirizzo}", p.contenitore)) {
                Ok(mut d) => {
                    let indici: Vec<u8> = [PROFILI, DPI_ESTESO, BATTERIA_UNICA, BATTERIA].iter().filter_map(|f| d.indice(*f).ok()).filter(|&i| i != 0).collect();
                    d.ascolto = Ascolto::avvia(percorso, caps, indirizzo, indici, evento);
                    return Ok(d);
                }
                Err(e) if e == "modello" => errore = e,
                Err(_) => {}
            }
        }
    }
    Err(errore)
}

/// Riceve gli avvisi spontanei del mouse (tasto DPI, profilo, batteria) su un canale separato.
/// Fermo finché non arriva nulla, e senza effetto sui comandi se non si apre.
pub struct Ascolto {
    file: Arc<File>,
    fine: Arc<AtomicBool>,
}

impl Ascolto {
    fn avvia(percorso: &str, caps: hid::Caps, indirizzo: u8, indici: Vec<u8>, evento: impl Fn() + Send + 'static) -> Option<Self> {
        let file = Arc::new(hid::open(percorso).ok()?);
        let fine = Arc::new(AtomicBool::new(false));
        let (f, s) = (file.clone(), fine.clone());
        std::thread::Builder::new()
            .name("Aero ascolto".into())
            .spawn(move || {
                while !s.load(Ordering::SeqCst) {
                    let mut r = vec![0; caps.input];
                    match hid::transfer(&f, &mut r, false, Instant::now() + Duration::from_secs(3600)) {
                        Ok(n) if spontaneo(&r[..n], indirizzo, &indici) => evento(),
                        Ok(_) => {}
                        Err(e) if e == "noAck" => {}
                        Err(_) => break,
                    }
                }
            })
            .ok()?;
        Some(Self { file, fine })
    }
}

impl Drop for Ascolto {
    fn drop(&mut self) {
        self.fine.store(true, Ordering::SeqCst);
        hid::annulla(&self.file);
    }
}

/// Un avviso ha l'identificativo software a zero; le risposte ne hanno sempre uno.
pub fn spontaneo(r: &[u8], indirizzo: u8, indici: &[u8]) -> bool {
    r.len() >= 7 && r[1] == indirizzo && r[3] & 15 == 0 && indici.contains(&r[2])
}

#[cfg(test)]
pub mod prove {
    use super::*;
    use crate::memoria::prove::settore;

    #[test]
    fn elenchi_dpi_come_nel_csharp() {
        let r = leggi_dpi(&[0, 100, 0xe0, 50, 3, 0x20, 0, 0]).unwrap();
        assert_eq!(r, (0..15).map(|i| 100 + i * 50).collect::<Vec<_>>());
        assert_eq!(leggi_dpi(&[1, 144, 3, 32, 6, 64, 0, 0]).unwrap(), [400, 800, 1600]);
        assert_eq!(leggi_dpi(&[0, 100, 0xe0, 10, 0xab, 0xe0, 0, 0]).unwrap().len(), 4391);
        for b in [
            &[0xe0, 10, 3, 0x20][..], &[0, 100, 0xe0, 0, 3, 0x20], &[0, 100, 0xe0, 10], &[3, 32, 1, 144], &[1, 144, 1, 144], &[0, 100, 1],
            &[0, 100, 0, 0, 0, 1], &[0, 100, 0xe0, 10, 0, 101], &[0, 100, 0xe0, 10, 0, 100], &[0, 0], &[], &[0; 209],
        ] {
            assert!(leggi_dpi(b).is_err(), "{b:?}");
        }
    }

    #[test]
    fn valore_ammesso_piu_vicino() {
        let v = [100, 200, 1230, 1240];
        assert_eq!((vicino(&v, 1234), vicino(&v, 1235), vicino(&v, 1236)), (Some(1230), Some(1230), Some(1240)));
        assert_eq!((vicino(&v, 100), vicino(&v, 1240), vicino(&v, 99), vicino(&v, 1241), vicino(&[], 5)), (Some(100), Some(1240), None, None, None));
    }

    #[test]
    fn frequenze_e_modelli_come_nel_csharp() {
        assert_eq!((frequenze_vecchie(0x8b), frequenze_vecchie(1)), (vec![0, 1, 2, 3], vec![3]));
        assert_eq!((codice_vecchio(8), codice_vecchio(1)), (Ok(0), Ok(3)));
        assert!(codice_vecchio(3).is_err());
        for (p, n, m) in [
            (0xc54d, "PRO X 2", Some("superlight2")), (0xc09b, "PRO X SUPERLIGHT 2", Some("superlight2")), (0xc54d, "PRO X 2 DEX", None),
            (0xc54d, "PRO X SUPERLIGHT 2 SE", None), (0xc08b, "G502 HERO", Some("g502")), (0xc547, "G502 X", None), (0xc53f, "G305", Some("g305")),
            (0xc53f, "G305 X", None), (0xc53f, "Other Logitech Mouse", None),
        ] {
            assert_eq!(riconosci(p, n), m, "{n}");
        }
    }

    /// Un Superlight 2 finto con memoria vera: serve a provare le scritture senza toccare quello vero.
    pub struct Finto {
        dpi: u16,
        lod: u8,
        freq: u8,
        pub modo: u8,
        attivo: u8,
        batteria: [u8; 4],
        settori: HashMap<u8, Vec<u8>>,
        scrivi: Option<(u8, Vec<u8>)>,
        ignora_dpi: bool,
        ignora_freq: bool,
        corrompi: bool,
        muto_dopo: bool,
        muto: bool,
        pub scritture: usize,
        pub variante: u8,
        /// Ogni tempo ricevuto per il BHOP, in centesimi di secondo.
        pub bhop: Vec<u8>,
    }

    impl Finto {
        pub fn nuovo() -> Self {
            let mut indice = vec![255u8; 255];
            for (i, s) in [1u8, 5].iter().enumerate() {
                indice[i * 4..i * 4 + 4].copy_from_slice(&[0, *s, 1, 0]);
            }
            let c = memoria::crc(&indice[..253]).to_be_bytes();
            indice[253..].copy_from_slice(&c);
            Self {
                dpi: 1230, lod: 2, freq: 5, modo: 2, attivo: 0, batteria: [74, 4, 0, 0],
                settori: HashMap::from([(0, indice), (1, settore([800, 1200, 1600, 2400, 3200], 0, 3, "Profilo 1")), (5, settore([1230, 0, 0, 0, 0], 0, 5, "default"))]),
                scrivi: None, ignora_dpi: false, ignora_freq: false, corrompi: false, muto_dopo: false, muto: false, scritture: 0, variante: 0, bhop: vec![],
            }
        }
        /// Come il mouse vero dopo aver dormito: di nuovo sulla sua memoria, coi valori del profilo.
        pub fn risveglia(&mut self) {
            (self.modo, self.dpi, self.freq, self.lod) = (1, 1230, 5, 2);
        }
        fn aperto(self) -> Dispositivo<Self> {
            Dispositivo::apri(self, 0xc54d, "prova:1").unwrap()
        }
    }

    impl Canale for Finto {
        fn chiama(&mut self, i: u8, f: u8, d: &[u8]) -> Esito<Vec<u8>> {
            if self.muto {
                return Err("noAck".into());
            }
            let [a, b] = self.dpi.to_be_bytes();
            let mut r = match (i, f) {
                (0, 0) => vec![match u16::from_be_bytes([d[0], d[1]]) {
                    NOME => 1, IDENTITA => 2, DPI_ESTESO => 3, FREQUENZA_ESTESA => 4, BATTERIA_UNICA => 5, PROFILI => 6, BHOP => 7, _ => 0,
                }],
                (1, 0) => vec![7],
                (1, 0x10) => b"PRO X 2".to_vec(),
                (2, 0) => vec![2, 0xd2, 0x1c, 0xab, 0xea, 0, 0x0c, 0x40, 0xa9, 0xc0, 0x9b, 0, 0, self.variante, 1],
                (7, 0x20) => {
                    self.bhop.push(d[0]);
                    vec![]
                }
                (3, 0x10) => vec![0, 0, 3],
                (3, 0x20) => vec![0, 0, 0, 0, 100, 0xe0, 10, 0xab, 0xe0, 0, 0, 0, 0, 0, 0, 0],
                (3, 0x50) => vec![0, a, b, 0, 0, a, b, 0, 0, self.lod],
                (3, 0x60) => {
                    self.scritture += 1;
                    if !self.ignora_dpi {
                        self.dpi = u16::from_be_bytes([d[1], d[2]]);
                        self.lod = d[5];
                    }
                    vec![]
                }
                (4, 0x10) => vec![0, 0x7f],
                // Senza parametro, o con zero, risponde quella del cavo: è l'errore che faceva dire "non riuscita".
                (4, 0x20) => vec![if d.first() == Some(&1) { self.freq } else { 3 }],
                (4, 0x30) => {
                    if !self.ignora_freq {
                        self.freq = d[0];
                    }
                    vec![]
                }
                (5, 0x10) => self.batteria.to_vec(),
                (6, 0) => vec![1, 7, 1, 5, 0, 0, 16, 0, 255],
                (6, 0x10) => {
                    self.modo = d[0];
                    vec![]
                }
                (6, 0x20) => vec![self.modo],
                (6, 0x30) => {
                    self.attivo = d[1];
                    vec![]
                }
                (6, 0x40) => vec![0, self.attivo],
                (6, 0x50) => self.settori[&d[1]][d[3] as usize..d[3] as usize + 16].to_vec(),
                (6, 0x60) => {
                    assert_eq!(d[2..], [0, 0, 0, 255]);
                    self.scrivi = Some((d[1], vec![]));
                    vec![]
                }
                (6, 0x70) => {
                    assert_eq!(d.len(), 16);
                    self.scrivi.as_mut().unwrap().1.extend(d);
                    vec![]
                }
                (6, 0x80) => {
                    let (s, mut v) = self.scrivi.take().unwrap();
                    assert_eq!((v.len(), v[255]), (256, 255));
                    v.truncate(255);
                    if self.corrompi {
                        v[100] ^= 1;
                    }
                    self.settori.insert(s, v);
                    self.scritture += 1;
                    self.muto = self.muto_dopo;
                    vec![]
                }
                _ => return Err(format!("comando non previsto {i} {f:02X}")),
            };
            r.resize(r.len().max(16), 0);
            Ok(r)
        }
    }

    fn cartella(nome: &str) -> PathBuf {
        let c = std::env::temp_dir().join(format!("aero-prove-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&c);
        c
    }

    #[test]
    fn colore_ore_e_bhop() {
        for (v, t) in [(0, Tinta::Nero), (1, Tinta::Bianco), (2, Tinta::Magenta), (6, Tinta::Ignota)] {
            let mut f = Finto::nuovo();
            f.variante = v;
            assert_eq!(f.aperto().tinta, t);
        }
        // Le ore di Logitech al cento per cento: novantadue a 1000 Hz, diciannove a 8000.
        assert_eq!([3, 4, 5, 6].map(|f| ore_rimaste("superlight2", 100, f)), [Some(92), Some(54), Some(35), Some(19)]);
        assert_eq!((ore_rimaste("superlight2", 0, 3), ore_rimaste("g305", 80, 3), ore_rimaste("g502", 80, 3)), (Some(0), None, None));
        let mut d = Finto::nuovo().aperto();
        assert!(d.ha_bhop);
        for ms in [300, 1000, 0] { d.imposta_bhop(ms).unwrap(); }
        assert!([50, 150, 1100].iter().all(|ms| d.imposta_bhop(*ms).is_err()), "solo i tempi che il mouse accetta");
        assert_eq!((d.c.bhop.clone(), d.c.scritture), (vec![30, 100, 0], 0), "centesimi di secondo, e niente in memoria");
        d.letto.modalita = 1;
        assert_eq!(d.imposta_bhop(300), Err("modalita".into()));
    }
    #[test]
    fn lettura_del_superlight() {
        let mut d = Finto::nuovo().aperto();
        assert_eq!((d.id.as_str(), d.modello, d.collegamento), ("superlight2:D21CABEA", "superlight2", Collegamento::Ricevitore));
        assert_eq!((d.letto.x, d.letto.frequenza, d.letto.lod, d.letto.batteria, d.letto.carica), (1230, 5, 2, Some(74), Carica::No));
        assert!(d.memoria_ok && d.ha_lod && d.frequenze == [0, 1, 2, 3, 4, 5, 6]);
        d.leggi_memoria().unwrap();
        let m = d.memoria.as_ref().unwrap();
        assert_eq!(m.iter().map(|s| s.settore).collect::<Vec<_>>(), [1, 5]);
        d.c.batteria = [100, 8, 3, 1];
        d.leggi().unwrap();
        assert_eq!(d.letto.carica, Carica::Completa);
    }

    #[test]
    fn applica_scrive_rilegge_e_rifiuta() {
        let mut d = Finto::nuovo().aperto();
        d.applica(1600, 6, 1).unwrap();
        assert_eq!((d.letto.x, d.letto.y, d.letto.frequenza, d.letto.lod), (1600, 1600, 6, 1));
        assert_eq!(d.applica(1605, 6, 1), Err("valori".into()));
        assert_eq!(d.applica(1600, 6, 4), Err("valori".into()));
        d.c.ignora_dpi = true;
        assert_eq!(d.applica(800, 3, 1), Err("dpiRifiutato".into()));
        assert_eq!(d.letto.x, 1600);
        (d.c.ignora_dpi, d.c.ignora_freq) = (false, true);
        assert_eq!(d.applica(800, 6, 1), Err("frequenzaRifiutata".into()));
        assert_eq!((d.letto.x, d.letto.frequenza), (800, 3), "il DPI è passato, la frequenza no");
        (d.c.ignora_dpi, d.c.ignora_freq) = (true, true);
        assert_eq!(d.applica(1600, 6, 1), Err("nonConfermata".into()));
        d.c.modo = 1;
        assert_eq!(d.applica(1600, 6, 1), Err("modalita".into()));
        d.imposta_modalita(2).unwrap();
        assert_eq!(d.letto.modalita, 2);
    }

    #[test]
    fn memoria_scritta_con_copia_e_verifica() {
        let dir = cartella("memoria");
        let mut d = Finto::nuovo().aperto();
        d.leggi_memoria().unwrap();
        let s = d.memoria.as_ref().unwrap()[0].clone();
        let v = Valori { livelli: [800, 1230, 1600, 2400, 3200], ..s.valori() };
        assert_eq!(d.scrivi_memoria(1, &s.valori(), &s.grezzo, &dir, || true).unwrap().0, Scritto::Invariato);
        assert_eq!(d.scrivi_memoria(1, &v, &s.grezzo, &dir, || false).unwrap_err(), "ghub");
        assert_eq!(d.c.scritture, 0);
        let (e, copia) = d.scrivi_memoria(1, &v, &s.grezzo, &dir, || true).unwrap();
        assert_eq!(e, Scritto::Verificato);
        assert_eq!(d.memoria.as_ref().unwrap()[0].valori(), v);
        let j: serde_json::Value = serde_json::from_slice(&std::fs::read(copia.unwrap()).unwrap()).unwrap();
        assert_eq!(j["Original"], crate::sistema::base64(&s.grezzo));
        // La pagina aperta prima di questa scrittura non può più sovrascrivere.
        assert_eq!(d.scrivi_memoria(1, &s.valori(), &s.grezzo, &dir, || true).unwrap_err(), "profiloCambiato");
        let ora = d.memoria.as_ref().unwrap()[0].clone();
        assert_eq!(d.scrivi_memoria(1, &s.valori(), &ora.grezzo, &dir, || true).unwrap_err(), "attesa");
        d.usa_profilo(1).unwrap();
        assert_eq!((d.letto.modalita, d.attivo), (1, 1));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn memoria_non_dichiarata_salva_se_non_lo_e() {
        let dir = cartella("errori");
        let prova = |f: fn(&mut Finto)| {
            let mut finto = Finto::nuovo();
            f(&mut finto);
            let mut d = finto.aperto();
            d.leggi_memoria().unwrap();
            let s = d.memoria.as_ref().unwrap()[0].clone();
            let v = Valori { frequenza: 6, ..s.valori() };
            d.scrivi_memoria(1, &v, &s.grezzo, &dir, || true).map(|r| r.0)
        };
        assert_eq!(prova(|f| f.corrompi = true), Err("nonConfermata".into()));
        assert_eq!(prova(|f| f.muto_dopo = true), Ok(Scritto::Inviato));
        assert_eq!(prova(|f| f.batteria[0] = 19), Err("batteriaBassa".into()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Un mouse via cavo con le funzioni più vecchie.
    struct Vecchio;
    impl Canale for Vecchio {
        fn chiama(&mut self, i: u8, f: u8, d: &[u8]) -> Esito<Vec<u8>> {
            Ok(match (i, f) {
                (0, 0) => match u16::from_be_bytes([d[0], d[1]]) {
                    NOME => vec![1], DPI => vec![2], FREQUENZA => vec![3], _ => vec![0],
                },
                (1, 0) => vec![9],
                (1, 0x10) => b"G502 HERO\0\0\0\0\0\0\0".to_vec(),
                (2, 0) => vec![1],
                (2, 0x10) => vec![0, 0, 100, 0xe0, 50, 0x64, 0, 0, 0],
                (2, 0x20) => vec![0, 0, 0, 6, 64],
                (3, 0) => vec![0x8b],
                (3, 0x10) => vec![1],
                _ => return Err("scrittura non prevista".into()),
            })
        }
    }

    #[test]
    fn funzioni_vecchie_senza_inventare_capacita() {
        let d = Dispositivo::apri(Vecchio, 0xc08b, "USB:255").unwrap();
        assert_eq!((d.id.as_str(), d.modello, d.collegamento), ("USB:255", "g502", Collegamento::Cavo));
        assert!(d.zone.is_empty() && !d.ha_memoria && !d.memoria_ok && !d.ha_lod);
        assert_eq!((d.letto.x, d.letto.y, d.letto.frequenza, d.letto.modalita, d.letto.batteria), (1600, 1600, 3, 0, None));
        assert_eq!(d.dpis.last(), Some(&25600));
    }

    #[test]
    fn solo_gli_avvisi_spontanei_svegliano_aero() {
        let r = |a, i, f| [0x11, a, i, f, 0, 1, 0, 0];
        assert!(spontaneo(&r(1, 6, 0x10), 1, &[6, 3]));
        assert!(!spontaneo(&r(1, 6, 0x19), 1, &[6]) && !spontaneo(&r(2, 6, 0x10), 1, &[6]) && !spontaneo(&r(1, 9, 0x10), 1, &[6]));
    }

    /// Sul PC vero, sola lettura: come sta il mouse adesso.
    #[test]
    #[ignore = "legge il mouse vero, senza scrivere"]
    fn dal_vivo() {
        for p in presenti().unwrap() {
            match collega(&p, || {}) {
                Ok(mut d) => {
                    println!("{:04X} {} {:?}", p.prodotto, d.id, d.letto);
                    println!("identità {:02X?}, BHOP all'indice {:?}", d.chiama(IDENTITA, 0, &[]), d.indice(0x80e0));
                    println!("DPI {}..{} ({}), 1100: {}, frequenze {:?}, lod {}, y separato {}", d.dpis[0], d.dpis[d.dpis.len() - 1], d.dpis.len(), d.dpis.contains(&1100), d.frequenze, d.ha_lod, d.y_separato);
                    println!("memoria {:?} attivo {} {:?}", d.leggi_memoria(), d.attivo, d.memoria.iter().flatten().map(|s| (s.settore, s.abilitato, s.nome.clone())).collect::<Vec<_>>());
                    if d.freq == FREQUENZA_ESTESA {
                        for (nome, f) in [("capacità", 0u8), ("elenco", 0x10), ("ora", 0x20)] {
                            println!("{nome} per collegamento: {:?}", [0u8, 1, 2].map(|c| d.chiama(FREQUENZA_ESTESA, f, &[c]).map(|r| r[..2].to_vec())));
                        }
                    }
                }
                Err(e) => println!("{:04X}: {e}", p.prodotto),
            }
        }
    }

    /// Sul PC vero: riprova la frequenza che chi usa Aero ha già scelto e che è rimasta in sospeso, e guarda come va.
    #[test]
    #[ignore = "manda al mouse vero la frequenza in AERO_FREQUENZA"]
    fn frequenza_dal_vivo() {
        let f: u8 = std::env::var("AERO_FREQUENZA").unwrap().parse().unwrap();
        let p = presenti().unwrap().into_iter().next().unwrap();
        let mut d = collega(&p, || {}).unwrap();
        let inizio = Instant::now();
        println!("risposta {:?}", d.chiama(FREQUENZA_ESTESA, 0x30, &[f]));
        for _ in 0..24 {
            println!("{:>5} ms: {:?}", inizio.elapsed().as_millis(), d.chiama(FREQUENZA_ESTESA, 0x20, &[]).map(|r| r[0]));
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
