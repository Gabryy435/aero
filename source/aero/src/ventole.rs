//! Le ventole delle schede madri ASUS, dalla porta che ASUS mette in Windows per i suoi programmi (`ASUSManagement`).
//!
//! Serve un amministratore: lo fa una seconda Aero, avviata da Windows col permesso, che parla con la prima da un canale
//! privato e sa fare tre cose sole: leggere, dare a una ventola una curva dentro i limiti, rimettere com'era. I limiti li
//! controlla lei, chiunque chieda. Nessun driver, niente tensioni, niente overclock, niente impostazioni del BIOS.

use crate::wmi::{Classe, Valore, Valori};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// Tre punti: gradi e percento, gradi e percento, gradi e percento.
pub type Curva = [u8; 6];
/// Il processore e fino a tre ventole del case. La pompa di un raffreddamento a liquido non si tocca mai.
pub const TIPI: [u8; 4] = [0, 1, 2, 3];
const MANUALE: &str = "MANUAL";

/// Sotto questa velocità una ventola può fermarsi: Aero non ci scende. Se la scheda vuole di più lo dice lei.
pub const MINIMO: u8 = 20;
/// I gradi fra cui stanno i tre punti: quelli che ASUS accetta nel suo BIOS.
pub const GRADI: (u8, u8) = (20, 75);
/// Una curva da cui partire, dalla velocità a riposo.
pub fn curva_da(riposo: u8) -> Curva {
    let r = riposo.clamp(MINIMO, 100);
    [40, r, 60, (f32::from(r) + f32::from(100 - r) * 0.45).round() as u8, 75, 100]
}
/// Sempre la stessa velocità. Il processore ai 75 gradi va comunque al massimo.
pub fn fissa(tipo: u8, v: u8) -> Curva {
    let v = v.clamp(MINIMO, 100);
    [40, v, 70, v, 75, if tipo == 0 { 100 } else { v }]
}
pub fn e_fissa(tipo: u8, c: &Curva) -> bool {
    *c == fissa(tipo, c[1])
}
/// Sposta un punto dove vuole la mano. I gradi restano in fila; se una velocità supera le vicine se le porta dietro,
/// perché più caldo non può voler dire più lento. L'ultimo punto del processore resta al cento per cento.
pub fn sposta_punto(tipo: u8, c: &Curva, i: usize, gradi: i32, velocita: i32) -> Curva {
    let mut n = *c;
    let (da, a) = (if i == 0 { GRADI.0 } else { c[2 * i - 2] + 1 }, if i == 2 { GRADI.1 } else { c[2 * i + 2] - 1 });
    n[2 * i] = gradi.clamp(da.into(), a.max(da).into()) as u8;
    let v = if tipo == 0 && i == 2 { 100 } else { velocita.clamp(MINIMO.into(), 100) as u8 };
    for j in 0..3 {
        let d = &mut n[2 * j + 1];
        *d = match j.cmp(&i) {
            std::cmp::Ordering::Less => (*d).min(v),
            std::cmp::Ordering::Equal => v,
            std::cmp::Ordering::Greater => (*d).max(v),
        };
    }
    n
}
/// La stessa curva per un'altra ventola.
pub fn adatta(tipo: u8, c: &Curva) -> Curva {
    let mut n = *c;
    if tipo == 0 {
        n[5] = 100;
    }
    n
}
/// Ciò che può arrivare alla scheda: più caldo mai più lento, mai sotto il minimo, e il processore al massimo entro i 75 gradi.
pub fn sicura(tipo: u8, c: &Curva) -> bool {
    let [t1, d1, t2, d2, t3, d3] = *c;
    TIPI.contains(&tipo) && t1 >= GRADI.0 && t1 < t2 && t2 < t3 && t3 <= GRADI.1 && d1 >= MINIMO && d1 <= d2 && d2 <= d3 && d3 <= 100 && (tipo != 0 || d3 == 100)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Regola {
    pub modo: String,
    /// La soglia di allarme in giri: si riscrive sempre com'era.
    pub allarme: u32,
    pub profilo: String,
    /// Da quale sensore: solo alcune schede lo chiedono.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorgente: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComEra {
    regola: Regola,
    curva: Option<Curva>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ventola {
    pub tipo: u8,
    pub profilo: String,
    pub curva: Option<Curva>,
    /// La curva che ha adesso gliel'ha data Aero.
    pub nostra: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Lavoro {
    /// Chiede il permesso a Windows e legge le ventole.
    Apri,
    Metti(u8, Curva),
    Rimetti(u8),
}
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
struct Risposta {
    ventole: Vec<Ventola>,
    errore: Option<String>,
    /// Parola per parola ciò che la scheda ha risposto, quando non si capisce.
    #[serde(default)]
    dettagli: String,
}

/// La scheda, vera o finta.
trait Scheda {
    fn regola(&mut self, tipo: u8) -> Result<Regola, String>;
    fn metti_regola(&mut self, tipo: u8, r: &Regola) -> Result<(), String>;
    fn curva(&mut self, tipo: u8, modo: &str) -> Result<Curva, String>;
    fn metti_curva(&mut self, tipo: u8, modo: &str, c: &Curva) -> Result<(), String>;
    fn ricordo(&self, tipo: u8) -> Option<ComEra>;
    fn ricorda(&mut self, tipo: u8, v: Option<&ComEra>) -> bool;
    /// Che cosa risponde davvero, per capire una scheda mai vista. Legge soltanto.
    fn racconta(&mut self) -> String {
        String::new()
    }
}

fn leggi(s: &mut impl Scheda) -> Vec<Ventola> {
    TIPI.into_iter().filter_map(|tipo| {
        let r = s.regola(tipo).ok().filter(|r| !r.modo.is_empty())?;
        let nostra = r.profilo == MANUALE && s.ricordo(tipo).is_some();
        Some(Ventola { tipo, curva: s.curva(tipo, &r.modo).ok(), profilo: r.profilo, nostra })
    }).collect()
}

fn riscrivi(s: &mut impl Scheda, tipo: u8, c: &ComEra) -> Result<(), String> {
    if let Some(curva) = &c.curva {
        // La curva si può scrivere solo col profilo manuale: prima lei, poi il profilo di prima.
        let _ = s.metti_curva(tipo, &c.regola.modo, curva);
    }
    s.metti_regola(tipo, &c.regola)?;
    if s.regola(tipo)? == c.regola { Ok(()) } else { Err("vErrore".into()) }
}

/// Dice se la scheda ha preso proprio quella curva, o se l'ha corretta lei.
fn metti(s: &mut impl Scheda, tipo: u8, c: &Curva) -> Result<bool, String> {
    if !sicura(tipo, c) {
        return Err("valori".into());
    }
    let regola = s.regola(tipo)?;
    let ora = ComEra { curva: s.curva(tipo, &regola.modo).ok(), regola };
    // Se il profilo manuale non è nostro, com'è adesso è "com'era": il ricordo vecchio non vale più.
    let nostra = ora.regola.profilo == MANUALE && s.ricordo(tipo).is_some();
    if !nostra && !s.ricorda(tipo, Some(&ora)) {
        return Err("vErrore".into());
    }
    let modo = ora.regola.modo.clone();
    let esito = (|| {
        let nuova = Regola { profilo: MANUALE.into(), ..ora.regola.clone() };
        if !nostra {
            s.metti_regola(tipo, &nuova)?;
        }
        s.metti_curva(tipo, &modo, c)?;
        // Non basta che dica di sì: si rilegge. Alcune schede alzano da sole ciò che per loro è troppo basso: va bene, e si dice.
        let presa = s.curva(tipo, &modo)?;
        let corretta = presa != *c;
        if s.regola(tipo)? == nuova && (!corretta || (sicura(tipo, &presa) && Some(presa) != ora.curva)) { Ok(!corretta) } else { Err("vErrore".to_string()) }
    })();
    if let Err(e) = esito {
        let tornata = riscrivi(s, tipo, &ora).is_ok();
        if tornata && !nostra {
            s.ricorda(tipo, None);
        }
        return Err(if tornata { "vErrore".into() } else { e });
    }
    esito
}

fn rimetti(s: &mut impl Scheda, tipo: u8) -> Result<(), String> {
    let Some(c) = s.ricordo(tipo) else { return Ok(()) };
    riscrivi(s, tipo, &c)?;
    s.ricorda(tipo, None);
    Ok(())
}

fn esegui(s: &mut impl Scheda, l: &Lavoro) -> Risposta {
    let esito = match l {
        Lavoro::Apri => Ok(()),
        Lavoro::Metti(t, c) => metti(s, *t, c).and_then(|uguale| if uguale { Ok(()) } else { Err("vCorretta".into()) }),
        Lavoro::Rimetti(t) if TIPI.contains(t) => rimetti(s, *t),
        Lavoro::Rimetti(_) => Err("valori".into()),
    };
    let ventole = leggi(s);
    let errore = esito.err().map(|e| if ["vErrore", "vCorretta", "valori"].contains(&e.as_str()) { e } else { "vNonRisponde".into() });
    let dettagli = if ventole.is_empty() { s.racconta() } else { String::new() };
    Risposta { errore: errore.or(ventole.is_empty().then(|| "vNessuna".into())), ventole, dettagli }
}

// ---------- la scheda vera ----------

const RICORDI: &str = r"SOFTWARE\AeroHub\Ventole";

struct Asus {
    c: Classe,
    /// Chiede anche da quale sensore leggere la temperatura.
    con_sorgente: bool,
    /// L'ultima lettura: due uguali di fila danno la risposta vecchia.
    ultima: Option<(&'static str, u8)>,
}
impl Asus {
    fn apri() -> Result<Self, String> {
        let c = Classe::apri(r"root\wmi", "ASUSManagement")?;
        let con_sorgente = c.parametri("SetFanPolicy")?.iter().any(|p| p.0 == "Source");
        // Di solito la scheda dice da sé a chi parlare. Se non lo dice, o se quello non risponde, si prova con ogni porta ACPI.
        let mut posti = c.trovati.clone();
        posti.extend(crate::hid::instances("ACPI", r"ACPI\PNP0C14").unwrap_or_default().iter().map(|d| porta(d)).filter(|p| !c.trovati.contains(p)));
        let primo = c.in_uso();
        let mut s = Self { c, con_sorgente, ultima: None };
        let risponde = posti.iter().any(|p| {
            s.c.usa(p);
            s.ultima = None;
            TIPI.into_iter().any(|t| s.regola(t).is_ok())
        });
        if !risponde {
            s.c.usa(&primo);
        }
        Ok(s)
    }
    /// Solo per leggere: ciò che questa scheda vuole in più, e Aero non conosce, parte vuoto.
    fn chiedi(&mut self, metodo: &'static str, tipo: u8, altre: &[(&str, Valore)]) -> Result<Valori, String> {
        let vuole = self.c.parametri(metodo)?;
        let parti = |t: u8| vuole.iter().map(|(n, testo)| {
            let v = altre.iter().find(|a| a.0 == n).map(|a| a.1.clone());
            (n.as_str(), if n == "FanType" { Valore::Numero(t.into()) } else { v.unwrap_or(if *testo { Valore::Testo(String::new()) } else { Valore::Numero(0) }) })
        }).collect::<Vec<_>>();
        if self.ultima == Some((metodo, tipo)) {
            let _ = self.c.chiama(metodo, &parti(if tipo == 0 { 1 } else { 0 }));
        }
        self.ultima = Some((metodo, tipo));
        bene(self.c.chiama(metodo, &parti(tipo))?)
    }
}
/// Il sensore può mancare: sulle schede AM5 la ventola del processore lo lascia vuoto, e non per questo non c'è.
fn regola_da(v: &Valori, con_sorgente: bool) -> Result<Regola, String> {
    Ok(Regola { modo: testo(v, "Mode")?, allarme: numero(v, "LowLimit")?, profilo: testo(v, "Profile")?, sorgente: con_sorgente.then(|| testo(v, "Source").unwrap_or_default()) })
}
/// Con quale modo si chiede la curva. Dove la scheda sceglie da sé (AUTO) alcune vogliono sentirsi dire PWM.
fn modi_curva(modo: &str) -> &'static [&'static str] {
    if modo == "AUTO" { &["AUTO", "PWM"] } else if modo == "DC" { &["DC"] } else { &["PWM"] }
}
/// Come WMI chiama l'oggetto di un dispositivo: il suo nome con le barre doppie, e il primo blocco.
fn porta(dispositivo: &str) -> String {
    format!("ASUSManagement.InstanceName=\"{}_0\"", dispositivo.replace('\\', r"\\"))
}
fn bene(v: Valori) -> Result<Valori, String> {
    match v.get("ErrorCode") {
        Some(Valore::Numero(0)) => Ok(v),
        altro => Err(format!("{altro:?}")),
    }
}
fn numero(v: &Valori, n: &str) -> Result<u32, String> {
    if let Some(Valore::Numero(x)) = v.get(n) { Ok(*x) } else { Err(n.into()) }
}
fn testo(v: &Valori, n: &str) -> Result<String, String> {
    if let Some(Valore::Testo(x)) = v.get(n) { Ok(x.trim().to_string()) } else { Err(n.into()) }
}
const PUNTI: [&str; 6] = ["LowTemp", "LowDuty", "MidTemp", "MidDuty", "HighTemp", "HighDuty"];

impl Scheda for Asus {
    fn regola(&mut self, tipo: u8) -> Result<Regola, String> {
        regola_da(&self.chiedi("GetFanPolicy", tipo, &[])?, self.con_sorgente)
    }
    fn metti_regola(&mut self, tipo: u8, r: &Regola) -> Result<(), String> {
        let p = vec![("FanType", Valore::Numero(tipo.into())), ("Mode", Valore::Testo(r.modo.clone())), ("LowLimit", Valore::Numero(r.allarme)), ("Profile", Valore::Testo(r.profilo.clone()))];
        // Il sensore lasciato vuoto si riscrive vuoto; se la scheda non lo vuole così, è quello del processore.
        let prove = match r.sorgente.as_deref() { None => vec![None], Some("") => vec![Some(""), Some("CPU")], s => vec![s] };
        let mut esito = Err(String::new());
        for s in prove {
            let mut p = p.clone();
            p.extend(s.map(|s| ("Source", Valore::Testo(s.into()))));
            esito = self.c.chiama("SetFanPolicy", &p).and_then(bene).map(|_| ());
            if esito.is_ok() {
                break;
            }
        }
        esito
    }
    fn curva(&mut self, tipo: u8, modo: &str) -> Result<Curva, String> {
        let mut v = Err(String::new());
        for m in modi_curva(modo) {
            v = self.chiedi("GetManualFanCurve", tipo, &[("Mode", Valore::Testo((*m).into()))]);
            if v.is_ok() {
                break;
            }
        }
        let v = v?;
        let mut c = [0; 6];
        for (x, n) in c.iter_mut().zip(PUNTI) {
            *x = u8::try_from(numero(&v, n)?).map_err(|_| n.to_string())?;
        }
        Ok(c)
    }
    fn metti_curva(&mut self, tipo: u8, modo: &str, c: &Curva) -> Result<(), String> {
        let mut esito = Err(String::new());
        for m in modi_curva(modo) {
            let mut p = vec![("FanType", Valore::Numero(tipo.into())), ("Mode", Valore::Testo((*m).into()))];
            p.extend(PUNTI.iter().zip(c).map(|(n, v)| (*n, Valore::Numero((*v).into()))));
            esito = self.c.chiama("SetManualFanCurve", &p).and_then(bene).map(|_| ());
            if esito.is_ok() {
                break;
            }
        }
        esito
    }
    fn ricordo(&self, tipo: u8) -> Option<ComEra> {
        serde_json::from_str(&crate::sistema::testo_di_registro(RICORDI, &tipo.to_string())?).ok()
    }
    fn ricorda(&mut self, tipo: u8, v: Option<&ComEra>) -> bool {
        let t = v.map(|v| serde_json::to_string(v).unwrap_or_default());
        crate::sistema::scrivi_registro(RICORDI, &tipo.to_string(), t.as_deref())
    }
    fn racconta(&mut self) -> String {
        let mut r: Vec<String> = ["GetFanPolicy", "SetFanPolicy", "GetManualFanCurve", "SetManualFanCurve"].map(|m| self.c.firma(m)).into();
        r.push(format!("trovati {:?} {}", self.c.trovati, self.c.nota));
        r.push(format!("porte {:?}", crate::hid::instances("ACPI", r"ACPI\PNP0C14").unwrap_or_default()));
        r.push(format!("in uso {}", self.c.in_uso()));
        for t in 0..=4u8 {
            r.push(format!("{t}: {:?}", self.c.chiama("GetFanPolicy", &[("FanType", Valore::Numero(t.into()))])));
        }
        for m in ["PWM", "DC", "AUTO"] {
            r.push(format!("0 {m}: {:?}", self.c.chiama("GetManualFanCurve", &[("FanType", Valore::Numero(0)), ("Mode", Valore::Testo(m.into()))])));
        }
        r.join("\n")
    }
}

// ---------- il canale ----------

const CANALE: &str = "AeroVentole-";

/// La parte coi permessi: risponde finché Aero resta aperta, poi esce. Le ventole restano come sono.
pub fn servi(nome: &str) -> i32 {
    use std::os::windows::fs::OpenOptionsExt;
    if !nome.strip_prefix(CANALE).is_some_and(|r| r.len() == 32 && r.bytes().all(|b| b.is_ascii_hexdigit())) {
        return 2;
    }
    // Chi sta dall'altra parte può sapere chi sono, non agire a mio nome.
    const SOLO_IDENTITA: u32 = 0x0001_0000;
    let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).security_qos_flags(SOLO_IDENTITA).open(format!(r"\\.\pipe\{nome}")) else { return 1 };
    let Ok(mut scrivi) = f.try_clone() else { return 1 };
    let mut scheda = Asus::apri();
    for riga in BufReader::new(f).lines() {
        let Some(l) = riga.ok().filter(|r| r.len() < 256).and_then(|r| serde_json::from_str::<Lavoro>(&r).ok()) else { return 0 };
        let r = match &mut scheda {
            Ok(s) => esegui(s, &l),
            Err(e) => Risposta { errore: Some("vNonRisponde".into()), dettagli: e.clone(), ..Default::default() },
        };
        if writeln!(scrivi, "{}", serde_json::to_string(&r).unwrap_or_default()).is_err() {
            return 0;
        }
    }
    0
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Quadro {
    /// La parte coi permessi è qui e risponde.
    pub aperta: bool,
    pub in_corso: Option<Lavoro>,
    pub ventole: Vec<Ventola>,
    pub errore: Option<String>,
    pub dettagli: String,
}

/// Il capo che sta nella finestra. Il filo nasce alla prima richiesta.
#[derive(Default)]
pub struct Maniglia {
    posta: Option<Sender<Lavoro>>,
    pub quadro: Arc<Mutex<Quadro>>,
}
impl Maniglia {
    pub fn manda(&mut self, hwnd: isize, l: Lavoro, avvisa: impl Fn() + Send + 'static) {
        self.quadro.lock().unwrap().in_corso = Some(l.clone());
        if let Some(p) = &self.posta
            && p.send(l.clone()).is_ok()
        {
            return;
        }
        let (posta, arrivo) = channel();
        let quadro = self.quadro.clone();
        // Si parte sempre col permesso e una lettura; ciò che si voleva fare viene dopo.
        let _ = posta.send(Lavoro::Apri);
        if l != Lavoro::Apri {
            let _ = posta.send(l);
        }
        self.posta = Some(posta);
        let _ = std::thread::Builder::new().name("Aero ventole".into()).spawn(move || {
            let errore = filo(|cosa| crate::sistema::avvia_da_amministratore(hwnd, cosa), &arrivo, &quadro, &avvisa).err();
            drop(arrivo);
            *quadro.lock().unwrap() = Quadro { errore, ..Default::default() };
            avvisa();
        });
    }
}

fn filo(avvia: impl FnOnce(&str) -> Option<windows::Win32::Foundation::HANDLE>, arrivo: &Receiver<Lavoro>, quadro: &Mutex<Quadro>, avvisa: &impl Fn()) -> Result<(), String> {
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::*;
    use windows::Win32::System::Threading::{GetProcessId, WaitForSingleObject};
    use std::os::windows::io::FromRawHandle;
    let guasto = || "vNonRisponde".to_string();
    let mut caso = [0u8; 16];
    unsafe { windows::Win32::Security::Cryptography::BCryptGenRandom(None, &mut caso, windows::Win32::Security::Cryptography::BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|_| guasto())?;
    let nome = format!("{CANALE}{}", caso.iter().map(|b| format!("{b:02x}")).collect::<String>());
    let via = crate::sistema::wide(&format!(r"\\.\pipe\{nome}"));
    unsafe {
        let canale = CreateNamedPipeW(windows::core::PCWSTR(via.as_ptr()), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 4096, 4096, 0, None);
        if canale.is_invalid() {
            return Err(guasto());
        }
        let file = std::fs::File::from_raw_handle(canale.0);
        let aiuto = avvia(&format!("--ventole {nome}")).ok_or("bloccoNegato")?;
        // Si aspetta che si presenti, e che sia proprio quella appena avviata.
        let mut arrivata = false;
        for _ in 0..300 {
            let mut chi = 0;
            let _ = ConnectNamedPipe(canale, None);
            if GetNamedPipeClientProcessId(canale, &mut chi).is_ok() && chi != 0 {
                arrivata = chi == GetProcessId(aiuto);
                break;
            }
            if WaitForSingleObject(aiuto, 50) != WAIT_TIMEOUT {
                break;
            }
        }
        let _ = CloseHandle(aiuto);
        let modo = PIPE_READMODE_BYTE | PIPE_WAIT;
        if !arrivata || SetNamedPipeHandleState(canale, Some(&modo), None, None).is_err() {
            return Err(guasto());
        }
        let mut scrivi = file.try_clone().map_err(|_| guasto())?;
        let mut righe = BufReader::new(file).lines();
        while let Ok(l) = arrivo.recv() {
            quadro.lock().unwrap().in_corso = Some(l.clone());
            writeln!(scrivi, "{}", serde_json::to_string(&l).unwrap_or_default()).map_err(|_| guasto())?;
            let r: Risposta = righe.next().and_then(Result::ok).and_then(|r| serde_json::from_str(&r).ok()).ok_or_else(guasto)?;
            *quadro.lock().unwrap() = Quadro { aperta: true, in_corso: None, ventole: r.ventole, errore: r.errore, dettagli: r.dettagli };
            avvisa();
        }
    }
    Ok(())
}

#[cfg(test)]
mod prove {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Clone)]
    struct Finta {
        v: BTreeMap<u8, (Regola, Curva)>,
        ricordi: BTreeMap<u8, ComEra>,
        /// Dice di sì e non cambia nulla.
        bugiarda: bool,
        /// Sotto questa velocità corregge lei.
        alza: u8,
        senza_ricordi: bool,
        scritture: usize,
    }
    fn finta() -> Finta {
        let r = |a: u32, p: &str| Regola { modo: "PWM".into(), allarme: a, profilo: p.into(), sorgente: None };
        Finta { v: [(0, (r(600, "STANDARD"), [20, 20, 70, 70, 75, 100])), (1, (r(200, "SILENT"), [40, 60, 60, 70, 70, 100]))].into(), ricordi: BTreeMap::new(), bugiarda: false, alza: 0, senza_ricordi: false, scritture: 0 }
    }
    impl Scheda for Finta {
        fn regola(&mut self, t: u8) -> Result<Regola, String> { self.v.get(&t).map(|v| v.0.clone()).ok_or("manca".into()) }
        fn metti_regola(&mut self, t: u8, r: &Regola) -> Result<(), String> {
            assert!(self.ricordi.contains_key(&t), "si scrive solo dopo aver salvato com'era");
            self.scritture += 1;
            if !self.bugiarda { self.v.get_mut(&t).ok_or("manca")?.0 = r.clone(); }
            Ok(())
        }
        fn curva(&mut self, t: u8, _: &str) -> Result<Curva, String> { self.v.get(&t).map(|v| v.1).ok_or("manca".into()) }
        fn metti_curva(&mut self, t: u8, _: &str, c: &Curva) -> Result<(), String> {
            self.scritture += 1;
            let v = self.v.get_mut(&t).ok_or("manca")?;
            if v.0.profilo != MANUALE { return Err("solo manuale".into()); }
            if !self.bugiarda { v.1 = *c; for d in [1, 3, 5] { v.1[d] = v.1[d].max(self.alza); } }
            Ok(())
        }
        fn ricordo(&self, t: u8) -> Option<ComEra> { self.ricordi.get(&t).cloned() }
        fn ricorda(&mut self, t: u8, v: Option<&ComEra>) -> bool {
            if self.senza_ricordi { return false; }
            match v { Some(v) => self.ricordi.insert(t, v.clone()), None => self.ricordi.remove(&t) };
            true
        }
    }

    #[test]
    fn ogni_curva_di_aero_e_sicura() {
        for t in TIPI {
            for v in 0..=255u8 {
                assert!(sicura(t, &curva_da(v)) && sicura(t, &fissa(t, v)) && e_fissa(t, &fissa(t, v)), "{t} {v}");
            }
            // Dovunque porti la mano, e per quante volte, resta una curva che la scheda può avere.
            let mut c = curva_da(40);
            for n in 0..4000i32 {
                let (i, g, v) = ((n * 7 % 3) as usize, n * 37 % 140 - 20, n * 53 % 160 - 30);
                c = sposta_punto(t, &c, i, g, v);
                assert!(sicura(t, &c), "{t} punto {i} a {g} gradi {v}%: {c:?}");
            }
        }
        // I punti si toccano con precisione, e chi sta in mezzo spinge le vicine.
        assert_eq!(sposta_punto(1, &[40, 30, 60, 50, 75, 100], 1, 55, 20), [40, 20, 55, 20, 75, 100]);
        assert_eq!(sposta_punto(1, &[40, 30, 60, 50, 75, 80], 0, 90, 90), [59, 90, 60, 90, 75, 90]);
        assert_eq!((sposta_punto(1, &[40, 30, 60, 50, 75, 100], 2, 70, 60)[5], sposta_punto(0, &[40, 30, 60, 50, 75, 100], 2, 70, 60)[5]), (60, 100));
        assert!(!e_fissa(0, &curva_da(40)) && adatta(0, &fissa(1, 50)) == fissa(0, 50));
        for (t, c) in [(4, curva_da(50)), (0, [40, 10, 60, 50, 75, 100]), (1, [40, 50, 60, 40, 75, 100]), (0, [40, 50, 60, 60, 85, 100]), (0, [60, 50, 40, 60, 75, 100]), (0, [40, 50, 60, 60, 75, 90]), (1, [40, 50, 60, 60, 75, 101])] {
            assert!(!sicura(t, &c), "{t} {c:?}");
        }
    }
    #[test]
    fn si_regola_e_si_rimette_com_era() {
        let (prima, mut s) = (finta(), finta());
        let r = esegui(&mut s, &Lavoro::Apri);
        assert_eq!((r.ventole.len(), r.errore, s.scritture), (2, None, 0), "aprire legge soltanto");
        let r = esegui(&mut s, &Lavoro::Metti(0, curva_da(35)));
        assert_eq!((r.errore, r.ventole[0].nostra, r.ventole[0].curva, r.ventole[1].nostra), (None, true, Some(curva_da(35)), false));
        assert_eq!(s.v[&0].0.allarme, 600, "l'allarme resta il suo");
        // Cambiare ancora non perde com'era prima di Aero.
        esegui(&mut s, &Lavoro::Metti(0, curva_da(80)));
        let r = esegui(&mut s, &Lavoro::Rimetti(0));
        assert_eq!((r.errore, r.ventole[0].nostra), (None, false));
        assert!(s.v == prima.v && s.ricordi.is_empty(), "profilo, allarme e curva di prima");
    }
    #[test]
    fn se_la_scheda_non_accetta_torna_tutto_com_era() {
        let mut s = finta();
        s.bugiarda = true;
        assert_eq!(esegui(&mut s, &Lavoro::Metti(1, curva_da(70))).errore.as_deref(), Some("vErrore"));
        assert!(s.v == finta().v && s.ricordi.is_empty());
        // Una scheda che alza da sola le velocità basse: la curva che vale è la sua, e si vede.
        let mut s = finta();
        s.alza = 60;
        let r = esegui(&mut s, &Lavoro::Metti(1, curva_da(30)));
        assert_eq!((r.errore.as_deref(), r.ventole[1].curva, r.ventole[1].nostra), (Some("vCorretta"), Some([40, 60, 60, 62, 75, 100]), true));
        // Senza poter salvare com'era non si scrive nulla.
        let mut s = finta();
        s.senza_ricordi = true;
        assert_eq!((esegui(&mut s, &Lavoro::Metti(0, curva_da(50))).errore.as_deref(), s.scritture), (Some("vErrore"), 0));
        // Una ventola che non c'è, e la pompa.
        let mut s = finta();
        assert_eq!(esegui(&mut s, &Lavoro::Metti(3, curva_da(50))).errore.as_deref(), Some("vNonRisponde"));
        assert_eq!((esegui(&mut s, &Lavoro::Metti(4, curva_da(50))).errore.as_deref(), esegui(&mut s, &Lavoro::Rimetti(4)).errore.as_deref(), s.scritture), (Some("valori"), Some("valori"), 0));
        s.v.clear();
        assert_eq!(esegui(&mut s, &Lavoro::Apri).errore.as_deref(), Some("vNessuna"));
    }
    #[test]
    fn una_scelta_fatta_nel_bios_diventa_il_nuovo_com_era() {
        let mut s = finta();
        esegui(&mut s, &Lavoro::Metti(0, curva_da(35)));
        // Qualcuno entra nel BIOS e sceglie un altro profilo.
        s.v.get_mut(&0).unwrap().0.profilo = "TURBO".into();
        assert!(!leggi(&mut s)[0].nostra);
        esegui(&mut s, &Lavoro::Metti(0, curva_da(50)));
        esegui(&mut s, &Lavoro::Rimetti(0));
        assert_eq!(s.v[&0].0.profilo, "TURBO");
    }
    /// Il giro intero con l'altra parte vera, ma senza i permessi: risponde, e dice che la scheda non si lascia leggere.
    #[test]
    fn il_canale_va_e_torna() {
        let (posta, arrivo) = channel();
        posta.send(Lavoro::Apri).unwrap();
        posta.send(Lavoro::Rimetti(9)).unwrap();
        drop(posta);
        let (quadro, giri) = (Mutex::new(Quadro::default()), std::sync::atomic::AtomicUsize::new(0));
        let avvia = |cosa: &str| {
            let nome = cosa.strip_prefix("--ventole ").unwrap().to_string();
            std::thread::spawn(move || servi(&nome));
            Some(unsafe { windows::Win32::System::Threading::GetCurrentProcess() })
        };
        filo(avvia, &arrivo, &quadro, &|| { giri.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }).unwrap();
        let q = quadro.lock().unwrap().clone();
        assert!(q.aperta && q.in_corso.is_none() && q.errore.is_some(), "{q:?}");
        assert_eq!(giri.into_inner(), 2);
        // Permesso negato: lo si dice, e non resta niente in sospeso.
        let (posta, arrivo) = channel();
        posta.send(Lavoro::Apri).unwrap();
        assert_eq!(filo(|_| None, &arrivo, &Mutex::new(Quadro::default()), &|| {}), Err("bloccoNegato".into()));
    }
    /// Sulla scheda di questo PC, da amministratore e in sola lettura: scrive ciò che trova in un file.
    #[test]
    #[ignore]
    fn scheda_vera_in_lettura() {
        let t = match Asus::apri() {
            Ok(mut s) => format!("{:?}\n{}", leggi(&mut s), s.racconta()),
            Err(e) => e,
        };
        std::fs::write(std::env::temp_dir().join("aero-ventole-prova.txt"), t).unwrap();
    }
    /// Le risposte vere di una PRIME Z370-P e quelle documentate per le schede AM5, dove il sensore del processore è vuoto.
    #[test]
    fn la_ventola_senza_sensore_si_legge_lo_stesso() {
        let v = |campi: &[(&str, Valore)]| campi.iter().map(|(n, v)| (n.to_string(), v.clone())).collect::<Valori>();
        let (t, n) = (|s: &str| Valore::Testo(s.into()), Valore::Numero);
        let z370 = v(&[("ErrorCode", n(0)), ("LowLimit", n(200)), ("Mode", t("PWM")), ("Profile", t("MANUAL"))]);
        assert_eq!(regola_da(&z370, false).unwrap().sorgente, None);
        let am5 = v(&[("ErrorCode", n(0)), ("LowLimit", n(200)), ("Mode", t("AUTO")), ("Profile", t("STANDARD"))]);
        assert_eq!(regola_da(&am5, true).unwrap(), Regola { modo: "AUTO".into(), allarme: 200, profilo: "STANDARD".into(), sorgente: Some(String::new()) });
        // Un attacco senza ventola risponde 3, e resta fuori.
        assert!(bene(v(&[("ErrorCode", n(3)), ("LowLimit", n(0))])).is_err());
        assert_eq!((modi_curva("AUTO"), modi_curva("DC"), modi_curva("PWM")), (&["AUTO", "PWM"][..], &["DC"][..], &["PWM"][..]));
    }
    #[test]
    fn la_porta_si_scrive_come_vuole_windows() {
        assert_eq!(porta(r"ACPI\PNP0C14\ASUSWMI"), r#"ASUSManagement.InstanceName="ACPI\\PNP0C14\\ASUSWMI_0""#);
    }
    #[test]
    fn il_canale_accetta_solo_il_suo_nome() {
        for n in ["", "altro", "AeroVentole-", "AeroVentole-zz", r"AeroVentole-..\..\x"] {
            assert_eq!(servi(n), 2, "{n}");
        }
        assert_eq!(servi(&format!("{CANALE}{}", "0".repeat(32))), 1, "nessuno dall'altra parte");
    }
}
