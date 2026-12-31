//! Combinazioni di tasti fermate mentre si gioca. Il gancio esiste solo se almeno una è scelta e
//! guarda soltanto quei tasti: non legge né ricorda ciò che si scrive.

use crate::preferenze::Preferenze;
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F4, VK_LWIN, VK_RWIN, VK_SHIFT, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::*;

static SCELTI: AtomicU8 = AtomicU8::new(0);
thread_local! {
    static GANCIO: Cell<Option<HHOOK>> = const { Cell::new(None) };
}

fn maschera(p: &Preferenze) -> u8 {
    u8::from(p.block_win) | u8::from(p.block_alt_tab) << 1 | u8::from(p.block_alt_f4) << 2 | u8::from(p.block_shift_tab) << 3
}

/// Se quel tasto, con Alt o Maiusc premuti, va fermato.
/// Quelli che manda Aero, con una macro, passano sempre: li ha chiesti la persona.
fn ferma(scelti: u8, vk: u16, alt: bool, maiusc: bool, di_aero: bool) -> bool {
    let tab = vk == VK_TAB.0;
    !di_aero && ((scelti & 1 != 0 && (vk == VK_LWIN.0 || vk == VK_RWIN.0)) || (scelti & 2 != 0 && tab && alt) || (scelti & 4 != 0 && vk == VK_F4.0 && alt) || (scelti & 8 != 0 && tab && maiusc && !alt))
}

unsafe extern "system" fn ascolta(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if n >= 0 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if ferma(SCELTI.load(Relaxed), k.vkCode as u16, k.flags.contains(LLKHF_ALTDOWN), GetAsyncKeyState(VK_SHIFT.0.into()) < 0, k.dwExtraInfo == crate::ingresso::SEGNO) {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, n, w, l)
    }
}

/// Dal filo della finestra, a ogni cambio di preferenze. Dice se la scelta è attiva.
pub fn applica(p: &Preferenze) -> bool {
    let m = maschera(p);
    SCELTI.store(m, Relaxed);
    GANCIO.with(|g| unsafe {
        match (g.get(), m != 0) {
            (None, true) => g.set(SetWindowsHookExW(WH_KEYBOARD_LL, Some(ascolta), GetModuleHandleW(None).ok().map(Into::into), 0).ok()),
            (Some(h), false) => {
                let _ = UnhookWindowsHookEx(h);
                g.set(None);
            }
            _ => {}
        }
        m == 0 || g.get().is_some()
    })
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn si_ferma_solo_cio_che_si_e_scelto() {
        let tutti = maschera(&Preferenze { block_win: true, block_alt_tab: true, block_alt_f4: true, block_shift_tab: true, ..Default::default() });
        assert_eq!(tutti, 15);
        assert!(ferma(1, VK_LWIN.0, false, false, false) && ferma(2, VK_TAB.0, true, false, false) && ferma(4, VK_F4.0, true, false, false) && ferma(8, VK_TAB.0, false, true, false));
        for m in 0..16 {
            // I tasti da soli passano sempre, e così ogni altra lettera.
            assert!(!ferma(m, VK_TAB.0, false, false, false) && !ferma(m, VK_F4.0, false, false, false) && !ferma(m, 0x41, true, true, false));
        }
        assert!(!ferma(0, VK_LWIN.0, false, false, false) && !ferma(2, VK_TAB.0, false, true, false));
        // Una macro che fa Alt Tab o apre Start funziona anche coi blocchi accesi.
        assert!(!ferma(15, VK_LWIN.0, false, false, true) && !ferma(15, VK_TAB.0, true, false, true) && !ferma(15, VK_F4.0, true, false, true));
    }
}
