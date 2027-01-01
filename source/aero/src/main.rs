#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::items_after_test_module)]
#![cfg_attr(not(test), windows_subsystem = "windows")]
mod accesso;
mod aggiorna;
mod app;
mod aura;
mod aura_host;
mod aura_protocol;
mod blocca;
mod blocchi;
mod bozze;
mod comandi;
mod componenti;
mod disegno;
mod dpi_vista;
mod effetti_tastiera;
mod migra;
mod misure;
mod tavolozza;
mod falchion;
mod finestra;
mod foto;
mod gfx;
mod hid;
mod home;
mod in_mano;
mod impostazioni;
mod ingresso;
mod keyboard;
mod layout;
mod lingue;
mod liquido;
mod luci;
mod macro_vista;
mod macros;
mod memoria;
mod metronomo;
mod menu;
mod motore;
mod mouse;
mod novita;
mod pannello;
mod scheda_madre;
mod ventole;
mod wmi;
mod preferenze;
mod pulsanti_vista;
mod scatti;
mod sistema;
mod tastiera_vista;
mod tema;
mod ui;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ha = |a: &str| args.iter().any(|x| x == a);
    let dopo = |a: &str| args.iter().position(|x| x == a).and_then(|i| args.get(i + 1)).map(std::path::PathBuf::from);
    if args.get(1).is_some_and(|a| a == aura_protocol::WORKER_FLAG) {
        aura::serve();
    }
    if ha(ingresso::GUARDIA) {
        return ingresso::fai_la_guardia();
    }
    // Riavviata da Windows coi permessi di amministratore, solo per chiudere un programma e uscire.
    if let Some(p) = dopo("--chiudi").and_then(|p| sistema::Programma::da(&p.to_string_lossy())) {
        std::process::exit(sistema::chiudi_da_amministratore(p));
    }
    if let Some(n) = dopo("--ventole") {
        std::process::exit(ventole::servi(&n.to_string_lossy()));
    }
    for (come, si) in [("--blocca", true), ("--sblocca", false)] {
        if let Some(p) = dopo(come) {
            let p = p.to_string_lossy().into_owned();
            // La disinstallazione li rimette tutti e due con una domanda sola.
            let quali = [sistema::Programma::Ghub, sistema::Programma::Armoury].into_iter().filter(|q| q.sigla() == p || (p == "tutti" && !si && blocca::stato(*q) == blocca::Stato::Bloccato));
            std::process::exit(quali.map(|q| blocca::da_amministratore(q, si)).max().unwrap_or(0));
        }
    }
    // Riavviata dopo un aggiornamento: prima deve uscire la versione vecchia.
    if let Some(pid) = dopo("--dopo").and_then(|p| p.to_string_lossy().parse().ok()) {
        sistema::aspetta(pid);
    }
    if let Ok(io) = std::env::current_exe() {
        aggiorna::pulisci(&io);
    }
    if let Some(d) = dopo("--scatti") {
        std::process::exit(scatti::esegui(&d, dopo("--solo").map(|s| s.to_string_lossy().into_owned()).as_deref()));
    }
    let personali_luci = || std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("AeroHub/falchion-lighting.json");
    if ha("--rimetti-colore") {
        std::process::exit(rimetti_colore(&personali_luci()));
    }
    let personali = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("AeroHub");
    let (sola, foto) = (ha("--qa-sola-lettura"), dopo("--foto"));
    let dati = match dopo("--qa-data") {
        None if sola || foto.is_some() => return errore_grave("Le prove richiedono --qa-data con un percorso assoluto."),
        None => personali,
        Some(d) if d.is_absolute() && d != personali => d,
        Some(_) => return errore_grave("--qa-data richiede un percorso assoluto diverso dai dati personali."),
    };
    if let Some(v) = dopo("--qa-testo").filter(|_| sola).and_then(|v| v.to_string_lossy().parse::<f32>().ok()) {
        let _ = sistema::TESTO_DI_PROVA.set((v / 100.).clamp(1., 2.25));
    }
    let a = finestra::Avvio { finti_hz: dopo("--qa-hz").filter(|_| sola).and_then(|h| h.to_string_lossy().parse().ok()), tempi: dopo("--qa-tempi").filter(|_| sola).map(|f| (f, vec![])), dati, verticale: ha("--portrait-monitor"), sola_lettura: sola || foto.is_some(), tastiera_viva: ha("--qa-tastiera"), separata: sola || foto.is_some(), all_accesso: ha("--startup"), foto };
    match finestra::apri(a) {
        Ok(c) => std::process::exit(c),
        Err(e) => errore_grave(&e),
    }
}

fn errore_grave(testo: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    let t = sistema::wide(testo);
    unsafe { MessageBoxW(None, windows::core::PCWSTR(t.as_ptr()), windows::core::w!("Aero"), MB_ICONERROR) };
    std::process::exit(1);
}

/// Dopo una prova: riporta sulla tastiera il colore salvato, via USB e senza riscrivere il file.
fn rimetti_colore(f: &std::path::Path) -> i32 {
    let esito = (|| {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(f).ok()?).ok()?;
        let quadro: keyboard::Frame = serde_json::from_value(v["frame"].clone()).ok()?;
        let id = falchion::connected_ids().ok()?.into_iter().next()?;
        falchion::apply(&id, &quadro).ok()
    })();
    i32::from(esito.is_none())
}
