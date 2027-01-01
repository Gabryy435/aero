//! Il permesso di amministratore dato una volta sola, e solo se lo vuole chi usa il PC.
//!
//! Aero resta un programma normale. Quando serve un amministratore (le ventole, tenere chiusi altri programmi) lo fa una sua
//! copia, messa dove può scrivere solo un amministratore e avviata da un'attività di Windows. Se i permessi li avesse l'Aero
//! di ogni giorno, che sta in una cartella di chi usa il PC, qualunque programma potrebbe prenderne il posto e averli anche
//! lui. La copia sa fare un elenco chiuso di cose, le stesse per cui altrimenti Windows chiederebbe ogni volta.

use crate::sistema::{scrivi_registro, testo_di_registro, wide};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::core::{BSTR, PCWSTR, PWSTR};

/// Con questa parola comincia la riga dell'attività: la copia coi permessi fa solo ciò che viene dopo, se è nell'elenco.
pub const CHIAVE: &str = "--permesso";
const NOME: &str = "Aero Permessi";
const RICORDI: &str = r"SOFTWARE\AeroHub";
const ESITI: &str = r"SOFTWARE\AeroHub\Esiti";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Stato {
    #[default]
    No,
    /// Dati a una versione di prima: al prossimo bisogno Windows lo chiede ancora una volta.
    Vecchi,
    Si,
}

/// La copia coi permessi.
pub fn copia() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
        let d = PathBuf::from(p.to_string().ok()?);
        CoTaskMemFree(Some(p.0.cast()));
        Some(d.join(NOME).join("AeroHub.exe"))
    }
}
fn confronta(segno: Option<String>, mia: &str) -> Stato {
    match segno {
        Some(s) if s == mia => Stato::Si,
        Some(s) if !s.is_empty() => Stato::Vecchi,
        _ => Stato::No,
    }
}
/// Per l'Aero che sta in quel file.
#[allow(dead_code, reason = "la usa il setup")]
pub fn stato_di(exe: &Path) -> Stato {
    let segno = testo_di_registro(RICORDI, "Permessi");
    if segno.is_none() || !copia().is_some_and(|c| c.is_file()) {
        return Stato::No;
    }
    confronta(segno, &std::fs::read(exe).map(|b| crate::aggiorna::impronta(&b)).unwrap_or_default())
}
/// Per questa Aero. Il suo file non cambia mentre è aperta: la sua impronta si calcola una volta.
pub fn stato() -> Stato {
    static MIA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let segno = testo_di_registro(RICORDI, "Permessi");
    if segno.is_none() || !copia().is_some_and(|c| c.is_file()) {
        return Stato::No;
    }
    confronta(segno, MIA.get_or_init(|| std::env::current_exe().ok().and_then(|f| std::fs::read(f).ok()).map(|b| crate::aggiorna::impronta(&b)).unwrap_or_default()))
}

/// Chi sta usando questo programma, col numero che gli dà Windows.
pub fn utente() -> Option<String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut g = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut g).ok()?;
        // Allineata come la vuole la struttura che ci si legge dentro.
        let (mut b, mut n) = ([0u64; 32], 0u32);
        let letto = GetTokenInformation(g, TokenUser, Some(b.as_mut_ptr().cast()), size_of_val(&b) as u32, &mut n);
        let _ = CloseHandle(g);
        letto.ok()?;
        let mut t = PWSTR::null();
        ConvertSidToStringSidW((*b.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut t).ok()?;
        let s = t.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(t.0.cast())));
        s
    }
}

// ---------- dare e togliere: lo fa Windows col suo consenso ----------

fn xml(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
/// L'attività: nessun orario, parte solo quando la chiama Aero, per questa persona e coi suoi permessi più alti.
fn attivita(exe: &Path, chi: &str, alti: bool) -> String {
    format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<RegistrationInfo><Author>Aero</Author><Description>Aero: fans and blocked programs without asking every time. Turn it off in Aero, Settings.</Description></RegistrationInfo>
<Triggers/>
<Principals><Principal id="Author"><UserId>{}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>{}</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><AllowStartOnDemand>true</AllowStartOnDemand><Enabled>true</Enabled><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority></Settings>
<Actions Context="Author"><Exec><Command>{}</Command><Arguments>{CHIAVE} $(Arg0)</Arguments></Exec></Actions>
</Task>"#, xml(chi), if alti { "HighestAvailable" } else { "LeastPrivilege" }, xml(&exe.to_string_lossy()))
}
unsafe fn pianificazione() -> windows::core::Result<windows::Win32::System::TaskScheduler::ITaskFolder> {
    use windows::Win32::System::Com::*;
    use windows::Win32::System::TaskScheduler::{ITaskService, TaskScheduler};
    use windows::Win32::System::Variant::VARIANT;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let v = VARIANT::default();
        s.Connect(&v, &v, &v, &v)?;
        s.GetFolder(&BSTR::from("\\"))
    }
}
fn registra(nome: &str, testo: &str) -> windows::core::Result<()> {
    use windows::Win32::System::TaskScheduler::{TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN};
    use windows::Win32::System::Variant::VARIANT;
    let v = VARIANT::default();
    unsafe { pianificazione()?.RegisterTask(&BSTR::from(nome), &BSTR::from(testo), TASK_CREATE_OR_UPDATE.0, &v, &v, TASK_LOGON_INTERACTIVE_TOKEN, &v).map(|_| ()) }
}
fn cancella(nome: &str) -> bool {
    unsafe { pianificazione().and_then(|c| c.DeleteTask(&BSTR::from(nome), 0)).is_ok() }
}
fn lancia_attivita(nome: &str, cosa: &str) -> bool {
    use windows::Win32::System::Variant::VARIANT;
    unsafe { pianificazione().and_then(|c| c.GetTask(&BSTR::from(nome))).and_then(|t| t.Run(&VARIANT::from(cosa))).is_ok() }
}

/// Il file di un processo.
fn file_di(pid: u32) -> Option<PathBuf> {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let letto = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        letto.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
    }
}
fn stesso(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}
/// Ferma solo le copie coi permessi, riconosciute dal loro file. Le ventole restano come sono.
fn ferma_copie(exe: &Path) {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject};
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut c_e = Process32FirstW(s, &mut e).is_ok();
        while c_e {
            let pid = e.th32ProcessID;
            if pid != GetCurrentProcessId() && file_di(pid).is_some_and(|f| stesso(&f, exe)) && let Ok(p) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                let _ = TerminateProcess(p, 0);
                WaitForSingleObject(p, 3000);
                let _ = CloseHandle(p);
            }
            c_e = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
}

/// Da amministratore: mette la copia e l'attività. Zero se è andata, tre se ha risposto un'altra persona: i permessi
/// varrebbero per lei e non per chi usa Aero.
pub fn dai(per: &str) -> i32 {
    if utente().is_none_or(|u| u != per) {
        return 3;
    }
    let esito = (|| {
        let (io, c) = (std::env::current_exe().ok()?, copia()?);
        let b = std::fs::read(&io).ok()?;
        ferma_copie(&c);
        std::fs::create_dir_all(c.parent()?).ok()?;
        std::fs::write(&c, &b).ok()?;
        if std::fs::read(&c).ok()? != b {
            return None;
        }
        registra(NOME, &attivita(&c, per, true)).ok()?;
        svuota_esiti();
        scrivi_registro(RICORDI, "Permessi", Some(&crate::aggiorna::impronta(&b))).then_some(())
    })();
    if esito.is_none() {
        // A metà non resta niente.
        togli();
        return 1;
    }
    0
}
/// Da amministratore: via tutto.
pub fn togli() -> i32 {
    let _ = cancella(NOME);
    scrivi_registro(RICORDI, "Permessi", None);
    svuota_esiti();
    let Some(c) = copia() else { return 1 };
    ferma_copie(&c);
    let _ = std::fs::remove_file(&c);
    // La cartella se ne va solo se è vuota: un file di altri resta dov'è.
    if let Some(d) = c.parent() {
        let _ = std::fs::remove_dir(d);
    }
    i32::from(c.exists())
}
fn svuota_esiti() {
    let k = wide(ESITI);
    let _ = unsafe { windows::Win32::System::Registry::RegDeleteTreeW(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, PCWSTR(k.as_ptr())) };
}

// ---------- la copia coi permessi ----------

/// Le sole cose che sa fare chi ha i permessi.
pub fn una_cosa(cosa: &str, su: &str) -> Option<i32> {
    use crate::blocca;
    use crate::sistema::{Programma, chiudi_da_amministratore};
    match cosa {
        "--ventole" => Some(crate::ventole::servi(su)),
        "--chiudi" => Programma::da(su).map(chiudi_da_amministratore),
        "--blocca" | "--sblocca" => {
            let si = cosa == "--blocca";
            // La disinstallazione li rimette tutti e due con una domanda sola.
            let quali: Vec<_> = [Programma::Ghub, Programma::Armoury].into_iter().filter(|q| q.sigla() == su || (su == "tutti" && !si && blocca::stato(*q) == blocca::Stato::Bloccato)).collect();
            if quali.is_empty() && su != "tutti" {
                return None;
            }
            Some(quali.into_iter().map(|q| blocca::da_amministratore(q, si)).max().unwrap_or(0))
        }
        _ => None,
    }
}
fn buono(segno: &str) -> bool {
    segno.len() == 32 && segno.bytes().all(|b| b.is_ascii_hexdigit())
}
/// Arriva dall'attività: un segno, la cosa e su che cosa. Qualunque altra riga non fa niente. L'esito si scrive dove può
/// scrivere solo un amministratore, così nessuno può fingerlo.
pub fn servi(parti: &[String]) -> i32 {
    let [segno, cosa, su] = parti else { return 2 };
    if !buono(segno) {
        return 2;
    }
    let Some(e) = una_cosa(cosa, su) else { return 2 };
    if cosa != "--ventole" {
        scrivi_registro(ESITI, segno, Some(&e.to_string()));
    }
    e
}

// ---------- chi chiede ----------

/// Chi sta facendo il lavoro da amministratore.
pub enum Aiuto {
    /// Un'Aero a cui Windows ha appena dato il permesso.
    Processo(HANDLE),
    /// La copia che ce l'ha già, col segno di questa richiesta.
    Copia(String),
}
impl Aiuto {
    /// Quel processo è proprio lui?
    pub fn e_lui(&self, pid: u32) -> bool {
        match self {
            Self::Processo(p) => pid == unsafe { windows::Win32::System::Threading::GetProcessId(*p) },
            Self::Copia(_) => copia().zip(file_di(pid)).is_some_and(|(c, f)| stesso(&c, &f)),
        }
    }
    /// Aspetta un attimo. Falso se intanto ha finito.
    pub fn ancora_qui(&self, ms: u32) -> bool {
        use windows::Win32::Foundation::WAIT_TIMEOUT;
        match self {
            Self::Processo(p) => unsafe { windows::Win32::System::Threading::WaitForSingleObject(*p, ms) == WAIT_TIMEOUT },
            Self::Copia(s) => {
                std::thread::sleep(std::time::Duration::from_millis(ms.into()));
                testo_di_registro(ESITI, s).is_none()
            }
        }
    }
    /// Com'è andata. Nulla se non finisce in tempo.
    pub fn esito(&self, secondi: u32) -> Option<u32> {
        let fine = std::time::Instant::now() + std::time::Duration::from_secs(secondi.into());
        while self.ancora_qui(50) {
            if std::time::Instant::now() > fine {
                return None;
            }
        }
        match self {
            Self::Processo(p) => {
                let mut e = 1;
                unsafe { windows::Win32::System::Threading::GetExitCodeProcess(*p, &mut e) }.ok()?;
                Some(e)
            }
            Self::Copia(s) => testo_di_registro(ESITI, s)?.parse().ok(),
        }
    }
}
impl Drop for Aiuto {
    fn drop(&mut self) {
        if let Self::Processo(p) = self {
            let _ = unsafe { CloseHandle(*p) };
        }
    }
}

fn lancia(cosa: &str) -> Option<Aiuto> {
    use windows::Win32::Security::Cryptography::*;
    let mut caso = [0u8; 16];
    unsafe { BCryptGenRandom(None, &mut caso, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().ok()?;
    let segno: String = caso.iter().map(|b| format!("{b:02x}")).collect();
    lancia_attivita(NOME, &format!("{segno} {cosa}")).then_some(Aiuto::Copia(segno))
}
/// Fa fare una cosa dell'elenco a chi ha i permessi: alla copia se glieli hanno dati, altrimenti chiede Windows. Nulla se la
/// risposta è no.
pub fn avvia(hwnd: isize, cosa: &str) -> Option<Aiuto> {
    let chiedi = || crate::sistema::avvia_da_amministratore(hwnd, cosa).map(Aiuto::Processo);
    match stato() {
        Stato::No => chiedi(),
        Stato::Si => lancia(cosa).or_else(chiedi),
        // La copia è di prima dell'aggiornamento: una domanda sola la rinnova, e poi si va avanti.
        Stato::Vecchi => match cambia(hwnd, true) {
            Some(0) => lancia(cosa).or_else(chiedi),
            Some(_) => chiedi(),
            None => None,
        },
    }
}
/// Dà o toglie il permesso, con la domanda di Windows. Nulla se la risposta è no.
pub fn cambia(hwnd: isize, si: bool) -> Option<u32> {
    let riga = if si { format!("--permessi-si {}", utente()?) } else { "--permessi-no".into() };
    crate::sistema::avvia_da_amministratore(hwnd, &riga).map(Aiuto::Processo)?.esito(120)
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn la_copia_fa_solo_cio_che_sta_nell_elenco() {
        let r = |v: &[&str]| servi(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let segno = "0123456789abcdef0123456789abcdef";
        for v in [&[][..], &[segno], &[segno, "--ventole"], &["corto", "--chiudi", "ghub"], &[segno, "--qa-data", r"C:\x"], &[segno, "--permessi-si", "S-1-5-18"], &[segno, "--chiudi", "explorer"],
            &[segno, "--blocca", "tutti"], &[segno, "--blocca", "spooler"], &[segno, "--startup", "x"], &[segno, "--ventole", "altro"], &[segno, "--chiudi", "ghub", "altro"]] {
            assert!([2, 0].contains(&r(v)) && (r(v) == 2 || v.contains(&"tutti")), "{v:?}");
        }
        assert!(testo_di_registro(ESITI, segno).is_none(), "senza permessi non si scrive nessun esito");
    }
    #[test]
    fn lo_stato_segue_la_versione() {
        assert_eq!([confronta(None, "a"), confronta(Some(String::new()), "a"), confronta(Some("b".into()), "a"), confronta(Some("a".into()), "a")], [Stato::No, Stato::No, Stato::Vecchi, Stato::Si]);
    }
    #[test]
    fn utente_e_cartella_si_leggono() {
        assert!(utente().unwrap().starts_with("S-1-5-"));
        let c = copia().unwrap();
        assert!(c.is_absolute() && c.ends_with(r"Aero Permessi\AeroHub.exe"));
        // Chi non è la persona indicata non riceve niente.
        assert_eq!(dai("S-1-5-18"), 3);
    }
    /// L'attività vera di Windows, senza permessi e con un nome di prova: si crea, passa la riga com'è, e se ne va.
    #[test]
    fn l_attivita_porta_la_riga_a_destinazione() {
        let d = std::env::temp_dir().join(format!("aero permessi & prova {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (nome, scritto) = (format!("Aero Prova {}", std::process::id()), d.join("riga.txt"));
        // Al posto di Aero un comando di Windows che scrive ciò che riceve.
        let cmd = crate::sistema::di_sistema("cmd.exe").unwrap();
        let testo = attivita(&cmd, &utente().unwrap(), false).replace(&format!("{CHIAVE} $(Arg0)"), &format!("/c echo {CHIAVE} $(Arg0)&gt;{}", xml(&format!("\"{}\"", scritto.display()))));
        registra(&nome, &testo).unwrap();
        let partita = lancia_attivita(&nome, "0123 --ventole AeroVentole-45");
        let fine = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::fs::read_to_string(&scritto).unwrap_or_default().trim().is_empty() && std::time::Instant::now() < fine {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let letto = std::fs::read_to_string(&scritto).unwrap_or_default();
        assert!(cancella(&nome) && !lancia_attivita(&nome, "x"));
        let _ = std::fs::remove_dir_all(&d);
        assert!(partita);
        assert_eq!(letto.trim(), "--permesso 0123 --ventole AeroVentole-45");
    }
}
