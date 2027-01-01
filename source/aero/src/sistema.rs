//! Piccoli servizi di Windows: appunti, registro, ora, G HUB, alimentazione.

use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, w};

/// Un programma dentro la cartella di Windows, col percorso intero: cercarlo per nome troverebbe prima un file messo accanto ad Aero.
pub fn di_sistema(nome: &str) -> Option<std::path::PathBuf> {
    let mut b = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut b)) } as usize;
    (n > 0 && n < b.len()).then(|| std::path::PathBuf::from(String::from_utf16_lossy(&b[..n])).join(nome))
}

pub fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}

/// Avvia un'altra Aero coi permessi di amministratore, con la domanda di Windows. Nulla se la risposta è no.
pub fn avvia_da_amministratore(hwnd: isize, cosa: &str) -> Option<HANDLE> {
    use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    let (io, cosa) = (wide(&std::env::current_exe().ok()?.to_string_lossy()), wide(cosa));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC, hwnd: windows::Win32::Foundation::HWND(hwnd as _), lpVerb: w!("runas"),
        lpFile: PCWSTR(io.as_ptr()), lpParameters: PCWSTR(cosa.as_ptr()), ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut i) }.ok()?;
    (!i.hProcess.is_invalid()).then_some(i.hProcess)
}

/// Un testo del registro valido per tutto il PC.
pub fn testo_di_registro(chiave: &str, nome: &str) -> Option<String> {
    let (c, k, mut b, mut n) = (wide(chiave), wide(nome), [0u16; 1024], 2048u32);
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(c.as_ptr()), PCWSTR(k.as_ptr()), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}
/// Lo scrive, o lo toglie. Ci riesce solo un amministratore.
pub fn scrivi_registro(chiave: &str, nome: &str, v: Option<&str>) -> bool {
    let (c, k) = (wide(chiave), wide(nome));
    unsafe {
        match v {
            Some(v) => {
                let v = wide(v);
                RegSetKeyValueW(HKEY_LOCAL_MACHINE, PCWSTR(c.as_ptr()), PCWSTR(k.as_ptr()), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32).is_ok()
            }
            None => {
                let e = RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, PCWSTR(c.as_ptr()), PCWSTR(k.as_ptr()));
                e.is_ok() || e == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND
            }
        }
    }
}

const TESTO_UNICODE: u32 = 13;

pub fn leggi_appunti() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let testo = (|| {
            let h = HGLOBAL(GetClipboardData(TESTO_UNICODE).ok()?.0);
            let p = GlobalLock(h) as *const u16;
            if p.is_null() {
                return None;
            }
            let massimo = GlobalSize(h) / 2;
            let n = (0..massimo).take_while(|&i| *p.add(i) != 0).count();
            let t = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(h);
            Some(t)
        })();
        let _ = CloseClipboard();
        testo
    }
}

pub fn scrivi_appunti(t: &str) {
    let u = wide(t);
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2) {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
                let _ = GlobalUnlock(h);
                if SetClipboardData(TESTO_UNICODE, Some(HANDLE(h.0))).is_err() {
                    let _ = GlobalFree(Some(h));
                }
            }
        }
        let _ = CloseClipboard();
    }
}

/// I programmi dei produttori che Aero sa chiudere, solo quando glielo chiede chi la usa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Programma {
    Ghub,
    Armoury,
}

impl Programma {
    /// I processi che girano a nome di chi usa il PC, in minuscolo.
    pub fn processi(self) -> &'static [&'static str] {
        match self {
            Self::Ghub => &["lghub_system_tray.exe", "lghub.exe", "lghub_agent.exe"],
            Self::Armoury => &["armourycrate.exe", "armourycrate.usersessionhelper.exe", "armourysocketserver.exe", "armouryswagent.exe", "asus_framework.exe"],
        }
    }
    /// I servizi di Windows che li tengono in vita o lavorano per loro: servono i permessi di
    /// amministratore. Si fermano e basta: al prossimo avvio del PC tornano da soli.
    fn servizi(self) -> &'static [&'static str] {
        match self {
            Self::Ghub => &["LGHUBUpdaterService"],
            Self::Armoury => &["ArmouryCrateService", "LightingService"],
        }
    }
    pub fn sigla(self) -> &'static str {
        match self {
            Self::Ghub => "ghub",
            Self::Armoury => "armoury",
        }
    }
    pub fn da(sigla: &str) -> Option<Self> {
        [Self::Ghub, Self::Armoury].into_iter().find(|p| p.sigla() == sigla)
    }
    pub fn aperto(self) -> bool {
        !in_esecuzione(self.processi()).is_empty()
    }
}

/// I numeri dei processi che si chiamano in uno di questi modi (nomi in minuscolo).
fn in_esecuzione(nomi: &[&str]) -> Vec<u32> {
    let mut v = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(s, &mut p).is_ok();
        while ok {
            let n = p.szExeFile.iter().position(|&c| c == 0).unwrap_or(p.szExeFile.len());
            if nomi.contains(&String::from_utf16_lossy(&p.szExeFile[..n]).to_lowercase().as_str()) && p.th32ProcessID != std::process::id() {
                v.push(p.th32ProcessID);
            }
            ok = Process32NextW(s, &mut p).is_ok();
        }
        let _ = CloseHandle(s);
    }
    v
}

/// Il file del programma a cui appartiene una finestra, col percorso intero.
fn file_di(h: windows::Win32::Foundation::HWND) -> Option<String> {
    use windows::Win32::System::Threading::*;
    unsafe {
        let mut pid = 0;
        windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}
fn solo_nome(f: &str) -> String {
    f.rsplit(['\\', '/']).next().unwrap_or(f).to_lowercase()
}
/// Il file del programma in primo piano. Niente se è Aero: guardando Aero non cambia nulla.
pub fn programma_davanti() -> Option<String> {
    file_di(unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }).map(|f| solo_nome(&f))
}
/// Come un programma si presenta: la descrizione scritta nel suo file, o il nome del file.
fn nome_programma(f: &str) -> String {
    use windows::Win32::Storage::FileSystem::*;
    let descritto = || unsafe {
        let w = wide(f);
        let n = GetFileVersionInfoSizeW(PCWSTR(w.as_ptr()), None);
        if n == 0 {
            return None;
        }
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(PCWSTR(w.as_ptr()), None, n, b.as_mut_ptr().cast()).ok()?;
        let (mut p, mut l) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(b.as_ptr().cast(), w!("\\VarFileInfo\\Translation"), &mut p, &mut l).as_bool() || l < 4 {
            return None;
        }
        let (lingua, codice) = (*(p as *const u16), *(p as *const u16).add(1));
        let dove = wide(&format!("\\StringFileInfo\\{lingua:04x}{codice:04x}\\FileDescription"));
        if !VerQueryValueW(b.as_ptr().cast(), PCWSTR(dove.as_ptr()), &mut p, &mut l).as_bool() || l < 2 {
            return None;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, l as usize));
        Some(s.trim_end_matches('\0').trim().chars().filter(|c| !c.is_control()).take(60).collect::<String>()).filter(|s| !s.is_empty())
    };
    descritto().unwrap_or_else(|| {
        let n = f.rsplit(['\\', '/']).next().unwrap_or(f);
        n.strip_suffix(".exe").unwrap_or(n).into()
    })
}
/// I programmi che adesso hanno una finestra col suo titolo, uno per file, in ordine di primo piano.
pub fn programmi_aperti() -> Vec<crate::macros::Programma> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::BOOL;
    unsafe extern "system" fn una(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0 {
                (*(l.0 as *mut Vec<HWND>)).push(h);
            }
        }
        true.into()
    }
    let mut finestre: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(una), LPARAM(&raw mut finestre as isize));
    }
    // Pezzi di Windows che hanno sempre una finestra e non sono programmi da scegliere.
    let no = ["explorer.exe", "applicationframehost.exe", "textinputhost.exe", "systemsettings.exe", "shellexperiencehost.exe", "searchhost.exe"];
    let mut v: Vec<crate::macros::Programma> = vec![];
    for f in finestre.into_iter().filter_map(file_di) {
        let file = solo_nome(&f);
        if !no.contains(&file.as_str()) && !v.iter().any(|p| p.file == file) {
            v.push(crate::macros::Programma { name: nome_programma(&f), file });
        }
    }
    v
}

/// G HUB può riscrivere le impostazioni mentre Aero le cambia.
pub fn ghub_aperto() -> bool {
    !in_esecuzione(&["lghub_agent.exe", "lghub.exe"]).is_empty()
}

/// Aspetta che un processo finisca, al massimo dieci secondi.
pub fn aspetta(pid: u32) {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, 10_000);
            let _ = CloseHandle(h);
        }
    }
}

/// Chiude i processi che si chiamano così. Dice quanti ne ha chiusi e quanti Windows non gli
/// ha lasciato toccare: quelli avviati da un amministratore o da un servizio.
pub fn chiudi_processi(nomi: &[&str]) -> (usize, usize) {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject};
    let (mut chiusi, mut negati) = (0, 0);
    for pid in in_esecuzione(nomi) {
        unsafe {
            match OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                Ok(h) => {
                    if TerminateProcess(h, 0).is_ok() {
                        WaitForSingleObject(h, 1500);
                        chiusi += 1;
                    } else {
                        negati += 1;
                    }
                    let _ = CloseHandle(h);
                }
                // Nel frattempo può essersi già chiuso da solo: allora non è un rifiuto.
                Err(_) if in_esecuzione(nomi).contains(&pid) => negati += 1,
                Err(_) => {}
            }
        }
    }
    (chiusi, negati)
}

/// La stessa cosa coi permessi di amministratore: prima ferma i servizi, poi chiude ciò che resta.
/// È ciò che fa Aero quando viene riavviata da Windows con `--chiudi`. Zero se non resta nulla.
pub fn chiudi_da_amministratore(p: Programma) -> i32 {
    use std::os::windows::process::CommandExt;
    for servizio in p.servizi() {
        let Some(sc) = di_sistema("sc.exe") else { continue };
        // 0x08000000: senza far comparire una finestra nera.
        let _ = std::process::Command::new(sc).args(["stop", servizio]).creation_flags(0x0800_0000).status();
    }
    for _ in 0..3 {
        std::thread::sleep(std::time::Duration::from_millis(600));
        chiudi_processi(p.processi());
        if !p.aperto() {
            return 0;
        }
    }
    1
}

fn dword(chiave: PCWSTR, nome: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, chiave, nome, RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) }.ok().ok()?;
    Some(v)
}
const TEMI: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const AVVIO: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

pub fn sistema_chiaro() -> bool {
    dword(TEMI, w!("AppsUseLightTheme")).is_some_and(|v| v != 0)
}
/// "Effetti di trasparenza" di Windows. Se la voce manca, Windows li considera accesi.
pub fn trasparenza_di_windows() -> bool {
    dword(TEMI, w!("EnableTransparency")).is_none_or(|v| v != 0)
}
/// Solo nelle prove: guarda il testo grande senza toccare le impostazioni di Windows.
pub static TESTO_DI_PROVA: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
/// "Dimensioni del testo" di Windows: da 1 a 2,25.
pub fn testo_di_windows() -> f32 {
    if let Some(v) = TESTO_DI_PROVA.get() {
        return *v;
    }
    dword(w!(r"Software\Microsoft\Accessibility"), w!("TextScaleFactor")).map_or(1., |v| v.clamp(100, 225) as f32 / 100.)
}
pub fn risparmio_batteria() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.SystemStatusFlag == 1
}

/// Avvio con Windows, nella stessa voce usata dalle versioni precedenti.
pub fn avvio_con_windows(acceso: bool) -> Result<(), String> {
    let esito = unsafe {
        if acceso {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let v = wide(&format!("\"{}\" --startup", exe.display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, AVVIO, w!("Aero"), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32)
        } else {
            let e = RegDeleteKeyValueW(HKEY_CURRENT_USER, AVVIO, w!("Aero"));
            if e == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND { windows::Win32::Foundation::ERROR_SUCCESS } else { e }
        }
    };
    esito.ok().map_err(|e| e.message())
}

pub fn data_file() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}

pub fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3)
        .flat_map(|c| {
            let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
            (0..4).map(move |i| if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        })
        .collect()
}

/// Scrive un file senza mai lasciarlo a metà.
pub fn scrivi_file(f: &std::path::Path, testo: &[u8]) -> std::io::Result<()> {
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut nome = f.as_os_str().to_owned();
    nome.push(".tmp");
    std::fs::write(&nome, testo)?;
    std::fs::rename(&nome, f)
}

#[cfg(test)]
mod prove {
    #[test]
    fn base64_come_dotnet() {
        assert_eq!([&b"a"[..], b"ab", b"abc", b"", &[255; 4]].map(super::base64), ["YQ==", "YWI=", "YWJj", "", "/////w=="]);
    }
}

#[cfg(test)]
mod prove_chiusura {
    use super::*;

    /// Si chiude un programma finto avviato qui: una copia di ping con un nome che non ha nessun altro.
    #[test]
    fn si_chiude_solo_cio_che_ha_quel_nome() {
        let nome = format!("aero-prova-chiudi-{}.exe", std::process::id());
        let copia = std::env::temp_dir().join(&nome);
        let ping = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/ping.exe");
        std::fs::copy(ping, &copia).unwrap();
        let mut figlio = std::process::Command::new(&copia).args(["-n", "40", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(in_esecuzione(&[&nome]), [figlio.id()]);
        // Un nome che non esiste non chiude niente, e Aero non chiude mai se stessa.
        assert_eq!(chiudi_processi(&["aero-nessuno-si-chiama-cosi.exe"]), (0, 0));
        assert!(figlio.try_wait().unwrap().is_none());
        assert_eq!(chiudi_processi(&[&nome]), (1, 0));
        assert!(figlio.wait().is_ok() && in_esecuzione(&[&nome]).is_empty());
        let _ = std::fs::remove_file(copia);
        assert_eq!((Programma::da("ghub"), Programma::da("armoury"), Programma::da("altro")), (Some(Programma::Ghub), Some(Programma::Armoury), None));
    }
}
