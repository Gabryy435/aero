//! Tastiera ROG: un thread esegue un comando alla volta, tenendo solo l'ultima scelta in coda.

use crate::aura_host::AuraHost;
use crate::keyboard::{Controller, FalchionUsb, Interrupt};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Secondi dall'avvio di Aero: l'orologio unico di anteprime e tastiera.
pub fn orologio() -> f64 {
    static EPOCA: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    EPOCA.get_or_init(Instant::now).elapsed().as_secs_f64()
}
/// Sessanta immagini al secondo, o quante la tastiera riesce a confermare: i movimenti devono scorrere, non scattare.
const PASSO: Duration = Duration::from_millis(16);
/// Che cosa deve fare la barra touch in ognuno dei sei profili: lo scrive la finestra quando cambiano le preferenze.
pub static BARRA: Mutex<[crate::falchion::Bar; 6]> = Mutex::new([[0; 5]; 6]);
const PASSO_PROFILO: Duration = Duration::from_millis(400);
const PASSO_AURA: Duration = Duration::from_millis(66);
/// Mentre si aspetta un tasto da accendere si guarda più spesso: il ritardo fra dito e luce non deve sentirsi.
const PASSO_TOCCHI: Duration = Duration::from_millis(16);

/// I tasti premuti da poco, quando li accende Aero: quale, a che istante di `orologio`, e il suo numero d'ordine.
/// Vuoto quando nessun effetto lo chiede. Restano qui un paio di secondi, il tempo di spegnersi, e non vanno altrove.
pub static TOCCATI: Mutex<Option<Vec<(usize, f64, u32)>>> = Mutex::new(None);

/// I tasti da indicare in questo momento, perché la persona li trovi sulla tastiera. Vuoto quasi sempre.
static INDICATI: Mutex<Vec<usize>> = Mutex::new(vec![]);

/// Per quanti secondi si ricorda un tasto: alla velocità più bassa un'onda ne impiega cinque e mezzo ad attraversare tutto.
pub const RICORDA: f64 = 6.;
/// Quanti tocchi insieme: oltre, il più vecchio è già quasi spento.
pub const MOLTI: usize = 96;

/// Chiede a Windows quali tasti sono giù, solo mentre girano Reattivo o Onda.
#[derive(Default)]
struct Orecchio {
    /// Il codice di Windows di ogni tasto, nell'ordine della pianta; l'ultimo è l'Invio.
    codici: Vec<i32>,
    giu: Vec<bool>,
    conta: u32,
}
impl Orecchio {
    /// Aggiorna l'elenco. Dice se è sceso un tasto nuovo.
    fn guarda(&mut self, ora: f64) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, MAPVK_VSC_TO_VK_EX, MapVirtualKeyW};
        if self.codici.is_empty() {
            let di = |c: u16| if c == 0 { 0 } else { unsafe { MapVirtualKeyW(u32::from(c & 0xff) | if c > 0xff { 0xe000 } else { 0 }, MAPVK_VSC_TO_VK_EX) as i32 } };
            self.codici = tasti().iter().map(|k| k.codice).chain([INVIO]).map(di).collect();
            // La prima volta si butta via ciò che era stato premuto prima.
            self.giu = self.codici.iter().map(|&c| c != 0 && unsafe { GetAsyncKeyState(c) } < 0).collect();
        }
        let premuti: Vec<bool> = self.codici.iter().map(|&c| c != 0 && unsafe { GetAsyncKeyState(c) } as u16 & 0x8001 != 0).collect();
        self.segna(&premuti, ora)
    }
    fn segna(&mut self, premuti: &[bool], ora: f64) -> bool {
        let mut elenco = TOCCATI.lock().unwrap();
        let v = elenco.get_or_insert_default();
        v.retain(|x| ora - x.1 < RICORDA);
        let mut nuovo = false;
        for (i, (&p, era)) in premuti.iter().zip(&mut self.giu).enumerate() {
            if p && !*era {
                // Lo stesso tasto ripremuto è un'onda in più: quella di prima arriva comunque in fondo.
                if v.len() >= MOLTI {
                    v.remove(0);
                }
                v.push((i, ora, self.conta));
                self.conta = self.conta.wrapping_add(1);
                nuovo = true;
            }
            *era = p;
        }
        nuovo
    }
    fn smetti(&mut self) {
        if !self.codici.is_empty() {
            *TOCCATI.lock().unwrap() = None;
            self.codici.clear();
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Lavoro {
    Cerca,
    Leggi,
    /// `tutti`: insieme alla presa di Aura, cerca ogni dispositivo e non solo la tastiera.
    Imposta { quadro: crate::keyboard::Frame, presa: bool, tutti: bool },
    /// Accende o spegne un dispositivo Aura, contando dall'elenco.
    Dispositivo(usize, bool),
    /// Scrive la luce attuale nella memoria della tastiera.
    Salva,
    Profilo(u8),
    /// La luce di ogni profilo, portata da un altro programma. Quella del profilo in uso va subito alla tastiera.
    Importa(std::collections::BTreeMap<u8, crate::keyboard::Frame>),
    Rilascia,
    Sospendi,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stato {
    pub tastiera: Option<Value>,
    pub cercato: bool,
    pub in_corso: Option<Lavoro>,
    pub errore: Option<String>,
    /// La scelta che la tastiera non ha preso: "Riprova" rimanda questa.
    pub fallito: Option<Lavoro>,
}

#[derive(Default)]
struct Coda {
    cerca: bool,
    altro: Option<Lavoro>,
    fine: bool,
}

pub struct Luci {
    coda: Arc<(Mutex<Coda>, Condvar)>,
    interrompi: Arc<Interrupt>,
    pub stato: Arc<Mutex<Stato>>,
    /// Luminosità ed effetto chiesti con Fn e le frecce: li decide la finestra, che conosce la luce in uso.
    pub frecce: Arc<Mutex<Vec<crate::falchion::Shortcut>>>,
    /// La finestra si vede: Aero accende i tasti uno per uno, in sincrono con le anteprime.
    segui: Arc<AtomicBool>,
    filo: Option<std::thread::JoinHandle<()>>,
}

impl Luci {
    pub fn avvia(dati: PathBuf, sola_lettura: bool, avvisa: impl Fn() + Send + Clone + 'static) -> Self {
        let coda = Arc::new((Mutex::new(Coda::default()), Condvar::new()));
        let (frecce, dillo) = (Arc::new(Mutex::new(vec![])), avvisa.clone());
        let interrompi = Arc::new(Interrupt::default());
        let stato = Arc::new(Mutex::new(Stato::default()));
        let segui = Arc::new(AtomicBool::new(false));
        let (c, i, s, vede) = (coda.clone(), interrompi.clone(), stato.clone(), segui.clone());
        let filo = std::thread::Builder::new()
            .name("Aero luci".into())
            .spawn(move || {
                let mut k = Controller::new(Box::new(FalchionUsb), Box::new(AuraHost::default()), sola_lettura, i);
                // Con la finestra aperta la velocità la decide lei, anche mentre si trascina il cursore.
                let v = vede.clone();
                let istante = move |q: &crate::keyboard::Frame, t: f64| { let c = crate::tastiera_vista::Cornice::da(q); crate::effetti_tastiera::istante(c.effetto, c.velocita, t, !v.load(Ordering::Relaxed)) };
                // Quando Aero dipinge la tastiera: la prossima immagine, e se lo sta facendo.
                let (mut prossima, mut dipinge) = (Instant::now(), false);
                let mut orecchio = Orecchio::default();
                // Quando chiedere di nuovo alla tastiera quale profilo ha: cambia con Fn e non lo dice a nessuno.
                let mut chiedi = Instant::now() + PASSO_PROFILO;
                // I tasti che si stanno indicando sulla tastiera, e da quando.
                let mut mostrati: (Vec<usize>, Instant) = (vec![], Instant::now());
                // L'ultima immagine mandata mentre si aspettano i tasti, e quando: se non cambia nulla non si riscrive.
                let mut mandata: (Vec<[u8; 4]>, Instant) = (vec![], Instant::now());
                'giro: loop {
                    if chiedi <= Instant::now() {
                        if k.follow_keyboard() {
                            let foto = k.snapshot();
                            s.lock().unwrap().tastiera = (!foto.is_null()).then_some(foto);
                            mandata.0.clear();
                            prossima = Instant::now();
                            avvisa();
                        }
                        let barra = *BARRA.lock().unwrap();
                        k.keep_touch_bar(&barra);
                        chiedi = Instant::now() + PASSO_PROFILO;
                    }
                    // Aura non ha effetti suoi da far girare: finché la comanda Aero, li calcola Aero.
                    let aura = k.aura_in_control();
                    // Reattivo con più di due colori vive solo finché lo accende Aero: anche a finestra chiusa nell'area di notifica.
                    let ascolta = !aura && k.wants_touches();
                    if !ascolta {
                        orecchio.smetti();
                    }
                    let lavoro = {
                        let mut q = c.0.lock().unwrap();
                        loop {
                            if q.fine {
                                return;
                            }
                            if let Some(l) = q.altro.take() {
                                break Some(l);
                            }
                            if std::mem::take(&mut q.cerca) {
                                break Some(Lavoro::Cerca);
                            }
                            // Indicare un tasto non aspetta il prossimo giro, che per una luce ferma è fra un secondo.
                            if !aura && *INDICATI.lock().unwrap() != mostrati.0 {
                                break None;
                            }
                            if aura || ascolta || vede.load(Ordering::Relaxed) {
                                let manca = prossima.saturating_duration_since(Instant::now());
                                if manca.is_zero() {
                                    break None;
                                }
                                // Una luce ferma aspetta più di un secondo: il profilo si chiede lo stesso al suo passo.
                                let profilo = chiedi.saturating_duration_since(Instant::now());
                                if profilo.is_zero() {
                                    continue 'giro;
                                }
                                q = c.1.wait_timeout(q, manca.min(profilo)).unwrap().0;
                            } else if dipinge {
                                break None;
                            } else if k.present() {
                                let profilo = chiedi.saturating_duration_since(Instant::now());
                                if profilo.is_zero() {
                                    continue 'giro;
                                }
                                q = c.1.wait_timeout(q, profilo).unwrap().0;
                            } else {
                                q = c.1.wait(q).unwrap();
                            }
                        }
                    };
                    let Some(lavoro) = lavoro else {
                        let prima = dipinge;
                        if aura {
                            // Quindici immagini al secondo: il passo che ASUS consiglia per Aura.
                            dipinge = false;
                            if !k.stream_aura(&mut |quadro, d| crate::effetti_tastiera::dipingi_aura(quadro, istante(quadro, orologio()), d)) {
                                let foto = k.snapshot();
                                s.lock().unwrap().tastiera = (!foto.is_null()).then_some(foto);
                                avvisa();
                            }
                            prossima = (prossima + PASSO_AURA).max(Instant::now());
                            continue;
                        }
                        let chiesti = if vede.load(Ordering::Relaxed) { INDICATI.lock().unwrap().clone() } else { vec![] };
                        if *INDICATI.lock().unwrap() != mostrati.0 {
                            mostrati = (INDICATI.lock().unwrap().clone(), Instant::now());
                            prossima = Instant::now();
                        }
                        if !chiesti.is_empty() {
                            let quanto = (mostrati.1.elapsed().as_secs_f32() / 0.16).min(1.);
                            dipinge = k.stream(&mut |quadro| crate::effetti_tastiera::indica(quadro, istante(quadro, orologio()), &chiesti, quanto * (2. - quanto)));
                            mandata.0.clear();
                            prossima = (prossima + PASSO).max(Instant::now()) + if dipinge { Duration::ZERO } else { Duration::from_millis(1200) };
                        } else if ascolta {
                            let ora = orologio();
                            if orecchio.guarda(ora) && vede.load(Ordering::Relaxed) {
                                avvisa();
                            }
                            let tocchi: Vec<_> = TOCCATI.lock().unwrap().iter().flatten().map(|&(i, da, n)| { let (x, y, _) = crate::tastiera_vista::centro_tasto(i); (x, y, (ora - da) as f32, n) }).collect();
                            let ferma = dipinge && tocchi.is_empty() && !mandata.0.is_empty() && mandata.0.iter().all(|l| l[1..] == [0; 3]) && mandata.1.elapsed() < Duration::from_millis(500);
                            if !ferma {
                                let mut leds = vec![];
                                dipinge = k.stream(&mut |quadro| { leds = crate::effetti_tastiera::dipingi(quadro, istante(quadro, ora), &tocchi); leds.clone() });
                                mandata = (leds, Instant::now());
                            }
                            prossima = (prossima + PASSO_TOCCHI).max(Instant::now()) + if dipinge { Duration::ZERO } else { Duration::from_millis(1200) };
                        } else if vede.load(Ordering::Relaxed) {
                            k.renew();
                            // Gli effetti li fa la tastiera, come con Armoury Crate: Aero accende solo ciò che lei da sola non sa fare.
                            dipinge = k.stream(&mut |quadro| if quadro.needs_help() { crate::effetti_tastiera::dipingi(quadro, istante(quadro, orologio()), &[]) } else { vec![] });
                            // Se non c'è nulla da dipingere, o la tastiera non risponde, si riprova con calma.
                            prossima = (prossima + PASSO).max(Instant::now()) + if dipinge { Duration::ZERO } else { Duration::from_millis(1200) };
                        } else {
                            // La finestra non si vede più: l'effetto torna alla tastiera.
                            k.stop_stream();
                            dipinge = false;
                        }
                        if prima != dipinge {
                            let foto = k.snapshot();
                            s.lock().unwrap().tastiera = (!foto.is_null()).then_some(foto);
                            avvisa();
                        }
                        continue;
                    };
                    // Dopo un comando si ricomincia subito, col nuovo effetto.
                    prossima = Instant::now();
                    let silenzioso = lavoro == Lavoro::Cerca;
                    let id = s.lock().unwrap().tastiera.as_ref().map(|t| t["id"].clone()).unwrap_or(Value::Null);
                    if !silenzioso {
                        s.lock().unwrap().in_corso = Some(lavoro.clone());
                        avvisa();
                    }
                    let (nome, dati_comando) = match &lavoro {
                        Lavoro::Cerca => ("scan", json!({})),
                        Lavoro::Leggi => ("getKeyboardLighting", json!({"keyboardId": id})),
                        Lavoro::Rilascia => ("releaseKeyboardLighting", json!({"keyboardId": id})),
                        Lavoro::Sospendi => ("suspend", json!({})),
                        Lavoro::Salva => ("saveKeyboardLighting", json!({"keyboardId": id})),
                        Lavoro::Profilo(n) => ("setKeyboardProfile", json!({"keyboardId": id, "profile": n})),
                        Lavoro::Importa(v) => ("importKeyboardLighting", json!({"keyboardId": id, "profiles": v})),
                        Lavoro::Dispositivo(n, acceso) => ("setAuraDevice", json!({"keyboardId": id, "index": n, "on": acceso})),
                        Lavoro::Imposta { quadro, presa, tutti } => {
                            let aura = *presa || s.lock().unwrap().tastiera.as_ref().is_some_and(|t| t["lighting"]["canRelease"] == true);
                            let mut v = serde_json::to_value(quadro).unwrap();
                            // Aura non sente i tasti: Reattivo e Onda lì diventano un colore fisso.
                            if quadro.brightness == 0 || aura && matches!(quadro.effect.as_str(), "reactive" | "ripple") {
                                v["effect"] = "static".into();
                            }
                            v["all"] = (*tutti).into();
                            (v["keyboardId"], v["takeover"], v["provider"]) = (id, (*presa).into(), if aura { "aura" } else { "hid" }.into());
                            ("setKeyboardLighting", v)
                        }
                    };
                    let r = serde_json::from_value(json!({"command": nome, "payload": dati_comando, "dataDirectory": dati})).unwrap();
                    let esito = k.execute(r);
                    let foto = k.snapshot();
                    let mut st = s.lock().unwrap();
                    let prima = st.clone();
                    st.tastiera = (!foto.is_null()).then_some(foto);
                    st.cercato = true;
                    st.in_corso = None;
                    if !silenzioso {
                        st.errore = esito.err();
                        st.fallito = st.errore.as_ref().filter(|_| lavoro != Lavoro::Leggi).map(|_| lavoro);
                    }
                    let cambiato = *st != prima;
                    drop(st);
                    if cambiato || !silenzioso {
                        avvisa();
                    }
                }
            })
            .ok();
        // Fn e una lettera: la tastiera lo dice al PC ma da sola non cambia profilo, lo faceva Armoury Crate. Ora tocca ad Aero.
        if !sola_lettura {
            let (c, s, frecce) = (Arc::downgrade(&coda), stato.clone(), frecce.clone());
            let _ = std::thread::Builder::new().name("Aero Fn".into()).spawn(move || {
                crate::falchion::listen_for_shortcuts(
                    || c.upgrade().is_some_and(|c| !c.0.lock().unwrap().fine),
                    |chiesto| {
                        let c_e = s.lock().unwrap().tastiera.is_some();
                        let Some(c) = c.upgrade().filter(|_| c_e) else { return };
                        if let crate::falchion::Shortcut::Profile(p) = chiesto {
                            c.0.lock().unwrap().altro = Some(Lavoro::Profilo(p));
                            c.1.notify_one();
                        } else {
                            frecce.lock().unwrap().push(chiesto);
                            dillo();
                        }
                    },
                )
            });
        }
        Self { coda, interrompi, stato, frecce, segui, filo }
    }

    pub fn manda(&self, l: Lavoro) {
        match &l {
            Lavoro::Sospendi => self.interrompi.stop(),
            Lavoro::Imposta { presa: true, .. } => self.interrompi.arm(),
            _ => {}
        }
        let mut q = self.coda.0.lock().unwrap();
        if l == Lavoro::Cerca { q.cerca = true } else { q.altro = Some(l) }
        self.coda.1.notify_one();
    }
    /// Dice al filo se la finestra si vede. Solo allora Aero comanda i tasti uno per uno.
    pub fn segui(&self, si: bool) {
        if self.segui.swap(si, Ordering::Relaxed) != si {
            self.coda.1.notify_one();
        }
    }
    /// Accende questi tasti e abbassa gli altri, finché l'elenco non torna vuoto. Solo se la luce la comanda Aero:
    /// altrimenti non saprebbe rimettere quella che c'era.
    pub fn indica(&self, tasti: Vec<usize>) {
        *INDICATI.lock().unwrap() = tasti;
        self.coda.1.notify_one();
    }
    pub fn annulla(&self) {
        self.interrompi.cancel();
    }
    /// L'uscita rilascia Aura, ma un driver bloccato non tiene Aero aperto.
    pub fn chiudi(&mut self) {
        self.interrompi.stop();
        self.coda.0.lock().unwrap().fine = true;
        self.coda.1.notify_one();
        if let Some(f) = self.filo.take() {
            let limite = Instant::now() + Duration::from_secs(6);
            while !f.is_finished() && Instant::now() < limite {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// Geometria della Falchion Ace ISO, in unità di tasto. La stessa della versione precedente.
pub struct Tasto {
    /// Il codice fisico del tasto, uguale in ogni lingua di Windows. Zero: il computer non lo vede.
    pub codice: u16,
    pub x: f32,
    pub y: f32,
    pub l: f32,
    pub testo: &'static str,
}

pub const LARGA: f32 = 15.79;
pub const ALTA: f32 = 5.;
pub const CENTRO_INVIO: f32 = 14.12;

/// L'Invio occupa due righe ed è disegnato a parte.
pub const INVIO: u16 = 0x1c;

/// La pianta si costruisce una volta sola: le anteprime la leggono a ogni immagine.
pub fn tasti() -> &'static [Tasto] {
    static T: std::sync::OnceLock<Vec<Tasto>> = std::sync::OnceLock::new();
    T.get_or_init(costruisci_tasti)
}
fn costruisci_tasti() -> Vec<Tasto> {
    let mut v = Vec::new();
    let mut riga = |y: f32, t: &[(&'static str, f32, u16)], ultimo: (&'static str, u16)| {
        let mut x = 0.;
        for &(testo, l, codice) in t {
            v.push(Tasto { codice, x, y, l, testo });
            x += l;
        }
        v.push(Tasto { codice: ultimo.1, x: 14.79, y, l: 1., testo: ultimo.0 });
    };
    let u = |s: &'static str, c: u16| (s, 1., c);
    riga(0., &[u("Esc", 0x01), u("1", 0x02), u("2", 0x03), u("3", 0x04), u("4", 0x05), u("5", 0x06), u("6", 0x07), u("7", 0x08), u("8", 0x09), u("9", 0x0a), u("0", 0x0b), u("'", 0x0c), u("ì", 0x0d), ("⌫", 1.74, 0x0e)], ("Ins", 0x152));
    riga(1., &[("⇥", 1.5, 0x0f), u("Q", 0x10), u("W", 0x11), u("E", 0x12), u("R", 0x13), u("T", 0x14), u("Y", 0x15), u("U", 0x16), u("I", 0x17), u("O", 0x18), u("P", 0x19), u("è", 0x1a), u("+", 0x1b)], ("Canc", 0x153));
    riga(2., &[("Caps", 1.75, 0x3a), u("A", 0x1e), u("S", 0x1f), u("D", 0x20), u("F", 0x21), u("G", 0x22), u("H", 0x23), u("J", 0x24), u("K", 0x25), u("L", 0x26), u("ò", 0x27), u("à", 0x28), u("ù", 0x2b)], ("Pg↑", 0x149));
    riga(3., &[("⇧", 1.25, 0x2a), u("<", 0x56), u("Z", 0x2c), u("X", 0x2d), u("C", 0x2e), u("V", 0x2f), u("B", 0x30), u("N", 0x31), u("M", 0x32), u(",", 0x33), u(".", 0x34), u("-", 0x35), ("⇧", 1.49, 0x36), u("↑", 0x148)], ("Pg↓", 0x151));
    riga(4., &[("Ctrl", 1.25, 0x1d), ("⊞", 1.25, 0x15b), ("Alt", 1.25, 0x38), ("␣", 5.24, 0x39), ("Alt", 1.25, 0x138), ("Fn", 1.25, 0), ("Ctrl", 1.25, 0x11d), u("←", 0x14b), u("↓", 0x150)], ("→", 0x14d));
    v
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn un_tasto_tenuto_conta_una_volta_e_poi_si_dimentica() {
        let mut o = Orecchio { codici: vec![1; 3], giu: vec![false; 3], conta: 0 };
        assert!(o.segna(&[true, false, false], 1.) && !o.segna(&[true, false, false], 1.1), "tenuto giù non riparte");
        assert!(o.segna(&[false, true, false], 1.2));
        assert_eq!(TOCCATI.lock().unwrap().clone(), Some(vec![(0, 1., 0), (1, 1.2, 1)]));
        assert!(o.segna(&[true, false, false], 1.3), "ripremuto prende il colore dopo");
        assert_eq!(TOCCATI.lock().unwrap().clone(), Some(vec![(0, 1., 0), (1, 1.2, 1), (0, 1.3, 2)]));
        o.segna(&[false; 3], 9.);
        assert_eq!(TOCCATI.lock().unwrap().clone(), Some(vec![]));
        o.smetti();
        assert!(TOCCATI.lock().unwrap().is_none());
    }
    #[test]
    fn la_tastiera_ha_i_suoi_68_tasti() {
        let t = tasti();
        // 68 tasti più l’Invio ISO, disegnato a parte.
        assert_eq!(t.len(), 68);
        for y in 0..5 {
            let mut r: Vec<_> = t.iter().filter(|k| k.y == y as f32).collect();
            r.sort_by(|a, b| a.x.total_cmp(&b.x));
            assert!(r.windows(2).all(|w| w[0].x + w[0].l <= w[1].x + 0.001));
            assert!((r.last().unwrap().x + 1. - LARGA).abs() < 0.001);
        }
        // Ogni tasto ha il suo codice, tranne Fn che la tastiera tiene per sé.
        let mut c: Vec<u16> = t.iter().map(|k| k.codice).chain([INVIO]).collect();
        c.sort_unstable();
        c.dedup();
        assert_eq!((c.len(), c[0]), (69, 0));
    }
}
