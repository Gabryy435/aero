//! Portare in Aero ciò che si era già impostato in Logitech G HUB e in Armoury Crate.
//! Si leggono soltanto i loro file su questo PC: nei loro dati non si scrive mai, e ai
//! programmi non si chiede nulla.

use crate::keyboard::Frame;
use serde_json::Value;
use std::path::PathBuf;

fn cartella(variabile: &str, resto: &str) -> Option<PathBuf> {
    std::env::var_os(variabile).map(|v| PathBuf::from(v).join(resto))
}
fn file_ghub() -> Option<PathBuf> {
    cartella("LOCALAPPDATA", "LGHUB/settings.db").filter(|f| f.is_file())
}
/// Armoury Crate chiama la Falchion Ace col suo nome di progetto, M602.
fn cartella_armoury() -> Option<PathBuf> {
    cartella("ProgramData", "ASUS/ArmourySDK/Keyboard/ROG M602").filter(|d| d.is_dir())
}
/// Il dato di G HUB com'è adesso. Mentre è aperto SQLite scrive le novità in un file a parte (`-wal`) e le riversa nel
/// principale solo ogni tanto: senza guardare anche lì si leggerebbe la versione di ore prima.
fn leggi_ghub() -> Option<Vec<u8>> {
    let f = file_ghub()?;
    let mut nome = f.clone().into_os_string();
    nome.push("-wal");
    let b = std::fs::read(f).ok()?;
    Some(match std::fs::read(nome) { Ok(w) => con_novita(b, &w), Err(_) => b })
}
/// Le pagine del giornale sopra quelle del file, fino all'ultima scrittura completa.
fn con_novita(mut b: Vec<u8>, w: &[u8]) -> Vec<u8> {
    let n = |da: usize| w.get(da..da + 4).map(|v| u32::from_be_bytes(v.try_into().unwrap()));
    let (Some(0x377f_0682 | 0x377f_0683), Some(pagina), Some(s1), Some(s2)) = (n(0), n(8), n(16), n(20)) else { return b };
    let pagina = pagina as usize;
    if !(512..=65536).contains(&pagina) {
        return b;
    }
    let mut sospese: Vec<(usize, &[u8])> = vec![];
    for q in w[32..].chunks_exact(24 + pagina) {
        let v = |da: usize| u32::from_be_bytes(q[da..da + 4].try_into().unwrap());
        // Dopo l'ultima scrittura nuova restano pagine di un giro precedente: hanno un altro sale.
        if (v(8), v(12)) != (s1, s2) || v(0) == 0 {
            break;
        }
        sospese.push(((v(0) as usize - 1) * pagina, &q[24..]));
        if v(4) != 0 {
            for (da, dati) in sospese.drain(..) {
                if da > 256 << 20 { return b; }
                if b.len() < da + pagina { b.resize(da + pagina, 0); }
                b[da..da + pagina].copy_from_slice(dati);
            }
        }
    }
    b
}

/// Quali dei due programmi hanno lasciato qualcosa da leggere: G HUB, Armoury Crate.
pub fn sorgenti() -> (bool, bool) {
    (file_ghub().is_some(), cartella_armoury().is_some())
}

// ---------------------------------------------------------------- Armoury Crate

/// La luce di uno dei sei profili della tastiera, come l'ha salvata Armoury Crate.
pub fn luce_armoury(profilo: u8) -> Option<Frame> {
    let b = std::fs::read(cartella_armoury()?.join(format!("EffectInfomation_Profile{}.xml", profilo.clamp(1, 6)))).ok()?;
    // Il file è in UTF-16 con la sua marca in testa.
    let testo = match b.strip_prefix(&[0xff, 0xfe]) {
        Some(resto) => String::from_utf16_lossy(&resto.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()),
        None => String::from_utf8_lossy(&b).into_owned(),
    };
    quadro_armoury(&testo)
}

/// Un file dove Armoury Crate tiene le sue scelte per questa tastiera: dentro l'XML c'è un JSON scritto in base 64.
fn scelte_armoury(nome: &str) -> Option<Value> {
    let x = std::fs::read_to_string(cartella("ProgramData", "ASUS/Framework/keyboard/ROG M602")?.join(nome)).ok()?;
    scelte_da(&x)
}
fn scelte_da(x: &str) -> Option<Value> {
    let mut bit = (0u32, 0u32);
    let mut b = vec![];
    for c in valori(x, "file_data").first()?.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, b'=' | b'\n' | b'\r' | b' ' => continue, _ => return None };
        bit = (bit.0 << 6 | u32::from(v), bit.1 + 6);
        if bit.1 >= 8 {
            bit.1 -= 8;
            b.push((bit.0 >> bit.1) as u8);
            bit.0 &= (1 << bit.1) - 1;
        }
    }
    // Il JSON è scritto come in un indirizzo: %22 per le virgolette, e così via.
    let (mut o, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let esa = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        o.push(esa.unwrap_or(b[i]));
        i += if esa.is_some() { 3 } else { 1 };
    }
    serde_json::from_slice(&o).ok()
}
/// Come si chiamano lì i sei profili della tastiera.
fn nomi_da(v: &Value) -> std::collections::BTreeMap<u8, String> {
    v["profileList"].as_array().into_iter().flatten().filter_map(|p| {
        let n = p["id"].as_str()?.parse::<u8>().ok().filter(|n| (1..=6).contains(n))?;
        let nome: String = p["name"].as_str()?.trim().chars().filter(|c| !c.is_control()).take(24).collect();
        (!nome.is_empty()).then_some((n, nome))
    }).collect()
}
/// I tre tocchi della barra, se lì erano comandi multimediali: ogni comando è un numero di riga e colonna, e la colonna è la 19.
fn tocchi_da(v: &Value) -> Option<[u8; 3]> {
    let t = &v["touchBar"]["touchBarKeyList"];
    let uno = |i: u8| {
        let k = &t[format!("keyfunction_22_{i}")];
        let n = k["keydata_1"].as_str().filter(|_| k["selectedmode"] == "5")?.parse::<u16>().ok()?;
        crate::falchion::MEDIA.get(usize::from(n >> 8)).copied().filter(|_| n & 0xff == 19)
    };
    let v = [uno(2), uno(3), uno(4)];
    v.iter().any(Option::is_some).then(|| v.map(|x| x.unwrap_or(0)))
}
/// Nomi dei profili e tocchi della barra, tutti insieme.
pub fn tastiera_di_armoury() -> (std::collections::BTreeMap<u8, String>, std::collections::BTreeMap<u8, [u8; 3]>) {
    let nomi = scelte_armoury("config.xml").map(|v| nomi_da(&v)).unwrap_or_default();
    (nomi, (1..=6).filter_map(|n| Some((n, tocchi_da(&scelte_armoury(&format!("fp_{n}_config.xml"))?)?))).collect())
}

/// Tutti i valori di un tipo, nell'ordine in cui compaiono: `<nome>valore</nome>`.
fn valori<'a>(x: &'a str, nome: &str) -> Vec<&'a str> {
    let (apre, chiude) = (format!("<{nome}>"), format!("</{nome}>"));
    x.split(&apre).skip(1).filter_map(|r| r.split(&chiude).next()).map(str::trim).collect()
}

fn quadro_armoury(x: &str) -> Option<Frame> {
    let n = |nome: &str| valori(x, nome).first().and_then(|v| v.parse::<i32>().ok());
    let effetto = n("effect_id")?;
    let canale = |nome: &str| valori(x, nome).into_iter().map(|v| v.parse::<u8>().unwrap_or(0)).collect::<Vec<_>>();
    let (r, g, b) = (canale("color_r"), canale("color_g"), canale("color_b"));
    let mut colori: Vec<String> = r.iter().zip(&g).zip(&b).map(|((r, g), b)| format!("#{r:02X}{g:02X}{b:02X}")).collect();
    if colori.is_empty() {
        // Onda, increspatura e sabbia hanno una sfumatura a fermate.
        let (r, g, b) = (canale("color_separate_r"), canale("color_separate_g"), canale("color_separate_b"));
        colori = r.iter().zip(&g).zip(&b).map(|((r, g), b)| format!("#{r:02X}{g:02X}{b:02X}")).collect();
    }
    let fondo = [n("backgroundcolor_r"), n("backgroundcolor_g"), n("backgroundcolor_b")].map(|v| v.unwrap_or(0).clamp(0, 255) as u8);
    // 240 è "spento"; gli altri numeri sono quelli della tastiera.
    let spento = effetto == 240;
    let nome = if spento { "static" } else { *crate::falchion::EFFECTS.get(usize::try_from(effetto).ok()?)? };
    // Un'onda coi colori di una sfumatura pronta è quella sfumatura; altrimenti sono colori scelti.
    let uguale = |f: &[crate::falchion::Stop]| f.len() == colori.len() && f.iter().zip(&colori).all(|((_, [r, g, b]), c)| *c == format!("#{r:02X}{g:02X}{b:02X}"));
    let pronta = (nome == "wave").then(|| (0..=7).find(|n| uguale(&crate::falchion::pattern(*n)))).flatten();
    colori.truncate(if pronta.is_some() { 1 } else { crate::tastiera_vista::MASSIMI_COLORI });
    Some(Frame {
        color: colori.first().cloned().unwrap_or_else(|| "#FFFFFF".into()),
        // Cinque passi, da 0 a 4.
        brightness: if spento { 0 } else { n("brightness").unwrap_or(4).clamp(0, 4) as u8 * 25 },
        effect: nome.into(),
        color2: colori.get(1).cloned(),
        more: colori.get(2..).unwrap_or_default().to_vec(),
        color3: (fondo != [0; 3]).then(|| format!("#{:02X}{:02X}{:02X}", fondo[0], fondo[1], fondo[2])),
        random: n("random") == Some(1) || pronta.is_some(),
        // Armoury conta al contrario: 2 lenta, 1 normale, 0 veloce.
        speed: match n("speed") { Some(2) => 0, Some(0) => 4, _ => 2 },
        pace: Some(crate::falchion::PACES[match n("speed") { Some(2) => 0, Some(0) => 2, _ => 1 }]),
        direction: match n("direction") { Some(1) => "downRight", Some(2) => "down", Some(3) => "downLeft", Some(4) => "left", Some(5) => "upLeft", Some(6) => "up", Some(7) => "upRight", Some(8) => "both", _ => "right" }.into(),
        width: n("width").and_then(|w| u8::try_from(w).ok()).filter(|w| *w <= 2 && matches!(nome, "wave" | "ripple")),
        pattern: pronta.filter(|p| *p > 0),
    })
}

// ---------------------------------------------------------------- Logitech G HUB

/// Un profilo di G HUB ridotto a ciò che Aero sa usare: il DPI in uso, gli altri livelli e le frequenze.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DaGhub {
    /// Il mouse, col nome che gli dà Aero.
    pub modello: String,
    pub nome: String,
    pub dpi: u32,
    pub frequenza: u32,
    pub lod: i32,
    pub livelli: Vec<u32>,
    /// La frequenza col cavo, per i mouse che ne hanno una a parte.
    pub cavo: Option<u32>,
}

/// I profili che G HUB tiene per questi mouse, uno per ogni programma o gioco.
pub fn profili_ghub(modelli: &[&str]) -> Option<Vec<DaGhub>> {
    let j = serde_json::from_slice(&dato_ghub(&leggi_ghub()?)?).ok()?;
    Some(modelli.iter().filter_map(|m| profili_da(&j, m)).flatten().collect())
}

fn profili_da(j: &Value, modello: &str) -> Option<Vec<DaGhub>> {
    // Come G HUB chiama il mouse nelle sue assegnazioni: il nome della sua cartella, senza trattini.
    let sigla = match modello {
        "superlight2" => "prox2wirelessmouse",
        "g502" => "g502hero",
        "g305" => "g305",
        _ => return None,
    };
    let carta = |id: &Value| j["cards"]["cards"].as_array()?.iter().find(|c| &c["id"] == id);
    let mut v: Vec<DaGhub> = vec![];
    for p in j["profiles"]["profiles"].as_array()? {
        let assegnata = |cosa: &str| p["assignments"].as_array().and_then(|a| a.iter().find(|x| x["slotId"] == format!("{sigla}_{cosa}"))).and_then(|a| carta(&a["cardId"]));
        // I mouse recenti hanno una scelta fra preimpostazioni di cinque livelli; quelli di prima una tabella sola.
        let (dpi, hz, lod, livelli, cavo) = if let Some(sens) = assegnata("mouse_sensitivity") {
            let Some(scelta) = carta(&sens["mouseSensitivity"]["presetId"]) else { continue };
            let indice = sens["mouseSensitivity"]["activeDpiIndex"].as_u64().unwrap_or(1);
            let voci = &scelta["mouseSettings"]["advancedDpiTable"]["entries"];
            let voce = &voci[indice.to_string()];
            let frequenza = &scelta["mouseSettings"]["reportRate"];
            let livelli = (1..=5).map_while(|i| voci[i.to_string()]["dpi"].as_u64()).map(|d| d as u32).collect();
            (voce["dpi"].as_u64(), frequenza["wirelessRate"].as_u64().or(frequenza["value"].as_u64()), voce["lod"].as_i64().unwrap_or(2), livelli, frequenza["wirelessRate"].as_u64().and(frequenza["value"].as_u64()))
        } else if let Some(tabella) = assegnata("mouse_settings") {
            let t = &tabella["mouseSettings"];
            let livelli = t["dpiTable"]["levels"].as_array().into_iter().flatten().filter_map(|d| d.as_u64()).map(|d| d as u32).collect();
            (t["dpiTable"]["activeDpi"].as_u64().or(t["dpiTable"]["defaultDpi"].as_u64()), t["reportRate"]["value"].as_u64(), 2, livelli, None)
        } else {
            continue;
        };
        let (Some(dpi), Some(hz)) = (dpi, hz) else { continue };
        let programma = j["applications"]["applications"].as_array().and_then(|a| a.iter().find(|x| x["applicationId"] == p["applicationId"])).and_then(|a| a["name"].as_str()).unwrap_or("");
        let programma = if programma.is_empty() || programma == "APPLICATION_NAME_DESKTOP" { "Desktop" } else { programma };
        // Un gioco può avere più profili: quelli con un nome suo lo tengono, gli altri si contano.
        let suo = p["name"].as_str().map(str::trim).filter(|n| !n.is_empty() && !n.starts_with("PROFILE_NAME") && !n.eq_ignore_ascii_case("default"));
        let base: String = suo.map_or(format!("G HUB · {programma}"), |n| format!("G HUB · {programma} · {n}")).chars().filter(|c| !c.is_control()).take(56).collect();
        let Some(nome) = std::iter::once(base.clone()).chain((2..100).map(|n| format!("{base} {n}"))).find(|n| !v.iter().any(|x| x.nome == *n)) else { continue };
        v.push(DaGhub { modello: modello.into(), nome, dpi: dpi as u32, frequenza: hz as u32, lod: (lod - 1).clamp(0, 2) as i32, livelli, cavo: cavo.map(|c| c as u32) });
    }
    Some(v)
}

/// G HUB tiene tutto in un solo dato dentro un file SQLite: la tabella `data`, una riga.
/// Qui si legge quanto basta di quel formato, senza portarsi dietro un motore di database.
fn dato_ghub(b: &[u8]) -> Option<Vec<u8>> {
    if !b.starts_with(b"SQLite format 3\0") {
        return None;
    }
    let pagina = match u16::from_be_bytes([b[16], b[17]]) { 1 => 65536, n => usize::from(n) };
    let db = Db { b, pagina, utile: pagina.checked_sub(usize::from(b[20]))? };
    // L'elenco delle tabelle sta sempre nella prima pagina: tipo, nome, tabella, pagina radice, definizione.
    let mut tabelle = vec![];
    db.righe(1, &mut tabelle, 0)?;
    let radice = tabelle.iter().filter_map(|r| campi(r)).find(|c| matches!(c.get(1), Some(Campo::Testo(n)) if n == b"data")).and_then(|c| match c.get(3) { Some(Campo::Numero(n)) => u32::try_from(*n).ok(), _ => None })?;
    let mut righe = vec![];
    db.righe(radice, &mut righe, 0)?;
    // L'ultima riga è la più recente; il dato è l'ultimo campo.
    match campi(righe.last()?)?.pop()? {
        Campo::Testo(v) => Some(v),
        Campo::Numero(_) => None,
    }
}

struct Db<'a> {
    b: &'a [u8],
    pagina: usize,
    utile: usize,
}
enum Campo {
    Numero(i64),
    Testo(Vec<u8>),
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for k in 0..9 {
        let x = *b.get(*i)?;
        *i += 1;
        if k == 8 {
            return Some(v << 8 | u64::from(x));
        }
        v = v << 7 | u64::from(x & 0x7f);
        if x & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

impl Db<'_> {
    fn pag(&self, n: u32) -> Option<&[u8]> {
        let da = (n as usize).checked_sub(1)? * self.pagina;
        self.b.get(da..da + self.pagina)
    }
    /// Il contenuto di ogni riga di una tabella, seguendo l'albero e le pagine di continuazione.
    fn righe(&self, n: u32, out: &mut Vec<Vec<u8>>, fondo: u8) -> Option<()> {
        let p = self.pag(n)?;
        let t = if n == 1 { 100 } else { 0 };
        let (tipo, celle) = (p[t], usize::from(u16::from_be_bytes([p[t + 3], p[t + 4]])));
        let indice = t + if tipo == 5 { 12 } else { 8 };
        if fondo > 12 || !matches!(tipo, 5 | 13) || out.len() > 4096 {
            return None;
        }
        for k in 0..celle {
            let mut i = usize::from(u16::from_be_bytes([*p.get(indice + 2 * k)?, *p.get(indice + 2 * k + 1)?]));
            if tipo == 5 {
                self.righe(u32::from_be_bytes(p.get(i..i + 4)?.try_into().ok()?), out, fondo + 1)?;
                continue;
            }
            let lungo = usize::try_from(varint(p, &mut i)?).ok()?;
            varint(p, &mut i)?;
            // Quanto sta nella pagina e quanto prosegue altrove, come lo stabilisce SQLite.
            let massimo = self.utile - 35;
            let qui = if lungo <= massimo {
                lungo
            } else {
                let minimo = (self.utile - 12) * 32 / 255 - 23;
                let k = minimo + (lungo - minimo) % (self.utile - 4);
                if k <= massimo { k } else { minimo }
            };
            let mut v = p.get(i..i + qui)?.to_vec();
            let mut prossima = if qui < lungo { u32::from_be_bytes(p.get(i + qui..i + qui + 4)?.try_into().ok()?) } else { 0 };
            while prossima != 0 && v.len() < lungo {
                let o = self.pag(prossima)?;
                prossima = u32::from_be_bytes(o[..4].try_into().ok()?);
                let serve = (lungo - v.len()).min(self.utile - 4);
                v.extend_from_slice(o.get(4..4 + serve)?);
            }
            if v.len() != lungo || lungo > 64 << 20 {
                return None;
            }
            out.push(v);
        }
        if tipo == 5 {
            self.righe(u32::from_be_bytes(p.get(t + 8..t + 12)?.try_into().ok()?), out, fondo + 1)?;
        }
        Some(())
    }
}

/// I campi di una riga: in testa i tipi, poi i valori uno dopo l'altro.
fn campi(r: &[u8]) -> Option<Vec<Campo>> {
    let mut i = 0;
    let testa = usize::try_from(varint(r, &mut i)?).ok()?;
    let (mut tipi, mut dove) = (vec![], testa);
    while i < testa {
        tipi.push(varint(r, &mut i)?);
    }
    tipi.into_iter().map(|t| {
        let lungo = match t { 0 | 8 | 9 => 0, 1..=4 => t as usize, 5 => 6, 6 | 7 => 8, n if n >= 12 => ((n - 12) / 2) as usize, _ => return None };
        let v = r.get(dove..dove + lungo)?;
        dove += lungo;
        Some(match t {
            8 => Campo::Numero(0),
            9 => Campo::Numero(1),
            0..=6 => Campo::Numero(v.iter().fold(if v.first().is_some_and(|x| x & 0x80 != 0) { -1i64 } else { 0 }, |n, x| n << 8 | i64::from(*x))),
            _ => Campo::Testo(v.to_vec()),
        })
    }).collect()
}

/// Ciò che i due programmi hanno in questo momento, riletto ogni tanto mentre si guarda la pagina.
#[derive(Debug)]
pub struct LaFuori {
    quando: f64,
    pub ghub: Vec<DaGhub>,
    pub armoury: std::collections::BTreeMap<u8, Frame>,
    /// Le date dei file e i mouse all'ultima lettura: se non sono cambiati non si rilegge niente.
    date: Vec<Option<std::time::SystemTime>>,
    modelli: Vec<&'static str>,
    /// Un trasferimento appena chiesto: si segna come fatto quando è arrivato davvero.
    in_arrivo: Option<(Da, String, f64)>,
}
impl Default for LaFuori {
    fn default() -> Self {
        Self { quando: f64::NEG_INFINITY, ghub: vec![], armoury: Default::default(), date: vec![], modelli: vec![], in_arrivo: None }
    }
}
impl LaFuori {
    /// Nelle prove non si leggono i programmi di questo PC: ci sono solo i dati messi qui.
    pub fn finta(ghub: Vec<DaGhub>, armoury: std::collections::BTreeMap<u8, Frame>) -> Self {
        Self { quando: f64::INFINITY, ghub, armoury, date: vec![], modelli: vec![], in_arrivo: None }
    }
}
/// Ogni quanti millisecondi si riguarda se là fuori è cambiato qualcosa.
const RILEGGI: f64 = 2500.;

/// Che cosa dice il tasto di un programma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stato {
    /// Mai portato niente.
    Mai,
    /// Tutto ciò che c'è là è già qui.
    Fatto,
    /// Da allora là è cambiato qualcosa.
    Cambiato,
}

/// Un'impronta corta e sempre uguale per gli stessi dati, anche fra una versione di Aero e l'altra.
fn impronta(testo: &str) -> String {
    let h = testo.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{h:016x}")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Da {
    Ghub,
    Armoury,
}

impl crate::app::App {
    /// Quali programmi hanno qualcosa da dare. Si guarda una volta: cercare file a ogni immagine sarebbe uno spreco.
    pub fn sorgenti(&mut self) -> (bool, bool) {
        *self.sorgenti.get_or_insert_with(sorgenti)
    }

    /// I mouse collegati che Aero conosce, senza doppioni.
    fn modelli(&self) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = self.q.mouse.iter().map(|m| m.modello).filter(|m| !m.is_empty()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    pub fn guarda_fuori(&mut self, ora: f64) {
        if ora - self.la_fuori.quando < RILEGGI {
            return;
        }
        self.la_fuori.quando = ora;
        let di = |f: PathBuf| std::fs::metadata(f).and_then(|m| m.modified()).ok();
        let date: Vec<_> = [cartella("LOCALAPPDATA", "LGHUB/settings.db"), cartella("LOCALAPPDATA", "LGHUB/settings.db-wal")].into_iter()
            .chain((1..=6).map(|n| cartella_armoury().map(|c| c.join(format!("EffectInfomation_Profile{n}.xml"))))).map(|f| f.and_then(di)).collect();
        let modelli = self.modelli();
        if date == self.la_fuori.date && modelli == self.la_fuori.modelli {
            return;
        }
        // Se in questo istante l'altro programma sta scrivendo si tiene la lettura di prima, e si riprova fra poco.
        let letti = if modelli.is_empty() { Some(vec![]) } else { profili_ghub(&modelli) };
        if let Some(v) = letti {
            (self.la_fuori.ghub, self.la_fuori.modelli) = (v, modelli);
        }
        self.la_fuori.date = date;
        let luci: std::collections::BTreeMap<u8, Frame> = (1..=6).filter_map(|n| Some((n, luce_armoury(n)?))).collect();
        if !luci.is_empty() {
            self.la_fuori.armoury = luci;
        }
    }
    /// Sotto che nome si ricorda un trasferimento, e l'impronta di ciò che c'è là adesso.
    fn chiave(&self, da: Da) -> Option<(String, String)> {
        match da {
            Da::Ghub => Some((format!("ghub:{}", self.modelli().join("+")), impronta(&format!("{:?}", (!self.la_fuori.ghub.is_empty()).then_some(&self.la_fuori.ghub)?)))),
            Da::Armoury => Some(("armoury".into(), impronta(&serde_json::to_string((!self.la_fuori.armoury.is_empty()).then_some(&self.la_fuori.armoury)?).ok()?))),
        }
    }
    /// I profili di G HUB come li terrebbe Aero, ognuno al suo mouse.
    fn da_ghub(&self) -> Vec<crate::bozze::Profilo> {
        let passo = |hz: u32| (hz / 125).checked_ilog2();
        self.q.mouse.iter().flat_map(|m| self.la_fuori.ghub.iter().filter(|p| p.modello == m.modello).filter_map(|p| Some(crate::bozze::Profilo {
            name: p.nome.clone(), dpi: p.dpi as i32, rate: passo(p.frequenza)? as i32, lod: p.lod, automatic: false, device_id: m.id.clone(),
            levels: crate::bozze::Livelli::da_elenco(&p.livelli, p.dpi), wired: p.cavo.and_then(passo).map(|c| c as u8),
        })).filter(|p| p.valido(&m.id))).collect()
    }
    /// Se è già tutto qui, se è cambiato qualcosa o se non si è mai portato niente.
    pub fn stato_di(&mut self, da: Da, ora: f64) -> Stato {
        self.guarda_fuori(ora);
        let Some((nome, adesso)) = self.chiave(da) else { return Stato::Mai };
        let suoi = self.da_ghub();
        let tutti = |io: &Self| suoi.iter().all(|p| io.q.profili.contains(p));
        // Quello appena chiesto vale solo se è arrivato davvero; se non arriva si torna a proporlo.
        if let Some((_, segno, da_quando)) = self.la_fuori.in_arrivo.clone().filter(|x| x.0 == da) {
            let arrivato = match da {
                Da::Ghub => tutti(self),
                Da::Armoury => self.luci.in_corso.is_none() && self.luci.errore.is_none() && ora - da_quando > 300.,
            };
            if arrivato {
                self.la_fuori.in_arrivo = None;
                self.pref.transferred.insert(nome.clone(), segno.clone());
                self.cambia_pref(|p| { p.transferred.insert(nome.clone(), segno); });
            } else if ora - da_quando > 8000. || (da == Da::Armoury && self.luci.errore.is_some()) {
                self.la_fuori.in_arrivo = None;
            }
        }
        match self.pref.transferred.get(&nome) {
            Some(prima) if *prima == adesso => Stato::Fatto,
            Some(_) => Stato::Cambiato,
            // Portati con una versione che non lo segnava: si riconoscono dai nomi.
            None if da == Da::Ghub && !suoi.is_empty() && tutti(self) => Stato::Fatto,
            None if da == Da::Ghub && suoi.iter().any(|p| self.q.profili.iter().any(|x| x.device_id == p.device_id && x.name == p.name)) => Stato::Cambiato,
            None => Stato::Mai,
        }
    }

    /// Porta in Aero ciò che l'altro programma ha. Non tocca il mouse: i profili arrivano nell'elenco
    /// dei profili sul PC, da applicare quando si vuole. Della tastiera arrivano tutti e sei i profili; quello in uso
    /// va subito ai tasti, che lo stavano già mostrando.
    pub fn trasferisci(&mut self, da: Da, ora: f64) {
        use crate::lingue::{con, errore, t};
        self.sorgenti = None;
        if self.la_fuori.quando.is_finite() {
            self.la_fuori.quando = f64::NEG_INFINITY;
        }
        if self.stato_di(da, ora) == Stato::Fatto {
            return self.avvisa(ora, t("giaTrasferito"), false);
        }
        let segno = self.chiave(da);
        match da {
            Da::Ghub => {
                let Some(m) = self.mouse().cloned() else { return self.avvisa(ora, t("migraMouse"), true) };
                let suoi = self.da_ghub();
                let nuovi: Vec<_> = suoi.iter().filter(|p| !self.q.profili.contains(p)).cloned().collect();
                if suoi.is_empty() {
                    return self.avvisa(ora, t("migraNiente"), true);
                }
                if !nuovi.is_empty() {
                    let file = self.dati.join("da-ghub.json");
                    if crate::sistema::scrivi_file(&file, &serde_json::to_vec_pretty(&nuovi).unwrap()).is_err() {
                        return self.avvisa(ora, errore("salvataggio"), true);
                    }
                    self.effetti.push(crate::app::Effetto::Mouse(crate::motore::Comando::AggiornaProfili(m.id.clone(), file)));
                }
                self.avvisa(ora, &if nuovi.is_empty() { t("giaTrasferito").to_string() } else { con("migratiProfili", nuovi.len()) }, false);
            }
            Da::Armoury => {
                if self.luci.tastiera.is_none() { return self.avvisa(ora, t("migraTastiera"), true) }
                let luci = self.la_fuori.armoury.clone();
                if luci.is_empty() { return self.avvisa(ora, t("migraNiente"), true) }
                self.avvisa(ora, &con("migrateLuci", luci.len()), false);
                self.luci.errore = None;
                let l = crate::luci::Lavoro::Importa(luci);
                self.luci.in_corso = Some(l.clone());
                self.quadro_luci.toccata = false;
                self.effetti.push(crate::app::Effetto::Luci(l));
            }
        }
        self.la_fuori.in_arrivo = segno.map(|(_, s)| (da, s, ora));
    }

    /// Le due righe del trasferimento: da dove, cosa arriva, e il tasto. `q` è la prima riga.
    pub fn righe_trasferimento(&mut self, ui: &mut crate::ui::Ui, q: crate::gfx::Rett) {
        use crate::componenti::Peso;
        use crate::disegno::Icona;
        use crate::lingue::t;
        use crate::ui::idn;
        let (ghub, armoury) = self.sorgenti();
        // I tre nomi possibili occupano lo stesso posto: quando il tasto cambia, non si sposta.
        let nomi = ["trasferisci", "trasferito", "aggiornaDa"].map(t);
        let lp = nomi.iter().map(|n| ui.larghezza_pulsante(n)).fold(0., f32::max) + 26.;
        for (i, (k, c_e, da)) in [("daGhub", ghub, Da::Ghub), ("daArmoury", armoury, Da::Armoury)].into_iter().enumerate() {
            let q = q.sposta(0., i as f32 * q.a);
            if i > 0 {
                ui.filo(q.x, q.y, q.l);
            }
            let stato = if c_e { self.stato_di(da, ui.s.ora) } else { Stato::Mai };
            let (nome, icona, peso) = match stato {
                Stato::Mai => (nomi[0], None, Peso::Secondario),
                Stato::Fatto => (nomi[1], Some(Icona::Spunta), Peso::Fatto),
                Stato::Cambiato => (nomi[2], Some(Icona::Tieni), Peso::Nuovo),
            };
            let clic = ui.pulsante_con(idn("trasferisci", i), crate::gfx::rett(q.destra() - lp, q.cy() - 20., lp, 40.), nome, icona, peso, !c_e);
            ui.s.nodi.last_mut().unwrap().nome = format!("{nome}: {}", t(["daGhub", "daArmoury"][i]));
            let nota = if !c_e { "nonTrovato".into() } else if stato == Stato::Cambiato { "cambiatoLi".into() } else { format!("{k}Nota") };
            let tagliato = ui.etichetta(crate::gfx::rett(q.x, q.y, q.l - lp - 16., q.a), t(k), t(&nota), if c_e { 1. } else { 0.55 });
            ui.s.nodi.last_mut().unwrap().tagliato |= tagliato;
            if clic {
                self.trasferisci(da, ui.s.ora);
            }
        }
    }

    /// Il primo avvio: si sceglie la lingua, si porta ciò che si aveva già, e si comincia.
    pub fn vista_benvenuto(&mut self, ui: &mut crate::ui::Ui, l: f32, a: f32) {
        use crate::gfx::{Allinea, rett};
        use crate::lingue::{NOMI, t};
        use crate::preferenze::LINGUE;
        use crate::tema::{MARGINE, Stile};
        use crate::ui::{Extra, Ruolo, id, tasti};
        let tema = ui.tema;
        ui.s.modale = true;
        let o = ui.anima(id("benvenuto"), 1., 320.);
        // Tutto il resto si fa da parte, senza sparire.
        ui.t.sopra();
        ui.t.riempi(rett(0., 0., l, a), 0., tema.sfondo.alfa(0.5 * o));
        let largo = (l - 2. * MARGINE).min(640.);
        // Alto quanto serve: sotto le righe non resta un vuoto.
        let hp = ui.t.impagina(t("benvenutoFrase"), Stile::Secondario, Some(largo - 64.), 2).a;
        let alto = (94. + hp + 20. + 24. + 40. + 22. + 20. + 2. * 58. + 24. + 44. + 28.).min(a - 2. * MARGINE);
        let r = rett(((l - largo) / 2.).round(), ((a - alto) / 2.).round() + if ui.s.riduci { 0. } else { 12. * (1. - o) }, largo, alto);
        ui.t.vetro(r, 28., &tema, o);
        ui.t.velo(r, o);
        ui.nodo(id("benvenuto"), r, Ruolo::Finestra, t("benvenutoTitolo"), Extra::default());
        let (x, lc) = (r.x + 32., r.l - 64.);
        let lm = ui.t.testo("aero", x, r.y + 26., Stile::Marchio, tema.testo, Allinea::Inizio);
        ui.t.testo(".", x + lm, r.y + 26., Stile::Marchio, tema.accento, Allinea::Inizio);
        ui.testo(x, r.y + 66., t("benvenutoTitolo"), Stile::Titolo, tema.testo, Allinea::Inizio);
        ui.paragrafo(rett(x, r.y + 94., lc, 0.), t("benvenutoFrase"), Stile::Secondario, tema.secondario, 2, Allinea::Inizio);
        let mut y = r.y + 94. + hp + 20.;
        ui.testo(x, y, t("lingua"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        y += 24.;
        let voci: Vec<String> = NOMI.iter().map(|n| n.to_string()).collect();
        if let Some(i) = ui.segmenti(id("benvenuto lingua"), rett(x, y, lc, 40.), &voci, LINGUE.iter().position(|v| *v == self.pref.language), t("lingua"), false) {
            self.cambia_pref(|p| p.language = LINGUE[i].into());
        }
        y += 40. + 22.;
        ui.testo(x, y, t("trasferimento"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        self.righe_trasferimento(ui, rett(x, y + 20., lc, 58.));
        let lp = ui.larghezza_alto(t("comincia"), 44.);
        if ui.pulsante(id("comincia"), rett(r.destra() - 32. - lp, r.basso() - 28. - 44., lp, 44.), t("comincia"), crate::componenti::Peso::Primario, false) || ui.premuto(tasti::ESC) {
            ui.consuma();
            self.benvenuto = false;
            // Da qui in poi le preferenze esistono, e il benvenuto non torna.
            self.cambia_pref(|p| (p.first_steps, p.seen_version) = (true, crate::novita::DI.into()));
        }
        ui.t.fine_velo();
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn il_file_di_ghub_si_legge_anche_quando_il_dato_continua_su_altre_pagine() {
        let db = include_bytes!("../prove/ghub-prova.db");
        let dato = dato_ghub(db).expect("la tabella data");
        assert_eq!(dato.len(), 19202);
        let j: Value = serde_json::from_slice(&dato).expect("un JSON intero");
        let letti: Vec<_> = profili_da(&j, "superlight2").unwrap().into_iter().map(|p| (p.nome, p.dpi, p.frequenza, p.lod)).collect();
        assert_eq!(letti, [("G HUB · Desktop".to_string(), 1600, 1000, 1), ("G HUB · Gioco di prova".into(), 1230, 4000, 1)]);
        assert!(profili_da(&j, "g305").is_some_and(|v| v.is_empty()) && profili_da(&j, "sconosciuto").is_none());
        // Il G502 HERO ha la tabella semplice: si legge anche quella.
        let g502: Value = serde_json::json!({"applications": {"applications": [{"applicationId": "a", "name": "APPLICATION_NAME_DESKTOP"}]}, "profiles": {"profiles": [{"applicationId": "a", "assignments": [{"cardId": "c", "slotId": "g502hero_mouse_settings"}]}]},
            "cards": {"cards": [{"id": "c", "attribute": "MOUSE_SETTINGS", "mouseSettings": {"dpiTable": {"activeDpi": 1050, "defaultDpi": 800, "levels": [1050]}, "reportRate": {"value": 500}}}]}});
        assert_eq!(profili_da(&g502, "g502").unwrap(), [DaGhub { modello: "g502".into(), nome: "G HUB · Desktop".into(), dpi: 1050, frequenza: 500, lod: 1, livelli: vec![1050], cavo: None }]);
        // Un file che non è un database, o tagliato a metà, non fa cadere niente.
        assert!(dato_ghub(b"non un database").is_none() && dato_ghub(&db[..6000]).is_none());
    }

    #[test]
    fn nomi_e_barra_di_armoury_si_leggono() {
        let chiudi = |j: &str| format!("<root><file_data>{}</file_data></root>", crate::sistema::base64(j.replace('"', "%22").replace(' ', "%20").as_bytes()));
        let v = scelte_da(&chiudi(r#"{"profileList":[{"id":"6","name":"blu e viola"},{"id":"1","name":" GHIACCIO "},{"id":"9","name":"no"},{"id":"2","name":""}]}"#)).unwrap();
        assert_eq!(nomi_da(&v), [(1, "GHIACCIO".to_string()), (6, "blu e viola".to_string())].into());
        let tocco = |m: &str, d: &str| format!(r#"{{"selectedmode":"{m}","keydata_1":"{d}"}}"#);
        let v = scelte_da(&chiudi(&format!(r#"{{"touchBar":{{"touchBarKeyList":{{"keyfunction_22_2":{},"keyfunction_22_3":{},"keyfunction_22_4":{}}}}}}}"#, tocco("5", "787"), tocco("5", "19"), tocco("5", "531")))).unwrap();
        assert_eq!(tocchi_da(&v), Some([0xb4, 0xb7, 0xb5]), "indietro, play, avanti");
        // Ciò che non è multimediale non si indovina, e un file rovinato non fa cadere niente.
        let v = scelte_da(&chiudi(&format!(r#"{{"touchBar":{{"touchBarKeyList":{{"keyfunction_22_2":{},"keyfunction_22_3":{}}}}}}}"#, tocco("1", "787"), tocco("5", "9000")))).unwrap();
        assert_eq!(tocchi_da(&v), None);
        assert!(scelte_da("<root></root>").is_none() && scelte_da("<file_data>???</file_data>").is_none() && scelte_da("<file_data>AAAA</file_data>").is_none());
    }
    /// Su questo PC, in sola lettura.
    #[test]
    #[ignore]
    fn tastiera_dal_vivo() {
        println!("{:02X?}", tastiera_di_armoury());
    }
    #[test]
    fn la_luce_di_armoury_diventa_il_comando_di_aero() {
        let x = "<root><lighting><effect_id>1</effect_id><brightness>3</brightness><speed>0</speed><direction>-1</direction><random>-1</random>\
            <backgroundcolor_r>0</backgroundcolor_r><backgroundcolor_g>0</backgroundcolor_g><backgroundcolor_b>0</backgroundcolor_b><pattern key=\"-1\"><color_number>2</color_number>\
            <color_count_1 key=\"1\"><color_r>255</color_r><color_g>156</color_g><color_b>66</color_b></color_count_1><color_count_2 key=\"2\"><color_r> 246 </color_r><color_g>145</color_g><color_b>207</color_b></color_count_2></pattern></lighting></root>";
        let q = quadro_armoury(x).unwrap();
        assert_eq!((q.effect.as_str(), q.brightness, q.speed, q.color.as_str(), q.color2.as_deref(), q.color3.as_deref(), q.random), ("breathing", 75, 4, "#FF9C42", Some("#F691CF"), None, false));
        let spento = quadro_armoury(&x.replace("<effect_id>1<", "<effect_id>240<")).unwrap();
        assert_eq!((spento.effect.as_str(), spento.brightness), ("static", 0));
        // Onda in giù con lo sfondo: la direzione e il fondo si conservano.
        let onda = quadro_armoury(&x.replace("<effect_id>1<", "<effect_id>9<").replace("<direction>-1<", "<direction>2<").replace("<backgroundcolor_b>0<", "<backgroundcolor_b>64<")).unwrap();
        assert_eq!((onda.effect.as_str(), onda.direction.as_str(), onda.color3.as_deref()), ("rainDrop", "down", Some("#000040")));
        assert!(quadro_armoury("<root></root>").is_none() && quadro_armoury(&x.replace("<effect_id>1<", "<effect_id>77<")).is_none());
    }

    /// Un giornale di SQLite: valgono le pagine fino all'ultima scrittura completa, e solo quelle del giro in corso.
    #[test]
    fn le_novita_non_ancora_riversate_si_leggono() {
        const P: usize = 512;
        let testa = |sale: u32| [0x377f_0682u32, 3_007_000, P as u32, 1, sale, 7, 0, 0].iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
        let pagina = |n: u32, chiude: u32, sale: u32, v: u8| [n, chiude, sale, 7, 0, 0].iter().flat_map(|v| v.to_be_bytes()).chain([v; P]).collect::<Vec<u8>>();
        let b = vec![1u8; 2 * P];
        let w = [testa(5), pagina(2, 0, 5, 9), pagina(3, 3, 5, 8), pagina(1, 0, 5, 7), pagina(1, 1, 4, 6)].concat();
        let v = con_novita(b.clone(), &w);
        assert_eq!((v.len(), v[0], v[P], v[2 * P]), (3 * P, 1, 9, 8), "la terza non è chiusa e la quarta è di un giro vecchio");
        assert_eq!(con_novita(b.clone(), b"niente"), b);
    }

    /// Tutto ciò che un profilo di G HUB dice: i livelli, la frequenza col cavo, più profili per lo stesso gioco, e ogni mouse.
    #[test]
    fn di_ghub_arriva_tutto() {
        let j: Value = serde_json::from_str(r#"{
            "applications":{"applications":[{"applicationId":"a","name":"APPLICATION_NAME_DESKTOP"},{"applicationId":"v","name":"Valorant"}]},
            "profiles":{"profiles":[
                {"applicationId":"a","name":"default","assignments":[{"slotId":"prox2wirelessmouse_mouse_sensitivity","cardId":"s"},{"slotId":"g502hero_mouse_settings","cardId":"t"},{"slotId":"g305_mouse_settings","cardId":"t"}]},
                {"applicationId":"v","name":"PROFILE_NAME_DEFAULT","assignments":[{"slotId":"g502hero_mouse_settings","cardId":"u"}]},
                {"applicationId":"v","name":"Cecchino","assignments":[{"slotId":"g502hero_mouse_settings","cardId":"u"}]},
                {"applicationId":"v","name":"PROFILE_NAME_DEFAULT","assignments":[{"slotId":"g502hero_mouse_settings","cardId":"t"}]}]},
            "cards":{"cards":[
                {"id":"s","mouseSensitivity":{"activeDpiIndex":2,"presetId":"p"}},
                {"id":"p","mouseSettings":{"advancedDpiTable":{"entries":{"1":{"dpi":800,"lod":1},"2":{"dpi":1600,"lod":3},"3":{"dpi":3200,"lod":2}}},"reportRate":{"value":1000,"wirelessRate":4000}}},
                {"id":"t","mouseSettings":{"dpiTable":{"activeDpi":1050,"levels":[1050]},"reportRate":{"value":125}}},
                {"id":"u","mouseSettings":{"dpiTable":{"activeDpi":2400,"levels":[1200,2400,3200,6400]},"reportRate":{"value":1000}}}]}}"#).unwrap();
        let x = profili_da(&j, "superlight2").unwrap();
        assert_eq!(x, [DaGhub { modello: "superlight2".into(), nome: "G HUB · Desktop".into(), dpi: 1600, frequenza: 4000, lod: 2, livelli: vec![800, 1600, 3200], cavo: Some(1000) }]);
        let g: Vec<_> = profili_da(&j, "g502").unwrap().into_iter().map(|p| (p.nome, p.dpi, p.livelli.len())).collect();
        assert_eq!(g, [("G HUB · Desktop".to_string(), 1050, 1), ("G HUB · Valorant".into(), 2400, 4), ("G HUB · Valorant · Cecchino".into(), 2400, 4), ("G HUB · Valorant 2".into(), 1050, 1)]);
        assert_eq!(profili_da(&j, "g305").unwrap().len(), 1);
        // Con due mouse collegati ognuno riceve i suoi, coi livelli che Aero sa usare.
        let mut app = crate::app::App::nuova(std::env::temp_dir(), crate::preferenze::Preferenze::default());
        let mut altro = crate::scatti::mouse_di_prova();
        (altro.id, altro.modello) = ("altro".into(), "g502");
        app.q.mouse = vec![crate::scatti::mouse_di_prova(), altro];
        app.la_fuori = LaFuori::finta([profili_da(&j, "superlight2").unwrap(), profili_da(&j, "g502").unwrap()].concat(), Default::default());
        let v = app.da_ghub();
        assert_eq!((v.len(), v.iter().filter(|p| p.device_id == "altro").count()), (5, 4));
        let l = v[0].levels.unwrap();
        assert_eq!((&l.dpi[..3], l.enabled, l.stage, v[0].wired, v[0].rate), (&[800, 1600, 3200][..], [true, true, true, false, false], 1, Some(3), 5));
    }

    /// Mai portato, poi verde, poi ambra se là cambia qualcosa, poi di nuovo verde.
    #[test]
    fn il_tasto_dice_se_e_gia_tutto_qui() {
        use crate::app::Effetto;
        use crate::motore::Comando;
        let dir = std::env::temp_dir().join(format!("aero-stato-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let g = |dpi| vec![DaGhub { modello: "superlight2".into(), nome: "G HUB · Desktop".into(), dpi, frequenza: 1000, lod: 1, livelli: vec![400, dpi, 3200], cavo: None }];
        let mut app = crate::app::App::nuova(dir.clone(), crate::preferenze::Preferenze::default());
        app.q.mouse = vec![crate::scatti::mouse_di_prova()];
        app.la_fuori = LaFuori::finta(g(800), Default::default());
        assert_eq!(app.stato_di(Da::Ghub, 0.), Stato::Mai);
        app.trasferisci(Da::Ghub, 0.);
        assert_eq!(app.stato_di(Da::Ghub, 100.), Stato::Mai, "chiesto ma non ancora arrivato");
        // Ciò che fa il motore quando esegue il comando.
        let arriva = |app: &mut crate::app::App| {
            let Some(Effetto::Mouse(Comando::AggiornaProfili(_, f))) = app.effetti.iter().rev().find(|e| matches!(e, Effetto::Mouse(_))) else { panic!("nessun comando") };
            app.q.profili = serde_json::from_slice(&std::fs::read(f).unwrap()).unwrap();
        };
        arriva(&mut app);
        assert_eq!(app.stato_di(Da::Ghub, 200.), Stato::Fatto);
        // Cambiarlo in Aero non vuol dire che G HUB abbia qualcosa di nuovo.
        app.q.profili[0].dpi = 1200;
        assert_eq!(app.stato_di(Da::Ghub, 300.), Stato::Fatto);
        app.la_fuori = LaFuori::finta(g(1600), Default::default());
        assert_eq!(app.stato_di(Da::Ghub, 400.), Stato::Cambiato);
        app.trasferisci(Da::Ghub, 400.);
        arriva(&mut app);
        assert_eq!((app.stato_di(Da::Ghub, 500.), app.q.profili[0].dpi), (Stato::Fatto, 1600));
        // La luce dei sei profili della tastiera: verde solo se il comando è andato a buon fine.
        app.luci.tastiera = Some(crate::scatti::tastiera_di_prova());
        let luce = quadro_armoury("<root><effect_id>9</effect_id><color_r>255</color_r><color_g>0</color_g><color_b>0</color_b></root>").unwrap();
        app.la_fuori = LaFuori::finta(vec![], (1..=6).map(|n| (n, luce.clone())).collect());
        app.trasferisci(Da::Armoury, 1000.);
        assert!(matches!(app.effetti.last(), Some(Effetto::Luci(crate::luci::Lavoro::Importa(v))) if v.len() == 6));
        (app.luci.in_corso, app.luci.errore) = (None, Some("usbBusy".into()));
        assert_eq!(app.stato_di(Da::Armoury, 1400.), Stato::Mai);
        app.trasferisci(Da::Armoury, 2000.);
        app.luci.in_corso = None;
        assert_eq!(app.stato_di(Da::Armoury, 2400.), Stato::Fatto);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Il tasto Trasferisci, coi dati veri di G HUB: i profili arrivano come file per l'importazione
    /// normale, e il mouse non riceve nulla. Scrive solo in una cartella temporanea.
    #[test]
    #[ignore = "legge i dati veri di G HUB"]
    fn trasferire_da_ghub_prepara_i_profili_senza_toccare_il_mouse() {
        use crate::app::Effetto;
        use crate::motore::Comando;
        let dir = std::env::temp_dir().join(format!("aero-migra-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = crate::app::App::nuova(dir.clone(), crate::preferenze::Preferenze::default());
        app.q.mouse = vec![crate::scatti::mouse_di_prova()];
        app.trasferisci(Da::Ghub, 0.);
        let scritti: Vec<crate::bozze::Profilo> = serde_json::from_slice(&std::fs::read(dir.join("da-ghub.json")).expect("il file dei profili")).unwrap();
        println!("{:?} -> {:?}", app.messaggio, scritti.iter().map(|p| (&p.name, p.dpi, 125 << p.rate)).collect::<Vec<_>>());
        assert!(!scritti.is_empty() && scritti.iter().all(|p| p.valido(&app.q.mouse[0].id)));
        assert!(matches!(app.effetti.as_slice(), [Effetto::Mouse(Comando::AggiornaProfili(..))]), "un solo comando, e non scrive nel mouse");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Sul PC vero: solo lettura dei file dei due programmi.
    #[test]
    #[ignore = "legge i dati veri di G HUB e Armoury Crate"]
    fn dal_vivo() {
        println!("sorgenti {:?}", sorgenti());
        println!("G HUB {:?}", profili_ghub(&["superlight2", "g502", "g305"]));
        println!("solo dal file principale {:?}", std::fs::read(file_ghub().unwrap()).ok().and_then(|b| dato_ghub(&b)).and_then(|d| profili_da(&serde_json::from_slice(&d).ok()?, "superlight2")));
        for n in 1..=6 {
            println!("Armoury {n}: {:?}", luce_armoury(n).map(|q| (q.effect, q.brightness, q.speed, q.color, q.color2, q.color3, q.random, q.direction)));
        }
    }
}
