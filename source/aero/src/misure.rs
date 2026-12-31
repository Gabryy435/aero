//! Quanto consuma Aero adesso: processore, memoria, scheda video. Si misura ogni due secondi e
//! solo mentre la finestra si vede: nascosta, Aero non deve fare niente, nemmeno contarsi.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Performance::*;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::core::PCWSTR;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Consumo {
    /// Percento di tutto il processore, come in Gestione attività.
    pub cpu: f32,
    /// Memoria privata, in megabyte.
    pub ram: u32,
    /// Percento della scheda video e megabyte di memoria video; nulla se Windows non lo dice.
    pub gpu: Option<f32>,
    pub vram: Option<u32>,
}

pub struct Misure {
    visibile: Arc<(Mutex<bool>, Condvar)>,
    pub ultimo: Arc<Mutex<Option<Consumo>>>,
}

impl Misure {
    pub fn avvia(avvisa: impl Fn() + Send + 'static) -> Self {
        let visibile = Arc::new((Mutex::new(false), Condvar::new()));
        let ultimo = Arc::new(Mutex::new(None));
        let (v, u) = (visibile.clone(), ultimo.clone());
        let _ = std::thread::Builder::new().name("Aero misure".into()).spawn(move || {
            let (mut video, mut prima) = (None::<Video>, None::<(Instant, u64)>);
            loop {
                {
                    let mut si = v.0.lock().unwrap();
                    if !*si {
                        // Al ritorno il primo intervallo ripartirebbe da un tempo vecchio.
                        prima = None;
                        while !*si {
                            si = v.1.wait(si).unwrap();
                        }
                    }
                }
                let (adesso, tempo) = (Instant::now(), tempo_processore());
                let cpu = prima.map(|(quando, t)| {
                    let trascorso = adesso.duration_since(quando).as_secs_f64().max(0.001);
                    (tempo.saturating_sub(t) as f64 / 1e7 / trascorso / processori() as f64 * 100.) as f32
                });
                prima = Some((adesso, tempo));
                if video.is_none() {
                    video = Video::apri();
                }
                let (gpu, vram) = video.as_ref().map_or((None, None), Video::leggi);
                if let Some(cpu) = cpu {
                    // Arrotondato come lo si legge: se il testo non cambia, non c'è nulla da ridisegnare.
                    let c = Consumo { cpu: (cpu * 10.).round() / 10., ram: memoria(), gpu: gpu.map(f32::round), vram };
                    let mut ora = u.lock().unwrap();
                    if *ora != Some(c) {
                        *ora = Some(c);
                        drop(ora);
                        avvisa();
                    }
                }
                let si = v.0.lock().unwrap();
                let _ = v.1.wait_timeout_while(si, Duration::from_secs(2), |si| *si).unwrap();
            }
        });
        Self { visibile, ultimo }
    }

    pub fn visibile(&self, si: bool) {
        *self.visibile.0.lock().unwrap() = si;
        self.visibile.1.notify_all();
    }
}

fn processori() -> u32 {
    let mut i = SYSTEM_INFO::default();
    unsafe { GetSystemInfo(&mut i) };
    i.dwNumberOfProcessors.max(1)
}

/// Tempo di processore usato finora da Aero, in decimi di microsecondo.
fn tempo_processore() -> u64 {
    let mut t = [FILETIME::default(); 4];
    let [crea, esce, nucleo, utente] = &mut t;
    if unsafe { GetProcessTimes(GetCurrentProcess(), crea, esce, nucleo, utente) }.is_err() {
        return 0;
    }
    let n = |f: FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
    n(t[2]) + n(t[3])
}

/// La memoria che è solo di Aero, come la mostra Gestione attività.
fn memoria() -> u32 {
    let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
    let grande = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    let byte = unsafe {
        if GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), grande).is_ok() && m.PrivateWorkingSetSize > 0 {
            m.PrivateWorkingSetSize
        } else {
            // Windows 10 non conosce la misura nuova: resta la memoria in uso.
            let mut v = PROCESS_MEMORY_COUNTERS::default();
            let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut v, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
            v.WorkingSetSize
        }
    };
    (byte as f64 / 1_048_576.).round() as u32
}

/// I contatori di Windows per la scheda video, solo per questo processo.
struct Video {
    q: PDH_HQUERY,
    uso: PDH_HCOUNTER,
    memoria: PDH_HCOUNTER,
}

impl Video {
    fn apri() -> Option<Self> {
        unsafe {
            let mut q = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) != 0 {
                return None;
            }
            let pid = std::process::id();
            let aggiungi = |testo: String| {
                let w: Vec<u16> = testo.encode_utf16().chain([0]).collect();
                let mut c = PDH_HCOUNTER::default();
                (PdhAddEnglishCounterW(q, PCWSTR(w.as_ptr()), 0, &mut c) == 0).then_some(c)
            };
            let contatori = aggiungi(format!("\\GPU Engine(pid_{pid}_*)\\Utilization Percentage")).zip(aggiungi(format!("\\GPU Process Memory(pid_{pid}_*)\\Dedicated Usage")));
            let Some((uso, memoria)) = contatori else {
                PdhCloseQuery(q);
                return None;
            };
            PdhCollectQueryData(q);
            Some(Self { q, uso, memoria })
        }
    }

    fn leggi(&self) -> (Option<f32>, Option<u32>) {
        unsafe { PdhCollectQueryData(self.q) };
        // Come Gestione attività: conta il motore più impegnato, non la somma di tutti.
        let uso = self.valori(self.uso).map(|v| {
            let mut tipi = std::collections::HashMap::<String, f64>::new();
            for (nome, x) in v {
                *tipi.entry(nome.rsplit("engtype_").next().unwrap_or("").to_string()).or_default() += x;
            }
            tipi.into_values().fold(0., f64::max).min(100.) as f32
        });
        let memoria = self.valori(self.memoria).map(|v| (v.iter().map(|x| x.1).sum::<f64>() / 1_048_576.).round() as u32);
        (uso, memoria)
    }

    fn valori(&self, c: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        unsafe {
            let (mut byte, mut quanti) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut byte, &mut quanti, None);
            if byte == 0 {
                return None;
            }
            // Allineato come la struttura che Windows scrive, seguita dai nomi.
            let mut spazio = vec![0u64; (byte as usize).div_ceil(8)];
            let voci = spazio.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut byte, &mut quanti, Some(voci)) != 0 {
                return None;
            }
            Some((0..quanti as usize).map(|i| {
                let v = &*voci.add(i);
                (v.szName.to_string().unwrap_or_default(), if v.FmtValue.CStatus == 0 { v.FmtValue.Anonymous.doubleValue } else { 0. })
            }).collect())
        }
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.q) };
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn le_misure_di_base_sono_plausibili() {
        // Windows conta il tempo a scatti di circa quindici millisecondi: si lavora finché ne passa qualcuno.
        let (prima, inizio) = (tempo_processore(), Instant::now());
        let mut x = 0u64;
        while inizio.elapsed() < Duration::from_millis(120) {
            x = std::hint::black_box(x.wrapping_mul(31).wrapping_add(7));
        }
        assert!(tempo_processore() > prima && processori() >= 1);
        assert!((1..4000).contains(&memoria()), "{} MB", memoria());
    }
}
