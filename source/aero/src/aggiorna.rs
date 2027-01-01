//! Le versioni nuove di Aero, prese dalle pubblicazioni su GitHub. Si scarica solo da lì, solo con una
//! connessione cifrata, e si installa solo se l'impronta del file è quella dichiarata dalla pubblicazione.

use crate::lingue::{con, t};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::core::{PCWSTR, w};

/// Dove vengono pubblicate le versioni di Aero.
pub const ARCHIVIO: &str = "Gabryy435/aero";
/// Aero e, se la pubblicazione lo porta, il pezzo a parte per Aura Sync: vanno sempre insieme.
const FILE: [&str; 2] = ["AeroHub.exe", "AeroAura.exe"];
/// Un eseguibile di Aero pesa pochi megabyte: oltre questa misura c'è qualcosa che non va.
const MASSIMO: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Nuova {
    pub versione: String,
    pezzi: Vec<Pezzo>,
}
#[derive(Clone, Debug, PartialEq)]
struct Pezzo {
    nome: &'static str,
    scarica: String,
    impronta: String,
    peso: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stato {
    /// Non si è ancora guardato.
    #[default]
    Mai,
    Cerca,
    Aggiornata,
    /// Non c'è ancora nessuna versione pubblicata.
    Nessuna,
    Disponibile(Nuova),
    Scarica(Nuova, u8),
    /// Scaricata e controllata: si mette al suo posto quando Aero si chiude.
    Pronta(Nuova),
    Errore(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Lavoro {
    /// `true`: se ce n'è una nuova la scarica subito.
    Cerca(bool),
    Scarica(Nuova),
    Riavvia,
}

impl Stato {
    pub fn frase(&self) -> String {
        let qui = &questa();
        match self {
            Self::Mai => con("aggMai", qui),
            Self::Cerca => t("aggCerca").into(),
            Self::Aggiornata => con("aggAggiornata", qui),
            Self::Nessuna => t("aggNessuna").into(),
            Self::Disponibile(n) => con("aggDisponibile", &n.versione),
            Self::Scarica(n, _) => con("aggScarica", &n.versione),
            Self::Pronta(n) => con("aggPronta", &n.versione),
            Self::Errore(e) => t(e).into(),
        }
    }
    /// Il tasto accanto: cosa c'è scritto e cosa fa. Nulla mentre sta già lavorando.
    pub fn tasto(&self) -> (String, Option<Lavoro>) {
        match self {
            Self::Cerca => (t("aggCerco").into(), None),
            Self::Scarica(_, p) => (format!("{p}%"), None),
            Self::Disponibile(n) => (t("scarica").into(), Some(Lavoro::Scarica(n.clone()))),
            Self::Pronta(_) => (t("riavvia").into(), Some(Lavoro::Riavvia)),
            _ => (t("cercaAgg").into(), Some(Lavoro::Cerca(false))),
        }
    }
    /// La versione nuova di cui si sa già qualcosa.
    pub fn nuova(&self) -> Option<&Nuova> {
        match self {
            Self::Disponibile(n) | Self::Scarica(n, _) | Self::Pronta(n) => Some(n),
            _ => None,
        }
    }
    /// Solo nelle prove.
    #[cfg(test)]
    pub fn finta(quale: u8) -> Self {
        let n = Nuova { versione: "Beta 9.0".into(), pezzi: vec![] };
        match quale {
            0 => Self::Disponibile(n),
            1 => Self::Scarica(n, 40),
            _ => Self::Pronta(n),
        }
    }
    pub fn occupato(&self) -> bool {
        matches!(self, Self::Cerca | Self::Scarica(..))
    }
}

/// Una versione da confrontare: i tre numeri, poi una finale vale più di ogni sua beta. "v0.7.10" viene
/// dopo "0.7.9", "1.1.0-beta" dopo "1.0.0-beta", "1.0.0" dopo "1.0.0-beta.4".
fn ordine(v: &str) -> Option<([u32; 3], bool, u32)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let (numeri, coda) = v.split_once('-').map_or((v, None), |(n, c)| (n, Some(c)));
    let mut n = [0; 3];
    for (i, x) in numeri.split('.').enumerate() {
        *n.get_mut(i)? = x.parse().ok()?;
    }
    match coda {
        None => Some((n, true, 0)),
        Some(c) => {
            let giro = c.strip_prefix("beta")?;
            Some((n, false, if giro.is_empty() { 1 } else { giro.strip_prefix('.')?.parse().ok()? }))
        }
    }
}
pub fn piu_nuova(nuova: &str, questa: &str) -> bool {
    matches!((ordine(nuova), ordine(questa)), (Some(a), Some(b)) if a > b)
}

/// Come si legge una versione: "1.0.0-beta" è "Beta 1.0", "1.0.1" resta "1.0.1".
pub fn nome(v: &str) -> String {
    let Some((n, finale, giro)) = ordine(v) else { return v.trim_start_matches(['v', 'V']).into() };
    let mut s = format!("{}.{}", n[0], n[1]);
    if n[2] > 0 {
        s += &format!(".{}", n[2]);
    }
    if finale {
        return s;
    }
    if giro > 1 { format!("Beta {s} ({giro})") } else { format!("Beta {s}") }
}
/// Il nome di questa versione, quello che si vede in Aero.
pub fn questa() -> String {
    nome(env!("CARGO_PKG_VERSION"))
}

/// Cosa dice GitHub dell'ultima pubblicazione. Senza impronta, o con un indirizzo che non è il
/// nostro, non si scarica niente.
fn leggi(v: &Value, questa: &str) -> Result<Option<Nuova>, &'static str> {
    let versione = v["tag_name"].as_str().ok_or("aggErrore")?;
    if v["draft"] == true || v["prerelease"] == true || !piu_nuova(versione, questa) {
        return Ok(None);
    }
    let mut pezzi = vec![];
    for nome in FILE {
        let Some(a) = v["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"] == nome)) else {
            if nome == FILE[0] { return Err("aggSenzaFile") } else { continue }
        };
        let scarica = a["browser_download_url"].as_str().unwrap_or_default();
        let impronta = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or_default().to_lowercase();
        let peso = a["size"].as_u64().unwrap_or(0);
        let nostro = scarica.starts_with(&format!("https://github.com/{ARCHIVIO}/releases/download/"));
        if !nostro || impronta.len() != 64 || !impronta.bytes().all(|b| b.is_ascii_hexdigit()) || peso == 0 || peso > MASSIMO {
            return Err("aggNonSicura");
        }
        pezzi.push(Pezzo { nome, scarica: scarica.into(), impronta, peso });
    }
    Ok(Some(Nuova { versione: nome(versione), pezzi }))
}

pub fn impronta(b: &[u8]) -> String {
    let mut h = [0u8; 32];
    if unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut h) }.is_err() {
        return String::new();
    }
    h.iter().map(|x| format!("{x:02x}")).collect()
}
fn buono(b: &[u8], p: &Pezzo) -> bool {
    b.len() as u64 == p.peso && b.starts_with(b"MZ") && impronta(b) == p.impronta
}

/// Una maniglia di WinHTTP, che si chiude da sola.
struct Rete(*mut core::ffi::c_void);
impl Rete {
    fn nuova(h: *mut core::ffi::c_void) -> Result<Self, &'static str> {
        if h.is_null() { Err("aggRete") } else { Ok(Self(h)) }
    }
}
impl Drop for Rete {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// Legge un indirizzo https. `Ok(None)` se lì non c'è niente.
fn prendi(url: &str, massimo: u64, mut avanza: impl FnMut(u64)) -> Result<Option<Vec<u8>>, &'static str> {
    let (sito, resto) = url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or("aggNonSicura")?;
    let (sito, resto) = (crate::sistema::wide(sito), crate::sistema::wide(&format!("/{resto}")));
    let rete = |_| "aggRete";
    unsafe {
        // Un nome generico: a GitHub non si dice niente di chi usa Aero.
        let s = Rete::nuova(WinHttpOpen(w!("Aero"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(s.0, 8_000, 8_000, 15_000, 30_000);
        let c = Rete::nuova(WinHttpConnect(s.0, PCWSTR(sito.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let r = Rete::nuova(WinHttpOpenRequest(c.0, w!("GET"), PCWSTR(resto.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(rete)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(rete)?;
        let (mut codice, mut lungo) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(std::ptr::from_mut(&mut codice).cast()), &mut lungo, std::ptr::null_mut()).map_err(rete)?;
        match codice {
            200 => {}
            404 => return Ok(None),
            403 | 429 => return Err("aggTroppe"),
            _ => return Err("aggErrore"),
        }
        let mut tutto = vec![];
        let mut pezzo = vec![0u8; 65_536];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, pezzo.as_mut_ptr().cast(), pezzo.len() as u32, &mut n).map_err(rete)?;
            if n == 0 {
                return Ok(Some(tutto));
            }
            tutto.extend_from_slice(&pezzo[..n as usize]);
            if tutto.len() as u64 > massimo {
                return Err("aggNonSicura");
            }
            avanza(tutto.len() as u64);
        }
    }
}

/// Dove si tiene la versione scaricata, in attesa di prendere il posto di questa.
fn deposito(dati: &Path, nome: &str) -> PathBuf {
    dati.join("aggiornamento").join(nome)
}

/// Cerca o scarica in un filo a parte: la finestra non aspetta mai la rete.
pub fn avvia(stato: &Arc<Mutex<Stato>>, dati: &Path, l: Lavoro, avvisa: impl Fn() + Send + 'static) {
    {
        let mut s = stato.lock().unwrap();
        if s.occupato() || l == Lavoro::Riavvia {
            return;
        }
        *s = match &l {
            Lavoro::Scarica(n) => Stato::Scarica(n.clone(), 0),
            _ => Stato::Cerca,
        };
    }
    let (stato, dati) = (stato.clone(), dati.to_path_buf());
    let _ = std::thread::Builder::new().name("Aero aggiornamenti".into()).spawn(move || {
        let metti = |s: Stato| {
            *stato.lock().unwrap() = s;
            avvisa();
        };
        let da_scaricare = match l {
            Lavoro::Scarica(n) => n,
            Lavoro::Cerca(subito) => {
                let trovato = prendi(&format!("https://api.github.com/repos/{ARCHIVIO}/releases/latest"), 4 * 1024 * 1024, |_| {})
                    .and_then(|b| b.map(|b| serde_json::from_slice::<Value>(&b).map_err(|_| "aggErrore").and_then(|v| leggi(&v, env!("CARGO_PKG_VERSION")))).transpose());
                match trovato {
                    Ok(None) => return metti(Stato::Nessuna),
                    Ok(Some(None)) => return metti(Stato::Aggiornata),
                    Ok(Some(Some(n))) if subito => n,
                    Ok(Some(Some(n))) => return metti(Stato::Disponibile(n)),
                    Err(e) => return metti(Stato::Errore(e)),
                }
            }
            Lavoro::Riavvia => return,
        };
        let n = da_scaricare;
        let (tutto, mut fatti, mut detto) = (n.pezzi.iter().map(|p| p.peso).sum::<u64>().max(1), 0, 0);
        for p in &n.pezzi {
            let file = deposito(&dati, p.nome);
            // Già scaricato l'altra volta: basta ricontrollarlo.
            if !std::fs::read(&file).is_ok_and(|b| buono(&b, p)) {
                metti(Stato::Scarica(n.clone(), detto));
                let esito = prendi(&p.scarica, p.peso, |letti| {
                    let ora = ((fatti + letti) * 100 / tutto).min(100) as u8;
                    if ora >= detto + 4 {
                        detto = ora;
                        metti(Stato::Scarica(n.clone(), ora));
                    }
                });
                let guasto = match esito {
                    Ok(Some(b)) if buono(&b, p) => {
                        let _ = std::fs::create_dir_all(file.parent().unwrap());
                        std::fs::write(&file, &b).err().map(|_| "aggDisco")
                    }
                    Ok(Some(_)) => Some("aggNonSicura"),
                    Ok(None) => Some("aggErrore"),
                    Err(e) => Some(e),
                };
                if let Some(e) = guasto {
                    return metti(Stato::Errore(e));
                }
            }
            fatti += p.peso;
        }
        metti(Stato::Pronta(n));
    });
}

/// Mette la versione scaricata al posto di questa. O cambiano tutti i pezzi o non ne cambia nessuno;
/// quelli vecchi restano accanto finché la nuova non parte.
pub fn installa(dati: &Path, n: &Nuova, questo: &Path) -> Result<(), &'static str> {
    // Si ricontrolla adesso: fra lo scaricamento e l'installazione i file potrebbero essere cambiati.
    let mut pronti = vec![];
    for p in &n.pezzi {
        let file = deposito(dati, p.nome);
        let b = std::fs::read(&file).map_err(|_| "aggDisco")?;
        if !buono(&b, p) {
            let _ = std::fs::remove_file(&file);
            return Err("aggNonSicura");
        }
        // Aero può essere stata rinominata da chi la usa: il suo posto è dove si trova adesso.
        let dove = if p.nome == FILE[0] { questo.to_path_buf() } else { questo.with_file_name(p.nome) };
        pronti.push((b, dove, file));
    }
    let indietro = |fatti: &[(Vec<u8>, PathBuf, PathBuf)]| {
        for (_, dove, _) in fatti {
            let vecchio = dove.with_extension("precedente");
            if vecchio.exists() {
                let _ = std::fs::remove_file(dove);
                let _ = std::fs::rename(vecchio, dove);
            }
        }
        Err("aggCartella")
    };
    for (i, (b, dove, _)) in pronti.iter().enumerate() {
        let vecchio = dove.with_extension("precedente");
        let _ = std::fs::remove_file(&vecchio);
        if dove.exists() && std::fs::rename(dove, &vecchio).is_err() {
            return indietro(&pronti[..i]);
        }
        if std::fs::write(dove, b).is_err() {
            return indietro(&pronti[..=i]);
        }
    }
    for (_, _, file) in &pronti {
        let _ = std::fs::remove_file(file);
    }
    Ok(())
}

/// All'avvio: la versione di prima non serve più.
pub fn pulisci(questo: &Path) {
    let _ = std::fs::remove_file(questo.with_extension("precedente"));
    let _ = std::fs::remove_file(questo.with_file_name(FILE[1]).with_extension("precedente"));
}

#[cfg(test)]
mod prove {
    use super::*;
    use serde_json::json;

    fn rilascio(tag: &str, url: &str, digest: &str) -> Value {
        json!({"tag_name": tag, "assets": [{"name": "Altro.zip"}, {"name": FILE[0], "browser_download_url": url, "digest": digest, "size": 5}]})
    }

    #[test]
    fn si_accetta_solo_una_versione_nuova_nostra_e_con_impronta() {
        assert!(piu_nuova("v0.7.10", "0.7.9") && piu_nuova("1.0", "0.9.9") && !piu_nuova("0.7.2", "0.7.2") && !piu_nuova("0.7", "0.7.0") && !piu_nuova("boh", "0.1"));
        // Le beta: ognuna dopo la precedente, e la finale dopo tutte.
        assert!(piu_nuova("v1.1.0-beta", "1.0.0-beta") && piu_nuova("1.0.0-beta.2", "1.0.0-beta") && piu_nuova("1.0.0", "1.0.0-beta.9") && piu_nuova("1.0.0-beta", "0.7.2"));
        assert!(!piu_nuova("1.0.0-beta", "1.0.0-beta") && !piu_nuova("1.0.0-beta", "1.0.0") && !piu_nuova("1.0.0-prova", "0.1"));
        assert_eq!((nome("1.0.0-beta"), nome("v1.0.1"), nome("1.2.0-beta.3")), ("Beta 1.0".into(), "1.0.1".into(), "Beta 1.2 (3)".into()));
        let nostro = format!("https://github.com/{ARCHIVIO}/releases/download/v9.0.0/AeroHub.exe");
        let sha = format!("sha256:{}", impronta(b"MZabc"));
        let n = leggi(&rilascio("v9.0.0", &nostro, &sha), "0.7.2").unwrap().unwrap();
        assert_eq!(n.versione, "9.0");
        let p = &n.pezzi[0];
        assert!(n.pezzi.len() == 1 && buono(b"MZabc", p) && !buono(b"MZabd", p) && !buono(b"ZZabc", p));
        // Col pezzo per Aura Sync i file sono due, e un'impronta sbagliata ferma tutto.
        let mut due = rilascio("v9.0.0", &nostro, &sha);
        let mut a = due["assets"][1].clone();
        a["name"] = json!(FILE[1]);
        due["assets"].as_array_mut().unwrap().push(a);
        assert_eq!(leggi(&due, "0.7.2").unwrap().unwrap().pezzi.len(), 2);
        due["assets"][2]["digest"] = json!("");
        assert_eq!(leggi(&due, "0.7.2"), Err("aggNonSicura"));
        assert_eq!(leggi(&rilascio("v0.7.2", &nostro, &sha), "0.7.2"), Ok(None));
        for (url, d) in [("https://github.com/altro/aero/releases/download/v9/AeroHub.exe", sha.as_str()), ("http://github.com/x", &sha), (&nostro, ""), (&nostro, "sha256:zz")] {
            assert_eq!(leggi(&rilascio("v9.0.0", url, d), "0.7.2"), Err("aggNonSicura"), "{url} {d}");
        }
    }

    #[test]
    fn l_impronta_e_quella_giusta() {
        assert_eq!(impronta(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn si_installa_solo_un_file_intatto_e_si_puo_tornare_indietro() {
        let d = std::env::temp_dir().join(format!("aero-agg-{}", std::process::id()));
        std::fs::create_dir_all(d.join("aggiornamento")).unwrap();
        let (questo, aura, nuovo) = (d.join("AeroHub.exe"), d.join("AeroAura.exe"), b"MZnuovo".to_vec());
        std::fs::write(&questo, b"MZvecchio").unwrap();
        std::fs::write(&aura, b"MZaura").unwrap();
        let pezzo = |nome| Pezzo { nome, scarica: String::new(), impronta: impronta(&nuovo), peso: nuovo.len() as u64 };
        let n = Nuova { versione: "9".into(), pezzi: FILE.map(pezzo).to_vec() };
        // Un file cambiato dopo lo scaricamento non si installa, e Aero resta com'era: tutta.
        std::fs::write(deposito(&d, FILE[0]), &nuovo).unwrap();
        std::fs::write(deposito(&d, FILE[1]), b"MZcattiv").unwrap();
        assert_eq!(installa(&d, &n, &questo), Err("aggNonSicura"));
        assert_eq!((std::fs::read(&questo).unwrap(), std::fs::read(&aura).unwrap()), (b"MZvecchio".to_vec(), b"MZaura".to_vec()));
        // Se il secondo pezzo è bloccato da qualcuno, torna indietro anche il primo.
        std::fs::write(deposito(&d, FILE[1]), &nuovo).unwrap();
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _tenuto = std::fs::OpenOptions::new().read(true).share_mode(1).open(&aura).unwrap();
            assert_eq!(installa(&d, &n, &questo), Err("aggCartella"));
            assert_eq!(std::fs::read(&questo).unwrap(), b"MZvecchio");
        }
        assert_eq!(installa(&d, &n, &questo), Ok(()));
        assert_eq!((std::fs::read(&questo).unwrap(), std::fs::read(&aura).unwrap()), (nuovo.clone(), nuovo));
        assert_eq!(std::fs::read(d.join("AeroHub.precedente")).unwrap(), b"MZvecchio");
        pulisci(&questo);
        assert!(!d.join("AeroHub.precedente").exists() && !d.join("AeroAura.precedente").exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Dal vivo: GitHub risponde. Finché Aero non è pubblicata la risposta giusta è "nessuna versione".
    #[test]
    #[ignore = "usa la rete"]
    fn dal_vivo_github_risponde() {
        let b = prendi(&format!("https://api.github.com/repos/{ARCHIVIO}/releases/latest"), 4 * 1024 * 1024, |_| {});
        println!("aero: {:?}", b.as_ref().map(|b| b.as_ref().map(Vec::len)));
        assert!(b.is_ok());
        // Un'altra pubblicazione vera, solo per provare la lettura e lo scaricamento a pezzi.
        let v: Value = serde_json::from_slice(&prendi("https://api.github.com/repos/Gabryy435/vela/releases/latest", 4 * 1024 * 1024, |_| {}).unwrap().unwrap()).unwrap();
        println!("vela: {} {}", v["tag_name"], v["assets"][0]["digest"]);
        assert!(v["assets"][0]["digest"].as_str().is_some_and(|d| d.starts_with("sha256:")));
    }
}
