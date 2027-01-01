//! Installare, aggiornare e togliere Aero. Si toccano solo i file, i collegamenti e le voci di Aero.

use crate::aggiorna::impronta;
use crate::lingue::{con, t};
use crate::sistema::wide;
use std::io::{Error, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR, PWSTR, w};

pub const VERSIONE: &str = env!("CARGO_PKG_VERSION");
pub const AERO: &str = "AeroHub.exe";
/// Il pezzo a 32 bit per Aura Sync: sta sempre accanto ad Aero.
const AURA: &str = "AeroAura.exe";
pub const TOGLI: &str = "Uninstall Aero.exe";
const FILE: [&str; 3] = [AERO, AURA, TOGLI];
/// I due programmi compressi e la loro impronta, preparati da build.rs.
static DENTRO: [(&[u8], &str); 2] = [
    (include_bytes!(concat!(env!("OUT_DIR"), "/aero.z")), include_str!(concat!(env!("OUT_DIR"), "/aero.sha"))),
    (include_bytes!(concat!(env!("OUT_DIR"), "/aura.z")), include_str!(concat!(env!("OUT_DIR"), "/aura.sha"))),
];

/// Dove finiscono collegamenti e voci. Nelle prove tutto sta in una cartella a parte.
#[derive(Clone, Debug)]
pub struct Posto {
    chiave: String,
    avvio: String,
    menu: PathBuf,
    desktop: PathBuf,
    dati: PathBuf,
    pub proposta: PathBuf,
}
fn nota(k: &windows::core::GUID) -> PathBuf {
    unsafe {
        SHGetKnownFolderPath(k, KF_FLAG_DEFAULT, None).ok().map(|p| {
            let r = PathBuf::from(p.to_string().unwrap_or_default());
            CoTaskMemFree(Some(p.0.cast()));
            r
        }).unwrap_or_default()
    }
}
impl Posto {
    pub fn vero() -> Self {
        let locale = nota(&FOLDERID_LocalAppData);
        Self { chiave: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Aero".into(), avvio: r"Software\Microsoft\Windows\CurrentVersion\Run".into(), menu: nota(&FOLDERID_Programs), desktop: nota(&FOLDERID_Desktop), dati: locale.join("AeroHub"), proposta: locale.join(r"Programs\Aero") }
    }
    pub fn prova(d: &Path) -> Self {
        let k = format!(r"Software\Aero-Prova\{}", d.file_name().unwrap_or_default().to_string_lossy());
        Self { avvio: format!(r"{k}\Run"), chiave: k, menu: d.join("menu"), desktop: d.join("desktop"), dati: d.join("dati"), proposta: d.join("Aero") }
    }
    pub fn di_prova(&self) -> bool {
        self.chiave.starts_with(r"Software\Aero-Prova")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Guaio {
    /// La cartella vuole il permesso di amministratore.
    Permesso,
    Testo(String),
}
/// Un guaio già scritto nella lingua di chi legge.
fn guaio(k: &str) -> Guaio {
    Guaio::Testo(t(k).into())
}
fn spiega(e: &Error) -> Guaio {
    match e.raw_os_error().map(|c| WIN32_ERROR(c as u32)) {
        Some(ERROR_ACCESS_DENIED) => Guaio::Permesso,
        Some(ERROR_SHARING_VIOLATION | ERROR_USER_MAPPED_FILE) => guaio("i_e_uso"),
        Some(ERROR_DISK_FULL | ERROR_HANDLE_DISK_FULL) => guaio("i_e_spazio"),
        Some(ERROR_VIRUS_INFECTED | ERROR_VIRUS_DELETED) => guaio("i_e_antivirus"),
        Some(ERROR_WRITE_PROTECT) => guaio("i_e_scrivere"),
        _ => Guaio::Testo(con("i_e_altro", e)),
    }
}

// ---------- registro ----------

fn leggi(chiave: &str, nome: &str) -> Option<String> {
    let (k, n, mut b, mut l) = (wide(chiave), wide(nome), vec![0u16; 1024], 2048u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut l)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&b[..(l as usize / 2).saturating_sub(1)]))
}
fn scrivi(chiave: &str, nome: &str, v: &str) -> Result<(), Guaio> {
    let (k, n, v) = (wide(chiave), wide(nome), wide(v));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32) }.ok().map_err(|e| Guaio::Testo(e.message()))
}
fn numero(chiave: &str, nome: &str, v: u32) {
    let (k, n) = (wide(chiave), wide(nome));
    let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), REG_DWORD.0, Some((&raw const v).cast()), 4) };
}

/// Aero già installata su questo PC: cartella e versione.
pub fn installata(p: &Posto) -> Option<(PathBuf, String)> {
    let d = PathBuf::from(leggi(&p.chiave, "InstallLocation")?);
    (d.is_absolute() && d.join(AERO).is_file()).then(|| (d, leggi(&p.chiave, "DisplayVersion").unwrap_or_default()))
}
pub fn icona_sul_desktop(p: &Posto) -> bool {
    p.desktop.join("Aero.lnk").exists()
}

// ---------- cartella ----------

fn stessa(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().trim_end_matches('\\').to_lowercase() == b.to_string_lossy().trim_end_matches('\\').to_lowercase()
}
fn e_aero(f: &Path) -> bool {
    let segno: Vec<u8> = "AeroFinestra".encode_utf16().flat_map(u16::to_le_bytes).collect();
    std::fs::read(f).is_ok_and(|b| b.windows(segno.len()).any(|x| x == segno))
}
/// Dalla cartella scelta a quella giusta: Aero sta sempre in una cartella tutta sua.
pub fn cartella(scelta: &Path) -> Result<PathBuf, Guaio> {
    let testo = scelta.to_string_lossy();
    if !scelta.is_absolute() || testo.starts_with(r"\\") {
        return Err(guaio("i_e_disco"));
    }
    let radice = wide(&format!(r"{}\", &testo[..2]));
    // 3 = disco fisso. Da una chiavetta o dalla rete Aero sparirebbe insieme al disco.
    if unsafe { GetDriveTypeW(PCWSTR(radice.as_ptr())) } != 3 {
        return Err(guaio("i_e_disco"));
    }
    let sua = scelta.file_name().is_some_and(|n| n.eq_ignore_ascii_case("aero")) || scelta.join(TOGLI).is_file();
    let d = if sua { scelta.to_path_buf() } else { scelta.join("Aero") };
    let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default());
    if d.ancestors().any(|x| stessa(x, &windows)) {
        return Err(guaio("i_e_windows"));
    }
    if d.join(AERO).exists() && !e_aero(&d.join(AERO)) {
        return Err(guaio("i_e_omonimo"));
    }
    Ok(d)
}

// ---------- copia ----------

fn dentro(i: usize) -> Result<Vec<u8>, Guaio> {
    let mut v = vec![];
    let letto = flate2::read::DeflateDecoder::new(DENTRO[i].0).read_to_end(&mut v);
    if letto.is_err() || impronta(&v) != DENTRO[i].1 {
        return Err(guaio("i_e_rovinato"));
    }
    Ok(v)
}
/// Appena chiuso, un programma resta occupato per un attimo: si riprova per qualche secondo.
fn con_calma(mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let inizio = Instant::now();
    loop {
        match f() {
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 1224)) && inizio.elapsed() < Duration::from_secs(3) => std::thread::sleep(Duration::from_millis(150)),
            r => return r,
        }
    }
}
/// Prima si scrive accanto, poi si scambia: la vecchia Aero non resta mai a metà.
fn metti(f: &Path, b: &[u8]) -> std::io::Result<()> {
    let nuovo = f.with_extension("nuovo");
    let r = std::fs::write(&nuovo, b).and_then(|()| {
        if std::fs::read(&nuovo)? != b {
            return Err(Error::new(ErrorKind::InvalidData, "la copia non è uguale"));
        }
        con_calma(|| std::fs::rename(&nuovo, f))
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&nuovo);
    }
    r
}
/// Solo i file. È l'unica parte che può servire da amministratore.
pub fn copia(d: &Path) -> Result<(), Guaio> {
    let (aero, aura) = (dentro(0)?, dentro(1)?);
    let nuova = !d.exists();
    let io = || -> std::io::Result<()> {
        std::fs::create_dir_all(d)?;
        metti(&d.join(AURA), &aura)?;
        metti(&d.join(AERO), &aero)?;
        let io = std::env::current_exe()?;
        if !stessa(&io, &d.join(TOGLI)) {
            metti(&d.join(TOGLI), &std::fs::read(io)?)?;
        }
        Ok(())
    };
    io().map_err(|e| {
        if nuova {
            let _ = togli_file(d);
        }
        spiega(&e)
    })
}
/// Toglie i file di Aero, e la cartella solo se resta vuota.
pub fn togli_file(d: &Path) -> Result<(), Guaio> {
    for f in FILE {
        match con_calma(|| std::fs::remove_file(d.join(f))) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(spiega(&e)),
            _ => {}
        }
    }
    let _ = std::fs::remove_dir(d);
    Ok(())
}
/// La stessa cosa col permesso di Windows: una copia di questo programma fa solo quella e si chiude.
fn da_amministratore(hwnd: isize, cosa: &str, d: &Path) -> Result<(), Guaio> {
    let io = std::env::current_exe().map_err(|e| spiega(&e))?;
    riavvia_da_amministratore(hwnd, &io, &format!("{cosa} \"{}\"", d.display().to_string().trim_end_matches('\\')))
}
fn riavvia_da_amministratore(hwnd: isize, exe: &Path, riga: &str) -> Result<(), Guaio> {
    let (exe, riga) = (wide(&exe.to_string_lossy()), wide(riga));
    let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC, hwnd: HWND(hwnd as _), lpVerb: w!("runas"), lpFile: PCWSTR(exe.as_ptr()), lpParameters: PCWSTR(riga.as_ptr()), ..Default::default() };
    let mut c = 1;
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut i) {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() { guaio("i_e_si") } else { Guaio::Testo(e.message()) });
        }
        WaitForSingleObject(i.hProcess, INFINITE);
        let _ = GetExitCodeProcess(i.hProcess, &mut c);
        let _ = CloseHandle(i.hProcess);
    }
    if c == 0 { Ok(()) } else { Err(guaio("i_e_permesso")) }
}
fn forse_da_amministratore(hwnd: isize, cosa: &str, d: &Path, f: fn(&Path) -> Result<(), Guaio>) -> Result<(), Guaio> {
    match f(d) {
        Err(Guaio::Permesso) if hwnd != 0 => da_amministratore(hwnd, cosa, d),
        r => r,
    }
}

// ---------- Aero aperta ----------

fn processo_di(h: HWND) -> Option<(HANDLE, PathBuf)> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid).ok()?;
        let (mut b, mut n) = (vec![0u16; 1024], 1024u32);
        if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_err() {
            let _ = CloseHandle(p);
            return None;
        }
        Some((p, PathBuf::from(String::from_utf16_lossy(&b[..n as usize]))))
    }
}
/// Chiede all'Aero di quella cartella di spegnersi da sola: rimette la luce della tastiera e poi esce. Mai a forza.
fn spegni(d: &Path) -> Result<(), Guaio> {
    unsafe {
        let spegniti = RegisterWindowMessageW(w!("Aero.Spegni"));
        let (mut prima, mut finite) = (None, true);
        while let Ok(h) = FindWindowExW(None, prima, w!("AeroFinestra"), PCWSTR::null()) {
            prima = Some(h);
            let Some((p, f)) = processo_di(h) else { continue };
            if stessa(&f, &d.join(AERO)) {
                let _ = PostMessageW(Some(h), spegniti, WPARAM(0), LPARAM(0));
                finite &= WaitForSingleObject(p, 20_000) == WAIT_OBJECT_0;
            }
            let _ = CloseHandle(p);
        }
        if finite { Ok(()) } else { Err(guaio("i_e_uso")) }
    }
}

// ---------- collegamenti ----------

fn collega(lnk: &Path, d: &Path) -> windows::core::Result<()> {
    unsafe {
        let _ = std::fs::create_dir_all(lnk.parent().unwrap());
        let (exe, dir) = (wide(&d.join(AERO).to_string_lossy()), wide(&d.to_string_lossy()));
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(PCWSTR(exe.as_ptr()))?;
        l.SetWorkingDirectory(PCWSTR(dir.as_ptr()))?;
        l.SetIconLocation(PCWSTR(exe.as_ptr()), 0)?;
        l.SetDescription(w!("Mouse Logitech e ROG Falchion Ace"))?;
        l.cast::<IPersistFile>()?.Save(PCWSTR(wide(&lnk.to_string_lossy()).as_ptr()), true)
    }
}
fn porta_a(lnk: &Path) -> Option<PathBuf> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(PCWSTR(wide(&lnk.to_string_lossy()).as_ptr()), STGM_READ).ok()?;
        let mut b = vec![0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
        let n = b.iter().position(|c| *c == 0)?;
        Some(PathBuf::from(String::from_utf16_lossy(&b[..n])))
    }
}
/// Un collegamento si toglie solo se porta all'Aero che si sta togliendo.
fn scollega(lnk: &Path, d: &Path) {
    if porta_a(lnk).is_some_and(|f| stessa(&f, &d.join(AERO))) {
        let _ = std::fs::remove_file(lnk);
    }
}

// ---------- tutto insieme ----------

/// `hwnd` è la finestra a cui si aggancia la domanda di Windows; zero nelle prove, senza domande.
pub fn installa(p: &Posto, scelta: &Path, sul_desktop: bool, hwnd: isize) -> Result<PathBuf, Guaio> {
    let d = cartella(scelta)?;
    let prima = installata(p).map(|x| x.0);
    spegni(&d)?;
    if let Some(v) = prima.as_ref().filter(|v| !stessa(v, &d)) {
        spegni(v)?;
    }
    forse_da_amministratore(hwnd, "--copia", &d, copia)?;
    let dir = d.to_string_lossy();
    let k = &p.chiave;
    let peso = FILE.iter().filter_map(|f| d.join(f).metadata().ok()).map(|m| m.len()).sum::<u64>() / 1024;
    for (n, v) in [("DisplayName", "Aero"), ("DisplayVersion", VERSIONE), ("Publisher", "Gabryy435"), ("InstallLocation", &dir), ("DisplayIcon", &format!(r"{dir}\{AERO}")), ("UninstallString", &format!("\"{dir}\\{TOGLI}\" --disinstalla"))] {
        scrivi(k, n, v)?;
    }
    for (n, v) in [("EstimatedSize", peso as u32), ("NoModify", 1), ("NoRepair", 1)] {
        numero(k, n, v);
    }
    collega(&p.menu.join("Aero.lnk"), &d).map_err(|e| Guaio::Testo(e.message()))?;
    let lnk = p.desktop.join("Aero.lnk");
    if sul_desktop {
        collega(&lnk, &d).map_err(|e| Guaio::Testo(e.message()))?;
    } else {
        scollega(&lnk, &d);
    }
    // Chi l'aveva in un'altra cartella: la vecchia se ne va, e l'avvio col PC segue la nuova.
    if let Some(v) = prima.filter(|v| !stessa(v, &d)) {
        if avvio_di(p, &v) {
            let _ = scrivi(&p.avvio, "Aero", &format!("\"{dir}\\{AERO}\" --startup"));
        }
        scollega(&lnk, &v);
        let _ = forse_da_amministratore(hwnd, "--togli", &v, togli_file);
    }
    Ok(d)
}
fn avvio_di(p: &Posto, d: &Path) -> bool {
    leggi(&p.avvio, "Aero").is_some_and(|v| v.to_lowercase().starts_with(&format!("\"{}\"", d.join(AERO).display()).to_lowercase()))
}

/// Dà o toglie ad Aero il permesso di amministratore, se non è già come lo si vuole. Falso se non è riuscito.
pub fn permessi(p: &Posto, d: &Path, si: bool, hwnd: isize) -> bool {
    use crate::permessi::{Stato, stato_di, utente};
    if p.di_prova() || hwnd == 0 {
        return true;
    }
    let exe = d.join(AERO);
    match (stato_di(&exe), si) {
        (Stato::Si, true) | (Stato::No, false) => true,
        (_, true) => utente().is_some_and(|u| riavvia_da_amministratore(hwnd, &exe, &format!("--permessi-si {u}")).is_ok()),
        (_, false) => riavvia_da_amministratore(hwnd, &exe, "--permessi-no").is_ok(),
    }
}

pub fn disinstalla(p: &Posto, d: &Path, anche_dati: bool, hwnd: isize) -> Result<(), Guaio> {
    spegni(d)?;
    // Se Aero teneva chiusi G HUB o Armoury Crate, prima di andarsene li rimette com'erano. Se il permesso non arriva si toglie lo stesso.
    if hwnd != 0 {
        use crate::sistema::Programma::{Armoury, Ghub};
        let permessi = !p.di_prova() && crate::permessi::stato_di(&d.join(AERO)) != crate::permessi::Stato::No;
        if permessi || [Ghub, Armoury].into_iter().any(|p| crate::blocca::stato(p) == crate::blocca::Stato::Bloccato) {
            let _ = riavvia_da_amministratore(hwnd, &d.join(AERO), "--sblocca tutti");
        }
        crate::blocca::voce_di_avvio(Ghub, false);
    }
    forse_da_amministratore(hwnd, "--togli", d, togli_file)?;
    for l in [&p.menu, &p.desktop] {
        scollega(&l.join("Aero.lnk"), d);
    }
    unsafe {
        if avvio_di(p, d) {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(wide(&p.avvio).as_ptr()), w!("Aero"));
        }
        if leggi(&p.chiave, "InstallLocation").is_none_or(|v| stessa(Path::new(&v), d)) {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(wide(&p.chiave).as_ptr()));
        }
    }
    if anche_dati {
        togli_dati(&p.dati).map_err(|e| spiega(&e))?;
    }
    Ok(())
}
/// Si cancella per nome solo ciò che scrive Aero: il resto della cartella non è suo.
fn togli_dati(d: &Path) -> std::io::Result<()> {
    let ok = |r: std::io::Result<()>| match r {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    for f in ["settings.json", "macros.json", "profiles.json", "device-drafts-v2.json", "da-ghub.json", "falchion-lighting.json", "falchion-painting", "aggiornamento-errore.txt"] {
        ok(con_calma(|| std::fs::remove_file(d.join(f))))?;
    }
    for c in ["aggiornamento", "backups"] {
        ok(std::fs::remove_dir_all(d.join(c)))?;
    }
    let _ = std::fs::remove_dir(d);
    Ok(())
}
pub fn ha_dati(p: &Posto) -> bool {
    p.dati.join("settings.json").exists()
}
/// Aero parte da Esplora risorse, così non eredita niente da questo programma.
pub fn apri(d: &Path) -> bool {
    std::process::Command::new(PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("explorer.exe")).arg(d.join(AERO)).spawn().is_ok()
}

/// Un programma non può cancellare sé stesso: la disinstallazione continua da una copia temporanea.
pub fn trasloca(d: &Path, prova: Option<&Path>) -> std::io::Result<()> {
    let base = std::env::temp_dir();
    // Le copie delle volte precedenti, se non sono in uso, se ne vanno adesso.
    for x in std::fs::read_dir(&base)?.flatten().filter(|x| x.file_name().to_string_lossy().starts_with("Aero-disinstalla-")) {
        let _ = std::fs::remove_file(x.path().join(TOGLI));
        let _ = std::fs::remove_dir(x.path());
    }
    let t = base.join(format!("Aero-disinstalla-{}", std::process::id()));
    std::fs::create_dir(&t)?;
    std::fs::copy(std::env::current_exe()?, t.join(TOGLI))?;
    let mut c = std::process::Command::new(t.join(TOGLI));
    c.current_dir(&t).arg("--disinstalla").arg("--da").arg(d);
    if let Some(p) = prova {
        c.arg("--prova").arg(p);
    }
    c.spawn().map(|_| ())
}

#[cfg(test)]
mod prove {
    use super::*;

    fn banco(n: &str) -> (PathBuf, Posto) {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let d = std::env::temp_dir().join(format!("aero-setup-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = Posto::prova(&d);
        (d, p)
    }
    fn via(d: &Path, p: &Posto) {
        unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(wide(&p.chiave).as_ptr())); }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn installa_aggiorna_sposta_e_toglie() {
        let (d, p) = banco("giro");
        let una = d.join("con spazi e così").join("Aero");
        assert!(installata(&p).is_none());
        assert_eq!(installa(&p, &una, true, 0).unwrap(), una);
        assert_eq!(installata(&p), Some((una.clone(), VERSIONE.into())));
        assert_eq!((std::fs::read(una.join(AERO)).unwrap(), std::fs::read(una.join(AURA)).unwrap()), (dentro(0).unwrap(), dentro(1).unwrap()));
        assert!(e_aero(&una.join(AERO)) && una.join(TOGLI).is_file());
        for l in [&p.menu, &p.desktop] {
            assert_eq!(porta_a(&l.join("Aero.lnk")), Some(una.join(AERO)));
        }
        // Di nuovo sopra: aggiorna, e un file di chi la usa resta dov'è.
        std::fs::write(una.join(AERO), "\u{0}").unwrap();
        std::fs::write(una.join("mio.txt"), "resta").unwrap();
        assert!(matches!(installa(&p, &una, false, 0), Err(Guaio::Testo(_))), "un file estraneo non si sovrascrive");
        std::fs::remove_file(una.join(AERO)).unwrap();
        installa(&p, &una, false, 0).unwrap();
        assert!(!icona_sul_desktop(&p));
        // In un'altra cartella: la vecchia se ne va, l'avvio col PC la segue.
        scrivi(&p.avvio, "Aero", &format!("\"{}\" --startup", una.join(AERO).display())).unwrap();
        let due = installa(&p, &d.join("altra"), true, 0).unwrap();
        assert_eq!(due, d.join("altra").join("Aero"));
        assert!(!una.join(AERO).exists() && una.join("mio.txt").exists() && avvio_di(&p, &due));
        // Via tutto, ma i dati restano se non si chiede il contrario.
        std::fs::create_dir_all(p.dati.join("backups")).unwrap();
        for f in ["settings.json", "macros.json", "altro.txt", r"backups\x.json"] {
            std::fs::write(p.dati.join(f), "x").unwrap();
        }
        disinstalla(&p, &due, false, 0).unwrap();
        assert!(!due.exists() && installata(&p).is_none() && leggi(&p.avvio, "Aero").is_none() && ha_dati(&p));
        assert!(!p.menu.join("Aero.lnk").exists() && !p.desktop.join("Aero.lnk").exists());
        installa(&p, &due, false, 0).unwrap();
        disinstalla(&p, &due, true, 0).unwrap();
        assert!(!ha_dati(&p) && !p.dati.join("backups").exists() && !p.dati.join("macros.json").exists() && p.dati.join("altro.txt").exists());
        via(&d, &p);
    }
    #[test]
    fn cartelle_buone_e_cattive() {
        let (d, p) = banco("cartelle");
        assert_eq!(cartella(&d).unwrap(), d.join("Aero"));
        assert_eq!(cartella(&d.join("aero")).unwrap(), d.join("aero"));
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        for x in [PathBuf::from("Aero"), r"\\server\cosa".into(), windows.clone(), windows.join("System32"), r"1:\x".into()] {
            assert!(matches!(cartella(&x), Err(Guaio::Testo(_))), "{x:?}");
        }
        via(&d, &p);
    }
    #[test]
    fn un_collegamento_di_altri_resta() {
        let (d, p) = banco("collegamenti");
        let mia = d.join("Aero");
        let lnk = p.desktop.join("Aero.lnk");
        collega(&lnk, &d.join("un'altra")).unwrap();
        scollega(&lnk, &mia);
        assert!(lnk.exists());
        via(&d, &p);
    }
}
