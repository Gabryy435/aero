//! Tenere chiusi G HUB e Armoury Crate anche dopo il riavvio del PC, solo quando lo chiede chi la usa, e rimettere tutto com'era.
//!
//! Non si cancella né si disinstalla nulla: si spengono i servizi, le attività e la voce di avvio che li riaprono, scrivendo
//! prima com'erano in un posto che può cambiare solo un amministratore. Le cose da toccare stanno in un elenco chiuso.

use crate::sistema::{Programma, chiudi_processi, di_sistema, wide};
use windows::Win32::System::Registry::*;
use windows::core::PCWSTR;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Stato {
    /// Su questo PC non c'è.
    #[default]
    Assente,
    Libero,
    Bloccato,
}

/// Il tipo di avvio di un servizio, coi numeri di Windows. Il ritardo è un segno a parte.
const AUTOMATICO: u32 = 2;
const A_RICHIESTA: u32 = 3;
const SPENTO: u32 = 4;
const IN_RITARDO: u32 = 0x100;

struct Pezzi {
    /// Il primo dice se il programma c'è.
    servizi: &'static [&'static str],
    attivita: &'static [&'static str],
    /// La voce fra le app che si aprono con Windows.
    avvio: Option<&'static str>,
    /// I processi dei servizi, oltre a quelli che Aero sa già chiudere.
    processi: &'static [&'static str],
}
/// Restano fuori di proposito LightingService, asComSvc e AsusCertService: servono ad Aura Sync, che Aero usa.
/// E il driver delle luci di Logitech, che non apre G HUB.
fn pezzi(p: Programma) -> Pezzi {
    match p {
        Programma::Ghub => Pezzi { servizi: &["LGHUBUpdaterService"], attivita: &[], avvio: Some("LGHUB"), processi: &["lghub_updater.exe"] },
        Programma::Armoury => Pezzi {
            servizi: &["ArmouryCrateService", "ArmouryCrateDownloadTool", "ROG Live Service", "AsusROGLSLService", "asus", "asusm"],
            attivita: &[r"\ASUS\ArmourySocketServer", r"\ASUS\AcPowerNotification", r"\ASUS\P508PowerAgent_sdk"],
            avvio: None,
            processi: &["armourycrate.service.exe"],
        },
    }
}

/// Ciò che serve per guardare e per cambiare: Windows vero, oppure finto nelle prove.
trait Mani {
    fn avvio(&self, servizio: &str) -> Option<u32>;
    fn metti_avvio(&mut self, servizio: &str, v: u32) -> bool;
    fn attiva(&self, attivita: &str) -> Option<bool>;
    fn metti_attiva(&mut self, attivita: &str, si: bool) -> bool;
    fn ricordo(&self, nome: &str) -> Option<u32>;
    fn ricorda(&mut self, nome: &str, v: Option<u32>) -> bool;
}

fn guarda(m: &impl Mani, p: Programma) -> Stato {
    let servizi = pezzi(p).servizi;
    if m.avvio(servizi[0]).is_none() {
        return Stato::Assente;
    }
    // Un aggiornamento dei produttori può riaccenderli: allora non è più bloccato, e si dice.
    if m.ricordo(p.sigla()).is_some() && servizi.iter().all(|s| m.avvio(s).is_none_or(|v| v == SPENTO)) { Stato::Bloccato } else { Stato::Libero }
}

/// Spegne ciò che li riapre. Prima scrive com'era: senza il ricordo non tocca.
fn blocca(m: &mut impl Mani, p: Programma) -> bool {
    let z = pezzi(p);
    let mut bene = m.ricorda(p.sigla(), Some(1));
    if !bene {
        return false;
    }
    for s in z.servizi {
        let Some(ora) = m.avvio(s).filter(|v| *v != SPENTO) else { continue };
        bene &= (m.ricordo(s).is_some() || m.ricorda(s, Some(ora))) && m.metti_avvio(s, SPENTO);
    }
    for a in z.attivita {
        if m.attiva(a) == Some(true) {
            bene &= (m.ricordo(a).is_some() || m.ricorda(a, Some(1))) && m.metti_attiva(a, false);
        }
    }
    bene
}

/// Rimette com'era solo ciò che ha spento Aero. Quello che non riesce resta scritto, per riprovare.
fn sblocca(m: &mut impl Mani, p: Programma) -> bool {
    let z = pezzi(p);
    let mut bene = true;
    for s in z.servizi {
        let Some(v) = m.ricordo(s) else { continue };
        // Un numero che Aero non avrebbe scritto non si usa: si torna all'avvio a richiesta, il più prudente.
        let v = if matches!(v, AUTOMATICO | A_RICHIESTA) || v == AUTOMATICO | IN_RITARDO { v } else { A_RICHIESTA };
        let fatto = m.avvio(s).is_none() || m.metti_avvio(s, v);
        bene &= fatto && m.ricorda(s, None);
    }
    for a in z.attivita {
        if m.ricordo(a).is_some() {
            let fatto = m.attiva(a).is_none() || m.metti_attiva(a, true);
            bene &= fatto && m.ricorda(a, None);
        }
    }
    bene && m.ricorda(p.sigla(), None)
}

// ---------- Windows vero ----------

const SERVIZI: &str = r"SYSTEM\CurrentControlSet\Services\";
/// Sotto HKLM: lo legge chiunque, lo scrive solo un amministratore.
pub const RICORDI: &str = r"SOFTWARE\AeroHub\Bloccati";
const MIE: &str = r"Software\AeroHub";
const APPROVATE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

fn leggi(radice: HKEY, chiave: &str, nome: &str) -> Option<u32> {
    let (c, k, mut v, mut n) = (wide(chiave), wide(nome), 0u32, 4u32);
    unsafe { RegGetValueW(radice, PCWSTR(c.as_ptr()), PCWSTR(k.as_ptr()), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) }.ok().ok()?;
    Some(v)
}
fn scrivi(radice: HKEY, chiave: &str, nome: &str, v: Option<u32>) -> bool {
    let (c, k) = (wide(chiave), wide(nome));
    unsafe {
        match v {
            Some(v) => RegSetKeyValueW(radice, PCWSTR(c.as_ptr()), PCWSTR(k.as_ptr()), REG_DWORD.0, Some((&raw const v).cast()), 4).is_ok(),
            None => {
                let e = RegDeleteKeyValueW(radice, PCWSTR(c.as_ptr()), PCWSTR(k.as_ptr()));
                e.is_ok() || e == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND
            }
        }
    }
}
/// Un programma di Windows, col percorso intero e senza finestra nera.
fn comando(nome: &str, parti: &[&str]) -> Option<std::process::Output> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(di_sistema(nome)?).args(parti).creation_flags(0x0800_0000).output().ok()
}

struct Windows;
impl Mani for Windows {
    fn avvio(&self, s: &str) -> Option<u32> {
        let chiave = format!("{SERVIZI}{s}");
        let v = leggi(HKEY_LOCAL_MACHINE, &chiave, "Start")?;
        Some(if v == AUTOMATICO && leggi(HKEY_LOCAL_MACHINE, &chiave, "DelayedAutostart") == Some(1) { v | IN_RITARDO } else { v })
    }
    fn metti_avvio(&mut self, s: &str, v: u32) -> bool {
        let come = match v {
            AUTOMATICO => "auto",
            A_RICHIESTA => "demand",
            SPENTO => "disabled",
            _ => "delayed-auto",
        };
        comando("sc.exe", &["config", s, "start=", come]).is_some_and(|o| o.status.success()) && self.avvio(s) == Some(v)
    }
    fn attiva(&self, a: &str) -> Option<bool> {
        let o = comando("schtasks.exe", &["/query", "/tn", a, "/xml"]).filter(|o| o.status.success())?;
        Some(attivita_attiva(&o.stdout))
    }
    fn metti_attiva(&mut self, a: &str, si: bool) -> bool {
        comando("schtasks.exe", &["/change", "/tn", a, if si { "/enable" } else { "/disable" }]).is_some_and(|o| o.status.success()) && self.attiva(a) == Some(si)
    }
    fn ricordo(&self, nome: &str) -> Option<u32> {
        leggi(HKEY_LOCAL_MACHINE, RICORDI, nome)
    }
    fn ricorda(&mut self, nome: &str, v: Option<u32>) -> bool {
        scrivi(HKEY_LOCAL_MACHINE, RICORDI, nome, v)
    }
}
/// Conta solo l'interruttore dell'attività: anche ogni suo orario ne ha uno.
fn attivita_attiva(xml: &[u8]) -> bool {
    let testo: String = xml.iter().filter(|b| **b != 0).map(|b| *b as char).collect();
    let dentro = testo.split("<Settings>").nth(1).and_then(|s| s.split("</Settings>").next()).unwrap_or("");
    !dentro.contains("<Enabled>false</Enabled>")
}

pub fn stato(p: Programma) -> Stato {
    guarda(&Windows, p)
}

/// La parte coi permessi di amministratore: Aero riavviata da Windows con `--blocca` o `--sblocca`. Zero se è andata.
pub fn da_amministratore(p: Programma, si: bool) -> i32 {
    let bene = if si { blocca(&mut Windows, p) } else { sblocca(&mut Windows, p) };
    if si {
        let z = pezzi(p);
        for s in z.servizi {
            let _ = comando("sc.exe", &["stop", s]);
        }
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            chiudi_processi(p.processi());
            chiudi_processi(z.processi);
            if !p.aperto() {
                break;
            }
        }
    }
    i32::from(!bene || (stato(p) == Stato::Bloccato) != si)
}

/// La voce fra le app di avvio è di chi usa il PC, non dell'amministratore. Si spegne come fa Gestione attività,
/// senza cancellarla; si riaccende solo se l'ha spenta Aero.
pub fn voce_di_avvio(p: Programma, si: bool) {
    let Some(nome) = pezzi(p).avvio else { return };
    let (c, k, mio) = (wide(APPROVATE), wide(nome), format!("Avvio{nome}"));
    let (mut ora, mut n) = ([0u8; 12], 12u32);
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, PCWSTR(c.as_ptr()), PCWSTR(k.as_ptr()), RRF_RT_REG_BINARY, None, Some(ora.as_mut_ptr().cast()), Some(&mut n));
        // Dispari vuol dire già spenta.
        let spenta = ora[0] & 1 == 1;
        if si == spenta || (!si && leggi(HKEY_CURRENT_USER, MIE, &mio).is_none()) || !scrivi(HKEY_CURRENT_USER, MIE, &mio, si.then_some(1)) {
            return;
        }
        let v = [if si { 3u8 } else { 2 }, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(c.as_ptr()), PCWSTR(k.as_ptr()), REG_BINARY.0, Some(v.as_ptr().cast()), 12);
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default, Clone, PartialEq, Debug)]
    struct Finto {
        servizi: BTreeMap<String, u32>,
        attivita: BTreeMap<String, bool>,
        ricordi: BTreeMap<String, u32>,
        /// Chi non si lascia cambiare.
        duro: Option<&'static str>,
        senza_ricordi: bool,
    }
    impl Mani for Finto {
        fn avvio(&self, s: &str) -> Option<u32> { self.servizi.get(s).copied() }
        fn metti_avvio(&mut self, s: &str, v: u32) -> bool {
            assert!(self.ricordi.contains_key(s), "{s}: si cambia solo ciò di cui si ricorda com'era");
            if self.duro == Some(s) { return false; }
            self.servizi.insert(s.into(), v);
            true
        }
        fn attiva(&self, a: &str) -> Option<bool> { self.attivita.get(a).copied() }
        fn metti_attiva(&mut self, a: &str, si: bool) -> bool {
            assert!(self.ricordi.contains_key(a));
            self.attivita.insert(a.into(), si);
            true
        }
        fn ricordo(&self, n: &str) -> Option<u32> { self.ricordi.get(n).copied() }
        fn ricorda(&mut self, n: &str, v: Option<u32>) -> bool {
            if self.senza_ricordi { return false; }
            match v { Some(v) => self.ricordi.insert(n.into(), v), None => self.ricordi.remove(n) };
            true
        }
    }
    fn pc() -> Finto {
        Finto {
            servizi: [("LGHUBUpdaterService", 2), ("ArmouryCrateService", 2), ("ArmouryCrateDownloadTool", 3), ("ROG Live Service", 2), ("asus", 2 | IN_RITARDO), ("asusm", 4), ("LightingService", 2), ("asComSvc", 2), ("AsusCertService", 2)].map(|(n, v)| (n.to_string(), v)).into(),
            attivita: [(r"\ASUS\ArmourySocketServer", true), (r"\ASUS\AcPowerNotification", false)].map(|(n, v)| (n.to_string(), v)).into(),
            ..Default::default()
        }
    }

    #[test]
    fn si_blocca_e_si_rimette_tutto_com_era() {
        for p in [Programma::Ghub, Programma::Armoury] {
            let (prima, mut m) = (pc(), pc());
            assert_eq!(guarda(&m, p), Stato::Libero);
            assert!(blocca(&mut m, p));
            assert_eq!(guarda(&m, p), Stato::Bloccato);
            for s in ["LightingService", "asComSvc", "AsusCertService"] {
                assert_eq!(m.servizi[s], 2, "{s} serve ad Aura Sync");
            }
            // Un aggiornamento lo riaccende: si vede, e ribloccando il ricordo resta quello vero.
            let uno = pezzi(p).servizi[0];
            m.servizi.insert(uno.into(), 3);
            assert_eq!(guarda(&m, p), Stato::Libero);
            assert!(blocca(&mut m, p) && guarda(&m, p) == Stato::Bloccato);
            assert!(sblocca(&mut m, p));
            assert_eq!(m, prima, "{p:?}: servizi, attività e ricordi come prima, compreso ciò che era già spento");
        }
    }
    #[test]
    fn senza_un_ricordo_non_si_tocca_nulla() {
        let mut m = pc();
        m.senza_ricordi = true;
        let prima = m.clone();
        assert!(!blocca(&mut m, Programma::Armoury));
        assert_eq!(m, prima);
        // Nulla di bloccato: sbloccare non accende ciò che qualcuno aveva spento per conto suo.
        let (mut m, prima) = (pc(), pc());
        assert!(sblocca(&mut m, Programma::Armoury));
        assert_eq!(m, prima);
    }
    #[test]
    fn quello_che_non_riesce_resta_scritto() {
        let mut m = pc();
        assert!(blocca(&mut m, Programma::Armoury));
        m.duro = Some("ROG Live Service");
        assert!(!sblocca(&mut m, Programma::Armoury));
        assert!(m.ricordi.contains_key("armoury"), "si può riprovare");
        // Un ricordo rovinato non diventa un comando strano.
        m.duro = None;
        m.servizi.insert("asus".into(), 4);
        m.ricordi.insert("asus".into(), 99);
        assert!(sblocca(&mut m, Programma::Armoury));
        assert_eq!(m.servizi["asus"], A_RICHIESTA);
        m.servizi.clear();
        assert_eq!(guarda(&m, Programma::Ghub), Stato::Assente);
    }
    #[test]
    fn l_interruttore_di_un_attivita_non_e_quello_dei_suoi_orari() {
        let x = |orario: &str, sua: &str| format!("<Task><Triggers><T><Enabled>{orario}</Enabled></T></Triggers><Settings><Hidden>true</Hidden><Enabled>{sua}</Enabled></Settings></Task>");
        assert!(attivita_attiva(x("false", "true").as_bytes()) && !attivita_attiva(x("true", "false").as_bytes()));
        let largo: Vec<u8> = x("true", "false").encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert!(!attivita_attiva(&largo) && attivita_attiva(b"<Task><Settings></Settings></Task>"));
    }
    /// Solo lettura, su questo PC.
    #[test]
    #[ignore]
    fn dal_vivo() {
        for p in [Programma::Ghub, Programma::Armoury] {
            let z = pezzi(p);
            println!("{p:?} {:?}", stato(p));
            z.servizi.iter().for_each(|s| println!("  {s}: {:?}", Windows.avvio(s)));
            z.attivita.iter().for_each(|a| println!("  {a}: {:?}", Windows.attiva(a)));
        }
    }
}
