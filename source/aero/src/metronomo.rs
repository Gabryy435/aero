//! Il battito dello schermo. Chi gioca spegne spesso la sincronizzazione verticale nel pannello della scheda video, e
//! allora `Present` non aspetta più nessuno: le immagini escono quando capita, qualcuna dura il doppio e qualcuna non si
//! vede mai. Qui un filo aspetta il ritorno vero dello schermo su cui sta la finestra e dice quando è ora di disegnare.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThread, SetEvent, SetThreadPriority, THREAD_PRIORITY_HIGHEST};

struct Dentro {
    monitor: AtomicIsize,
    hz: AtomicU32,
    /// Ogni quanti ritorni si batte.
    ogni: AtomicU32,
    /// Quanti ritorni ha fatto lo schermo da quando si conta.
    passi: AtomicU32,
    fine: AtomicBool,
    acceso: Mutex<bool>,
    cambia: Condvar,
    batte: OwnedHandle,
}
pub struct Metronomo(Arc<Dentro>);

/// Lo schermo vero dietro a un monitor di Windows.
fn schermo(monitor: isize) -> Option<IDXGIOutput> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        (0..).map_while(|i| f.EnumAdapters1(i).ok()).flat_map(|a| (0..).map_while(move |j| a.EnumOutputs(j).ok())).find(|o| o.GetDesc().is_ok_and(|d| d.Monitor.0 as isize == monitor))
    }
}

impl Metronomo {
    pub fn nuovo() -> Option<Self> {
        let e = unsafe { CreateEventW(None, false, false, None) }.ok()?;
        let d = Arc::new(Dentro {
            monitor: 0.into(), hz: 60.into(), ogni: 1.into(), passi: 0.into(), fine: false.into(), acceso: Mutex::new(false), cambia: Condvar::new(), batte: unsafe { OwnedHandle::from_raw_handle(e.0) },
        });
        let io = d.clone();
        std::thread::Builder::new().name("Aero metronomo".into()).spawn(move || io.conta()).ok()?;
        Some(Self(d))
    }
    pub fn dove(&self, monitor: isize, hz: u32) {
        self.0.monitor.store(monitor, Relaxed);
        self.0.hz.store(hz.clamp(24, 1000), Relaxed);
    }
    /// Batte ogni `n` ritorni dello schermo; zero lo ferma, e allora non consuma nulla.
    pub fn vai(&self, n: u32) {
        self.0.ogni.store(n.max(1), Relaxed);
        let mut a = self.0.acceso.lock().unwrap();
        if *a != (n > 0) {
            *a = n > 0;
            self.0.cambia.notify_one();
        }
    }
    pub fn segnale(&self) -> HANDLE {
        HANDLE(self.0.batte.as_raw_handle())
    }
    pub fn passi(&self) -> u32 {
        self.0.passi.load(Relaxed)
    }
}
impl Drop for Metronomo {
    fn drop(&mut self) {
        self.0.fine.store(true, Relaxed);
        self.vai(1);
        self.0.cambia.notify_one();
    }
}
impl Dentro {
    fn conta(&self) {
        // Un filo che dorme quasi sempre: quando lo schermo torna deve accorgersene subito.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
        let (mut chi, mut dove, mut n) = (0, None, 0);
        loop {
            {
                let mut a = self.acceso.lock().unwrap();
                while !*a && !self.fine.load(Relaxed) {
                    a = self.cambia.wait(a).unwrap();
                }
            }
            if self.fine.load(Relaxed) {
                return;
            }
            let m = self.monitor.load(Relaxed);
            if m != chi {
                (chi, dove) = (m, schermo(m));
            }
            // Uno schermo spento o staccato non torna mai: si va avanti a tempo stimato.
            if !dove.as_ref().is_some_and(|o| unsafe { o.WaitForVBlank() }.is_ok()) {
                std::thread::sleep(Duration::from_secs_f64(1. / f64::from(self.hz.load(Relaxed))));
            }
            self.passi.fetch_add(1, Relaxed);
            n += 1;
            if n >= self.ogni.load(Relaxed) {
                n = 0;
                let _ = unsafe { SetEvent(HANDLE(self.batte.as_raw_handle())) };
            }
        }
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use windows::Win32::System::Threading::WaitForSingleObject;
    #[test]
    fn batte_solo_quando_serve_e_poi_tace() {
        let m = Metronomo::nuovo().unwrap();
        m.dove(0, 200);
        assert_eq!(unsafe { WaitForSingleObject(m.segnale(), 40) }.0, 258, "fermo finché nessuno lo chiama");
        m.vai(2);
        let prima = m.passi();
        for _ in 0..4 {
            assert_eq!(unsafe { WaitForSingleObject(m.segnale(), 500) }.0, 0);
        }
        assert!(m.passi() - prima >= 7, "un battito ogni due ritorni");
        m.vai(0);
        std::thread::sleep(Duration::from_millis(60));
        let ferma = m.passi();
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(m.passi(), ferma);
    }
}
