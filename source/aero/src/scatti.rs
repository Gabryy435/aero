//! Prove visive senza finestra: stati costruiti a mano, mai valori letti da un dispositivo.
//! Ogni immagine passa gli stessi controlli: margini, aree cliccabili, testi, contrasti.

use crate::app::*;
use crate::gfx::{Rett, Tela};
use crate::motore::*;
use crate::mouse::{Carica, Collegamento, Letto};
use crate::preferenze::Preferenze;
use crate::tema::TEMI;
use crate::ui::*;
use std::path::Path;
use std::sync::Arc;

/// Quante prove possono lavorare insieme. Troppe schermate in memoria nello stesso momento
/// riempiono la scheda grafica e possono bloccare il PC: due bastano.
struct Turni(std::sync::Mutex<usize>, std::sync::Condvar);
static GRAFICA: Turni = Turni(std::sync::Mutex::new(2), std::sync::Condvar::new());
struct Turno;
impl Turno {
    fn prendi() -> Self {
        let mut n = GRAFICA.0.lock().unwrap_or_else(|e| e.into_inner());
        while *n == 0 {
            n = GRAFICA.1.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n -= 1;
        Turno
    }
}
impl Drop for Turno {
    fn drop(&mut self) {
        // La tela del filo che finisce si libera prima di cedere il posto.
        let _ = TELE.try_with(|p| p.borrow_mut().clear());
        *GRAFICA.0.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        GRAFICA.1.notify_one();
    }
}

thread_local! {
    /// Creare una tela costa più che disegnarci: quando un banco finisce, la sua passa al prossimo.
    static TELE: std::cell::RefCell<Vec<Tela>> = const { std::cell::RefCell::new(vec![]) };
}
impl Drop for Banco {
    fn drop(&mut self) {
        // Dopo questo punto nessuno usa più `t`.
        let t = unsafe { std::mem::ManuallyDrop::take(&mut self.t) };
        let _ = TELE.try_with(|p| if p.borrow().len() < 2 { p.borrow_mut().push(t) });
    }
}

pub struct Banco {
    pub t: std::mem::ManuallyDrop<Tela>,
    pub s: Stato,
    pub app: App,
    pub tema: usize,
    /// Contrasto elevato di Windows, al posto delle edizioni.
    pub contrasto: bool,
    /// Impagina senza dipingere: basta per cercare testi tagliati ed è molto più svelto.
    pub solo_misure: bool,
}

/// Le foto dei dispositivi che chi usa questo PC tiene fra i dati di Aero: servono solo a guardare le scene che le mostrano.
fn foto_di_qui() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("AeroHub/foto")
}

/// Lo stesso mouse di prova, ma di un altro modello: il G502 HERO è col filo e non ha batteria.
pub fn come_modello(m: &mut MouseQ, modello: &'static str) {
    (m.modello, m.nome) = (modello, nome_modello(modello));
    if modello == "g502" {
        m.collegamento = Collegamento::Cavo;
        (m.letto.batteria, m.letto.carica) = (None, Carica::Ignota);
        m.letto.frequenza = 3;
        m.frequenze = vec![0, 1, 2, 3];
    }
}

use crate::macros::{Macro, Modo, Tipo, passo};
fn macro_piena() -> Macro {
    let mut e = vec![];
    for (g, v) in [(true, 17), (true, 67), (false, 67), (false, 17)] {
        if !e.is_empty() {
            e.push(passo(Tipo::Pausa, 120));
        }
        e.push(passo(if g { Tipo::TastoGiu } else { Tipo::TastoSu }, v));
    }
    Macro { id: "m1".into(), name: "Copia veloce".into(), mode: Modo::UnaVolta, events: e, action_key: None }
}
pub fn mouse_di_prova() -> MouseQ {
    use crate::memoria::{Slot, decodifica};
    let slot = |n: u8, x: [u16; 5], f: u8, nome: &str| -> Slot {
        let mut b = vec![0u8; 255];
        (b[0], b[1]) = (f, 3);
        for (i, v) in x.iter().enumerate() {
            let p = 4 + 5 * i;
            b[p..p + 2].copy_from_slice(&v.to_le_bytes());
            b[p + 2..p + 4].copy_from_slice(&v.to_le_bytes());
            b[p + 4] = 2;
        }
        for (i, u) in nome.encode_utf16().enumerate() {
            b[160 + 2 * i..162 + 2 * i].copy_from_slice(&u.to_le_bytes());
        }
        let c = crate::memoria::crc(&b[..253]).to_be_bytes();
        b[253..].copy_from_slice(&c);
        decodifica(n, true, b).unwrap()
    };
    MouseQ {
        id: "superlight2:PROVA".into(), modello: "superlight2", nome: nome_modello("superlight2"), collegamento: Collegamento::Ricevitore,
        letto: Letto { nome: "PRO X 2".into(), batteria: Some(74), carica: Carica::No, x: 1230, y: 1230, lod: 2, frequenza: 5, modalita: 2 },
        dpis: Arc::new((0..4391).map(|i| 100 + i * 10).collect()), frequenze: (0..7).collect(), ha_lod: true, ha_memoria: true, memoria_ok: true,
        slot: Some(vec![slot(1, [800, 1200, 1600, 2400, 3200], 3, "Profilo 1"), slot(5, [1230, 0, 0, 0, 0], 5, "default")]), errore_memoria: None, attivo: 0, zone: vec![],
        sessione: None, fase: Fase::Ferma, livelli: crate::bozze::Livelli::da_mouse(1230), bozze: Default::default(), spenti: Default::default(), scrittura: Scrittura::Nessuna,
        assente: None, contenitore: "prova".into(), tinta: crate::mouse::Tinta::Ignota, ha_bhop: true, bhop: 0,
    }
}

impl Banco {
    pub fn nuovo(l: f32, a: f32, scala: f32) -> Self {
        let dir = std::env::temp_dir().join(format!("aero-scatti-{}", std::process::id()));
        let mut t = TELE.with(|p| p.borrow_mut().pop()).unwrap_or_else(|| Tela::nuova(false).expect("grafica"));
        t.come_nuova();
        let (pl, pa) = ((l * scala) as u32, (a * scala) as u32);
        if SOLO_MISURE.get() { t.dimensiona_finta(pl, pa, scala) } else { t.dimensiona(pl, pa, scala).unwrap() }
        let mut app = App::nuova(dir, Preferenze::default());
        app.sorgenti = Some((false, false));
        app.la_fuori = crate::migra::LaFuori::finta(vec![], Default::default());
        // Le prove non guardano quali programmi sono aperti su questo PC.
        app.armoury = (false, f64::INFINITY);
        (app.scheda, app.energia) = (None, (vec![0, 1, 2], Some(1), f64::INFINITY));
        app.blocchi = ([crate::blocca::Stato::Libero, crate::blocca::Stato::Bloccato], f64::INFINITY);
        app.senza_foto = true;
        // Nelle immagini ferme la luce è già tutta accesa.
        app.accesa = Some(-1e9);
        app.consumo = Some(crate::misure::Consumo { cpu: 0.2, ram: 34, gpu: Some(1.), vram: Some(118) });
        app.q = Quadro { mouse: vec![mouse_di_prova()], cercato: true, ..Default::default() };
        crate::lingue::scegli("it");
        Self { t: std::mem::ManuallyDrop::new(t), s: Stato { ora: 1000., appunti_prova: Some(String::new()), ..Default::default() }, app, tema: 0, contrasto: false, solo_misure: false }
    }
    /// Come la finestra: un passaggio per l'evento, uno per il disegno.
    pub fn evento(&mut self, e: Evento) {
        if matches!(e, Evento::Muovi | Evento::Giu(..) | Evento::Su(_)) {
            self.s.sopra = self.s.colpito();
        }
        self.t.muta = true;
        self.passata(e);
        self.t.muta = self.solo_misure;
        self.passata(Evento::Nessuno);
    }
    /// Un'immagine intera in questo istante, senza eventi.
    #[cfg(test)]
    pub fn passata_intera(&mut self) {
        self.t.muta = false;
        self.passata(Evento::Nessuno);
    }
    fn passata(&mut self, e: Evento) {
        let mut tema = if self.contrasto { contrasto_di_prova() } else if self.app.pref.edition == "Custom" { self.app.pref.edizione("Custom", TEMI[self.tema].scuro) } else { TEMI[self.tema] };
        if !self.contrasto && self.app.pref.edition == tema.edizione {
            tema.segno = self.app.pref.sfondo(tema.edizione);
        }
        (self.t.senza, self.t.tono) = (self.app.pref.senza_vetro(), self.app.pref.tono_vetro());
        (self.t.sfoca, self.t.opaco) = (f32::from(self.app.pref.glass_blur) * 0.4, f32::from(self.app.pref.glass_opacity) / 100.);
        if !self.t.muta {
            self.app.transizione(&mut self.t, &mut self.s, tema);
        }
        self.t.inizia(&tema);
        let mut ui = Ui::nuova(&mut self.t, &mut self.s, tema, e);
        self.app.disegna(&mut ui);
        ui.finisci();
        self.t.finisci();
    }
    /// Lascia finire le animazioni.
    pub fn posa(&mut self) {
        for _ in 0..4 {
            self.s.ora += 400.;
            self.evento(Evento::Nessuno);
        }
    }
    pub fn clic(&mut self, k: Id) {
        self.posa();
        let r = self.s.nodo(k).unwrap_or_else(|| panic!("nodo assente")).r;
        self.punta(r.cx(), r.cy());
        self.evento(Evento::Giu(1, false));
        self.evento(Evento::Su(1));
        self.posa();
    }
    pub fn punta(&mut self, x: f32, y: f32) {
        self.s.mouse = (x, y);
        self.evento(Evento::Muovi);
    }
    #[cfg(test)]
    pub fn tasto(&mut self, vk: u16) {
        self.evento(Evento::Tasto(Tasto { vk, ctrl: false, maiusc: false, alt: false }));
        self.posa();
    }
    #[cfg(test)]
    pub fn scrivi(&mut self, t: &str) {
        for c in t.chars() {
            self.evento(Evento::Carattere(c));
        }
    }
}

fn contrasto_di_prova() -> crate::tema::Tema {
    use crate::tema::Colore;
    let c = Colore::hex;
    crate::tema::alto_contrasto(c(0x000000), c(0xffffff), c(0x1aebff), c(0x000000), c(0x202020))
}

/// Disegna ogni stato in un tema scuro e in uno chiaro e segnala i difetti.
pub fn esegui(dir: &Path, filtro: Option<&str>) -> i32 {
    std::fs::create_dir_all(dir).unwrap();
    // Poche scene da guardare subito, a schermo intero e col primo stile.
    if let Some(f) = filtro {
        let quali: Vec<&str> = f.split(',').collect();
        // AERO_MISURA=1080x720 per guardarle in una finestra di un'altra misura.
        let misura = std::env::var("AERO_MISURA").ok().and_then(|m| m.split_once('x').and_then(|(l, a)| Some((l.parse().ok()?, a.parse().ok()?))));
        let (l, a): (f32, f32) = misura.unwrap_or((1920., 1080.));
        // AERO_LINGUA=en per le immagini della pagina su GitHub.
        let lingua = std::env::var("AERO_LINGUA").unwrap_or("it".into());
        let z = crate::finestra::zoom(l, a);
        scene(l / z, a / z, &quali, |nome, mut b| {
            crate::lingue::scegli(&lingua);
            b.app.pref.language.clone_from(&lingua);
            // AERO_TEMA=1 per guardarle in un altro stile, contando da `TEMI`.
            if let Some(i) = std::env::var("AERO_TEMA").ok().and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < TEMI.len()) {
                b.tema = i;
                (b.app.pref.edition, b.app.pref.mode) = (TEMI[i].edizione.into(), if TEMI[i].scuro { "dark" } else { "light" }.into());
            }
            b.t.dimensiona(l as u32, a as u32, z).unwrap();
            b.posa();
            b.t.salva_png(&dir.join(format!("{nome}.png"))).unwrap();
            controlla(&b.s, &b.t).into_iter().for_each(|d| println!("{nome}: {d}"));
        });
        return 0;
    }
    let mut guasti = vec![];
    // Finestra normale, minima, a schermo intero in Full HD e sul monitor verticale: un filo per misura.
    let misure = [("", 1080f32, 720f32), ("-piccola", 880., 600.), ("-intera", 1920., 1040.), ("-verticale", 1080., 1880.)].map(|(coda, l, a)| {
        let dir = dir.to_path_buf();
        std::thread::spawn(move || {
            let _turno = Turno::prendi();
            let mut guasti = vec![];
            let z = crate::finestra::zoom(l, a);
            let mut i = 0;
            scene(l / z, a / z, &[], |nome, mut b| {
                b.t.dimensiona(l as u32, a as u32, z).unwrap();
                b.tema = [2, 4, 0, 8, 6, 3, 1, 10, 12, 5, 7, 9][i % 12];
                if b.app.pref.edition != "Custom" {
                    b.app.pref.edition = TEMI[b.tema].edizione.into();
                }
                b.app.pref.mode = if TEMI[b.tema].scuro { "dark" } else { "light" }.into();
                b.posa();
                let f = format!("{nome}{coda}.png");
                b.t.salva_png(&dir.join(&f)).unwrap();
                guasti.extend(controlla(&b.s, &b.t).into_iter().map(|d| format!("{f}: {d}")));
                i += 1;
            });
            guasti
        })
    });
    // Ogni edizione, scura e chiara, col vetro acceso e spento.
    let cartella = dir.to_path_buf();
    let temi = std::thread::spawn(move || {
        let _turno = Turno::prendi();
        for (i, tema) in TEMI.iter().enumerate() {
            for vetro in [true, false] {
                for (nome, s) in [("home", Sezione::Home), ("impostazioni", Sezione::Impostazioni)] {
                    let mut b = Banco::nuovo(1240., 780., 1.);
                    (b.tema, b.t.vetro, b.app.pref.transparency) = (i, vetro, vetro);
                    (b.app.pref.edition, b.app.pref.mode) = (tema.edizione.into(), if tema.scuro { "dark" } else { "light" }.into());
                    b.app.sezione = s;
                    b.app.luci.tastiera = Some(tastiera_di_prova());
                    b.posa();
                    b.t.salva_png(&cartella.join(format!("tema-{i}-{nome}{}.png", if vetro { "" } else { "-pieno" }))).unwrap();
                }
            }
        }
    });
    for m in misure {
        guasti.extend(m.join().unwrap());
    }
    temi.join().unwrap();
    // Le quattro scale di Windows: stesse misure logiche, più pixel.
    for scala in [1.25f32, 1.5, 2.] {
        let mut b = Banco::nuovo(1080., 720., scala);
        b.app.sezione = Sezione::Sensibilita;
        b.posa();
        b.t.salva_png(&dir.join(format!("scala-{}.png", (scala * 100.) as u32))).unwrap();
        guasti.extend(controlla(&b.s, &b.t).into_iter().map(|d| format!("scala {scala}: {d}")));
    }
    scene(1080., 720., &["pulsanti-menu", "conferma", "tastiera"], |nome, mut b| {
        b.contrasto = true;
        b.t.vetro = false;
        b.posa();
        b.t.salva_png(&dir.join(format!("contrasto-{nome}.png"))).unwrap();
    });
    // Senza scheda grafica: disegna il processore, senza vetro.
    let mut b = Banco::nuovo(1080., 720., 1.);
    b.t = std::mem::ManuallyDrop::new(Tela::nuova(true).unwrap());
    b.t.dimensiona(1080, 720, 1.).unwrap();
    b.t.vetro = false;
    b.posa();
    b.t.salva_png(&dir.join("senza-scheda-grafica.png")).unwrap();
    std::fs::write(dir.join("difetti.txt"), guasti.join("\n")).unwrap();
    // Le tele si liberano qui: alla chiusura del processo la scheda grafica non risponde più.
    drop(b);
    let _ = TELE.try_with(|p| p.borrow_mut().clear());
    i32::from(!guasti.is_empty())
}

/// I difetti che si vedono a occhio, cercati a macchina: testi tagliati, aree piccole, sovrapposizioni.
pub fn controlla(s: &Stato, tela: &Tela) -> Vec<String> {
    let (l, a) = tela.misure();
    let mut v = vec![];
    let minimo = if s.modale { 2 } else { 0 };
    // Ciò che di una pagina che scorre passa sotto la barra non è fuori posto: ci sta passando.
    let barra = s.nodi.iter().filter(|n| n.strato == 1).map(|n| n.r.y).fold(a, f32::min);
    let vivi: Vec<&Nodo> = s.nodi.iter().filter(|n| n.strato >= minimo && n.r.y > -900. && (n.strato > 0 || n.r.basso() <= barra || s.nodi.iter().all(|x| x.strato != 1))).collect();
    for n in &vivi {
        let nome = &n.nome;
        if n.tagliato {
            v.push(format!("testo tagliato: {nome}"));
        }
        if n.nome.contains('?') && n.nome.len() == 1 {
            v.push("testo mancante".into());
        }
        let testo = matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato | Ruolo::Immagine | Ruolo::Finestra);
        if !testo && n.ruolo != Ruolo::Zona && (n.r.l < 31.9 || n.r.a < 31.9) {
            v.push(format!("area piccola: {nome} {:.0}x{:.0}", n.r.l, n.r.a));
        }
        if !testo && nome.trim().is_empty() {
            v.push("comando senza nome".into());
        }
        if n.strato != 2 && (n.r.x < 7.5 || n.r.destra() > l - 7.5 || n.r.y < 7.5 || n.r.basso() > a - 15.) {
            v.push(format!("fuori margine: {nome}"));
        }
    }
    // Un elemento sta tutto dentro un pannello o tutto fuori: a cavallo del bordo è un errore.
    let taglia = |p: Rett, q: Rett| (p.destra().min(q.destra()) - p.x.max(q.x), p.basso().min(q.basso()) - p.y.max(q.y));
    for n in vivi.iter().filter(|n| n.strato == 0 && n.ruolo != Ruolo::Finestra) {
        for (q, visto) in &tela.lastre {
            let ((x, y), (u, w)) = (taglia(n.r, *q), taglia(n.r, *visto));
            if u > 2. && w > 2. && (x < n.r.l - 2. || y < n.r.a - 2.) {
                v.push(format!("a cavallo di un pannello: {}", n.nome));
            }
        }
        if matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato) {
            for q in vivi.iter().filter(|q| q.strato < 2 && !matches!(q.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato | Ruolo::Immagine | Ruolo::Finestra)) {
                let (x, y) = taglia(n.r, q.r);
                if x > 2. && y > 3. && (x < n.r.l - 2. || y < n.r.a - 2.) {
                    v.push(format!("testo su un comando: {} / {}", n.nome, q.nome));
                }
            }
        }
    }
    // Due testi della stessa superficie non si coprono.
    let testi: Vec<&&Nodo> = vivi.iter().filter(|n| matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato) && n.strato < 2).collect();
    for (i, p) in testi.iter().enumerate() {
        for q in &testi[i + 1..] {
            let (x, y) = (p.r.destra().min(q.r.destra()) - p.r.x.max(q.r.x), p.r.basso().min(q.r.basso()) - p.r.y.max(q.r.y));
            if x > 2. && y > 3. {
                v.push(format!("testi sovrapposti: {} / {}", p.nome, q.nome));
            }
        }
    }
    v
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::bozze::Bozza;
    use crate::motore::{Comando as C, Sessione};

    fn comandi(b: &mut Banco) -> Vec<C> {
        std::mem::take(&mut b.app.effetti).into_iter().filter_map(|e| if let Effetto::Mouse(c) = e { Some(c) } else { None }).collect()
    }
    fn banco(s: Sezione) -> Banco {
        let mut b = Banco::nuovo(1080., 720., 1.);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("aero-scatti-{}", std::process::id())));
        let dati = std::env::temp_dir().join(format!("aero-ui-{}-{:?}", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
        let _ = std::fs::remove_dir_all(&dati);
        b.app.archivio = crate::macros::Archivio::apri(dati.join("macros.json"));
        b.app.sezione = s;
        b.posa();
        b
    }
    fn mouse(b: &mut Banco) -> &mut MouseQ {
        &mut b.app.q.mouse[0]
    }

    /// Lo sfondo della finestra deve vedersi quanto nella sua miniatura: si misura quanto ogni disegno
    /// cambia la luce rispetto allo stesso stile senza disegno, in tutti gli stili.
    #[test]
    fn lo_sfondo_vero_pesa_quanto_la_sua_anteprima() {
        use crate::tema::{SFONDI, Segno, Tema};
        let peso = |l: f32, a: f32, t: &Tema, scala: f32| {
            let mut v = Tela::nuova(false).unwrap();
            v.dimensiona(l as u32, a as u32, 1.).unwrap();
            let mut quadri = [Segno::Niente, t.segno].map(|segno| {
                v.sfondo_di_prova(&Tema { segno, ..*t }, scala);
                v.pixel().unwrap().2
            }).into_iter();
            let (a, b) = (quadri.next().unwrap(), quadri.next().unwrap());
            // Contano i punti dove il disegno c'è: quanto stacca lì, non quanto spazio occupa.
            let mut d: Vec<u8> = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).filter(|d| *d > 0).collect();
            d.sort_unstable();
            f32::from(d[d.len() * 85 / 100])
        };
        let mut male = vec![];
        for tema in TEMI.iter().filter(|t| matches!(t.edizione, "Oled" | "Carbon" | "Cherry")) {
            for (segno, nome) in SFONDI.iter().take(7) {
                let t = Tema { segno: *segno, ..*tema };
                let (vero, piccolo) = (peso(1280., 800., &t, 1.), peso(128., 80., &t, 0.42));
                if !(0.6..=2.).contains(&(vero / piccolo)) || vero < 12. {
                    male.push(format!("{} {} {nome}: vero {vero:.2}, anteprima {piccolo:.2}", tema.edizione, if tema.scuro { "scuro" } else { "chiaro" }));
                }
            }
        }
        assert!(male.is_empty(), "{}", male.join("\n"));
    }

    /// La goccia di vetro lascia passare la linea del cursore senza stirarla: sopra e sotto si vede il fondo.
    #[test]
    fn la_goccia_non_stira_la_linea_del_cursore() {
        super::scene(1280., 800., &["goccia-chiaro"], |_, b| {
            let r = b.s.nodo(id("luminosita")).unwrap().r;
            let (l, _, px) = b.t.pixel().unwrap();
            let grigio = |x: f32, y: f32| px[((y as u32 * l + x as u32) * 4 + 1) as usize];
            for dx in [-12., -6., 0., 6., 12.] {
                let v = grigio(r.x + r.l * 0.5 + dx, r.cy() - 9.);
                assert!(v > 215, "a {dx} dal centro, sopra la linea: {v}");
            }
            assert!(grigio(r.x + r.l * 0.5 - 14., r.cy()) < 60, "la linea invece si vede");
        });
    }

    /// I tasti di un blocco si mostrano solo finché ci si sta sopra, e alla tastiera vera lo si dice due volte: sì e basta.
    #[test]
    fn i_tasti_si_indicano_solo_mentre_si_guarda_la_riga() {
        use crate::app::Effetto;
        super::scene(1280., 800., &["blocco-f4"], |_, mut b| {
            let testi: Vec<&str> = b.app.indicati.iter().map(|&i| crate::luci::tasti()[i].testo).collect();
            assert_eq!((testi, b.app.indica), (vec!["Alt", "Fn", "4"], 1.));
            b.punta(640., 200.);
            b.posa();
            assert!(b.app.indicati.is_empty() && b.app.indica == 0.);
            let detti: Vec<usize> = b.app.effetti.iter().filter_map(|e| if let Effetto::Indica(v) = e { Some(v.len()) } else { None }).collect();
            assert_eq!(detti, [3, 0]);
        });
    }

    /// Dall'isoletta si cambia profilo senza lasciare la pagina, e la pagina mostra subito la luce di quello nuovo.
    #[test]
    fn cambiare_profilo_dall_isoletta_porta_la_sua_luce() {
        use crate::app::Effetto;
        super::scene(1280., 800., &["tastiera-profili"], |_, mut b| {
            assert_eq!(b.app.quadro_luci.effetto, 0);
            b.clic(idn("profilo t", 2));
            assert!(b.app.menu.is_none() && matches!(b.app.effetti.last(), Some(Effetto::Luci(crate::luci::Lavoro::Profilo(2)))));
            // Ciò che la tastiera risponde.
            let l = &mut b.app.luci.tastiera.as_mut().unwrap()["lighting"];
            l["profile"] = 2.into();
            l["accepted"] = l["profiles"]["2"].clone();
            l["saved"] = l["accepted"].clone();
            b.posa();
            assert_eq!((b.app.profilo_ora(), crate::falchion::EFFECTS[b.app.quadro_luci.effetto], b.app.quadro_luci.luce), (Some(2), "rainDrop", 100));
        });
    }

    #[test]
    fn ctrl_e_un_numero_segue_le_schede_che_si_vedono() {
        let mut b = Banco::nuovo(1280., 800., 1.);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.posa();
        b.evento(Evento::Tasto(Tasto { vk: u16::from(b'6'), ctrl: true, maiusc: false, alt: false }));
        assert!(b.app.sezione == Sezione::Tastiera && b.app.scheda_t == 2);
        b.app.vai(Sezione::Pulsanti);
        b.posa();
        b.evento(Evento::Tasto(Tasto { vk: u16::from(b'5'), ctrl: true, maiusc: false, alt: false }));
        assert!(b.app.sezione == Sezione::Sensibilita);
    }

    #[test]
    fn un_icona_dice_il_suo_nome_solo_a_chi_si_ferma() {
        let mut b = Banco::nuovo(1280., 800., 1.);
        b.app.sezione = Sezione::Pulsanti;
        b.posa();
        let r = b.s.nodi.iter().find(|n| n.id == id("layout in alto")).unwrap().r;
        b.punta(r.cx(), r.cy());
        assert!(b.s.in_moto, "deve tornare a disegnare per far uscire il nome");
        let da = b.s.sosta.unwrap().1;
        assert!(b.s.ora - da < 500. || b.s.sosta.is_some());
        b.punta(640., 420.);
        assert!(b.s.sosta.is_none(), "andandosene si dimentica");
    }

    #[test]
    fn dpi_scegliere_un_livello_lo_applica() {
        let mut b = banco(Sezione::Sensibilita);
        b.clic(idn("livello", 3));
        let v = comandi(&mut b);
        assert!(v.iter().any(|c| matches!(c, C::Livelli(_, l) if l.stage == 3)));
        assert!(v.contains(&C::Sessione("superlight2:PROVA".into(), Sessione { dpi: 2400, frequenza: 5, lod: 2 })));
        // Frecce: si passa al livello acceso vicino.
        b.tasto(tasti::SU);
        assert_eq!(mouse(&mut b).livelli.stage, 2);
    }

    #[test]
    fn dpi_trascinare_si_aggancia_al_rilascio() {
        let mut b = banco(Sezione::Sensibilita);
        let r = b.s.nodo(idn("cursore dpi", 1)).unwrap().r;
        b.punta(r.x + r.l * 0.4123, r.cy());
        b.evento(Evento::Giu(1, false));
        b.punta(r.x + r.l * 0.6, r.cy());
        assert!(comandi(&mut b).is_empty(), "durante il trascinamento il mouse non riceve nulla");
        b.evento(Evento::Su(1));
        let dpi = mouse(&mut b).livelli.dpi[1];
        assert!(dpi.is_multiple_of(10) && (3700..4000).contains(&dpi), "{dpi}");
        assert!(matches!(comandi(&mut b).last(), Some(C::Sessione(_, s)) if s.dpi == u32::from(dpi)));
        b.tasto(tasti::SINISTRA);
        assert_eq!(mouse(&mut b).livelli.dpi[1], dpi - 10);
    }

    #[test]
    fn dpi_un_altra_riga_non_cambia_il_valore_in_uso() {
        let mut b = banco(Sezione::Sensibilita);
        b.clic(idn("numero dpi", 4));
        b.scrivi("6407");
        b.tasto(tasti::INVIO);
        assert_eq!(mouse(&mut b).livelli.dpi[4], 6410);
        let v = comandi(&mut b);
        assert!(!v.is_empty() && v.iter().all(|c| matches!(c, C::Livelli(..))), "{v:?}");
        // Fuori scala si ferma al limite del sensore, lettere non entrano.
        b.clic(idn("numero dpi", 4));
        b.scrivi("9a9999");
        b.tasto(tasti::TAB);
        assert_eq!(mouse(&mut b).livelli.dpi[4], 44000);
    }

    #[test]
    fn dpi_spegnere_il_livello_in_uso_passa_al_vicino_e_l_ultimo_resta() {
        let mut b = banco(Sezione::Sensibilita);
        b.clic(idn("leva dpi", 1));
        let l = mouse(&mut b).livelli;
        assert!(!l.enabled[1] && l.enabled[l.in_uso()]);
        for i in [0, 2, 3, 4] {
            b.clic(idn("leva dpi", i));
        }
        assert_eq!(mouse(&mut b).livelli.accesi(), 1);
        assert!(b.app.messaggio.as_ref().unwrap().1);
    }

    #[test]
    fn memoria_dalla_modifica_alla_conferma() {
        let mut b = banco(Sezione::Sensibilita);
        b.app.fonte = Some(Fonte::Slot(1));
        b.posa();
        assert_eq!(b.app.stato_memoria(), StatoMemoria::Salvato);
        b.clic(idn("leva dpi", 4));
        b.app.sezione = Sezione::Sensibilita;
        b.posa();
        b.clic(id("frequenza") ^ ((6 + 7) << 8));
        assert_eq!(b.app.stato_memoria(), StatoMemoria::DaScrivere(2, true));
        assert!(comandi(&mut b).iter().all(|c| matches!(c, C::Bozza(_, 1, _) | C::LeggiMemoria(_))), "prima della conferma nulla va al mouse");
        b.clic(id("scrivi"));
        assert!(matches!(b.app.menu, Some((Menu::Conferma, _))));
        assert_eq!(b.app.righe_conferma().unwrap().1, [("Livello 5".into(), "3200 → spento".into()), ("Senza fili".into(), "1000 → 8000 Hz".into())]);
        b.clic(id("conferma no"));
        assert!(comandi(&mut b).is_empty());
        b.clic(id("scrivi"));
        b.tasto(tasti::INVIO);
        assert_eq!(comandi(&mut b), [C::Scrivi("superlight2:PROVA".into(), 1)]);
    }

    /// Un mouse con una macro sul laterale, senza toccare il file delle prove.
    fn con_macro(sezione: Sezione) -> Banco {
        let mut b = banco(sezione);
        let mouse = b.app.mouse().unwrap().id.clone();
        let m = super::macro_piena();
        let d = &mut b.app.archivio.doc;
        d.macros = vec![m.clone()];
        d.profiles = vec![crate::macros::ProfiloSoftware { device_id: mouse.clone(), id: "g0".into(), name: "Default".into(), program: None }];
        d.active_profiles.insert(mouse.clone(), "g0".into());
        d.bindings = vec![crate::macros::Legame { device_id: mouse, profile: "g0".into(), button: "forward".into(), macro_id: m.id }];
        b
    }

    /// Le assegnazioni restano accese finché non le spegne una persona: né l'avvio, né un mouse che dorme, né una
    /// registrazione possono lasciarle spente di nascosto, e "Pronta" si legge solo quando è vero.
    #[test]
    fn le_assegnazioni_dicono_sempre_la_verita() {
        let mut b = con_macro(Sezione::Macro);
        b.posa();
        assert!(b.app.macro_volute() && b.app.macro_ferme().is_none(), "accese da sole, senza aver toccato nulla");
        let stato = |b: &Banco| b.s.nodo(id("stato macro")).unwrap().nome.clone();
        assert!(stato(&b).starts_with("Pronta finché Aero è aperta:") && stato(&b).contains("Esc"), "si dice fino a quando e come fermarle: {}", stato(&b));
        b.app.pref.run_background = true;
        b.posa();
        assert!(stato(&b).starts_with("Pronta:"), "se resta accesa non c'è un ma: {}", stato(&b));
        // Se la scorciatoia è di un altro programma non la si promette.
        b.app.arresto_preso = true;
        b.posa();
        assert!(!stato(&b).contains("Esc") && b.s.nodo(id("ferma macro")).is_some(), "{}", stato(&b));
        b.app.arresto_preso = false;
        mouse(&mut b).assente = Some(Assenza::Standby);
        b.posa();
        assert!(!b.app.macro_volute() && stato(&b).contains("dorme"));
        mouse(&mut b).assente = Some(Assenza::Scollegato);
        b.posa();
        assert!(stato(&b).contains("scollegato") && !stato(&b).contains("dorme"), "dormire e non esserci sono due cose: {}", stato(&b));
        mouse(&mut b).assente = None;
        // Non sono partite: niente "Pronta", ma la causa e il tasto per riprovare.
        b.app.guasto_macro = Some("GuardUnavailable".into());
        b.posa();
        assert!(!stato(&b).contains("Pronta") && stato(&b).contains("non sono partite") && stato(&b).contains("protezione"), "{}", stato(&b));
        assert_eq!(b.s.nodo(id("ferma macro")).unwrap().nome, "Riprova");
        b.app.effetti.clear();
        b.clic(id("ferma macro"));
        assert!(b.app.effetti.contains(&Effetto::Attiva(true)));
        b.app.guasto_macro = None;
        mouse(&mut b).letto.modalita = 1;
        b.posa();
        assert!(!b.app.macro_volute() && stato(&b).contains("memoria"));
        // Il rimedio sta accanto: si spegne la memoria da qui.
        b.app.effetti.clear();
        b.clic(id("ferma macro"));
        assert!(matches!(comandi(&mut b)[..], [C::UsaApp(_)]) && !b.app.mouse().unwrap().a_bordo());
        mouse(&mut b).letto.modalita = 2;
        assert!(b.app.macro_volute(), "tornato il mouse, tornano anche loro");
        // Registrando si fermano, e alla fine ripartono.
        b.clic(id("registra"));
        assert!(!b.app.macro_volute() && b.app.effetti.contains(&Effetto::Attiva(false)));
        b.app.effetti.clear();
        b.clic(id("registra"));
        assert!(b.app.macro_volute() && b.app.effetti.contains(&Effetto::Attiva(true)));
        // Spente da una persona: lo si legge, col tasto per riaccenderle.
        b.app.pref.assignments_on = false;
        b.posa();
        assert!(stato(&b).contains("spente"));
        b.app.effetti.clear();
        b.clic(id("ferma macro"));
        assert!(matches!(&b.app.effetti[0], Effetto::Preferenze(p) if p.assignments_on) && b.app.effetti.contains(&Effetto::Attiva(true)));
    }

    /// "Registra di nuovo" non perde niente: se non si preme nulla torna quella di prima, se la si rifà si può ancora rimettere.
    #[test]
    fn registrare_di_nuovo_non_perde_la_macro() {
        let prima = super::macro_piena().events;
        let k = |vk| Tasto { vk, ctrl: false, maiusc: false, alt: false };
        let salvata = |b: &Banco| b.app.archivio.doc.macros[0].events.clone();
        // Esc, Fine, un'altra pagina, un'altra macro, la finestra che si chiude: in nessun caso resta il vuoto.
        for modo in 0..5 {
            let mut b = con_macro(Sezione::Macro);
            b.posa();
            b.clic(id("registra"));
            assert!(b.app.registra.is_some() && b.app.bozza_macro.as_ref().unwrap().events.is_empty());
            match modo {
                0 => b.tasto(tasti::ESC),
                1 => b.clic(id("registra")),
                2 => b.app.vai(Sezione::Pulsanti),
                3 => b.clic(id("nuova macro")),
                _ => b.app.lascia_macro(),
            }
            b.posa();
            assert_eq!(salvata(&b), prima, "modo {modo}");
            assert!(b.app.registra.is_none() && b.app.tolto.is_none(), "modo {modo}: niente da annullare");
        }
        let mut b = con_macro(Sezione::Macro);
        b.posa();
        b.clic(id("registra"));
        b.evento(Evento::Tasto(k(70)));
        b.evento(Evento::Tasto(k(tasti::ESC)));
        assert_eq!(salvata(&b).len(), 2, "F giù e su");
        b.s.ora += 200.;
        b.evento(Evento::Nessuno);
        assert!(b.s.nodi.iter().any(|n| n.nome == "Macro registrata di nuovo"));
        ctrl(&mut b, 'Z');
        b.posa();
        assert_eq!((salvata(&b), b.app.bozza_macro.as_ref().unwrap().events.clone()), (prima.clone(), prima));
    }

    /// Chiudendo Aero le macro si fermano: lo si dice alla prima, col tasto per tenerla attiva. Ctrl Z non lo preme per sbaglio.
    #[test]
    fn alla_prima_macro_si_dice_che_chiudendo_si_ferma() {
        let mut b = con_macro(Sezione::Macro);
        b.app.archivio.doc.bindings.clear();
        b.posa();
        b.app.effetti.clear();
        b.clic(idn("assegna", 4));
        assert!(b.s.nodi.iter().any(|n| n.nome == "Se chiudi Aero le macro si fermano"));
        ctrl(&mut b, 'Z');
        assert!(!b.app.effetti.iter().any(|e| matches!(e, Effetto::Preferenze(_))));
        let mut b = con_macro(Sezione::Macro);
        b.app.archivio.doc.bindings.clear();
        b.posa();
        b.clic(idn("assegna", 4));
        b.app.effetti.clear();
        b.clic(id("rimetti"));
        assert!(matches!(&b.app.effetti[..], [Effetto::Preferenze(p)] if p.run_background));
        // La seconda non lo ripete, e chi l'ha già scelto non lo legge mai.
        b.app.messaggio = None;
        b.clic(idn("assegna", 3));
        assert!(b.app.tolto.is_none());
        let mut b = con_macro(Sezione::Macro);
        b.app.archivio.doc.bindings.clear();
        b.app.pref.run_background = true;
        b.posa();
        b.clic(idn("assegna", 4));
        assert!(b.app.tolto.is_none());
    }

    /// I primi passi: si vedono solo a chi comincia, portano dove si fanno, prendono la spunta quando sono fatti e poi spariscono.
    #[test]
    fn i_primi_passi_si_imparano_facendo() {
        let mut b = banco(Sezione::Home);
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.posa();
        assert!(b.s.nodo(idn("guida", 0)).is_none(), "chi usa già Aero non li vede");
        let applica = |b: &mut Banco| for e in std::mem::take(&mut b.app.effetti) { if let Effetto::Preferenze(p) = e { b.app.pref = *p; } };
        // Si ritrovano dalla ricerca, con le parole di chi chiede aiuto.
        assert!(b.app.comandi("aiuto").iter().any(|v| v.cmd == crate::comandi::Cmd::Guida));
        b.app.benvenuto = true;
        b.clic(id("comincia"));
        applica(&mut b);
        b.clic(idn("guida", 1));
        assert_eq!(b.app.sezione, Sezione::Sensibilita);
        applica(&mut b);
        assert!(b.app.pref.steps_done.is_empty(), "guardare non è fare");
        b.clic(idn("livello", 2));
        applica(&mut b);
        assert_eq!(b.app.pref.steps_done, ["speed"]);
        b.app.vai(Sezione::Home);
        b.app.passo_fatto("light");
        applica(&mut b);
        b.posa();
        assert!(b.s.nodo(idn("guida", 0)).is_some());
        let io = b.app.mouse().unwrap().id.clone();
        b.app.archivio.assegna(&io, "back", Some(crate::macros::Scelta::Azione("copy".into()))).unwrap();
        b.posa();
        assert!(b.s.nodo(idn("guida", 0)).is_none(), "fatti tutti, la riga se ne va");
    }

    /// Da tastiera la ricerca c'è alla prima immagine e sparisce alla prima; col mouse resta la goccia.
    #[test]
    fn da_tastiera_la_ricerca_e_immediata() {
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.sezione = Sezione::Home;
        b.posa();
        ctrl(&mut b, 'K');
        assert!(b.app.menu.is_some() && b.app.bolla_cerca.passi() == [1.; 3] && b.s.valore(id("menu apre")) == 1.);
        b.evento(Evento::Tasto(Tasto { vk: tasti::ESC, ctrl: false, maiusc: false, alt: false }));
        assert!(b.app.menu.is_none() && b.app.uscita.is_none() && !b.app.bolla_cerca.si_vede());
        b.posa();
        let r = b.s.nodo(id("comandi")).unwrap().r;
        b.punta(r.cx(), r.cy());
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        b.s.ora += 16.;
        b.evento(Evento::Nessuno);
        assert!(b.app.menu.is_some() && b.app.bolla_cerca.passi()[1] < 0.5, "col mouse nasce dal suo pulsante");
    }

    /// Un mouse che dorme e uno che non c'è si leggono diversi in ogni pagina.
    #[test]
    fn dormire_non_e_essere_scollegato() {
        for (a, si, no) in [(Assenza::Standby, "A riposo", "Non collegato"), (Assenza::Scollegato, "Non collegato", "A riposo")] {
            for (l, h) in [(1080., 720.), (880., 600.)] {
                for s in [Sezione::Home, Sezione::Info] {
                    let mut b = Banco::nuovo(l, h, 1.);
                    b.app.sezione = s;
                    b.app.luci.tastiera = Some(tastiera_di_prova());
                    mouse(&mut b).assente = Some(a);
                    b.posa();
                    let c_e = |t: &str| b.s.nodi.iter().any(|n| n.nome.starts_with(t));
                    assert!(c_e(si) && !c_e(no), "{s:?} {l}: {si}");
                }
            }
        }
    }

    /// I nomi delle schede della Home cominciano sulla stessa linea, a ogni misura e in ogni lingua.
    #[test]
    fn i_nomi_della_home_stanno_in_colonna() {
        for lingua in ["it", "de", "fr"] {
            for (l, a) in [(880f32, 600f32), (1000., 640.), (1080., 720.), (1400., 900.), (1920., 1040.)] {
                let mut b = Banco::nuovo(l, a, 1.);
                b.app.sezione = Sezione::Home;
                b.app.luci.tastiera = Some(tastiera_di_prova());
                crate::lingue::scegli(lingua);
                b.posa();
                let x = |n: &str| b.s.nodi.iter().find(|q| q.nome == n).unwrap().r.x;
                assert!((x("PRO X SUPERLIGHT 2") - x("ROG FALCHION ACE")).abs() < 2., "{lingua} {l}x{a}");
            }
        }
        crate::lingue::scegli("it");
    }

    /// Un valore salvato è pieno solo quando il mouse lo sta usando davvero; prima si legge che è in attesa.
    #[test]
    fn un_valore_salvato_e_pieno_solo_se_confermato() {
        let mut b = banco(Sezione::Profili);
        b.app.q.profili = vec![crate::bozze::Profilo { name: "Gioco".into(), dpi: 1600, rate: 5, lod: 1, automatic: false, device_id: "superlight2:PROVA".into(), levels: None, wired: None }];
        mouse(&mut b).sessione = Some(Sessione { dpi: 1600, frequenza: 5, lod: 2 });
        mouse(&mut b).fase = Fase::InAttesa;
        b.posa();
        let k = idn("applica", 0);
        let nota = |b: &Banco| b.s.nodo(k).unwrap().valore.clone().unwrap();
        assert!(nota(&b).contains("In attesa") && b.s.valore(k ^ 4) == 0., "{}", nota(&b));
        (mouse(&mut b).letto.x, mouse(&mut b).letto.y) = (1600, 1600);
        mouse(&mut b).sessione = None;
        b.posa();
        assert!(!nota(&b).contains("In attesa") && b.s.valore(k ^ 4) == 1.);
    }

    /// Con G HUB aperto il motivo dell'attesa si legge in Sensibilità, a ogni misura.
    #[test]
    fn l_attesa_di_ghub_si_legge_in_sensibilita() {
        for (l, a) in [(1280., 800.), (1080., 720.), (880., 600.)] {
            let mut b = Banco::nuovo(l, a, 1.);
            b.app.sezione = Sezione::Sensibilita;
            b.app.q.ghub = true;
            mouse(&mut b).sessione = Some(Sessione { dpi: 1600, frequenza: 5, lod: 2 });
            mouse(&mut b).fase = Fase::AttesaGhub;
            b.posa();
            assert!(b.s.nodi.iter().any(|n| n.id != id("avviso") && n.ruolo == Ruolo::Stato && n.nome.contains("G HUB") && n.r.y > 60.), "{l}x{a}");
        }
    }

    /// "Riprova" rimanda la scelta che la tastiera non ha preso; senza una scelta fallita rilegge.
    #[test]
    fn riprova_rifa_cio_che_non_e_riuscito() {
        use crate::luci::Lavoro;
        for fallito in [Some(Lavoro::Profilo(3)), Some(Lavoro::Salva), None] {
            let mut b = banco(Sezione::Tastiera);
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = Sezione::Tastiera;
            b.app.luci.errore = Some("noAck".into());
            b.app.luci.fallito = fallito.clone();
            b.posa();
            b.app.effetti.clear();
            b.clic(id("riprova tastiera"));
            assert_eq!(b.app.effetti.first(), Some(&Effetto::Luci(fallito.unwrap_or(Lavoro::Leggi))));
        }
    }

    /// I tasti hanno il nome che c'è scritto sulla tastiera di chi legge.
    #[test]
    fn i_tasti_si_chiamano_come_sulla_tastiera_di_ognuno() {
        let nome = |v| crate::macro_vista::nome_tasto(&passo(Tipo::TastoGiu, v));
        for (l, canc, su, ctrl) in [("it", "Canc", "Pag↑", "Ctrl S"), ("en", "Del", "PgUp", "Ctrl L"), ("de", "Entf", "Bild↑", "Strg L"), ("fr", "Suppr", "Page↑", "Ctrl G"), ("ro", "Del", "PgUp", "Ctrl S")] {
            crate::lingue::scegli(l);
            assert_eq!((nome(46).as_str(), nome(33).as_str(), nome(162).as_str()), (canc, su, ctrl), "{l}");
        }
        crate::lingue::scegli("it");
    }

    /// Una macro sul tasto sinistro partirebbe anche ai clic per toglierla: serve sceglierlo due volte.
    #[test]
    fn il_tasto_sinistro_si_conferma() {
        let mut b = con_macro(Sezione::Macro);
        b.posa();
        let mio = b.app.mouse().unwrap().id.clone();
        b.clic(idn("assegna", 0));
        assert!(b.app.archivio.assegnata(&mio, "left").is_none() && b.app.messaggio.as_ref().unwrap().0.contains("clic sinistro"));
        assert_eq!(b.s.nodo(idn("assegna", 0)).unwrap().nome, "Sicuro? Clicca ancora");
        b.clic(idn("assegna", 0));
        assert!(b.app.archivio.assegnata(&mio, "left").is_some());
        // Passato il tempo si ricomincia, e gli altri tasti non chiedono nulla.
        let mut b = con_macro(Sezione::Macro);
        b.posa();
        b.clic(idn("assegna", 0));
        b.s.ora += 7000.;
        b.clic(idn("assegna", 0));
        assert!(b.app.archivio.assegnata(&mio, "left").is_none());
        b.clic(idn("assegna", 4));
        assert!(b.app.archivio.assegnata(&mio, "back").is_some());
    }

    /// Profili: un interruttore per la memoria, un clic usa, "Modifica" apre senza usare.
    #[test]
    fn la_memoria_integrata_si_accende_e_si_spegne() {
        let mut b = banco(Sezione::Profili);
        b.posa();
        let io = "superlight2:PROVA".to_string();
        assert!(!b.app.mouse().unwrap().a_bordo());
        b.clic(id("memoria integrata"));
        assert_eq!(comandi(&mut b), [C::UsaProfilo(io.clone(), 1)]);
        assert!(b.app.mouse().unwrap().a_bordo(), "a schermo cambia subito");
        b.clic(idn("fonte", 1));
        assert_eq!(comandi(&mut b), [C::UsaProfilo(io.clone(), 5)]);
        b.clic(idn("fonte", 1));
        assert!(comandi(&mut b).is_empty(), "quello già in uso non si riscrive");
        b.clic(id("memoria integrata"));
        assert_eq!(comandi(&mut b), [C::UsaApp(io.clone())]);
        // Modifica porta in Sensibilità senza dire al mouse di usarlo, e lì non si legge "In uso".
        b.clic(idn("modifica profilo", 0));
        assert!(comandi(&mut b).iter().all(|c| matches!(c, C::LeggiMemoria(_))));
        assert!(b.app.sezione == Sezione::Sensibilita && b.app.fonte_ora(b.app.mouse().unwrap()) == Fonte::Slot(1) && !App::fonte_in_uso(b.app.mouse().unwrap(), Fonte::Slot(1)));
        b.posa();
        b.clic(id("usa profilo"));
        assert_eq!(comandi(&mut b), [C::UsaProfilo(io, 1)]);
        b.posa();
        assert!(b.s.nodo(id("usa profilo")).is_none() && b.s.nodo(id("torna aero")).is_none(), "in uso: non c'è altro da scegliere");
    }

    #[test]
    fn valori_salvati_e_gruppi_si_usano_con_un_clic() {
        let mut b = con_macro(Sezione::Profili);
        let io = "superlight2:PROVA".to_string();
        let p = |nome: &str, dpi, automatic| crate::bozze::Profilo { name: nome.into(), dpi, rate: 5, lod: 1, automatic, device_id: io.clone(), levels: None, wired: None };
        b.app.q.profili = vec![p("Automatico", 900, true), p("Gioco", 1600, false)];
        b.posa();
        assert!(b.s.nodo(idn("applica", 0)).is_none(), "quello che Aero si tiene da sé non è una scelta");
        b.clic(idn("applica", 1));
        b.clic(id("salva profilo"));
        assert_eq!(comandi(&mut b), [C::ApplicaProfilo(io.clone(), 1), C::SalvaProfilo(io.clone(), "1230 DPI, 4000 Hz".into())]);
        b.app.effetti.clear();
        b.clic(id("nuovo software"));
        assert_eq!(b.app.archivio.doc.profiles.last().unwrap().name, "Gruppo 2");
        assert!(b.app.archivio.quante(&io) == 0 && !b.app.macro_volute(), "un gruppo nuovo è vuoto");
        b.posa();
        b.clic(idn("software", 0));
        assert!(b.app.archivio.quante(&io) == 1 && b.app.macro_volute() && b.app.effetti.contains(&Effetto::Attiva(true)));
        // Con la memoria accesa comanda il mouse: i valori non si possono applicare, e si dice perché.
        mouse(&mut b).letto.modalita = 1;
        b.posa();
        assert!(b.s.nodo(idn("applica", 1)).unwrap().spento);
    }

    /// Un gruppo si rinomina nella sua riga, si lega a un programma, si toglie e si rimette.
    #[test]
    fn un_gruppo_si_rinomina_si_lega_e_si_toglie() {
        let mut b = con_macro(Sezione::Profili);
        let io = "superlight2:PROVA".to_string();
        b.clic(id("nuovo software"));
        // Il nome proposto è già selezionato: basta scrivere.
        b.scrivi("Fortnite ");
        b.tasto(tasti::INVIO);
        let nomi = |b: &Banco| b.app.archivio.doc.profiles.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        assert_eq!(nomi(&b)[1], "Fortnite");
        assert!(b.app.rinomina.is_none());
        // Esc lascia il nome di prima.
        b.clic(idn("altro gruppo", 1));
        b.clic(idn("gruppo m", 0));
        b.scrivi("x");
        b.tasto(tasti::ESC);
        assert!(b.app.rinomina.is_none() && nomi(&b)[1] == "Fortnite");
        let gioco = crate::macros::Programma { file: "gioco.exe".into(), name: "Il gioco".into() };
        b.app.lega_programma(0., 1, Some(gioco.clone()));
        let g = |b: &Banco, i: usize| b.app.archivio.doc.profiles[i].clone();
        // Lo stesso programma non accende due gruppi: vale l'ultimo.
        b.app.lega_programma(0., 0, Some(gioco.clone()));
        assert_eq!((g(&b, 0).program, g(&b, 1).program), (Some(gioco), None));
        b.posa();
        b.clic(idn("altro gruppo", 1));
        b.clic(idn("gruppo m", 2));
        assert_eq!(nomi(&b).len(), 1, "tolto subito, senza domande");
        assert_eq!(b.app.archivio.gruppo_ora(&io), Some(&g(&b, 0).id), "ne resta sempre uno in uso");
        b.clic(id("rimetti"));
        assert_eq!((nomi(&b).len(), b.app.archivio.gruppo_ora(&io)), (2, Some(&g(&b, 1).id)));
        // L'ultimo rimasto non si toglie.
        b.app.archivio.cambia(|d| { let p = d.profiles[0].id.clone(); d.active_profiles.insert(d.profiles[0].device_id.clone(), p); d.profiles.truncate(1); }).unwrap();
        b.posa();
        b.clic(idn("altro gruppo", 0));
        assert!(b.s.nodo(idn("gruppo m", 2)).unwrap().spento);
    }

    #[test]
    fn scartare_rimette_il_mouse_com_era_e_si_annulla() {
        let mut b = banco(Sezione::Sensibilita);
        b.app.fonte = Some(Fonte::Slot(1));
        b.clic(idn("leva dpi", 4));
        assert_eq!(b.app.stato_memoria(), StatoMemoria::DaScrivere(1, true));
        b.app.effetti.clear();
        b.clic(id("scarta"));
        assert_eq!(b.app.stato_memoria(), StatoMemoria::Salvato);
        assert!(matches!(comandi(&mut b)[..], [C::Bozza(_, 1, None)]));
        b.clic(id("rimetti"));
        assert_eq!(b.app.stato_memoria(), StatoMemoria::DaScrivere(1, true));
    }

    #[test]
    fn una_macro_mai_riempita_non_resta_in_elenco() {
        let mut b = banco(Sezione::Macro);
        b.clic(id("nuova macro"));
        assert_eq!(b.app.archivio.doc.macros.len(), 1);
        b.app.vai(Sezione::Pulsanti);
        b.posa();
        assert!(b.app.archivio.doc.macros.is_empty());
        // Con un nome scelto da una persona invece resta: ci tornerà.
        b.app.vai(Sezione::Macro);
        b.clic(id("nuova macro"));
        b.scrivi(" salto");
        b.app.vai(Sezione::Pulsanti);
        b.posa();
        assert_eq!(b.app.archivio.doc.macros.len(), 1);
        // Dentro una vuota le idee pronte riempiono quella, non ne aprono un'altra.
        b.app.vai(Sezione::Macro);
        b.clic(idn("idea", 0));
        assert_eq!((b.app.archivio.doc.macros.len(), b.app.archivio.doc.macros[0].name.as_str()), (1, "Copia"));
    }

    /// Chi cerca usa le sue parole, non i nomi di Aero.
    #[test]
    fn la_ricerca_trova_tutto_con_le_parole_di_chi_cerca() {
        use crate::comandi::Cmd;
        let mut b = banco(Sezione::Home);
        b.app.luci.tastiera = Some(tastiera_di_prova());
        let primo = |b: &Banco, q: &str| b.app.comandi(q).into_iter().map(|v| v.cmd).collect::<Vec<_>>();
        for (q, atteso) in [
            ("velocità puntatore", Cmd::Vai(Sezione::Sensibilita)), ("rgb", Cmd::Luci(0)), ("blocca tasto windows", Cmd::Luci(1)), ("ram", Cmd::Luci(2)), ("pioggia", Cmd::Effetto(9)),
            ("tema", Cmd::Pagina(0)), ("aggiornamenti", Cmd::Pagina(2)), ("armoury", Cmd::Trasferisci), ("disposizione", Cmd::Disposizione), ("memoria integrata", Cmd::Vai(Sezione::Profili)),
            ("velocita puntatore", Cmd::Vai(Sezione::Sensibilita)), ("sensibilita", Cmd::Vai(Sezione::Sensibilita)),
        ] {
            assert!(primo(&b, q).contains(&atteso), "{q}: {:?}", primo(&b, q));
        }
        // Vince il nome che si legge adesso: di sera "ice" non deve scegliere Midnight.
        let ice = |b: &Banco| b.app.comandi("ice")[0].nome.clone();
        b.tema = 0;
        b.posa();
        assert_eq!(ice(&b), "Black Ice");
        b.tema = 1;
        b.posa();
        assert_eq!(ice(&b), "Ice");
        b.tema = 0;
        b.posa();
        // Invio senza aver scritto nulla non porta da nessuna parte.
        b.evento(Evento::Tasto(Tasto { vk: u16::from(b'K'), ctrl: true, maiusc: false, alt: false }));
        b.tasto(tasti::INVIO);
        assert!(b.app.sezione == Sezione::Home && b.app.menu.is_some());
        b.scrivi("pioggia");
        b.tasto(tasti::INVIO);
        assert_eq!((b.app.sezione, b.app.quadro_luci.effetto), (Sezione::Tastiera, 9));
    }

    #[test]
    fn stati_della_memoria_uno_per_volta() {
        let mut b = banco(Sezione::Sensibilita);
        b.app.fonte = Some(Fonte::Slot(1));
        for (s, atteso) in [
            (Scrittura::InCorso(1), StatoMemoria::InScrittura), (Scrittura::Verificata(1), StatoMemoria::Salvato), (Scrittura::Inviata(1), StatoMemoria::Inviato),
            (Scrittura::Fallita(1, "nonConfermata".into()), StatoMemoria::Fallita("nonConfermata".into())),
        ] {
            mouse(&mut b).scrittura = s;
            assert_eq!(b.app.stato_memoria(), atteso);
        }
        mouse(&mut b).scrittura = Scrittura::InCorso(1);
        b.posa();
        // Durante la scrittura i comandi sono bloccati.
        assert!(b.s.nodi.iter().filter(|n| n.nome.starts_with("Livello ")).all(|n| n.spento));
        mouse(&mut b).scrittura = Scrittura::Nessuna;
        mouse(&mut b).errore_memoria = Some("integrita".into());
        assert_eq!(b.app.stato_memoria(), StatoMemoria::Ignota);
        b.app.fonte = Some(Fonte::App);
        assert_eq!(b.app.stato_memoria(), StatoMemoria::SoloAero);
    }

    #[test]
    fn pulsanti_ricerca_assegna_e_ripristina() {
        let mut b = banco(Sezione::Pulsanti);
        b.clic(id("forward"));
        assert_eq!(b.s.fuoco, Some(id("cerca azione")));
        b.scrivi("copi");
        b.tasto(tasti::INVIO);
        let mio = "superlight2:PROVA";
        assert_eq!(b.app.archivio.assegnata(mio, "forward").unwrap().action_key.as_deref(), Some("copy"));
        assert!(b.app.effetti.contains(&Effetto::Attiva(true)) && b.app.menu.is_none());
        assert_eq!(b.s.nodo(id("forward")).unwrap().valore.as_deref(), Some("Copia"));
        // Tutto da tastiera: menu, categoria, indietro, originale.
        b.s.fuoco = Some(id("forward"));
        b.tasto(tasti::INVIO);
        for _ in 0..3 {
            b.tasto(tasti::GIU);
        }
        assert_eq!(b.s.fuoco, Some(id("tastiera")));
        b.tasto(tasti::INVIO);
        assert!(matches!(&b.app.menu, Some((Menu::Pulsante { pagina: Some("tastiera"), .. }, _))));
        b.tasto(tasti::SINISTRA);
        assert!(matches!(&b.app.menu, Some((Menu::Pulsante { pagina: None, .. }, _))));
        b.clic(id("azione originale"));
        assert!(b.app.archivio.assegnata(mio, "forward").is_none());
        // Esc chiude e riporta il focus sul tasto.
        b.s.fuoco = Some(id("back"));
        b.tasto(tasti::SPAZIO);
        b.tasto(tasti::ESC);
        assert_eq!((b.app.menu.is_none(), b.s.fuoco), (true, Some(id("back"))));
    }

    fn ctrl(b: &mut Banco, c: char) {
        b.evento(Evento::Tasto(Tasto { vk: c as u16, ctrl: true, maiusc: false, alt: false }));
        b.posa();
    }

    #[test]
    fn comandi_rapidi_da_tastiera() {
        let mut b = banco(Sezione::Pulsanti);
        ctrl(&mut b, 'K');
        assert_eq!(b.s.fuoco, Some(id("cerca comando")));
        b.scrivi("2000");
        b.tasto(tasti::INVIO);
        assert!(b.app.menu.is_none());
        assert!(matches!(comandi(&mut b).last(), Some(C::Sessione(_, s)) if s.frequenza == 4), "2000 Hz");
        // Anche per nome del gruppo, in qualunque ordine, e con le frecce.
        ctrl(&mut b, 'K');
        b.scrivi("ice stile");
        assert_eq!(b.app.comandi("ice stile").len(), 2);
        b.tasto(tasti::GIU);
        b.tasto(tasti::GIU);
        b.tasto(tasti::INVIO);
        assert!(matches!(b.app.effetti.last(), Some(Effetto::Preferenze(p)) if p.edition == "BlackIce"));
        // La stessa scorciatoia chiude; Ctrl+numero cambia pagina, ma non sotto un menu aperto.
        ctrl(&mut b, 'K');
        ctrl(&mut b, '3');
        assert_eq!(b.app.sezione, Sezione::Pulsanti);
        ctrl(&mut b, 'K');
        assert!(b.app.menu.is_none());
        for (c, s) in [('1', Sezione::Info), ('2', Sezione::Home), ('3', Sezione::Impostazioni), ('4', Sezione::Pulsanti), ('5', Sezione::Sensibilita), ('6', Sezione::Macro)] {
            ctrl(&mut b, c);
            assert_eq!(b.app.sezione, s);
        }
        // Con Ctrl premuto si vedono i numeri, al rilascio tornano le icone.
        b.evento(Evento::Tasto(Tasto { vk: tasti::CTRL, ctrl: true, maiusc: false, alt: false }));
        assert!(b.app.ctrl);
        b.evento(Evento::Rilascio(Tasto { vk: tasti::CTRL, ctrl: false, maiusc: false, alt: false }));
        assert!(!b.app.ctrl);
        // Durante una registrazione Ctrl+K è un tasto della macro, non un comando.
        ctrl(&mut b, 'N');
        assert_eq!((b.app.sezione, b.app.archivio.doc.macros.len()), (Sezione::Macro, 1));
        b.clic(id("registra"));
        ctrl(&mut b, 'K');
        assert!(b.app.menu.is_none() && b.app.bozza_macro.as_ref().unwrap().events.iter().any(|p| p.value == 'K' as i32));
    }

    #[test]
    fn togliere_una_macro_si_annulla() {
        let mut b = banco(Sezione::Macro);
        for _ in 0..2 {
            b.clic(id("nuova macro"));
            b.clic(id("aggiungi"));
            b.clic(idn("aggiungi", 1));
        }
        b.clic(idn("macro", 0));
        b.clic(idn("assegna", 4));
        let prima = b.app.archivio.doc.clone();
        b.clic(id("altro macro"));
        b.clic(idn("macro m", 5));
        assert_eq!(b.app.archivio.doc.macros.len(), 1, "subito, senza domande");
        assert!(b.app.archivio.doc.bindings.is_empty());
        b.clic(id("rimetti"));
        assert_eq!((&b.app.archivio.doc.macros, &b.app.archivio.doc.bindings), (&prima.macros, &prima.bindings));
        // Dopo qualche secondo l'avviso se ne va e la macro resta tolta.
        b.clic(id("altro macro"));
        b.clic(idn("macro m", 5));
        b.punta(5., 300.);
        b.s.ora += 8000.;
        b.posa();
        assert!(b.app.tolto.is_none() && b.s.nodo(id("rimetti")).is_none() && b.app.archivio.doc.macros.len() == 1);
    }

    #[test]
    fn un_doppio_clic_vale_una_volta() {
        let mut b = banco(Sezione::Macro);
        let r = b.s.nodo(id("nuova macro")).unwrap().r;
        b.punta(r.cx(), r.cy());
        for doppio in [false, true] {
            b.evento(Evento::Giu(1, doppio));
            b.evento(Evento::Su(1));
        }
        assert_eq!(b.app.archivio.doc.macros.len(), 1);
    }

    #[test]
    fn le_animazioni_si_interrompono_senza_salti() {
        let mut b = banco(Sezione::Pulsanti);
        b.app.sezione = Sezione::Macro;
        b.posa();
        b.clic(id("nuova macro"));
        b.clic(id("altro macro"));
        b.s.ora += 1000.;
        b.evento(Evento::Tasto(Tasto { vk: tasti::ESC, ctrl: false, maiusc: false, alt: false }));
        b.s.ora += 40.;
        b.evento(Evento::Nessuno);
        let uscita = b.s.valore(id("menu esce"));
        assert!((0.05..0.95).contains(&uscita), "{uscita}");
        // Riaperto a metà uscita: riparte da lì, non da zero.
        let r = b.s.nodo(id("altro macro")).unwrap().r;
        b.punta(r.cx(), r.cy());
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        let entra = b.s.valore(id("menu apre"));
        assert!((entra - uscita).abs() < 0.12, "{uscita} poi {entra}");
        // E chiuso a metà entrata svanisce da quel punto.
        b.s.ora += 20.;
        b.evento(Evento::Tasto(Tasto { vk: tasti::ESC, ctrl: false, maiusc: false, alt: false }));
        assert!(b.s.valore(id("menu esce")) < 0.99);
    }

    /// Riusare ciò che è già disegnato non deve cambiare niente: stessa immagine, pixel per pixel.
    #[test]
    fn le_scorte_non_cambiano_un_pixel() {
        let _turno = Turno::prendi();
        let (mut peggio, mut spigoli) = (0, 0);
        for (i, s) in [Sezione::Home, Sezione::Sensibilita, Sezione::Impostazioni, Sezione::Tastiera, Sezione::Macro].into_iter().enumerate() {
            for (n, (scala, edizione, scuro)) in [(1., "Custom", true), (1.3333, "Rose", false), (1.25, "BlackIce", true)].into_iter().enumerate() {
                let foto = |senza: bool| {
                    let mut b = Banco::nuovo(1280., 760., scala);
                    // Una volta su tre anche con l'aspetto realistico, che ha le sue scorte.
                    b.app.pref.real_images = n == 2;
                    b.app.luci.tastiera = Some(super::tastiera_di_prova());
                    b.app.sezione = s;
                    b.app.adotta_luci();
                    b.tema = TEMI.iter().position(|t| t.edizione == if edizione == "Custom" { "Carbon" } else { edizione } && t.scuro == scuro).unwrap();
                    b.app.pref.edition = edizione.into();
                    b.t.senza_scorte = senza;
                    b.t.deriva = if (i + n) % 2 == 0 { 0. } else { 7.3 };
                    b.posa();
                    b.posa();
                    let (largo, _, px) = b.t.pixel().unwrap();
                    (largo as usize, px)
                };
                let ((largo, a), (_, b)) = (foto(true), foto(false));
                let d = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
                let quanti = a.iter().zip(&b).filter(|(x, y)| x.abs_diff(**y) > 2).count();
                // Dove stanno le differenze, per trovarne la causa senza indovinare.
                let dove = a.iter().zip(&b).enumerate().filter(|(_, (x, y))| x.abs_diff(**y) > 2).map(|(i, _)| ((i / 4) % largo, (i / 4) / largo));
                let riquadro = dove.fold(None, |r: Option<[usize; 4]>, (x, y)| Some(r.map_or([x, y, x, y], |r| [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)])));
                println!("{s:?} {edizione} {scala}: massimo {d}, oltre due livelli {quanti}, in {riquadro:?}");
                if quanti > 60 && std::env::var_os("AERO_DUMP").is_some() {
                    let alto = (a.len() / 4 / largo) as u32;
                    let _ = crate::gfx::salva_png(Path::new("target/solo/scorte-senza.png"), largo as u32, alto, &a);
                    let _ = crate::gfx::salva_png(Path::new("target/solo/scorte-con.png"), largo as u32, alto, &b);
                }
                peggio = peggio.max(d);
                spigoli = spigoli.max(quanti);
            }
        }
        // Uno o due livelli sono arrotondamento; di più solo in qualche pixel sul bordo delle forme e dei disegni,
        // che ora sono più netti di prima: lo stesso centesimo di pixel vale qualche livello in più.
        assert!(peggio <= 16 && spigoli <= 24, "{spigoli} valori cambiano fino a {peggio} livelli su 255");
    }

    /// Il nome si scrive solo nello stile personale, e compare subito in basso a sinistra.
    #[test]
    fn il_nome_dello_stile_si_vede_mentre_si_scrive() {
        let mut b = Banco::nuovo(1440., 900., 1.);
        b.app.sezione = Sezione::Impostazioni;
        b.app.pref.edition = "Rose".into();
        b.posa();
        assert!(b.s.nodo(id("nome stile")).is_none());
        b.app.pref.edition = "Custom".into();
        b.clic(id("nome stile"));
        for c in "Notte viola".chars() {
            b.evento(Evento::Carattere(c));
        }
        b.posa();
        assert_eq!(b.app.pref.custom_name, "Notte viola");
        assert!(b.s.nodi.iter().any(|n| n.nome == "Notte viola" && n.r.y > 840. && n.r.x < 200.));
        assert!(b.app.effetti.iter().any(|e| matches!(e, crate::app::Effetto::Preferenze(p) if p.custom_name == "Notte viola")));
    }

    /// Nella Home la tastiera piccola mostra l'effetto vero che gira, non un fermo immagine.
    #[test]
    fn la_tastiera_nella_home_si_muove() {
        let _turno = Turno::prendi();
        let mut b = Banco::nuovo(1280., 760., 1.);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.adotta_luci();
        (b.app.quadro_luci.effetto, b.app.quadro_luci.casuale, b.app.quadro_luci.luce, b.app.quadro_luci.toccata) = (7, false, 100, true);
        b.posa();
        assert!(b.app.anima_pagina, "la Home chiede di ridisegnarsi");
        let (x, y, u) = b.app.casa_tastiera;
        let foto = |b: &mut Banco| {
            let (l, _, p) = b.t.pixel().unwrap();
            let i = ((y + 0.5 * u) as usize * l as usize + (x + 8. * u) as usize) * 4;
            [p[i], p[i + 1], p[i + 2]]
        };
        let mut visti = std::collections::HashSet::new();
        for _ in 0..40 {
            b.s.ora += 100.;
            b.evento(Evento::Nessuno);
            visti.insert(foto(&mut b));
        }
        assert!(visti.len() > 3, "la fila in alto si accende e si spegne: {}", visti.len());
        // Con un colore fisso invece resta ferma e non consuma.
        b.app.quadro_luci.effetto = 0;
        b.posa();
        assert!(!b.app.anima_pagina);
    }

    /// Per guardare qualche scena senza ricompilare tutto: AERO_SOLO=nome,nome.
    #[test]
    #[ignore = "salva immagini da guardare"]
    fn guarda_le_scene() {
        let quali = std::env::var("AERO_SOLO").unwrap();
        esegui(Path::new("target/solo"), Some(&quali));
    }

    /// 6 e 7 insieme: ballano, uno su e l'altro giù, poi tutto torna identico. Uno solo, o con le animazioni ridotte, niente.
    #[test]
    fn sei_e_sette_ballano() {
        let (sei, sette) = (0x07, 0x08);
        for foto in [false, true] {
            let mut b = Banco::nuovo(1240., 780., 1.);
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            (b.app.sezione, b.app.scheda_t) = (Sezione::Tastiera, 1);
            b.app.pref.real_images = foto;
            if foto && std::env::var("AERO_SOLO").is_err() { continue }
            b.app.adotta_luci();
            b.posa();
            let prima = b.t.pixel().unwrap();
            b.app.tasto_fisico(sei, true, b.s.ora);
            assert_eq!(b.app.sei_sette.1, -1e9, "uno solo non basta");
            b.app.tasto_fisico(sette, true, b.s.ora);
            b.app.tasto_fisico(sei, false, b.s.ora);
            b.app.tasto_fisico(sette, false, b.s.ora);
            let (da, a) = b.app.sei_sette;
            assert!(a > da);
            b.s.ora = da + 775.;
            b.app.tocchi.clear();
            b.evento(Evento::Nessuno);
            assert!(b.app.anima_pagina && b.t.pixel().unwrap() != prima);
            if std::env::var("AERO_SOLO").is_ok() { b.t.salva_png(Path::new(&format!("target/solo/67-{foto}.png"))).unwrap(); }
            b.s.ora = a + 1.;
            b.posa();
            assert!(!b.app.anima_pagina && b.t.pixel().unwrap() == prima, "tutto come prima");
            b.app.sei_sette = (b.s.ora, b.s.ora + 3000.);
            b.s.riduci = true;
            b.evento(Evento::Nessuno);
            assert!(!b.app.anima_pagina);
        }
    }

    /// Il profilo si cambia dall'alto anche coi nomi lunghi portati da Armoury Crate: si accorciano, non fanno sparire il comando.
    #[test]
    fn i_nomi_dei_profili_stanno_in_alto() {
        let nomi = [(1, "ICE CRYSTAL WHITE"), (3, "NIGHT PURPLE"), (4, "W".repeat(24).as_str()), (6, "neon e viola")].map(|(n, s)| (n, s.to_string()));
        for (l, a) in [(880f32, 600f32), (1080., 720.), (1920., 1040.)] {
            let z = crate::finestra::zoom(l, a);
            let mut b = Banco::nuovo(l / z, a / z, 1.);
            b.t.dimensiona(l as u32, a as u32, z).unwrap();
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            (b.app.sezione, b.app.scheda_t) = (Sezione::Tastiera, 1);
            let c_e = |b: &Banco| b.s.nodi.iter().any(|n| n.id == id("isola profilo"));
            b.posa();
            let prima = c_e(&b);
            crate::tastiera_vista::NOMI_PROFILI.set(nomi.clone().into());
            b.posa();
            let dopo = c_e(&b);
            if std::env::var("AERO_SOLO").is_ok() {
                b.t.salva_png(Path::new(&format!("target/solo/nomi-{l}.png"))).unwrap();
            }
            let difetti = controlla(&b.s, &b.t);
            crate::tastiera_vista::NOMI_PROFILI.set(Default::default());
            assert!(!prima || dopo, "a {l} il menu dei profili è sparito");
            println!("{l}: {prima} {dopo} {difetti:?}");
        }
    }

    /// Fn e le frecce: quarti di luminosità, giro degli effetti, e mai durante una presa di Aura.
    #[test]
    fn fn_e_le_frecce_cambiano_luce_ed_effetto() {
        use crate::falchion::Shortcut::{Brightness, Effect};
        use crate::luci::Lavoro;
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.adotta_luci();
        let chiesta = |b: &mut Banco| std::mem::take(&mut b.app.effetti).into_iter().filter_map(|e| if let Effetto::Luci(Lavoro::Imposta { quadro, .. }) = e { Some((quadro.effect, quadro.brightness)) } else { None }).collect::<Vec<_>>();
        let stat = |l: u8| vec![("static".to_string(), l)];
        // Da sessanta si va ai quarti vicini, poi fino ai due estremi.
        for (d, luce) in [(1, Some(75)), (1, Some(100)), (1, None), (-1, Some(75)), (-1, Some(50)), (-1, Some(25)), (-1, Some(0)), (-1, None), (1, Some(25))] {
            b.app.freccia_con_fn(Brightness(d));
            assert_eq!(chiesta(&mut b), luce.map_or(vec![], stat), "{d}");
        }
        b.app.freccia_con_fn(Effect(1));
        assert_eq!(chiesta(&mut b)[0].0, "breathing");
        b.app.freccia_con_fn(Effect(-1));
        b.app.freccia_con_fn(Effect(-1));
        assert_eq!(chiesta(&mut b).last().unwrap().0, "rainDrop", "prima del primo viene l'ultimo");
        b.app.luci.in_corso = Some(Lavoro::Imposta { quadro: b.app.quadro_luci.quadro(), presa: true, tutti: false });
        b.app.freccia_con_fn(Effect(1));
        assert!(chiesta(&mut b).is_empty());
        b.app.luci.in_corso = None;
        b.app.luci.tastiera = None;
        b.app.freccia_con_fn(Brightness(1));
        assert!(chiesta(&mut b).is_empty());
    }

    /// L'avviso della Home: un clic solo, a qualunque punto sia lo scaricamento.
    #[test]
    fn un_clic_sull_avviso_aggiorna() {
        use crate::aggiorna::{Lavoro, Stato};
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.sezione = Sezione::Home;
        b.posa();
        assert!(b.s.nodo(id("versione nuova")).is_none(), "senza una versione nuova non c'è");
        for (quale, subito) in [(0u8, true), (1, true), (2, false)] {
            b.app.aggiornamento = Stato::finta(quale);
            b.app.aggiorna_subito = false;
            b.app.effetti.clear();
            b.clic(id("versione nuova"));
            assert_eq!(b.app.aggiorna_subito, subito);
            let chiesto: Vec<_> = b.app.effetti.iter().filter_map(|e| if let Effetto::Aggiorna(l) = e { Some(l.clone()) } else { None }).collect();
            match quale {
                0 => assert!(matches!(chiesto[..], [Lavoro::Scarica(_)])),
                1 => assert!(chiesto.is_empty(), "sta già scaricando"),
                _ => assert!(matches!(chiesto[..], [Lavoro::Riavvia])),
            }
        }
    }

    /// Le novità si vedono una volta: chiuse, la versione resta scritta e sotto si torna a lavorare.
    #[test]
    fn le_novita_si_leggono_una_volta() {
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.sezione = Sezione::Impostazioni;
        b.app.novita = true;
        b.posa();
        // Sotto non si tocca niente finché sono aperte.
        let sotto = b.s.nodo(id("scheda imp") ^ ((2 + 7) << 8)).map(|n| n.r).unwrap();
        b.punta(sotto.cx(), sotto.cy());
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        assert_eq!((b.app.pagina_imp, b.app.novita), (0, true));
        b.clic(id("novita fatto"));
        assert!(!b.app.novita);
        let scritta = b.app.effetti.iter().any(|e| matches!(e, Effetto::Preferenze(p) if p.seen_version == crate::novita::DI));
        assert!(scritta);
        b.posa();
        assert!(b.s.nodo(id("novita fatto")).is_none());
        // Si ritrovano dalle impostazioni, e si chiudono con Esc.
        b.app.pagina_imp = 2;
        b.posa();
        b.s.nodo(id("apri novita")).expect("il tasto delle novità");
        b.app.novita = true;
        b.posa();
        b.tasto(tasti::ESC);
        assert!(!b.app.novita);
    }

    /// Gli interruttori nuovi chiedono proprio quello che c'è scritto accanto, e una volta sola.
    #[test]
    fn bhop_ventole_e_programmi_chiedono_il_giusto() {
        use crate::{sistema::Programma, ventole::Lavoro};
        let chiesti = |b: &mut Banco| std::mem::take(&mut b.app.effetti);
        // BHOP: si accende coi millisecondi che mostra, si regola, si spegne.
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.sezione = Sezione::Sensibilita;
        b.clic(id("bhop"));
        assert!(matches!(chiesti(&mut b)[..], [Effetto::Mouse(crate::motore::Comando::Bhop(_, 300))]));
        b.s.fuoco = Some(id("bhop tempo"));
        b.evento(Evento::Tasto(Tasto { vk: tasti::DESTRA, ctrl: false, maiusc: false, alt: false }));
        assert!(matches!(chiesti(&mut b)[..], [Effetto::Mouse(crate::motore::Comando::Bhop(_, 400))]));
        b.clic(id("bhop"));
        assert!(matches!(chiesti(&mut b)[..], [Effetto::Mouse(crate::motore::Comando::Bhop(_, 0))]));
        // Chi non ce l'ha non lo vede, e nemmeno chi sta usando la memoria del mouse.
        b.app.q.mouse[0].ha_bhop = false;
        b.posa();
        assert!(b.s.nodo(id("bhop")).is_none());
        // Gli altri programmi: uno libero si blocca, uno bloccato si rimette com'era; intanto non se ne chiede un altro.
        for (i, p, si) in [(0, Programma::Ghub, true), (1, Programma::Armoury, false)] {
            let mut b = Banco::nuovo(1240., 1400., 1.);
            (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 2);
            b.clic(idn("blocca", i));
            assert!(matches!(chiesti(&mut b)[..], [Effetto::Blocca(q, v)] if q == p && v == si));
            b.clic(idn("blocca", 1 - i));
            assert!(chiesti(&mut b).is_empty());
        }
        // Le ventole: dalla Home alla pagina, il permesso, poi chi decide.
        let v = |tipo, nostra| crate::ventole::Ventola { tipo, profilo: "STANDARD".into(), curva: Some(crate::ventole::curva_da(40)), nostra };
        let pronte = || crate::ventole::Quadro { aperta: true, ventole: vec![v(0, true), v(1, false), v(2, true)], ..Default::default() };
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.sezione = Sezione::Home;
        b.posa();
        assert!(b.s.nodo(id("apri scheda")).is_none(), "senza una scheda ASUS non c'è niente da aprire");
        b.app.scheda = Some(crate::scheda_madre::Scheda { nome: "PRIME Z370-P".into(), bios: "BIOS 3004".into() });
        b.clic(id("apri scheda"));
        assert_eq!(b.app.sezione, Sezione::Scheda);
        chiesti(&mut b);
        b.clic(id("apri ventole"));
        assert!(matches!(chiesti(&mut b)[..], [Effetto::Ventole(Lavoro::Apri)]));
        let lavori = |b: &mut Banco| std::mem::take(&mut b.app.effetti).into_iter().filter_map(|e| if let Effetto::Ventole(l) = e { Some(l) } else { None }).collect::<Vec<_>>();
        b.app.ventole = pronte();
        b.clic(id("modo ventola") ^ (7 << 8));
        assert_eq!(lavori(&mut b), [Lavoro::Rimetti(0)]);
        b.app.ventole = pronte();
        b.clic(id("modo ventola") ^ ((2 + 7) << 8));
        assert_eq!(lavori(&mut b), [Lavoro::Metti(0, crate::ventole::fissa(0, 67))]);
        // Trascinare un punto: segue la mano, e alla scheda si parla una volta sola, quando la si lascia.
        b.app.ventole = pronte();
        b.posa();
        let r = b.s.nodo(idn("punto ventola", 1)).unwrap().r;
        b.punta(r.cx() + 4., r.cy() - 3.);
        b.evento(Evento::Giu(1, false));
        for p in 1..=10 {
            b.punta(r.cx() + 4. + 5. * p as f32, r.cy() - 3. - 4. * p as f32);
        }
        assert!(lavori(&mut b).is_empty());
        let c = b.app.curva_mano.unwrap().2;
        b.evento(Evento::Su(1));
        assert_eq!(lavori(&mut b), [Lavoro::Metti(0, c)]);
        assert!(c[2] > 60 && c[3] > 67 && crate::ventole::sicura(0, &c), "{c:?}");
        // Dalla tastiera, e scrivendo il numero.
        b.app.ventole = pronte();
        b.posa();
        b.s.fuoco = Some(idn("punto ventola", 0));
        b.tasto(tasti::GIU);
        assert_eq!(lavori(&mut b), [Lavoro::Metti(0, [40, 39, 60, 67, 75, 100])]);
        b.app.ventole = pronte();
        b.clic(id("copia ventole"));
        assert_eq!(lavori(&mut b), [1, 2].map(|t| Lavoro::Metti(t, crate::ventole::curva_da(40))));
    }

    /// La rotella sopra la foto vera del G502, ferma e mentre gira: si guarda con gli occhi, serve la foto di G HUB.
    #[test]
    #[ignore = "salva immagini da guardare"]
    fn guarda_la_rotella_sulla_foto() {
        for gira in [false, true] {
            let mut b = Banco::nuovo(1240., 780., 1.);
            (b.app.pref.real_images, b.app.senza_foto) = (true, false);
            come_modello(&mut b.app.q.mouse[0], "g502");
            b.app.cartelle_foto = vec![foto_di_qui()];
            b.app.sezione = Sezione::Pulsanti;
            b.posa();
            assert!(b.app.foto_mouse("g502").is_some());
            if gira {
                b.evento(Evento::Rotella(1., false));
                for _ in 0..4 {
                    b.s.ora += 16.;
                    b.evento(Evento::Nessuno);
                }
            }
            b.t.salva_png(Path::new(&format!("target/solo/ruota-{gira}.png"))).unwrap();
        }
    }

    /// La rotella disegnata gira come quella vera: su porta in su le scanalature, giù le porta in giù, e poi si ferma.
    #[test]
    fn la_rotella_gira_nel_verso_giusto() {
        for (modello, vero, righe) in [("superlight2", false, 16.5..33.), ("superlight2", true, 17.5..32.), ("g305", false, 15.5..32.), ("g305", true, 16.5..31.5), ("g502", false, 24.5..38.5), ("g502", true, 24.5..38.5)] {
            let mut b = Banco::nuovo(1240., 780., 1.);
            b.app.pref.real_images = vero;
            b.app.q.mouse[0].tinta = crate::mouse::Tinta::Nero;
            if modello != "superlight2" {
                come_modello(&mut b.app.q.mouse[0], modello);
            }
            b.app.sezione = Sezione::Pulsanti;
            b.posa();
            b.punta(8., 400.);
            b.posa();
            let (l, a) = b.t.misure();
            let (s, y0) = b.app.scala_mouse(a);
            // Una colonna sola, appena a lato del centro: lì dentro c'è soltanto la rotella.
            let colonna = |b: &mut Banco| -> Vec<f32> {
                let (largo, _, px) = b.t.pixel().unwrap();
                let x = (l / 2. + 1.6 * s).round() as usize;
                ((y0 + righe.start * s) as usize..(y0 + righe.end * s) as usize).map(|y| (0..3).map(|c| f32::from(px[(y * largo as usize + x) * 4 + c])).sum()).collect()
            };
            // Di quanto si è spostato il disegno: lo spostamento che li fa somigliare di più.
            let scarto = |p: &[f32], d: &[f32]| (-6i32..=6).map(|k| {
                let coppie: Vec<f32> = (8..p.len() as i32 - 8).map(|i| (p[i as usize] - d[(i + k) as usize]).abs()).collect();
                (k, coppie.iter().sum::<f32>() / coppie.len() as f32)
            }).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
            let fermo = colonna(&mut b);
            for (verso, nome) in [(1f32, "su"), (-1., "giù")] {
                b.app.scatti_rotella += 0.3 * verso;
                for _ in 0..90 {
                    b.s.ora += 16.;
                    b.evento(Evento::Nessuno);
                }
                let mosso = colonna(&mut b);
                let k = scarto(&fermo, &mosso);
                assert!(k as f32 * verso < 0., "{modello}, realistico {vero}: {nome} sposta le scanalature di {k} punti");
                b.app.scatti_rotella -= 0.3 * verso;
                for _ in 0..90 {
                    b.s.ora += 16.;
                    b.evento(Evento::Nessuno);
                }
            }
            // E uno scatto vero arriva fin qui col suo verso.
            b.evento(Evento::Rotella(1., false));
            assert_eq!(b.app.scatti_rotella.round(), 1.);
            b.evento(Evento::Rotella(-2., false));
            assert_eq!(b.app.scatti_rotella.round(), -1.);
        }
    }

    /// Quando il mouse si posa nella sua pagina niente compare di scatto: numeri e punti arrivano con lui.
    #[test]
    fn il_mouse_si_posa_senza_scatti() {
        for reale in [false, true] {
            let mut b = Banco::nuovo(1240., 780., 1.);
            b.app.pref.real_images = reale;
            b.app.sezione = Sezione::Home;
            b.posa();
            let r = b.s.nodo(idn("modifica", 0)).unwrap().r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Giu(1, false));
            b.evento(Evento::Su(1));
            b.punta(4., 300.);
            assert_eq!(b.app.sezione, Sezione::Pulsanti);
            let (l, a) = b.t.misure();
            let (s, y0) = b.app.scala_mouse(a);
            // Il palmo, dove stanno il DPI e la batteria.
            let (x0, x1, su, giu) = ((l / 2. - 70.) as usize, (l / 2. + 70.) as usize, (y0 + 88.8 * s - 6.) as usize, (y0 + 88.8 * s + 62.) as usize);
            let (mut prima, mut peggio, mut posato) = (None::<Vec<u8>>, 0u8, false);
            for _ in 0..150 {
                b.s.ora += 16.;
                b.evento(Evento::Nessuno);
                let (largo, _, px) = b.t.pixel().unwrap();
                if b.app.volo > 0.985 && let Some(p) = &prima {
                    for y in su..giu {
                        for x in x0..x1 {
                            let i = (y * largo as usize + x) * 4;
                            peggio = (0..3).map(|c| px[i + c].abs_diff(p[i + c])).fold(peggio, u8::max);
                        }
                    }
                }
                posato |= b.app.volo == 1.;
                prima = Some(px);
            }
            assert!(posato, "il mouse non è arrivato");
            assert!(peggio < 40, "all'arrivo qualcosa compare di scatto sul mouse (reale: {reale}): {peggio} livelli in un'immagine");
        }
    }

    /// Un colpo veloce sul selettore arriva più in là di dove si lascia; un trascinamento lento no.
    #[test]
    fn il_selettore_sente_lo_slancio() {
        for (passo_ms, atteso_oltre) in [(8., true), (160., false)] {
            let mut b = Banco::nuovo(1240., 780., 1.);
            (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 0);
            b.posa();
            let voci: Vec<Rett> = (0..4u64).map(|i| b.s.nodo(id("scheda imp") ^ ((i + 7) << 8)).unwrap().r).collect();
            b.punta(voci[0].cx(), voci[0].cy());
            b.evento(Evento::Giu(1, false));
            // Si lascia ancora dentro la seconda voce, vicino alla terza.
            let fine = voci[1].destra() - 6.;
            for i in 1..=8 {
                b.s.ora += passo_ms;
                b.punta(voci[0].cx() + (fine - voci[0].cx()) * i as f32 / 8., voci[0].cy());
            }
            b.evento(Evento::Su(1));
            assert_eq!(b.app.pagina_imp > 1, atteso_oltre, "passo {passo_ms} ms: pagina {}", b.app.pagina_imp);
        }
    }

    /// Un selettore vero, coi suoi posti e la sua pillola, mosso un'immagine per volta come fa la finestra.
    struct Mano(Banco, Vec<Rett>);
    impl Mano {
        fn nuova() -> Self {
            let mut b = Banco::nuovo(1240., 780., 1.);
            (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 0);
            b.posa();
            let v = (0..4u64).map(|i| b.s.nodo(id("scheda imp") ^ ((i + 7) << 8)).unwrap().r).collect();
            Self(b, v)
        }
        /// Il centro della pillola, in punti.
        fn pillola(&self) -> f32 {
            let (a, b) = (self.1[0], self.1[3]);
            a.x + self.0.s.molle[&(id("scheda imp") ^ 2)].x * (b.destra() - a.x)
        }
        fn muovi(&mut self, x: f32, y: f32, ms: f64) {
            self.0.s.ora += ms;
            self.0.punta(x, y);
        }
        fn su(&mut self) {
            self.0.evento(Evento::Su(1));
        }
    }

    /// Mentre si trascina la pillola è incollata alla mano, nel punto in cui la si è presa.
    #[test]
    fn la_pillola_sta_incollata_alla_mano() {
        let mut m = Mano::nuova();
        let (r, y) = (m.1[0], m.1[0].cy());
        // Presa di lato, non al centro: non salta sotto il puntatore.
        let da = r.cx() + 9.;
        m.muovi(da, y, 5.);
        m.0.evento(Evento::Giu(1, false));
        assert!((m.pillola() - r.cx()).abs() < 0.1, "presa e ferma non si muove");
        for i in 1..=20 {
            let x = da + i as f32 * 7.;
            m.muovi(x, y, 5.5);
            assert!((m.pillola() - (x - 9.)).abs() < 0.1, "passo {i}: pillola a {:.1}, mano a {:.1}", m.pillola(), x - 9.);
        }
    }

    /// Una sosta non dà tempo da recuperare: né prima di premere, né col tasto giù prima di muoversi, né prima di lasciare.
    #[test]
    fn dopo_una_sosta_la_pillola_non_salta() {
        // Premuta lontano dopo un minuto: si incammina, non ci si trova già.
        let mut m = Mano::nuova();
        let (qui, la, y) = (m.1[0].cx(), m.1[3].cx(), m.1[0].cy());
        m.muovi(la, y, 60_000.);
        m.0.evento(Evento::Giu(1, false));
        let primo = m.pillola() - qui;
        assert!((0. ..(la - qui) * 0.12).contains(&primo), "al primo passo ha già fatto {primo:.0} punti su {:.0}", la - qui);
        // Scelta con un clic dopo una sosta: lo stesso.
        let mut m = Mano::nuova();
        m.0.s.ora += 60_000.;
        m.0.app.pagina_imp = 3;
        m.0.evento(Evento::Nessuno);
        assert!(m.pillola() - qui < (la - qui) * 0.12);
        // Trascinata in fretta, poi ferma, poi lasciata: resta dov'è, senza lancio.
        let mut m = Mano::nuova();
        m.muovi(qui, y, 5.);
        m.0.evento(Evento::Giu(1, false));
        let fine = m.1[1].destra() - 6.;
        for i in 1..=8 {
            m.muovi(qui + (fine - qui) * i as f32 / 8., y, 8.);
        }
        m.0.s.ora += 300.;
        m.su();
        assert_eq!(m.0.app.pagina_imp, 1);
    }

    /// Al rilascio va avanti da dove sta: mai un passo indietro verso la voce di prima.
    #[test]
    fn al_rilascio_la_pillola_non_torna_indietro() {
        let mut m = Mano::nuova();
        let (qui, y) = (m.1[0].cx(), m.1[0].cy());
        m.muovi(qui, y, 5.);
        m.0.evento(Evento::Giu(1, false));
        // Si lascia appena prima del centro della terza voce, arrivando piano.
        let fine = m.1[2].cx() - 12.;
        for i in 1..=30 {
            m.muovi(qui + (fine - qui) * i as f32 / 30., y, 11.);
        }
        m.0.s.ora += 100.;
        let mut prima = m.pillola();
        m.su();
        for i in 0..60 {
            assert!(m.pillola() >= prima - 0.05, "immagine {i}: da {prima:.2} a {:.2}", m.pillola());
            prima = m.pillola();
            m.0.s.ora += 11.;
            m.0.evento(Evento::Nessuno);
        }
        assert!((m.pillola() - m.1[2].cx()).abs() < 1.);
    }

    /// Un lancio un po' in diagonale vale; uscire molto di sopra o di sotto annulla.
    #[test]
    fn un_lancio_in_diagonale_vale() {
        for (giu, vale) in [(0., true), (30., true), (-30., true), (120., false)] {
            let mut m = Mano::nuova();
            let (qui, y) = (m.1[0].cx(), m.1[0].cy());
            m.muovi(qui, y, 5.);
            m.0.evento(Evento::Giu(1, false));
            for i in 1..=10 {
                let q = i as f32 / 10.;
                m.muovi(qui + (m.1[2].cx() - qui) * q, y + giu * q, 11.);
            }
            m.su();
            assert_eq!(m.0.app.pagina_imp > 0, vale, "in giù di {giu}");
        }
    }

    /// Conta l'ultimo movimento: avanti di corsa e poi un colpo indietro riporta indietro.
    #[test]
    fn un_colpo_all_indietro_vale_piu_della_corsa_di_prima() {
        let mut m = Mano::nuova();
        let (qui, y) = (m.1[0].cx(), m.1[0].cy());
        m.muovi(qui, y, 5.);
        m.0.evento(Evento::Giu(1, false));
        let lontano = m.1[2].x + 10.;
        for i in 1..=6 {
            m.muovi(qui + (lontano - qui) * i as f32 / 6., y, 8.);
        }
        assert!(m.0.s.slancio() > 500.);
        for i in 1..=3 {
            m.muovi(lontano - 8. * i as f32, y, 8.);
        }
        assert!(m.0.s.slancio() < -500., "{}", m.0.s.slancio());
        m.su();
        assert!(m.0.app.pagina_imp < 2, "pagina {}", m.0.app.pagina_imp);
    }

    /// Dopo un clic la pillola si posa e basta; solo un lancio può passare oltre di poco.
    #[test]
    fn la_pillola_rimbalza_solo_se_lanciata() {
        let mut m = Mano::nuova();
        m.0.app.pagina_imp = 2;
        let meta = m.1[2].cx();
        let mut oltre = 0f32;
        for _ in 0..120 {
            m.0.s.ora += 8.;
            m.0.evento(Evento::Nessuno);
            oltre = oltre.max(m.pillola() - meta);
        }
        assert!(oltre < 0.3, "{oltre}");
    }

    /// Premi, esci e lascia: non succede niente. Premi, esci, rientra e lascia: funziona.
    #[test]
    fn un_pulsante_si_annulla_e_si_riarma() {
        for rientra in [false, true] {
            let mut b = Banco::nuovo(1240., 780., 1.);
            b.app.sezione = Sezione::Home;
            b.posa();
            let r = b.s.nodo(idn("modifica", 0)).unwrap().r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Giu(1, false));
            b.punta(4., 400.);
            if rientra {
                b.punta(r.cx(), r.cy());
            }
            b.evento(Evento::Su(1));
            assert_eq!(b.app.sezione == Sezione::Pulsanti, rientra);
        }
    }

    /// Tornando su una pagina la si ritrova dove la si era lasciata.
    #[test]
    fn la_pagina_si_ritrova_dove_era() {
        let mut b = Banco::nuovo(900., 620., 1.);
        (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 2);
        b.posa();
        b.punta(450., 300.);
        b.evento(Evento::Rotella(-2., false));
        b.posa();
        let era = b.app.scorri_pagina;
        assert!(era > 50.);
        b.app.vai(Sezione::Home);
        b.posa();
        assert_eq!(b.app.scorri_pagina, 0.);
        b.app.vai(Sezione::Impostazioni);
        b.posa();
        assert_eq!(b.app.scorri_pagina, era);
    }

    /// Lo stile OLED è nero vero: quasi tutta la finestra ha i punti spenti.
    #[test]
    fn l_oled_spegne_i_punti() {
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.tema = TEMI.iter().position(|t| t.edizione == "Oled" && t.scuro).unwrap();
        b.app.pref.edition = "Oled".into();
        b.app.sezione = Sezione::Home;
        b.posa();
        let px = b.t.pixel().unwrap().2;
        let spenti = px.as_chunks::<4>().0.iter().filter(|p| p[..3] == [0, 0, 0]).count();
        let parte = spenti as f32 / (px.len() / 4) as f32;
        println!("punti spenti: {:.0}%", parte * 100.);
        assert!(parte > 0.35, "solo {:.0}%", parte * 100.);
    }

    /// Le cifre che scorrono arrivano esattamente dove le disegnerebbe il testo normale.
    #[test]
    fn le_cifre_finiscono_come_il_testo() {
        let foto = |scorre: bool| {
            let mut b = Banco::nuovo(1240., 780., 1.);
            b.app.sezione = Sezione::Home;
            if scorre {
                b.app.q.mouse[0].letto.x = 800;
                b.posa();
            }
            b.app.q.mouse[0].letto.x = 1600;
            b.posa();
            b.posa();
            b.t.pixel().unwrap().2
        };
        assert!(foto(true) == foto(false));
    }

    /// Il layout si apre anche dal suo pulsante in alto, e nasce da lì.
    #[test]
    fn il_layout_nasce_dal_pulsante_in_alto() {
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.sezione = Sezione::Home;
        b.posa();
        let r = b.s.nodo(id("layout in alto")).expect("il pulsante del layout accanto alla ricerca").r;
        let cerca = b.s.nodo(id("comandi")).unwrap().r;
        assert!(r.destra() <= cerca.x && cerca.x - r.destra() < 16., "sta subito a sinistra della ricerca");
        b.punta(r.cx(), r.cy());
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        assert_eq!(b.app.pannello, Some(Pannello::Layout));
        assert_eq!(b.app.pannello_da, r);
        b.posa();
        assert!(b.s.nodo(id("layout base")).is_some());
        b.tasto(tasti::ESC);
        assert!(b.app.pannello.is_none());
        // In una finestra stretta, dentro un dispositivo, lascia il posto alle schede.
        let mut b = Banco::nuovo(900., 620., 1.);
        b.app.sezione = Sezione::Pulsanti;
        b.posa();
        assert!(b.s.nodo(id("layout in alto")).is_none());
    }

    /// Il G502 HERO è col filo: della batteria non si parla in nessuna pagina.
    #[test]
    fn il_g502_non_parla_mai_di_batteria() {
        let mut b = Banco::nuovo(1240., 780., 1.);
        come_modello(&mut b.app.q.mouse[0], "g502");
        for reale in [false, true] {
            b.app.pref.real_images = reale;
            for s in [Sezione::Home, Sezione::Pulsanti, Sezione::Sensibilita, Sezione::Profili, Sezione::Info] {
                b.app.sezione = s;
                b.posa();
                let testi: Vec<String> = b.s.nodi.iter().map(|n| n.nome.to_lowercase()).collect();
                assert!(!testi.iter().any(|t| t.contains("batteria") || t == "74%"), "{s:?}: {testi:?}");
            }
        }
        b.app.sezione = Sezione::Home;
        b.posa();
        assert!(b.s.nodi.iter().any(|n| n.nome == crate::lingue::t("conFilo")));
    }

    /// Il layout: si trascina una voce, si nasconde un'altra, e le pagine cambiano davvero.
    #[test]
    fn il_layout_si_cambia_trascinando_e_vale_ovunque() {
        use crate::app::Effetto;
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.luci.tastiera = Some(tastiera_di_prova());
        (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 0);
        b.posa();
        b.clic(id("apri layout"));
        b.posa();
        // Le preferenze le applica la finestra: qui lo si fa a mano.
        let applica = |b: &mut Banco| {
            for e in std::mem::take(&mut b.app.effetti) {
                if let Effetto::Preferenze(p) = e {
                    b.app.pref = *p;
                }
            }
            b.posa();
        };
        let voce = |g: &str, v: u64| id(g) ^ ((v + 11) << 20);
        let r = b.s.nodo(voce("home", 0)).expect("la voce Mouse del gruppo Home").r;
        // Trascinare il mouse sotto la tastiera.
        b.punta(r.x + 20., r.cy());
        b.evento(Evento::Giu(1, false));
        for i in 1..=6 {
            b.punta(r.x + 20., r.cy() + i as f32 * 8.);
        }
        b.evento(Evento::Su(1));
        applica(&mut b);
        assert_eq!(b.app.pref.layout.visibili("home"), [1, 0, 2]);
        // Dalla tastiera del PC: freccia in su, e torna com'era.
        b.s.fuoco = Some(voce("home", 0));
        b.tasto(tasti::SU);
        applica(&mut b);
        assert_eq!(b.app.pref.layout.visibili("home"), [0, 1, 2]);
        // Nascondere Macro: sparisce dalle pagine del mouse, ma la ricerca la trova ancora.
        let macro_ = b.s.nodo(voce("schede", 2) ^ 5).expect("l'interruttore di Macro").id;
        b.s.fuoco = Some(macro_);
        b.s.fuoco_visibile = true;
        b.posa();
        b.clic(macro_);
        applica(&mut b);
        assert_eq!(b.app.pref.layout.visibili("schede"), [0, 1, 3]);
        assert!(b.app.comandi("macro").iter().any(|v| v.nome == crate::lingue::t("macro")));
        b.tasto(tasti::ESC);
        b.app.sezione = Sezione::Pulsanti;
        b.posa();
        assert!(!b.s.nodi.iter().any(|n| n.ruolo == Ruolo::Scheda && n.nome == crate::lingue::t("macro")));
    }

    /// Ogni parte può smettere di essere di vetro, da sola, e l'immagine cambia.
    #[test]
    fn ogni_parte_di_vetro_si_spegne_da_sola() {
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Sensibilita;
        b.t.vetro = true;
        // Di serie i riquadri non sono di vetro: qui si parte con tutto acceso.
        b.app.pref.glass_off.clear();
        b.posa();
        let intero = b.t.pixel().unwrap().2;
        for (i, n) in crate::gfx::VETRI.iter().enumerate().filter(|(i, _)| [0, 1, 3].contains(i)) {
            assert_eq!(crate::gfx::VETRI[i], *n);
            b.app.pref.glass_off = vec![n.to_string()];
            b.posa();
            assert!(b.t.pixel().unwrap().2 != intero, "{n} non cambia niente");
        }
        b.app.pref.glass_off.clear();
        b.posa();
        assert!(b.t.pixel().unwrap().2 == intero, "tornando indietro l'immagine è la stessa");
    }

    /// Il tasto Chiudi dentro l'avviso di G HUB: prima senza permessi, e se G HUB torna da solo, da amministratore.
    #[test]
    fn l_avviso_di_ghub_ha_il_tasto_per_chiuderlo() {
        use crate::app::Effetto;
        use crate::sistema::Programma::Ghub;
        let mut b = Banco::nuovo(1280., 760., 1.);
        b.posa();
        assert!(b.s.nodo(id("chiudi ghub")).is_none(), "senza G HUB aperto non c'è nulla da chiudere");
        b.app.q.ghub = true;
        b.clic(id("chiudi ghub"));
        assert!(matches!(b.app.effetti.as_slice(), [Effetto::Termina(Ghub, false)]));
        assert!(b.s.nodo(id("chiudi ghub")).unwrap().spento, "mentre si chiude non si preme due volte");
        // Dopo cinque secondi è ancora aperto: la volta dopo si chiede a Windows.
        b.s.ora += 5000.;
        b.posa();
        assert!(b.app.da_admin[0] && b.app.chiusura.is_none() && b.app.messaggio.is_some());
        b.app.effetti.clear();
        b.clic(id("chiudi ghub"));
        assert!(matches!(b.app.effetti.as_slice(), [Effetto::Termina(Ghub, true)]));
        // Chiuso davvero: l'avviso e il tasto spariscono.
        b.app.q.ghub = false;
        b.posa();
        assert!(b.s.nodo(id("chiudi ghub")).is_none() && b.app.chiusura.is_none());
    }

    /// Una macro trascinata su un pulsante gli viene assegnata; un clic senza trascinare la apre.
    #[test]
    fn una_macro_si_trascina_su_un_pulsante() {
        use crate::app::Effetto;
        let prendi = |b: &mut Banco| {
            b.app.sezione = Sezione::Pulsanti;
            b.posa();
            let r = b.s.nodo(idn("macro pronta", 0)).expect("la macro pronta c'è").r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Giu(1, false));
            r
        };
        let mut pronto = None;
        super::scene(1280., 760., &["macro"], |_, b| pronto = Some(b));
        let mut b = pronto.expect("la scena con una macro");
        let r = prendi(&mut b);
        let meta = b.s.nodo(id("right")).unwrap().r;
        b.punta(r.cx() + 12., r.cy() - 12.);
        assert!(b.app.trascina.as_ref().is_some_and(|x| x.3), "dopo qualche punto è in mano");
        // Tenerla non deve sembrare un clic: sul disegno il tasto sinistro resta spento, si accende solo chi la prende.
        for _ in 0..4 {
            b.s.ora += 60.;
            b.evento(Evento::Nessuno);
            assert!(b.s.valore(idn("parte", 0)) < 0.02);
        }
        b.punta(meta.cx(), meta.cy());
        for _ in 0..3 {
            b.s.ora += 80.;
            b.evento(Evento::Nessuno);
        }
        let destro = crate::disegno::PARTI.iter().position(|p| *p == crate::disegno::Parte::Destro).unwrap();
        assert!(b.s.valore(idn("parte", destro)) > 0.9 && b.s.valore(idn("parte", 0)) < 0.02);
        b.evento(Evento::Su(1));
        b.posa();
        assert!(b.app.trascina.is_none());
        let mouse = b.app.mouse().unwrap().id.clone();
        assert!(b.app.archivio.assegnata(&mouse, "right").is_some_and(|m| m.action_key.is_none()), "il tasto destro ha la macro");
        assert!(b.app.effetti.iter().any(|e| matches!(e, Effetto::Attiva(true))));
        // Lasciata nel vuoto non cambia niente.
        let quante = b.app.archivio.quante(&mouse);
        let r = prendi(&mut b);
        b.punta(r.cx() + 60., r.cy() + 90.);
        b.evento(Evento::Su(1));
        b.posa();
        assert_eq!(b.app.archivio.quante(&mouse), quante);
        // Un clic secco la apre nella sua pagina.
        let r = prendi(&mut b);
        b.punta(r.cx() + 1., r.cy());
        b.evento(Evento::Su(1));
        b.posa();
        assert!(b.app.sezione == Sezione::Macro && b.app.macro_scelta.is_some());
    }

    /// Ogni cursore dell'app: mentre lo si tiene premuto la pillola sta sotto il puntatore, subito.
    #[test]
    fn ogni_slider_segue_la_mano() {
        let _turno = Turno::prendi();
        let mut provati = 0;
        for (nome, s, pagina) in [("aspetto", Sezione::Impostazioni, 0), ("vetro", Sezione::Impostazioni, 1), ("sensibilita", Sezione::Sensibilita, 0), ("tastiera", Sezione::Tastiera, 0)] {
            let prepara = || {
                let mut b = Banco::nuovo(1440., 780., 1.);
                b.app.luci.tastiera = Some(super::tastiera_di_prova());
                (b.app.sezione, b.app.pagina_imp) = (s, pagina);
                b.app.adotta_luci();
                (b.app.quadro_luci.effetto, b.app.quadro_luci.casuale) = (0, true);
                b.app.pref.edition = "Custom".into();
                b.s.riduci = true;
                b.posa();
                b
            };
            let quali: Vec<(Id, crate::gfx::Rett)> = prepara().s.nodi.iter().filter(|n| n.ruolo == Ruolo::Cursore && !n.spento && n.r.y > 0.).map(|n| (n.id, n.r)).collect();
            assert!(!quali.is_empty(), "{nome}: nessun cursore");
            for (k, r) in quali {
                for dove in [0.2f32, 0.85] {
                    let mut b = prepara();
                    let (x, y) = (r.x + r.l * dove, r.cy());
                    b.punta(r.cx(), y);
                    b.evento(Evento::Giu(1, false));
                    b.punta(x, y);
                    b.posa();
                    assert_eq!(b.s.attivo, Some(k), "{nome}: il cursore non si prende");
                    // Sopra e sotto la pista, nel punto dove sta la mano, ora c'è la pillola.
                    let (l, _, tenuto) = b.t.pixel().unwrap();
                    b.punta(r.x + r.l * (1. - dove), y);
                    b.posa();
                    let (_, _, altrove) = b.t.pixel().unwrap();
                    let i = |p: &[u8]| { let i = (((y - 9.) as usize) * l as usize + x as usize) * 4; [p[i], p[i + 1], p[i + 2]] };
                    let d: i32 = i(&tenuto).iter().zip(i(&altrove)).map(|(a, b)| (i32::from(*a) - i32::from(b)).abs()).sum();
                    assert!(d > 6, "{nome}: la pillola non segue la mano ({d})");
                    provati += 1;
                }
            }
        }
        println!("{provati} trascinamenti");
    }

    /// La tavolozza cambia l'anteprima mentre si trascina e manda un comando solo quando si lascia.
    #[test]
    fn la_tavolozza_manda_il_colore_solo_al_rilascio() {
        use crate::app::{Effetto, Menu};
        let mut b = Banco::nuovo(1440., 780., 1.);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.app.adotta_luci();
        b.clic(id("apri tavolozza"));
        assert!(matches!(b.app.menu, Some((Menu::Colore, _))));
        let mandati = |b: &Banco| b.app.effetti.iter().filter(|e| matches!(e, Effetto::Luci(_))).count();
        let r = b.s.nodo(id("barra tinte")).unwrap().r;
        let prima = b.app.quadro_luci.colori[0];
        b.punta(r.x + 40., r.cy());
        b.evento(Evento::Giu(1, false));
        for i in 0..8 {
            b.punta(r.x + 40. + 12. * i as f32, r.cy());
        }
        assert_ne!(b.app.quadro_luci.colori[0], prima, "l'anteprima segue la mano");
        assert_eq!(mandati(&b), 0, "mentre si trascina la tastiera non riceve nulla");
        b.evento(Evento::Su(1));
        assert_eq!(mandati(&b), 1);
        // L'angolo in alto a destra è la tinta piena; in basso è nero, ma la tinta non si perde.
        let q = b.s.nodo(id("campo colore")).unwrap().r;
        let tinta = b.app.tavolozza.1[0];
        b.punta(q.cx(), q.basso() - 0.01);
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        b.posa();
        assert!(b.app.quadro_luci.colori[0] < 0x020202 && (b.app.tavolozza.1[0] - tinta).abs() < 0.001);
        b.tasto(tasti::ESC);
        assert!(b.app.menu.is_none());
    }

    /// Da guardare: il volo dalla Home al mouse, immagine per immagine, e uno slider tenuto.
    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_del_volo() {
        let _turno = Turno::prendi();
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        let mut b = Banco::nuovo(1000., 620., 1.);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.posa();
        b.app.sezione = Sezione::Pulsanti;
        for (i, passo) in [0., 16., 34., 50., 80., 120., 200., 400.].into_iter().enumerate() {
            b.s.ora += passo;
            b.evento(Evento::Nessuno);
            b.t.salva_png(&dir.join(format!("volo-{i}.png"))).unwrap();
        }
        b.app.sezione = Sezione::Home;
        for (i, passo) in [0., 16., 34., 50., 80., 120.].into_iter().enumerate() {
            b.s.ora += passo;
            b.evento(Evento::Nessuno);
            b.t.salva_png(&dir.join(format!("ritorno-{i}.png"))).unwrap();
        }
        let mut b = Banco::nuovo(1000., 620., 2.);
        (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 1);
        b.posa();
        let r = b.s.nodo(id("sfocatura")).unwrap().r;
        b.punta(r.x + r.l * 0.3, r.cy());
        b.evento(Evento::Giu(1, false));
        for (i, x) in [0.3f32, 0.3, 0.42, 0.6, 0.62, 0.62].into_iter().enumerate() {
            b.s.ora += if i == 1 { 300. } else { 24. };
            b.punta(r.x + r.l * x, r.cy());
            b.t.salva_png(&dir.join(format!("slider-{i}.png"))).unwrap();
        }
    }

    /// Da guardare: il layout che nasce dal suo pulsante in alto.
    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_del_layout() {
        let _turno = Turno::prendi();
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.sezione = Sezione::Home;
        b.posa();
        let r = b.s.nodo(id("layout in alto")).unwrap().r;
        b.punta(r.cx(), r.cy());
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        for i in 0..64 {
            b.s.ora += 1000. / 60.;
            b.evento(Evento::Nessuno);
            b.t.salva_png(&dir.join(format!("layout-{i}.png"))).unwrap();
        }
        b.evento(Evento::Tasto(Tasto { vk: tasti::ESC, ctrl: false, maiusc: false, alt: false }));
        for i in 0..32 {
            b.s.ora += 1000. / 60.;
            b.evento(Evento::Nessuno);
            b.t.salva_png(&dir.join(format!("chiude-{i}.png"))).unwrap();
        }
        let mut b = Banco::nuovo(1240., 780., 1.);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.sezione = Sezione::Home;
        b.posa();
        let r = b.s.nodo(id("comandi")).unwrap().r;
        b.punta(r.cx(), r.cy());
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        for i in 0..64 {
            b.s.ora += 1000. / 60.;
            b.evento(Evento::Nessuno);
            b.t.salva_png(&dir.join(format!("bolla-cerca-{i}.png"))).unwrap();
        }
    }

    /// La goccia non scatta mai: né da sola, né se la si richiama a metà, in un verso o nell'altro.
    #[test]
    fn la_bolla_e_sempre_continua_e_poi_si_ferma() {
        let apri = |b: &mut Banco| {
            let r = b.s.nodo(id("layout in alto")).unwrap().r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Giu(1, false));
            b.evento(Evento::Su(1));
        };
        // Quanti fotogrammi prima di cambiare idea, e quante volte. Col vetro e senza.
        for (giri, vetro) in [vec![], vec![6], vec![9, 5], vec![14, 7, 10], vec![30, 3, 3, 3]].into_iter().flat_map(|g| [(g.clone(), true), (g, false)]) {
            let mut b = Banco::nuovo(1240., 780., 1.);
            if !vetro {
                b.app.pref.glass_off.push("vMenu".into());
            }
            b.app.sezione = Sezione::Home;
            b.posa();
            let (mut prima, mut passo) = ([0f32; 3], [0f32; 3]);
            let mut avanza = |b: &mut Banco, n: usize| {
                for _ in 0..n {
                    b.s.ora += 1000. / 60.;
                    b.evento(Evento::Nessuno);
                    let ora = b.app.bolla_pannello.passi();
                    for i in 0..3 {
                        let d = ora[i] - prima[i];
                        assert!(d.abs() < 0.17, "salto: {prima:?} {ora:?}");
                        assert!((d - passo[i]).abs() < 0.085, "colpo secco: {passo:?} poi {d} in {i}");
                        (prima[i], passo[i]) = (ora[i], d);
                    }
                }
            };
            for (i, n) in giri.iter().enumerate() {
                if i % 2 == 0 { apri(&mut b) } else { b.evento(Evento::Tasto(Tasto { vk: tasti::ESC, ctrl: false, maiusc: false, alt: false })) }
                avanza(&mut b, *n);
            }
            if giri.len() % 2 == 0 {
                apri(&mut b);
            }
            avanza(&mut b, 90);
            assert_eq!(b.app.bolla_pannello.passi(), [1.; 3], "aperta del tutto in un secondo e mezzo");
            b.evento(Evento::Tasto(Tasto { vk: tasti::ESC, ctrl: false, maiusc: false, alt: false }));
            avanza(&mut b, 75);
            assert!(!b.app.bolla_pannello.si_vede() && !b.s.in_moto, "chiusa e ferma: a riposo non si ridisegna nulla");
        }
    }

    /// Da guardare: il pannello del layout che si apre senza vetro.
    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_senza_vetro() {
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        let mut b = Banco::nuovo(1080., 720., 1.);
        b.app.sezione = Sezione::Home;
        b.app.pref.glass_off = crate::gfx::VETRI.iter().map(|v| v.to_string()).collect();
        b.posa();
        let v = b.s.nodo(id("layout in alto")).unwrap().r;
        b.punta(v.cx(), v.cy());
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        for i in 1..=24 {
            b.s.ora += 1000. / 60.;
            b.evento(Evento::Nessuno);
            if [3, 6, 10, 24].contains(&i) {
                b.t.salva_png(&dir.join(format!("piena-{i}.png"))).unwrap();
            }
        }
    }

    /// Con il pannello del layout aperto la rotellina scorre lui, non la pagina che gli sta sotto.
    #[test]
    fn la_rotellina_scorre_il_pannello_aperto() {
        for sezione in [Sezione::Impostazioni, Sezione::Home, Sezione::Macro] {
            let mut b = Banco::nuovo(1080., 720., 1.);
            b.app.sezione = sezione;
            b.posa();
            b.clic(id("layout in alto"));
            let r = b.s.nodo(id("pannello")).unwrap().r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Rotella(-2., false));
            b.posa();
            assert!(b.app.scorri > 100. && b.app.scorri_pagina == 0., "{sezione:?}: {} {}", b.app.scorri, b.app.scorri_pagina);
            // E torna in cima.
            b.evento(Evento::Rotella(9., false));
            b.posa();
            assert_eq!(b.app.scorri, 0.);
        }
    }

    /// La regola di Apple sui comandi: ai lati della scritta il doppio dello spazio che c'è sopra e sotto. Nella barra e
    /// nei selettori vale per la pillola, e ogni voce ha la stessa aria attorno, corta o lunga che sia.
    #[test]
    fn ai_lati_c_e_il_doppio_dello_spazio() {
        let mut b = Banco::nuovo(1280., 800., 1.);
        b.app.luci.tastiera = Some(tastiera_di_prova());
        for s in [Sezione::Home, Sezione::Impostazioni, Sezione::Sensibilita, Sezione::Macro, Sezione::Tastiera] {
            b.app.sezione = s;
            b.posa();
            let nodi: Vec<(String, crate::gfx::Rett, bool)> = b.s.nodi.iter().filter(|n| matches!(n.ruolo, Ruolo::Scheda)).map(|n| (n.nome.clone(), n.r, n.r.a > 50.)).collect();
            assert!(nodi.len() >= 3, "{s:?}");
            for (nome, r, barra) in nodi {
                let (parola, sopra) = if barra { (b.t.largo(&nome, crate::tema::Stile::Secondario).max(20.), 9.) } else { (b.t.largo(&nome, crate::tema::Stile::Testo), (r.a - 20.) / 2.) };
                let lato = (r.l - parola) / 2.;
                // Nella barra le due voci ai lati sono larghe uguali, per tenere Home al centro: qualche punto in più.
                assert!((lato - 2. * sopra).abs() <= 1. || (barra && nome != "Home" && lato > 2. * sopra && lato < 2. * sopra + 6.), "{s:?} {nome}: sopra {sopra}, ai lati {lato}");
            }
        }
        let casa = b.s.nodo(id("barra") ^ ((1 + 7) << 8)).unwrap();
        assert!(casa.nome == "Home" && (casa.r.cx() - 640.).abs() <= 0.6, "Home sta al centro della finestra: {}", casa.r.cx());
        for alto in [32., 34., 36., 40., 44.] {
            assert_eq!(crate::componenti::lato(alto), alto - 20.);
        }
    }

    /// Il tono del vetro non deve toccare nulla di ciò che non è di vetro, nemmeno di un punto.
    #[test]
    fn il_tono_cambia_solo_cio_che_e_di_vetro() {
        let scatto = |spente: &[&str], tono: &str, scuro: bool, sezione, apri: bool| {
            let mut b = Banco::nuovo(1080., 720., 1.);
            b.tema = TEMI.iter().position(|t| t.edizione == "Ice" && t.scuro == scuro).unwrap();
            b.app.pref.glass_off = spente.iter().map(|v| v.to_string()).collect();
            (b.app.pref.glass_tone, b.app.pref.glass_opacity) = (tono.into(), 0);
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = sezione;
            // Il selettore del tono sta in Impostazioni e cambia da sé: qui si guardano le altre pagine.
            b.posa();
            if apri {
                b.clic(id("comandi"));
                b.posa();
            }
            b.t.pixel().unwrap()
        };
        let diversi = |a: &(u32, u32, Vec<u8>), b: &(u32, u32, Vec<u8>), da: u32, fino: u32| (da * a.0 * 4..fino * a.0 * 4).filter(|i| a.2[*i as usize].abs_diff(b.2[*i as usize]) > 1).count();
        let tutte = crate::gfx::VETRI;
        for (sezione, apri) in [(Sezione::Home, false), (Sezione::Tastiera, false), (Sezione::Home, true)] {
            for scuro in [true, false] {
                let prima = scatto(&tutte, "auto", scuro, sezione, apri);
                for tono in ["light", "dark"] {
                    assert_eq!(diversi(&prima, &scatto(&tutte, tono, scuro, sezione, apri), 0, 720), 0, "{tono}, scuro {scuro}");
                }
            }
        }
        // Con la sola barra di vetro cambia la barra, e solo lei: la pagina sopra resta identica.
        let resto: Vec<&str> = tutte.iter().copied().filter(|v| *v != "vBarra").collect();
        let (a, b) = (scatto(&resto, "auto", true, Sezione::Home, false), scatto(&resto, "light", true, Sezione::Home, false));
        assert_eq!(diversi(&a, &b, 0, 590), 0);
        assert!(diversi(&a, &b, 640, 704) > 500);
    }

    /// Il mouse che si posa sopra la barra non deve entrarci: la barra guarda solo lo sfondo.
    #[test]
    fn la_barra_non_cambia_quando_il_mouse_si_posa() {
        for tono in ["auto", "light", "dark"] {
            let mut b = Banco::nuovo(1080., 720., 1.);
            (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.app.pref.glass_tone) = (0, 0, tono.into());
            b.app.sezione = Sezione::Home;
            b.posa();
            b.app.vai(Sezione::Pulsanti);
            let zona = |b: &Banco| {
                let (l, _, px) = b.t.pixel().unwrap();
                (636..712).flat_map(|y| px[((y * l + 350) * 4) as usize..((y * l + 722) * 4) as usize].to_vec()).collect::<Vec<u8>>()
            };
            let mut prima: Option<Vec<u8>> = None;
            for _ in 0..70 {
                b.s.ora += 1000. / 60.;
                b.evento(Evento::Nessuno);
                if b.app.volo > 0.9 {
                    let ora = zona(&b);
                    if let Some(p) = &prima {
                        let salto = p.iter().zip(&ora).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                        assert!(salto <= 3, "{tono}: la barra salta di {salto} livelli");
                    }
                    prima = Some(ora);
                }
            }
            assert_eq!(b.app.volo, 1.);
        }
    }

    /// Da guardare: la barra in basso mentre si va e si resta in una pagina, col vetro del tutto trasparente.
    /// Da guardare: la macro presa, strappata, portata su un pulsante e lasciata; poi lasciata nel vuoto; poi il menu di
    /// un pulsante che esce, col vetro e senza.
    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_della_bolla() {
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        for vetro in [true, false] {
            let mut pronto = None;
            super::scene(1280., 760., &["macro"], |_, b| pronto = Some(b));
            let mut b = pronto.unwrap();
            b.tema = TEMI.iter().position(|t| t.edizione == "Ice" && t.scuro).unwrap();
            b.app.pref.edition = "Ice".into();
            b.t.vetro = vetro;
            b.app.sezione = Sezione::Pulsanti;
            b.posa();
            let n = |nome: &str, i: usize| dir.join(format!("bolla-{}-{nome}-{i}.png", if vetro { "vetro" } else { "piena" }));
            let r = b.s.nodo(idn("macro pronta", 0)).unwrap().r;
            let m = b.s.nodo(id("right")).unwrap().r;
            for (nome, meta) in [("presa", (m.cx(), m.cy())), ("vuoto", (r.cx() - 260., r.cy() + 40.))] {
                b.punta(r.x + 60., r.cy());
                b.evento(Evento::Giu(1, false));
                for i in 0..20 {
                    b.s.ora += 1000. / 60.;
                    let q = (i as f32 / 16.).min(1.);
                    let q = q * q * (3. - 2. * q);
                    b.punta(r.x + 60. + (meta.0 - r.x - 60.) * q, r.cy() + (meta.1 - r.cy()) * q);
                    b.t.salva_png(&n(nome, i)).unwrap();
                }
                b.evento(Evento::Su(1));
                for i in 20..32 {
                    b.s.ora += 1000. / 60.;
                    b.evento(Evento::Nessuno);
                    b.t.salva_png(&n(nome, i)).unwrap();
                }
                b.posa();
            }
            b.punta(m.cx(), m.cy());
            b.evento(Evento::Giu(1, false));
            b.evento(Evento::Su(1));
            for i in 0..32 {
                b.s.ora += 1000. / 60.;
                b.evento(Evento::Nessuno);
                b.t.salva_png(&n("menu", i)).unwrap();
            }
        }
    }

    /// Da guardare, ingrandita: la goccia che esce dall'isoletta Profilo, col vetro solo sui comandi, da chiara e senza vetro.
    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_del_liquido() {
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        for (nome, edizione, scuro, vetro) in [("suo", "Oled", true, true), ("chiaro", "Sunset", false, true), ("pieno", "Ice", true, false)] {
            let mut b = Banco::nuovo(1280., 800., 2.);
            b.tema = TEMI.iter().position(|t| t.edizione == edizione && t.scuro == scuro).unwrap();
            b.app.pref.edition = edizione.into();
            (b.app.pref.glass_blur, b.app.pref.glass_opacity) = (0, 0);
            b.app.pref.glass_tone = if scuro { "dark" } else { "auto" }.into();
            b.app.pref.glass_off = ["vBarra", "vPannelli", "vMenu"].map(String::from).to_vec();
            b.t.vetro = vetro;
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            b.app.sezione = Sezione::Tastiera;
            b.posa();
            let r = b.s.nodo(id("isola profilo")).unwrap().r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Giu(1, false));
            b.evento(Evento::Su(1));
            for i in 0..60 {
                b.s.ora += 1000. / 60.;
                if i == 44 { b.evento(Evento::Tasto(Tasto { vk: tasti::ESC, ctrl: false, maiusc: false, alt: false })); }
                b.evento(Evento::Nessuno);
                b.t.salva_png(&dir.join(format!("liquido-{nome}-{i}.png"))).unwrap();
            }
        }
    }

    /// Da guardare: l'onda da un tasto e poi da un altro, e un giro di respiro, pioggia e arcobaleno coi colori propri.
    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_delle_luci() {
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        for (nome, e, ogni) in [("onda", 5, 90.), ("respiro", 1, 900.), ("pioggia", 9, 120.), ("arco", 4, 700.)] {
            let mut b = Banco::nuovo(1280., 800., 1.);
            b.tema = TEMI.iter().position(|t| t.edizione == "Oled" && t.scuro).unwrap();
            b.app.pref.edition = "Oled".into();
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            b.app.sezione = Sezione::Tastiera;
            b.posa();
            (b.app.quadro_luci.effetto, b.app.quadro_luci.luce, b.app.quadro_luci.toccata) = (e, 100, true);
            b.app.quadro_luci.colori = vec![0x3f6bff, 0xf691cf, 0x48cfff];
            b.posa();
            for i in 0..12 {
                let ora = b.s.ora;
                if e == 5 && i == 0 { b.app.tasto_fisico(0x1f, true, ora); }
                if e == 5 && i == 5 { b.app.tasto_fisico(0x18, true, ora); }
                b.s.ora += ogni;
                b.evento(Evento::Nessuno);
                b.t.salva_png(&dir.join(format!("luce-{nome}-{i}.png"))).unwrap();
            }
        }
    }

    /// Da guardare: la tastiera della Home in ogni stile, spenta e con la luce bianca, i due casi in cui i tasti
    /// possono confondersi col telaio.
    #[test]
    #[ignore = "immagini da guardare"]
    fn tastiera_in_ogni_stile() {
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        for (i, t) in TEMI.iter().enumerate() {
            for luce in [0u8, 100] {
                let mut b = Banco::nuovo(1280., 800., 1.);
                b.app.luci.tastiera = Some(super::tastiera_di_prova());
                b.tema = i;
                b.app.pref.edition = t.edizione.into();
                b.posa();
                (b.app.quadro_luci.luce, b.app.quadro_luci.colori, b.app.quadro_luci.toccata) = (luce, vec![0xffffff], true);
                b.posa();
                b.t.salva_png(&dir.join(format!("stile-{i}-{luce}.png"))).unwrap();
            }
        }
    }

    /// Da guardare: la tastiera che si accende la prima volta, poi il passaggio ad Aura Sync, il nome di un'icona.
    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_della_tastiera() {
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        let mut b = Banco::nuovo(1280., 800., 1.);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.accesa = None;
        let gira = |b: &mut Banco, nome: &str, passi: usize, ogni: f64| for i in 0..passi {
            b.evento(Evento::Nessuno);
            b.t.salva_png(&dir.join(format!("{nome}-{i}.png"))).unwrap();
            b.s.ora += ogni;
        };
        gira(&mut b, "accende", 6, 170.);
        b.app.sezione = Sezione::Tastiera;
        b.posa();
        b.app.scheda_t = 2;
        gira(&mut b, "aura", 6, 60.);
        b.posa();
        let r = b.s.nodi.iter().find(|n| n.id == id("comandi")).unwrap().r;
        b.punta(r.cx(), r.cy());
        gira(&mut b, "nome", 6, 130.);
    }

    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_della_barra() {
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        let mut b = Banco::nuovo(1080., 720., 1.);
        b.tema = TEMI.iter().position(|t| t.edizione == "Cherry" && t.scuro).unwrap();
        b.app.pref.edition = "Cherry".into();
        b.app.pref.backgrounds.insert("Cherry".into(), "Crystals".into());
        (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.app.pref.moving_background) = (0, 0, true);
        b.app.pref.glass_tone = "light".into();
        b.app.sezione = Sezione::Home;
        b.posa();
        let r = b.s.nodo(idn("modifica", 0)).unwrap().r;
        b.punta(r.cx(), r.cy());
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        let mut prima: Option<Vec<u8>> = None;
        for i in 0..150 {
            b.s.ora += 1000. / 60.;
            if i % 4 == 0 {
                b.t.deriva += 0.066;
            }
            // Da fermi, ogni tanto passa il puntatore su una voce, come fa una persona.
            if i == 110 { b.punta(230., 190.); }
            if i == 125 { b.punta(500., 300.); }
            b.evento(Evento::Nessuno);
            let (l, _, px) = b.t.pixel().unwrap();
            let zona: Vec<u8> = (636..712).flat_map(|y| px[((y * l + 350) * 4) as usize..((y * l + 722) * 4) as usize].to_vec()).collect();
            if let Some(p) = &prima {
                let (somma, massimo) = p.iter().zip(&zona).fold((0u64, 0u8), |(s, m), (a, b)| (s + u64::from(a.abs_diff(*b)), m.max(a.abs_diff(*b))));
                println!("{i:3} volo {:.4} media {:.3} massimo {massimo}", b.app.volo, somma as f64 / zona.len() as f64);
            }
            prima = Some(zona);
            b.t.salva_png(&dir.join(format!("barra-{i}.png"))).unwrap();
        }
    }

    /// Da guardare: un menu che nasce dal suo pulsante, e la ricerca che si apre dalla sua pillola.
    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_dei_menu() {
        let _turno = Turno::prendi();
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        for (nome, sezione, quale) in [("tavolozza", Sezione::Tastiera, id("apri tavolozza")), ("cerca", Sezione::Home, id("comandi"))] {
            let mut b = Banco::nuovo(1000., 620., 1.);
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            b.app.sezione = sezione;
            b.app.adotta_luci();
            b.posa();
            let r = b.s.nodo(quale).unwrap().r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Giu(1, false));
            b.evento(Evento::Su(1));
            for (i, passo) in [16., 30., 40., 50., 60., 200.].into_iter().enumerate() {
                b.s.ora += passo;
                b.evento(Evento::Nessuno);
                b.t.salva_png(&dir.join(format!("{nome}-{i}.png"))).unwrap();
            }
        }
    }

    /// Una pellicola di ogni effetto, da mettere accanto alle riprese della tastiera vera.
    #[test]
    #[ignore = "immagini da guardare"]
    fn pellicola_degli_effetti() {
        let _turno = Turno::prendi();
        let dir = std::path::Path::new("target/pellicola");
        let _ = std::fs::create_dir_all(dir);
        for (e, nome, da, passo) in [(1, "respiro", 0., 0.35), (4, "arcobaleno", 0., 0.4), (5, "onda", 0.6, 0.1), (6, "stelle", 4., 0.1), (7, "sabbia", 0., 0.15), (8, "corrente", 3., 0.08), (9, "pioggia", 3., 0.08)] {
            let mut b = Banco::nuovo(940., 700., 1.);
            let t = crate::tema::scegli("Carbon", true);
            let c = crate::tastiera_vista::Cornice { effetto: e, luce: 100, casuale: true, ..Default::default() };
            b.t.muta = false;
            b.t.inizia(&t);
            for i in 0..50usize {
                let (x0, y0, ora) = ((i % 5) as f32 * 188. + 4., (i / 5) as f32 * 70. + 14., da + i as f32 * passo);
                b.t.testo(&format!("{ora:.2}"), x0, y0 - 14., crate::tema::Stile::Secondario, t.testo, crate::gfx::Allinea::Inizio);
                let tocchi = if e == 5 { vec![(5.5, 2.5, ora % 1.8, (ora / 1.8) as u32)] } else { vec![] };
                for k in crate::luci::tasti() {
                    let (q, f) = crate::effetti_tastiera::colore(&c, k.x + k.l / 2., k.y + 0.5, k.l / 2., ora, &tocchi);
                    let r = crate::gfx::rett(x0 + k.x * 11., y0 + k.y * 11., k.l * 11. - 1.5, 9.5);
                    b.t.riempi(r, 2., crate::tema::Colore::hex(0xffffff).alfa(0.08));
                    b.t.riempi(r, 2., q.alfa(f));
                }
            }
            b.t.finisci();
            b.t.salva_png(&dir.join(format!("{nome}.png"))).unwrap();
        }
    }

    /// Lo sfondo in movimento non deve mai fare uno scatto visibile fra un'immagine e la dopo.
    #[test]
    fn lo_sfondo_si_muove_senza_scatti() {
        let _turno = Turno::prendi();
        for (segno, nome) in crate::tema::SFONDI {
            // Sessanta al secondo, come tutto ciò che si muove in Aero.
            let passo = 1. / 60.;
            let mut b = Banco::nuovo(1440., 780., 1.3333);
            b.app.pref.backgrounds.insert("BlackIce".into(), nome.into());
            b.app.pref.edition = "BlackIce".into();
            let mut t = crate::tema::scegli("BlackIce", true);
            t.segno = segno;
            let mut foto = |s: f32| {
                b.t.deriva = s;
                b.t.muta = false;
                b.t.inizia(&t);
                b.t.finisci();
                b.t.pixel().unwrap().2
            };
            let mut salto = |p: f32| {
                let (x, y) = (foto(20.), foto(20. + p));
                x.iter().zip(&y).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
            };
            let (d, a_trenta) = (salto(passo), salto(0.033));
            println!("{nome}: {d} livelli a passo {passo}, {a_trenta} a trenta immagini");
            assert!(d <= 6 || segno.svelto(), "{nome}: {d} livelli in un passo");
        }
    }

    /// Processore e scheda video usati davvero in tre secondi con lo sfondo in movimento.
    #[test]
    #[ignore = "misura, non verifica"]
    fn consumo_vero() {
        let _turno = Turno::prendi();
        let gpu = || -> f64 {
            let c = format!("[math]::Round(((Get-Counter '\\GPU Engine(pid_{}_*)\\Running Time').CounterSamples | measure RawValue -Sum).Sum/10000,1).ToString([cultureinfo]::InvariantCulture)", std::process::id());
            let u = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &c]).output().unwrap();
            String::from_utf8_lossy(&u.stdout).trim().parse().unwrap_or(-1.)
        };
        for (nome, s) in [("home", Sezione::Home), ("impostazioni", Sezione::Impostazioni)] {
            for (quando, senza, ogni) in [("prima", true, 33u64), ("dopo", false, 66)] {
                let mut b = Banco::nuovo(1440., 780., 1.3333);
                b.app.luci.tastiera = Some(super::tastiera_di_prova());
                b.app.sezione = s;
                b.app.pref.edition = "Custom".into();
                b.app.pref.backgrounds.insert("Custom".into(), "Waves".into());
                b.app.adotta_luci();
                b.t.senza_scorte = senza;
                b.posa();
                let (g, mut cpu, inizio) = (gpu(), 0., std::time::Instant::now());
                let n = 3000 / ogni;
                for i in 0..n {
                    let q = std::time::Instant::now();
                    b.s.ora += ogni as f64;
                    b.t.deriva += ogni as f32 / 1000.;
                    b.t.muta = false;
                    b.passata(Evento::Nessuno);
                    cpu += q.elapsed().as_secs_f64() * 1000.;
                    std::thread::sleep(std::time::Duration::from_millis(ogni * (i + 1)).saturating_sub(inizio.elapsed()));
                }
                let _ = b.t.pixel();
                println!("{nome:13} {quando:6} processore {:5.1}% di un core, scheda video {:5.2}%", cpu / 30., (gpu() - g) / 30.);
            }
        }
    }

    /// Quanto costa un'immagine, pagina per pagina: la misura che guida ogni ottimizzazione.
    #[test]
    #[ignore = "misura, non verifica"]
    fn costo_di_ogni_pagina() {
        let _turno = Turno::prendi();
        for (nome, s) in [("home", Sezione::Home), ("pulsanti", Sezione::Pulsanti), ("sensibilita", Sezione::Sensibilita), ("macro", Sezione::Macro), ("impostazioni", Sezione::Impostazioni), ("tastiera", Sezione::Tastiera)] {
            let mut riga = format!("{nome:13}");
            for (vetro, moto) in [(false, false), (true, false), (true, true)] {
                let mut b = Banco::nuovo(1440., 780., 1.3333);
                b.app.luci.tastiera = Some(super::tastiera_di_prova());
                b.app.sezione = s;
                b.app.adotta_luci();
                (b.tema, b.t.vetro) = (4, vetro);
                b.app.pref.edition = "BlackIce".into();
                b.posa();
                let _ = b.t.pixel();
                let mut cpu = 0.;
                let t = std::time::Instant::now();
                for _ in 0..60 {
                    b.s.ora += 16.;
                    b.t.deriva += if moto { 0.033 } else { 0. };
                    let q = std::time::Instant::now();
                    b.t.muta = false;
                    b.passata(Evento::Nessuno);
                    cpu += q.elapsed().as_secs_f64();
                }
                let _ = b.t.pixel();
                riga += &format!("  {}: {:5.2} ms ({:4.2} invio)", if moto { "vetro+moto" } else if vetro { "vetro" } else { "senza" }, t.elapsed().as_secs_f64() * 1000. / 60., cpu * 1000. / 60.);
            }
            println!("{riga}");
        }
    }

    /// Fra un disegno e il successivo lo sfondo passa per le forme giuste: uguale a quello calcolato da capo, in ogni stile.
    #[test]
    fn lo_sfondo_mosso_e_quello_vero() {
        let _turno = Turno::prendi();
        let mut male = vec![];
        for edizione in ["Midas", "Carbon"] {
            for scuro in [true, false] {
                for (segno, nome) in crate::tema::SFONDI {
                    let mut b = Banco::nuovo(1080., 720., 1.);
                    let t = crate::tema::Tema { segno, ..crate::tema::scegli(edizione, scuro) };
                    let mut foto = |s: f32, dritto: bool| {
                        (b.t.deriva, b.t.muta, b.t.disegno_dritto) = (s, false, dritto);
                        b.t.inizia(&t);
                        b.t.finisci();
                        b.t.pixel().unwrap().2
                    };
                    for s in [20.03, 20.06, 20.11] {
                        let (a, z) = (foto(s, false), foto(s, true));
                        let d: Vec<u8> = a.iter().zip(&z).map(|(x, y)| x.abs_diff(*y)).collect();
                        let (peggio, diversi) = (*d.iter().max().unwrap(), d.iter().filter(|x| **x > 3).count());
                        if peggio > 24 || diversi > d.len() / 400 {
                            male.push(format!("{edizione} scuro={scuro} {nome} a {s}: {peggio} livelli, {diversi} valori"));
                        }
                    }
                }
            }
        }
        assert!(male.is_empty(), "{}", male.join("\n"));
    }

    /// Rifare solo la zona che cambia dà la stessa finestra di rifarla tutta: passando su ogni comando di ogni pagina, e
    /// trascinando ogni selettore, col vetro e senza.
    #[test]
    fn rifare_una_zona_e_come_rifare_tutto() {
        // Come la finestra, seguendo il ritmo dello schermo. Dice se è bastata una zona.
        fn immagine(b: &mut Banco, zone: &mut Zone, e: Evento) -> bool {
            let anima = b.app.anima_pagina;
            zone.prima(&b.s, &e);
            if e != Evento::Nessuno {
                b.t.muta = true;
                b.passata(e);
                zone.dopo(&b.s);
            }
            b.s.ridisegna = false;
            b.t.muta = false;
            let z = b.t.limita(zone.quale().filter(|_| !anima));
            b.passata(Evento::Nessuno);
            z
        }
        fn uguali(b: &mut Banco) -> usize {
            let a = b.t.pixel().unwrap().2;
            let s = (b.s.zona_mossa, b.s.mosso_tutto, b.s.in_moto);
            b.passata(Evento::Nessuno);
            (b.s.zona_mossa, b.s.mosso_tutto, b.s.in_moto) = s;
            a.iter().zip(&b.t.pixel().unwrap().2).filter(|(x, y)| x.abs_diff(**y) > 2).count()
        }
        let filo = |vetro: bool| std::thread::spawn(move || {
            let _turno = Turno::prendi();
            let (mut male, mut a_zone, mut tutte) = (vec![], 0, 0);
            super::scene(1080., 720., &PAGINE_PRINCIPALI, |nome, mut b| {
                b.tema = TEMI.iter().position(|t| t.edizione == "Emerald" && t.scuro).unwrap();
                b.app.pref.edition = "Emerald".into();
                (b.t.vetro, b.app.pref.transparency) = (vetro, vetro);
                b.posa();
                b.posa();
                let mut zone = Zone::default();
                let nodi: Vec<Nodo> = b.s.nodi.iter().filter(|n| !n.spento && n.r.y > 0. && !matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato | Ruolo::Immagine | Ruolo::Finestra)).cloned().collect();
                let mut prova = |b: &mut Banco, zone: &mut Zone, e: Evento, cosa: &str| {
                    b.s.ora += 1000. / 60.;
                    // Dove le miniature si muovono da sole si rifà tutto comunque.
                    tutte += i32::from(!b.app.anima_pagina && b.app.sezione != Sezione::Tastiera);
                    if immagine(b, zone, e) {
                        a_zone += 1;
                        let d = uguali(b);
                        if d > 40 {
                            male.push(format!("{nome} vetro={vetro}: {cosa}: {d} valori diversi"));
                        }
                    }
                };
                for n in &nodi {
                    b.s.mouse = (n.r.cx(), n.r.cy());
                    b.s.sopra = b.s.colpito();
                    prova(&mut b, &mut zone, Evento::Muovi, &n.nome);
                    for _ in 0..2 {
                        prova(&mut b, &mut zone, Evento::Nessuno, &n.nome);
                    }
                }
                // Si prende ogni selettore dalla sua prima voce e si va avanti e indietro, senza lasciarlo.
                for n in nodi.iter().filter(|n| matches!(n.ruolo, Ruolo::Scheda | Ruolo::Radio) && n.scelto == Some(true)) {
                    b.posa();
                    b.punta(n.r.cx(), n.r.cy());
                    b.evento(Evento::Giu(1, false));
                    for i in 0..5 {
                        b.s.mouse = (n.r.cx() + 14. * i as f32, n.r.cy() + 2.);
                        b.s.sopra = b.s.colpito();
                        prova(&mut b, &mut zone, Evento::Muovi, &format!("trascino {}", n.nome));
                    }
                    b.s.attivo = None;
                    b.punta(2., 300.);
                }
            });
            println!("vetro {vetro}: {a_zone} immagini su {tutte} rifatte a zone");
            if a_zone * 2 < tutte {
                male.push(format!("le zone servono a poco: {a_zone} su {tutte}"));
            }
            male
        });
        let v: Vec<String> = [true, false].map(filo).into_iter().flat_map(|f| f.join().unwrap()).collect();
        assert!(v.is_empty(), "{}\n{}", v.len(), v.join("\n"));
    }

    /// Il caso più pesante visto da chi usa Aero: a schermo intero su 180 Hz, trascinando la goccia della barra o passando
    /// sui comandi.
    #[test]
    #[ignore = "misura, non verifica"]
    fn costo_trascinando_a_schermo_intero() {
        let _turno = Turno::prendi();
        for zone_si in [false, true] {
            let mut b = Banco::nuovo(1240., 697., 1.5484);
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            b.app.sezione = Sezione::Home;
            b.tema = TEMI.iter().position(|t| t.edizione == "Emerald" && t.scuro).unwrap();
            b.app.pref.edition = "Emerald".into();
            b.app.pref.glass_off = vec!["vBarra".into(), "vPannelli".into(), "vMenu".into()];
            b.posa();
            b.posa();
            let r = b.s.nodo(id("barra") ^ ((1 + 7) << 8)).unwrap().r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Giu(1, false));
            b.posa();
            let mut zone = Zone::default();
            let _ = b.t.pixel();
            let (mut cpu, t) = (0., std::time::Instant::now());
            for i in 0..180 {
                b.s.ora += 1000. / 90.;
                b.s.mouse.0 = r.cx() + 60. * (i as f32 / 20.).sin();
                b.s.sopra = b.s.colpito();
                let q = std::time::Instant::now();
                zone.prima(&b.s, &Evento::Muovi);
                b.t.muta = true;
                b.passata(Evento::Muovi);
                zone.dopo(&b.s);
                b.t.muta = false;
                b.t.limita(zone.quale().filter(|_| zone_si));
                b.passata(Evento::Nessuno);
                cpu += q.elapsed().as_secs_f64();
            }
            let _ = b.t.pixel();
            println!("trascinando la barra, {}: {:.2} ms per immagine, {:.2} di processore", if zone_si { "a zone" } else { "intera" }, t.elapsed().as_secs_f64() * 1000. / 180., cpu * 1000. / 180.);
        }
    }

    /// Sfocatura e opacità si vedono: in ogni parte di vetro, con ogni tono, chiaro e scuro, da zero a metà e da metà a cento.
    #[test]
    fn i_cursori_del_vetro_cambiano_davvero_qualcosa() {
        let _turno = Turno::prendi();
        let mut male = vec![];
        for scuro in [true, false] {
            for (parte, apri) in [("vBarra", false), ("vPannelli", false), ("vMenu", true), ("vPulsanti", false)] {
                for tono in ["auto", "light", "dark"] {
                    let foto = |sfoca: u8, opaco: u8| {
                        let mut b = Banco::nuovo(1080., 720., 1.);
                        b.app.sezione = Sezione::Home;
                        b.tema = TEMI.iter().position(|t| t.edizione == "Emerald" && t.scuro == scuro).unwrap();
                        b.app.pref.edition = "Emerald".into();
                        b.app.pref.glass_off = crate::gfx::VETRI.iter().filter(|v| **v != parte).map(|v| v.to_string()).collect();
                        (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.app.pref.glass_tone) = (sfoca, opaco, tono.into());
                        b.posa();
                        if apri { b.clic(id("comandi")); }
                        b.posa();
                        let r = b.s.nodo(match parte { "vBarra" => id("barra") ^ (7 << 8), "vPannelli" => idn("modifica", 0), "vMenu" => id("menu comandi"), _ => id("comandi") }).unwrap().r;
                        let r = if parte == "vPannelli" { crate::gfx::rett(r.x, r.basso() + 8., 200., 24.) } else { r };
                        let (l, _, px) = b.t.pixel().unwrap();
                        let (mut v, mut n) = (vec![], 0);
                        for y in r.y as u32..r.basso() as u32 { for x in r.x as u32..r.destra() as u32 { let p = ((y * l + x) * 4) as usize; v.extend_from_slice(&px[p..p + 3]); n += 1; } }
                        assert!(n > 0);
                        v
                    };
                    let medio = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(x, y)| f32::from(x.abs_diff(*y))).sum::<f32>() / a.len() as f32;
                    let base = foto(0, 20);
                    for (nome, a, b) in [("sfocatura 0-50", base.clone(), foto(50, 20)), ("sfocatura 50-100", foto(50, 20), foto(100, 20)), ("opacità 0-50", foto(0, 0), foto(0, 50)), ("opacità 50-100", foto(0, 50), foto(0, 100))] {
                        let d = medio(&a, &b);
                        if d < 1.5 {
                            male.push(format!("{} {parte} tono {tono}, {nome}: {d:.2}", if scuro { "scuro" } else { "chiaro" }));
                        }
                    }
                }
            }
        }
        assert!(male.is_empty(), "{} passi che non si vedono\n{}", male.len(), male.join("\n"));
    }

    /// Chi prova gli stili in fretta vede solo l'ultimo: niente pezzi di quelli di prima.
    #[test]
    fn cambiando_stile_in_fretta_resta_solo_l_ultimo() {
        for vetro in [true, false] {
            let pronto = |b: &mut Banco, e: &str| {
                b.app.pref.edition = e.into();
                b.tema = TEMI.iter().position(|t| t.edizione == e && t.scuro).unwrap();
            };
            let mut b = Banco::nuovo(1080., 720., 1.);
            (b.t.vetro, b.app.pref.transparency) = (vetro, vetro);
            b.app.sezione = Sezione::Impostazioni;
            pronto(&mut b, "Carbon");
            b.posa();
            b.punta(540., 300.);
            // Il primo si apre dal punto toccato; dal secondo in poi, in fretta, si vede subito quello giusto e basta.
            for (i, (e, ms)) in [("Cherry", 60.), ("Emerald", 90.), ("Ice", 30.), ("Midas", 400.), ("Sunset", 0.)].into_iter().enumerate() {
                pronto(&mut b, e);
                b.evento(Evento::Nessuno);
                assert_eq!(b.t.sfumando(), i == 0, "{e}");
                b.s.ora += ms;
                b.evento(Evento::Nessuno);
            }
            let subito = b.t.pixel().unwrap().2;
            b.posa();
            let fine = b.t.pixel().unwrap().2;
            // Restano da posarsi solo il segno in basso a sinistra e il contorno della scelta.
            let diversi = subito.iter().zip(&fine).filter(|(a, b)| a.abs_diff(**b) > 12).count();
            assert!(diversi < subito.len() / 50, "vetro={vetro}: {diversi} valori di altri stili");
        }
    }

    /// La pagina sul suo foglio, appoggiata allo sfondo, è la stessa disegnata sopra: in ogni pagina, chiara e scura.
    /// E quando lo sfondo si muove resta giusta senza rifarla.
    #[test]
    fn la_pagina_sul_foglio_e_la_stessa() {
        let filo = |scuro: bool| std::thread::spawn(move || {
            let _turno = Turno::prendi();
            let mut male = vec![];
            super::scene(1080., 720., &["home", "home-ghub", "informazioni", "pulsanti-assegnati", "sensibilita", "macro-pronta", "macro-tempi", "profili", "impostazioni", "impostazioni-vetro", "impostazioni-generali", "tastiera", "pulsanti-menu", "comandi", "tolto", "home-realistica"], |nome, mut b| {
                b.tema = TEMI.iter().position(|t| t.edizione == "Midas" && t.scuro == scuro).unwrap();
                b.app.pref.edition = "Midas".into();
                (b.t.vetro, b.app.pref.transparency) = (false, false);
                b.posa();
                b.posa();
                for deriva in [20.03f32, 20.3] {
                    b.t.deriva = deriva;
                    b.t.muta = false;
                    b.passata(Evento::Nessuno);
                    let intera = b.t.pixel().unwrap().2;
                    let foglio = if deriva < 20.1 {
                        assert!(b.t.stacca(true));
                        b.passata(Evento::Nessuno);
                        b.t.stacca(false);
                        b.t.pixel().unwrap().2
                    } else {
                        // Un altro istante, con la pagina disegnata in quello di prima.
                        b.t.deriva = 20.03;
                        assert!(b.t.stacca(true));
                        b.passata(Evento::Nessuno);
                        b.t.stacca(false);
                        b.t.deriva = deriva;
                        let mut tema = TEMI[b.tema];
                        tema.segno = b.app.pref.sfondo(tema.edizione);
                        assert_eq!(b.t.solo_sfondo(&tema), Some(true));
                        b.t.pixel().unwrap().2
                    };
                    // Le miniature degli sfondi possono restare indietro di un istante: conta tutto il resto.
                    let diversi = intera.iter().zip(&foglio).filter(|(a, b)| a.abs_diff(**b) > 3).count();
                    if diversi > if nome == "impostazioni" { 4000 } else { 60 } {
                        male.push(format!("{nome} scuro={scuro} a {deriva}: {diversi} valori diversi"));
                    }
                }
            });
            male
        });
        let v: Vec<String> = [true, false].map(filo).into_iter().flat_map(|f| f.join().unwrap()).collect();
        assert!(v.is_empty(), "{}", v.join("\n"));
    }

    /// Le impostazioni di chi gioca davvero: senza vetro, disegni realistici, sfondo che si muove. Quanto costa un'immagine
    /// a finestra ferma, e quanto un movimento del mouse mentre si trascina.
    #[test]
    #[ignore = "misura, non verifica"]
    fn costo_con_lo_sfondo_che_si_muove() {
        let _turno = Turno::prendi();
        for (nome, s) in [("home", Sezione::Home), ("pulsanti", Sezione::Pulsanti), ("sensibilita", Sezione::Sensibilita), ("macro", Sezione::Macro), ("impostazioni", Sezione::Impostazioni), ("tastiera", Sezione::Tastiera)] {
            let mut riga = format!("{nome:13}");
            for vetro in [false, true] {
                let mut b = Banco::nuovo(1080., 720., 1.);
                b.app.luci.tastiera = Some(super::tastiera_di_prova());
                b.app.cartelle_foto = vec![super::foto_di_qui()];
                b.app.senza_foto = false;
                b.app.sezione = s;
                b.app.adotta_luci();
                b.tema = TEMI.iter().position(|t| t.edizione == "Midas" && t.scuro).unwrap();
                (b.app.pref.edition, b.app.pref.real_images) = ("Midas".into(), true);
                (b.t.vetro, b.app.pref.transparency) = (vetro, vetro);
                b.posa();
                b.posa();
                let _ = b.t.pixel();
                for moto in [false, true] {
                    let (mut cpu, t) = (0., std::time::Instant::now());
                    for _ in 0..60 {
                        b.s.ora += 16.;
                        b.t.deriva += if moto { 0.016 } else { 0. };
                        let q = std::time::Instant::now();
                        b.t.muta = false;
                        b.passata(Evento::Nessuno);
                        cpu += q.elapsed().as_secs_f64();
                    }
                    let _ = b.t.pixel();
                    riga += &format!("  {}{}: {:5.2} ms ({:4.2} cpu)", if vetro { "vetro" } else { "senza" }, if moto { "+moto" } else { "" }, t.elapsed().as_secs_f64() * 1000. / 60., cpu * 1000. / 60.);
                }
            }
            println!("{riga}");
            // A finestra ferma: la pagina è già pronta, si muove solo ciò che ha dietro.
            let mut b = Banco::nuovo(1080., 720., 1.);
            b.app.sezione = s;
            b.tema = TEMI.iter().position(|t| t.edizione == "Midas" && t.scuro).unwrap();
            (b.t.vetro, b.t.deriva) = (false, 20.);
            b.posa();
            b.t.stacca(true);
            b.t.muta = false;
            b.passata(Evento::Nessuno);
            b.t.stacca(false);
            let (tema, t) = (TEMI[b.tema], std::time::Instant::now());
            for _ in 0..120 {
                b.t.deriva += 1. / 60.;
                assert_eq!(b.t.solo_sfondo(&tema), Some(true));
            }
            println!("              ferma, si muove lo sfondo: {:.2} ms", t.elapsed().as_secs_f64() * 1000. / 120.);
        }
    }

    /// Lo sfondo in movimento ridisegna tutto venti volte al secondo: deve costare poco.
    #[test]
    fn lo_sfondo_in_movimento_costa_poco() {
        let mut b = Banco::nuovo(1440., 780., 1.333);
        b.app.sezione = Sezione::Sensibilita;
        b.posa();
        let t = std::time::Instant::now();
        for _ in 0..40 {
            b.t.deriva += 0.05;
            b.evento(Evento::Nessuno);
        }
        let _ = b.t.pixel();
        let ms = t.elapsed().as_secs_f64() * 1000. / 40.;
        println!("pagina in movimento: {ms:.1} ms per immagine");
        // La pagina della tastiera si muove quasi sempre: è quella che pesa di più.
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.app.adotta_luci();
        (b.app.quadro_luci.effetto, b.app.quadro_luci.casuale) = (4, true);
        b.posa();
        let t = std::time::Instant::now();
        for _ in 0..40 {
            b.s.ora += 33.;
            b.evento(Evento::Nessuno);
        }
        let _ = b.t.pixel();
        let ms = t.elapsed().as_secs_f64() * 1000. / 40.;
        println!("tastiera in movimento: {ms:.1} ms per immagine");
        assert!(ms < 40., "{ms:.1} ms");
    }

    /// Rifare solo la tastiera dà la stessa immagine di rifare tutta la finestra, pixel per pixel, e costa molto meno.
    #[test]
    fn rifare_solo_la_tastiera_non_cambia_un_pixel() {
        let _turno = Turno::prendi();
        for (s, edizione, scuro, scala, e, vetro) in [(Sezione::Tastiera, "Oled", true, 1., 7, true), (Sezione::Tastiera, "Rose", false, 1.25, 4, true), (Sezione::Home, "Ice", true, 1.3333, 9, false), (Sezione::Home, "Oled", true, 1., 1, true)] {
            let mut b = Banco::nuovo(1280., 800., scala);
            b.tema = TEMI.iter().position(|t| t.edizione == edizione && t.scuro == scuro).unwrap();
            b.app.pref.edition = edizione.into();
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            b.app.sezione = s;
            b.t.vetro = vetro;
            b.posa();
            (b.app.quadro_luci.effetto, b.app.quadro_luci.luce, b.app.quadro_luci.toccata) = (e, 100, true);
            b.posa();
            b.posa();
            for giro in 0..5 {
                b.s.ora += 137.;
                let nodi = b.s.nodi.len();
                assert_eq!(b.app.leggero(&mut b.t, &mut b.s, true), Some(true), "{s:?} {edizione}: si può rifare solo lei");
                assert_eq!(b.s.nodi.len(), nodi, "ciò che si tocca resta com'era");
                let solo = b.t.pixel().unwrap().2;
                b.evento(Evento::Nessuno);
                let tutto = b.t.pixel().unwrap().2;
                let diversi = solo.iter().zip(&tutto).filter(|(a, b)| a.abs_diff(**b) > 2).count();
                let largo = (1280. * scala) as usize;
                let dove = solo.iter().zip(&tutto).enumerate().filter(|(_, (a, b))| a.abs_diff(**b) > 2).map(|(i, (a, b))| (i / 4 % largo, i / 4 / largo, a.abs_diff(*b)));
                let q = dove.fold((9999, 9999, 0, 0, 0), |q: (usize, usize, usize, usize, u8), (x, y, d)| (q.0.min(x), q.1.min(y), q.2.max(x), q.3.max(y), q.4.max(d)));
                assert!(diversi <= 24, "{s:?} {edizione}, giro {giro}: {diversi} valori diversi, in {q:?}; pezzi {:?}", b.app.vive);
            }
            // Con un menu aperto, o mentre qualcosa si anima, serve l'immagine intera.
            b.s.in_moto = true;
            assert_eq!(b.app.leggero(&mut b.t, &mut b.s, true), None);
        }
    }

    /// Come nella finestra vera: la tastiera si muove, il mouse passa, si clicca, si cambia scheda. Ogni immagine rifatta a pezzi
    /// deve essere uguale a quella rifatta per intero nello stesso istante.
    #[test]
    fn le_anteprime_non_lasciano_resti() {
        let _turno = Turno::prendi();
        let mut guai = vec![];
        for (edizione, tutto_vetro, scala) in [("Oled", false, 1.3333f32), ("Emerald", true, 1.25), ("Oled", true, 1.)] {
            let (l, a) = (1920. / scala, 1009. / scala);
            let mut b = Banco::nuovo(l, a, scala);
            b.tema = TEMI.iter().position(|t| t.edizione == edizione && t.scuro).unwrap();
            b.app.pref.edition = edizione.into();
            b.app.pref.backgrounds.insert("Oled".into(), "Crystals".into());
            b.app.pref.backgrounds.insert("Emerald".into(), "Waves".into());
            (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.app.pref.glass_tone) = (0, 100, "dark".into());
            b.app.pref.moving_background = false;
            if !tutto_vetro {
                b.app.pref.glass_off = ["vBarra", "vPannelli", "vMenu"].map(String::from).into();
            }
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            b.app.sezione = Sezione::Tastiera;
            b.app.adotta_luci();
            (b.app.quadro_luci.effetto, b.app.quadro_luci.luce, b.app.quadro_luci.toccata) = (9, 100, true);
            b.posa();
            b.posa();
            let mut seme = 7u32;
            let mut caso = move |n: u32| { seme = seme.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (seme >> 16) % n };
            for giro in 0..60 {
                match giro % 6 {
                    1 | 3 => { let (x, y) = (caso(l as u32) as f32, caso(a as u32) as f32); b.punta(x, y); }
                    4 => { let k = idn("effetto", caso(10) as usize); if let Some(r) = b.s.nodo(k).map(|n| n.r) { b.punta(r.cx(), r.cy()); b.evento(Evento::Giu(1, false)); b.evento(Evento::Su(1)); } }
                    5 if giro % 12 == 11 => { b.app.scheda_t = caso(2) as usize; }
                    _ => {}
                }
                for _ in 0..40 {
                    b.s.ora += 1000. / 60.;
                    b.s.in_moto = false;
                    b.passata_intera();
                    if !b.s.in_moto { break; }
                }
                for _ in 0..3 {
                    b.s.ora += 1000. / 60.;
                    if b.app.leggero(&mut b.t, &mut b.s, true) != Some(true) { break; }
                    let solo = b.t.pixel().unwrap().2;
                    b.passata_intera();
                    let tutto = b.t.pixel().unwrap().2;
                    let largo = 1920usize;
                    let q = solo.iter().zip(&tutto).enumerate().filter(|(_, (a, b))| a.abs_diff(**b) > 6).fold((9999usize, 9999usize, 0usize, 0usize, 0u32, 0u8), |q, (i, (a, b))| { let (x, y) = (i / 4 % largo, i / 4 / largo); (q.0.min(x), q.1.min(y), q.2.max(x), q.3.max(y), q.4 + 1, q.5.max(a.abs_diff(*b))) });
                    if q.4 > 40 {
                        guai.push(format!("{edizione} vetro {tutto_vetro}, giro {giro}, effetto {}: {} valori diversi fino a {}, in {:?}", b.app.quadro_luci.effetto, q.4, q.5, (q.0, q.1, q.2, q.3)));
                    }
                }
            }
        }
        assert!(guai.is_empty(), "{} immagini sbagliate\n{}", guai.len(), guai[..guai.len().min(25)].join("\n"));
    }
    /// Quanto costa il solo giro delle anteprime, quello che la finestra rifà di continuo.
    #[test]
    #[ignore = "misura, non verifica"]
    fn peso_delle_anteprime() {
        let _turno = Turno::prendi();
        for sezione in [Sezione::Tastiera, Sezione::Home] {
            for effetto in [0usize, 9, 4] {
                let mut b = Banco::nuovo(1440., 757., 1.3333);
                b.tema = TEMI.iter().position(|t| t.edizione == "Oled" && t.scuro).unwrap();
                b.app.pref.edition = "Oled".into();
                b.app.luci.tastiera = Some(super::tastiera_di_prova());
                b.app.sezione = sezione;
                b.app.adotta_luci();
                (b.app.quadro_luci.effetto, b.app.quadro_luci.luce, b.app.quadro_luci.toccata) = (effetto, 100, true);
                b.posa();
                b.posa();
                b.t.aspetta();
                let misura = |b: &mut Banco, intera: bool| {
                    let (mut cpu, mut tutto) = (vec![], vec![]);
                    for _ in 0..80 {
                        b.s.ora += 1000. / 180.;
                        let t = std::time::Instant::now();
                        if intera { b.passata_intera() } else { b.app.leggero(&mut b.t, &mut b.s, true); }
                        cpu.push(t.elapsed().as_secs_f64() * 1000.);
                        b.t.aspetta();
                        tutto.push(t.elapsed().as_secs_f64() * 1000.);
                    }
                    cpu.sort_by(f64::total_cmp);
                    tutto.sort_by(f64::total_cmp);
                    format!("processore {:.1}/{:.1}, con la scheda video {:.1}/{:.1}", cpu[40], cpu[72], tutto[40], tutto[72])
                };
                let (solo, intera) = (misura(&mut b, false), misura(&mut b, true));
                println!("{sezione:?} effetto {effetto}: a pezzi {solo} | intera {intera}");
            }
        }
    }
    /// Quanto costa ogni immagine di un'animazione vera, a tutto schermo e con le impostazioni più pesanti: su uno schermo
    /// da 180 Hz ce ne stanno 5,5 millisecondi. Ogni immagine aspetta che la scheda video abbia finito.
    #[test]
    #[ignore = "misura, non verifica"]
    fn peso_delle_animazioni() {
        let _turno = Turno::prendi();
        let clic = |b: &mut Banco, k| { let r = b.s.nodo(k).unwrap().r; b.punta(r.cx(), r.cy()); b.evento(Evento::Giu(1, false)); b.evento(Evento::Su(1)); };
        let gesti: [(&str, Sezione, &dyn Fn(&mut Banco)); 8] = [
            ("Home, passa su un pulsante", Sezione::Home, &|b| { let r = b.s.nodo(idn("modifica", 0)).unwrap().r; b.punta(r.cx(), r.cy()); }),
            ("Home, apre il mouse", Sezione::Home, &|b| clic(b, idn("modifica", 0))),
            ("Home, apre la tastiera", Sezione::Home, &|b| clic(b, id("apri tastiera"))),
            ("Home, apre la scheda madre", Sezione::Home, &|b| clic(b, id("apri scheda"))),
            ("Home, va a Impostazioni", Sezione::Home, &|b| b.app.vai(Sezione::Impostazioni)),
            ("Impostazioni, cambia scheda", Sezione::Impostazioni, &|b| clic(b, id("scheda imp") ^ ((1 + 7) << 8))),
            ("apre la ricerca", Sezione::Home, &|b| clic(b, id("comandi"))),
            ("apre il layout", Sezione::Home, &|b| clic(b, id("layout in alto"))),
        ];
        for (nome, s, gesto) in gesti {
            let mut b = Banco::nuovo(1536., 815., 1.25);
            b.tema = TEMI.iter().position(|t| t.edizione == "Emerald" && t.scuro).unwrap();
            b.app.pref.edition = "Emerald".into();
            (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.app.pref.glass_tone) = (0, 100, "dark".into());
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            b.app.scheda = Some(crate::scheda_madre::Scheda { nome: "PRIME Z370-P".into(), bios: "BIOS 3004".into() });
            b.app.sezione = s;
            b.app.adotta_luci();
            b.posa();
            b.posa();
            let _ = b.t.pixel();
            gesto(&mut b);
            let (mut cpu, mut tutto) = (vec![], vec![]);
            for _ in 0..120 {
                b.s.ora += 1000. / 180.;
                b.s.in_moto = false;
                let t = std::time::Instant::now();
                b.t.muta = false;
                b.passata(Evento::Nessuno);
                cpu.push(t.elapsed().as_secs_f64() * 1000.);
                b.t.aspetta();
                tutto.push(t.elapsed().as_secs_f64() * 1000.);
                if !b.s.in_moto { break; }
            }
            let dice = |v: &mut Vec<f64>| { v.sort_by(f64::total_cmp); format!("mezzo {:4.1}  al 90% {:4.1}  peggio {:5.1}", v[v.len() / 2], v[v.len() * 9 / 10], v[v.len() - 1]) };
            println!("{nome:<30} {:3} immagini   processore {}   con la scheda video {}", tutto.len(), dice(&mut cpu), dice(&mut tutto));
        }
    }

    /// Dopo un gesto, per quanto Aero continua a ridisegnare, e quando l'immagine ha smesso davvero di cambiare.
    #[test]
    #[ignore = "misura, non verifica"]
    fn code_delle_animazioni() {
        let _turno = Turno::prendi();
        let gesti: [(&str, Sezione, &dyn Fn(&mut Banco)); 7] = [
            ("passa su un pulsante", Sezione::Home, &|b| { let r = b.s.nodo(idn("modifica", 0)).unwrap().r; b.punta(r.cx(), r.cy()); }),
            ("cambia scheda", Sezione::Tastiera, &|b| { let r = b.s.nodo(id("scheda t")).map(|n| n.r).unwrap_or(crate::gfx::rett(560., 14., 200., 40.)); b.punta(r.x + r.l * 0.5, r.cy()); b.evento(Evento::Giu(1, false)); b.evento(Evento::Su(1)); }),
            ("cambia pagina", Sezione::Home, &|b| b.app.vai(Sezione::Sensibilita)),
            ("apre l'isoletta", Sezione::Tastiera, &|b| { let r = b.s.nodo(id("isola profilo")).unwrap().r; b.punta(r.cx(), r.cy()); b.evento(Evento::Giu(1, false)); b.evento(Evento::Su(1)); }),
            ("Layout", Sezione::Home, &|b| { let r = b.s.nodo(id("layout in alto")).unwrap().r; b.punta(r.cx(), r.cy()); b.evento(Evento::Giu(1, false)); b.evento(Evento::Su(1)); }),
            ("Home, apre il mouse", Sezione::Home, &|b| { let r = b.s.nodo(idn("modifica", 0)).unwrap().r; b.punta(r.cx(), r.cy()); b.evento(Evento::Giu(1, false)); b.evento(Evento::Su(1)); }),
            ("cambia pagina in basso", Sezione::Home, &|b| b.app.vai(Sezione::Impostazioni)),
        ];
        for (nome, s, gesto) in gesti {
            let mut b = Banco::nuovo(1280., 800., 1.);
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            b.app.sezione = s;
            b.posa();
            b.posa();
            gesto(&mut b);
            let (mut finita, mut ultima, mut prima) = (0, 0, vec![]);
            for i in 1..400 {
                b.s.ora += 1000. / 120.;
                b.s.in_moto = false;
                b.evento(Evento::Nessuno);
                let px = b.t.pixel().unwrap().2;
                if !prima.is_empty() && px.iter().zip(&prima).any(|(a, b): (&u8, &u8)| a.abs_diff(*b) > 1) { ultima = i; }
                prima = px;
                if !b.s.in_moto { finita = i; break; }
            }
            println!("{nome:<24} si ferma a {:4.0} ms, ultima differenza visibile a {:4.0} ms", finita as f64 * 1000. / 120., ultima as f64 * 1000. / 120.);
        }
    }

    /// Quanto costa davvero un'immagine nelle situazioni in cui Aero si muove: processore di questo filo, e pagina per pagina.
    #[test]
    #[ignore = "misura, non verifica"]
    fn costi() {
        let _turno = Turno::prendi();
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> isize;
            fn QueryThreadCycleTime(filo: isize, cicli: *mut u64) -> i32;
        }
        let filo = || unsafe {
            let mut n = 0u64;
            assert_ne!(QueryThreadCycleTime(GetCurrentThread(), &mut n), 0);
            n as f64
        };
        // I cicli diventano millisecondi col ritmo vero di questo processore, misurato qui.
        let (c0, t0) = (filo(), std::time::Instant::now());
        while t0.elapsed().as_millis() < 60 { std::hint::black_box(c0.sqrt()); }
        let per_ms = (filo() - c0) / t0.elapsed().as_secs_f64() / 1000.;
        let prova = |nome: &str, ogni: f64, prepara: &dyn Fn(&mut Banco), passo: &dyn Fn(&mut Banco, usize)| {
            let mut b = Banco::nuovo(1080., 720., 1.);
            b.app.pref.edition = "Oled".into();
            b.app.pref.backgrounds.insert("Oled".into(), "None".into());
            b.tema = TEMI.iter().position(|t| t.edizione == "Oled" && t.scuro).unwrap();
            (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.app.pref.glass_tone) = (0, 0, "dark".into());
            b.app.pref.glass_off = ["vBarra", "vPannelli", "vMenu"].map(String::from).to_vec();
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            prepara(&mut b);
            b.posa();
            b.posa();
            const N: usize = 60;
            let (c, t) = (filo(), std::time::Instant::now());
            for i in 0..N {
                b.s.ora += ogni;
                passo(&mut b, i);
            }
            let cpu = (filo() - c) / per_ms / N as f64;
            let _ = b.t.pixel();
            println!("{nome:<26} processore {cpu:5.2} ms, in tutto {:5.2} ms per immagine", t.elapsed().as_secs_f64() * 1000. / N as f64);
        };
        let fermo = |b: &mut Banco, _: usize| b.evento(Evento::Nessuno);
        prova("home ferma", 16., &|b| b.app.sezione = Sezione::Home, &fermo);
        for (i, e) in crate::falchion::EFFECTS.iter().enumerate() {
            prova(&format!("tastiera, {e}"), 33., &|b| { b.app.sezione = Sezione::Tastiera; b.posa(); b.app.quadro_luci.effetto = i; b.app.quadro_luci.casuale = i == 4; }, &fermo);
        }
        let giri = std::cell::Cell::new(0usize);
        let solo = |b: &mut Banco, _: usize| { giri.set(giri.get() + 1); assert!(b.app.leggero(&mut b.t, &mut b.s, giri.get().is_multiple_of(2)).is_some()); };
        for i in [4, 7, 9] {
            prova(&format!("solo la tastiera, {}", crate::falchion::EFFECTS[i]), 16., &|b| { b.app.sezione = Sezione::Tastiera; b.posa(); b.app.quadro_luci.effetto = i; b.app.quadro_luci.casuale = i == 4; }, &solo);
        }
        prova("solo la tastiera, Home", 16., &|b| { b.app.sezione = Sezione::Home; b.posa(); b.app.quadro_luci.effetto = 4; b.app.quadro_luci.toccata = true; }, &solo);
        prova("home con arcobaleno", 33., &|b| { b.app.sezione = Sezione::Home; b.posa(); b.app.quadro_luci.effetto = 4; b.app.quadro_luci.toccata = true; }, &fermo);
        prova("pulsanti", 16., &|b| b.app.sezione = Sezione::Pulsanti, &fermo);
        prova("puntatore che passa", 6., &|b| b.app.sezione = Sezione::Impostazioni, &|b, i| b.punta(300. + i as f32 * 5., 300. + (i % 7) as f32 * 20.));
        prova("menu che esce", 6., &|b| { b.app.sezione = Sezione::Pulsanti; b.posa(); b.clic(id("right")); }, &|b, i| {
            if i % 30 == 0 { b.evento(Evento::Tasto(Tasto { vk: tasti::ESC, ctrl: false, maiusc: false, alt: false })); }
            b.evento(Evento::Nessuno);
        });
    }

    /// Ogni animazione, immagine per immagine, a schermo intero e con la scheda video che finisce davvero il lavoro.
    #[test]
    #[ignore = "misura, non verifica"]
    fn tempi_delle_animazioni() {
        let _turno = Turno::prendi();
        let scorre = std::cell::Cell::new(0f32);
        let prova = |nome: &str, prepara: &dyn Fn(&mut Banco), via: &dyn Fn(&mut Banco)| {
            scorre.set(0.);
            let (l, a) = (1920f32, 1040.);
            let z = crate::finestra::zoom(l, a);
            let mut b = Banco::nuovo(l / z, a / z, z);
            b.app.pref.edition = "BlackIce".into();
            b.tema = TEMI.iter().position(|t| t.edizione == "BlackIce" && t.scuro).unwrap();
            (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.app.pref.glass_tone) = (0, 0, "dark".into());
            b.app.pref.glass_off = ["vBarra", "vPannelli", "vMenu"].map(String::from).to_vec();
            b.app.luci.tastiera = Some(super::tastiera_di_prova());
            prepara(&mut b);
            b.posa();
            b.posa();
            via(&mut b);
            let mut tempi = vec![];
            for _ in 0..90 {
                b.s.ora += 1000. / 179.;
                b.t.deriva += scorre.get();
                let t = std::time::Instant::now();
                // Come nella finestra quando non succede nulla: un passaggio solo.
                b.t.muta = false;
                b.passata(Evento::Nessuno);
                b.t.aspetta();
                tempi.push(t.elapsed().as_secs_f64() * 1000.);
                if !b.s.in_moto && scorre.get() == 0. { break }
            }
            let mut o = tempi.clone();
            o.sort_by(f64::total_cmp);
            println!("{nome:<30} {:2} immagini, media {:5.1}, metà {:5.1}, peggiore {:5.1} ms, oltre 5,6: {:2}, oltre 16,7: {:2}   prime: {}", tempi.len(), tempi.iter().sum::<f64>() / tempi.len() as f64, o[o.len() / 2], o[o.len() - 1], tempi.iter().filter(|t| **t > 5.6).count(), tempi.iter().filter(|t| **t > 16.7).count(), tempi.iter().map(|t| format!("{t:.0}")).collect::<Vec<_>>().join(" "));
        };
        let sul_posto = |b: &mut Banco, k: Id| {
            let r = b.s.nodo(k).unwrap().r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Giu(1, false));
            b.evento(Evento::Su(1));
        };
        for vera in [false, true] {
            let casa = move |b: &mut Banco| { b.app.pref.real_images = vera; b.app.sezione = Sezione::Home; };
            prova(if vera { "mouse realistico, arriva" } else { "mouse, arriva" }, &casa, &|b| sul_posto(b, idn("modifica", 0)));
            prova(if vera { "mouse realistico, torna" } else { "mouse, torna" }, &move |b| { b.app.pref.real_images = vera; b.app.sezione = Sezione::Pulsanti; }, &|b| sul_posto(b, id("torna home")));
        }
        prova("tastiera, arriva", &|b| b.app.sezione = Sezione::Home, &|b| sul_posto(b, id("apri tastiera")));
        prova("tastiera, torna", &|b| b.app.sezione = Sezione::Tastiera, &|b| sul_posto(b, id("torna home")));
        prova("Home, Impostazioni", &|b| b.app.sezione = Sezione::Home, &|b| b.app.vai(Sezione::Impostazioni));
        prova("Pulsanti, Sensibilità", &|b| b.app.sezione = Sezione::Pulsanti, &|b| b.app.vai(Sezione::Sensibilita));
        prova("Sensibilità, Macro", &|b| b.app.sezione = Sezione::Sensibilita, &|b| b.app.vai(Sezione::Macro));
        prova("menu di un pulsante", &|b| b.app.sezione = Sezione::Pulsanti, &|b| sul_posto(b, id("right")));
        prova("ricerca", &|b| b.app.sezione = Sezione::Home, &|b| sul_posto(b, id("comandi")));
        prova("disposizione", &|b| b.app.sezione = Sezione::Home, &|b| sul_posto(b, id("layout in alto")));
        prova("menu profilo tastiera", &|b| b.app.sezione = Sezione::Tastiera, &|b| sul_posto(b, id("isola profilo")));
        prova("cambio di stile", &|b| b.app.sezione = Sezione::Impostazioni, &|b| { b.app.pref.edition = "Crimson".into(); b.tema = TEMI.iter().position(|t| t.edizione == "Crimson" && t.scuro).unwrap_or(2); });
        for (nome, sfondo) in [("petali che cadono", "Petals"), ("onde che scorrono", "Waves"), ("stelle, impostazioni", "Stars")] {
            prova(nome, &|b| {
                b.app.sezione = if sfondo == "Stars" { Sezione::Impostazioni } else { Sezione::Home };
                b.app.pref.backgrounds.insert("BlackIce".into(), sfondo.into());
            }, &|_| scorre.set(1. / 60.));
        }
        prova("interruttore", &|b| { b.app.sezione = Sezione::Impostazioni; b.app.pagina_imp = 2; }, &|b| sul_posto(b, id("restaAttivo")));
    }

    /// Ogni pagina è pronta entro un fotogramma, anche la prima volta.
    #[test]
    fn cambiare_pagina_e_immediato() {
        let mut b = banco(Sezione::Pulsanti);
        let nodi = b.s.nodi.len();
        for (s, ..) in PAGINE {
            b.app.scalda(&mut b.t, &mut b.s, TEMI[0], s);
        }
        assert_eq!((b.app.sezione, b.s.nodi.len()), (Sezione::Pulsanti, nodi), "preparare una pagina non lascia tracce");
        for i in [2, 3, 0, 1, 2, 3, 0] {
            let t = std::time::Instant::now();
            b.evento(Evento::Tasto(Tasto { vk: b'3' as u16 + i, ctrl: true, maiusc: false, alt: false }));
            let ms = t.elapsed().as_secs_f64() * 1000.;
            println!("pagina {i}: {ms:.1} ms");
            assert!(ms < 100., "pagina {i}: {ms:.1} ms");
        }
    }

    #[test]
    fn un_effetto_porta_con_se_le_sue_scelte_e_i_tasti_si_premono() {
        let mut b = banco(Sezione::Tastiera);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.posa();
        let ultimo = |b: &Banco| match b.app.effetti.last() {
            Some(Effetto::Luci(crate::luci::Lavoro::Imposta { quadro, .. })) => quadro.clone(),
            x => panic!("{x:?}"),
        };
        // Arcobaleno: colori suoi, poi i propri; la direzione viaggia col comando.
        b.clic(idn("effetto", 4));
        assert_eq!((ultimo(&b).effect.as_str(), ultimo(&b).random), ("wave", true));
        b.app.luci.in_corso = None;
        b.clic(id("direzione"));
        b.posa();
        assert!((0..9).all(|i| b.s.nodo(idn("direzione m", i)).is_some()), "nove direzioni col loro nome");
        b.clic(idn("direzione m", 2));
        assert_eq!(ultimo(&b).direction, "up");
        b.app.luci.in_corso = None;
        b.clic(id("colori a caso"));
        b.app.luci.in_corso = None;
        b.clic(idn("slot colore", 1));
        b.clic(idn("colore", 0));
        assert_eq!((ultimo(&b).random, ultimo(&b).color2.as_deref()), (false, Some("#FF3E57")));
        // Si aggiungono fino a sei colori, si toglie quello scelto, e l'ultimo rimasto non si toglie.
        for n in 3..=6 {
            b.app.luci.in_corso = None;
            b.clic(id("aggiungiColore"));
            assert_eq!((ultimo(&b).more.len() + 2, b.app.slot_colore), (n, n - 1));
        }
        b.app.luci.in_corso = None;
        assert!(b.s.nodo(id("aggiungiColore")).is_none(), "sei bastano");
        let via = b.app.quadro_luci.colori[2];
        b.clic(idn("slot colore", 2));
        b.clic(id("togliColore"));
        assert!(b.app.quadro_luci.colori.len() == 5 && !b.app.quadro_luci.colori.contains(&via), "va via proprio quello");
        for n in (1..5).rev() {
            b.app.luci.in_corso = None;
            b.clic(id("togliColore"));
            assert_eq!(b.app.quadro_luci.colori.len(), n);
        }
        assert!(b.s.nodo(id("togliColore")).unwrap().spento && ultimo(&b).color2.is_none());
        b.app.luci.in_corso = None;
        b.clic(id("aggiungiColore"));
        assert!(ultimo(&b).color2.is_some());
        // Il ciclo non ha colori da scegliere; spento manda luce zero e ricorda quella di prima.
        b.app.luci.in_corso = None;
        b.clic(idn("effetto", 2));
        assert!(b.s.nodo(idn("colore", 0)).is_none() && ultimo(&b).color2.is_none());
        b.app.luci.in_corso = None;
        b.clic(id("luci accese"));
        assert_eq!(ultimo(&b).brightness, 0);
        // Un tasto vero abbassa quello disegnato e non aziona i comandi della pagina.
        b.app.effetti.clear();
        let ora = b.s.ora;
        b.app.tasto_fisico(0x39, true, ora);
        b.tasto(tasti::SPAZIO);
        assert!(b.app.tasti_giu.len() == 1 && b.app.effetti.is_empty() && b.app.tocchi.len() == 1);
        b.app.tasto_fisico(0x39, false, ora);
        assert!(b.app.tasti_giu.is_empty());
    }

    #[test]
    fn il_mouse_vola_dalla_home_alla_sua_pagina_e_ritorno() {
        let mut b = banco(Sezione::Home);
        b.posa();
        assert_eq!(b.app.volo, 0.);
        let r = b.s.nodo(idn("modifica", 0)).unwrap().r;
        b.punta(r.cx(), r.cy());
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        b.s.ora += 90.;
        b.evento(Evento::Nessuno);
        let v = b.app.volo;
        assert!((0.02..0.9).contains(&v), "a metà strada: {v}");
        // Tornando indietro a metà si riparte da lì.
        b.clic(id("torna home"));
        assert!(b.app.volo < 0.01);
        // Da un'altra pagina del mouse è già al suo posto.
        b.app.sezione = Sezione::Sensibilita;
        b.posa();
        b.app.sezione = Sezione::Pulsanti;
        b.evento(Evento::Nessuno);
        assert!(b.app.volo > 0.99, "{}", b.app.volo);
    }

    #[test]
    fn passare_sul_mouse_accende_l_etichetta_e_viceversa() {
        let mut b = banco(Sezione::Pulsanti);
        b.punta(480., 250.);
        assert_eq!(b.app.sopra_parte, Some("left"));
        let r = b.s.nodo(id("right")).unwrap().r;
        b.punta(r.cx(), r.cy());
        assert_eq!(b.app.sopra_parte, Some("right"));
        // La pressione vera dei tasti laterali.
        b.evento(Evento::Giu(5, false));
        assert!(b.app.premuti[3]);
        b.evento(Evento::Su(5));
        assert!(!b.app.premuti[3]);
        // E il clic sul disegno apre il menu del tasto.
        b.punta(480., 250.);
        b.evento(Evento::Giu(1, false));
        b.evento(Evento::Su(1));
        assert!(matches!(&b.app.menu, Some((Menu::Pulsante { quale: "left", .. }, _))));
    }

    #[test]
    fn macro_registra_modifica_e_assegna() {
        let mut b = banco(Sezione::Macro);
        b.clic(id("nuova macro"));
        b.clic(id("registra"));
        let k = |vk| Tasto { vk, ctrl: false, maiusc: false, alt: false };
        for (e, attesa) in [(Evento::Tasto(k(17)), 0.), (Evento::Tasto(k(67)), 120.), (Evento::Rilascio(k(67)), 80.)] {
            b.s.ora += attesa;
            b.evento(e);
        }
        // Fermare rilascia il tasto rimasto giù.
        b.tasto(tasti::ESC);
        let m = b.app.bozza_macro.clone().unwrap();
        let v: Vec<(u8, i32)> = m.events.iter().map(|p| (p.kind as u8, p.value)).collect();
        assert_eq!(v, [(0, 17), (4, 120), (0, 67), (4, 80), (1, 67), (1, 17)]);
        assert_eq!(b.app.archivio.doc.macros.last(), Some(&m));
        // Cambiare un tasto cambia anche il rilascio.
        b.clic(idn("passo", 2));
        b.clic(idn("evento", 0));
        b.tasto(86);
        assert_eq!((b.app.bozza_macro.as_ref().unwrap().events[2].value, b.app.bozza_macro.as_ref().unwrap().events[4].value), (86, 86));
        b.clic(idn("pausa", 0));
        b.scrivi("250");
        b.tasto(tasti::INVIO);
        assert_eq!(b.app.bozza_macro.as_ref().unwrap().events[1].value, 250);
        // Una parola sola cambia tutti i tempi, e quelli veri si possono rimettere.
        let veri = b.app.bozza_macro.as_ref().unwrap().events.clone();
        b.clic(id("velocita") ^ ((2 + 7) << 8));
        assert_eq!(crate::macro_vista::pausa_uguale(&b.app.bozza_macro.as_ref().unwrap().events), Some(20));
        b.clic(id("velocita") ^ ((3 + 7) << 8));
        assert_eq!(b.app.bozza_macro.as_ref().unwrap().events, veri);
        b.clic(idn("assegna", 4));
        assert_eq!(b.app.archivio.assegnata("superlight2:PROVA", "back").map(|m| m.id.clone()), Some(m.id));
        // Prova: parte solo a fine conto e si può annullare.
        b.app.effetti.clear();
        let ora = b.s.ora;
        b.clic(id("prova"));
        assert!(b.app.conto.is_some_and(|c| c > ora));
        b.clic(id("prova"));
        assert!(b.app.conto.is_none() && b.app.effetti.is_empty());
    }

    #[test]
    fn impostazioni_da_tastiera() {
        let mut b = banco(Sezione::Pulsanti);
        b.clic(id("barra") ^ ((2 + 7) << 8));
        assert_eq!(b.app.sezione, Sezione::Impostazioni);
        b.clic(idn("edizione", 3));
        assert!(matches!(b.app.effetti.last(), Some(Effetto::Preferenze(p)) if p.edition == "BlackIce" && p.mode == b.app.pref.mode), "l'edizione non tocca chiaro e scuro");
        b.clic(id("modalita") ^ ((1 + 7) << 8));
        b.clic(idn("sfondo", 4));
        assert!(matches!(b.app.effetti.last(), Some(Effetto::Preferenze(p)) if p.backgrounds.get(&p.edition).map(String::as_str) == Some("Folds")), "lo sfondo si sceglie a parte");
        b.clic(id("scheda imp") ^ ((1 + 7) << 8));
        b.clic(id("trasparenza"));
        assert!(matches!(b.app.effetti.last(), Some(Effetto::Preferenze(p)) if !p.transparency));
        b.clic(id("scheda imp") ^ ((3 + 7) << 8));
        b.clic(idn("lingua", 2));
        assert!(matches!(b.app.effetti.last(), Some(Effetto::Preferenze(p)) if p.language == "ro"));
        // La pagina segue il focus fino in fondo.
        for _ in 0..60 {
            b.tasto(tasti::TAB);
            let n = b.s.fuoco.and_then(|f| b.s.nodo(f)).expect("focus");
            assert!(n.r.y > 0. && n.r.basso() < 720., "{}", n.nome);
        }
        // "Memoria integrata" porta alla scheda Profili, e anche lì la pagina segue il focus.
        b.clic(id("barra") ^ ((1 + 7) << 8));
        b.clic(idn("memoria", 0));
        assert!(b.app.sezione == Sezione::Profili && b.app.pannello.is_none());
        for _ in 0..40 {
            b.tasto(tasti::TAB);
            let n = b.s.fuoco.and_then(|f| b.s.nodo(f)).expect("focus");
            assert!(n.r.y > 0. && n.r.basso() < 720., "{}", n.nome);
        }
    }

    /// Oltre l'ultima voce la pillola cede ancora qualche punto, sempre meno, e lasciandola torna a posto.
    #[test]
    fn a_fine_corsa_il_selettore_cede_e_torna() {
        let mut b = banco(Sezione::Pulsanti);
        b.app.vai(Sezione::Impostazioni);
        b.posa();
        let r = b.s.nodo(id("barra") ^ ((2 + 7) << 8)).unwrap().r;
        let dove = |b: &Banco| b.s.molle[&(id("barra") ^ 2)].x;
        let fermo = dove(&b);
        b.s.mouse = (r.cx(), r.cy());
        b.s.sopra = b.s.colpito();
        b.passata(Evento::Giu(1, false));
        let mut prima = fermo;
        for oltre in [40., 120., 400.] {
            b.s.mouse = (r.cx() + oltre, r.cy());
            b.passata(Evento::Muovi);
            b.posa();
            assert!(dove(&b) > prima, "{oltre}: {} {prima}", dove(&b));
            prima = dove(&b);
        }
        assert!((prima - fermo) * (r.destra() - b.s.nodo(id("barra") ^ (7 << 8)).unwrap().r.x) < 18.5, "non esce mai più di 18 punti");
        b.s.mouse = (r.cx(), r.cy());
        b.passata(Evento::Su(1));
        b.posa();
        assert!((dove(&b) - fermo).abs() < 0.004 && b.app.sezione == Sezione::Impostazioni);
    }

    #[test]
    fn tastiera_un_comando_e_solo_se_richiesto() {
        let mut b = banco(Sezione::Pulsanti);
        b.app.luci.tastiera = Some(super::tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.app.adotta_luci();
        b.posa();
        assert!(b.app.effetti.is_empty());
        b.clic(idn("colore", 4));
        assert!(matches!(b.app.effetti.last(), Some(Effetto::Luci(crate::luci::Lavoro::Imposta { quadro, presa: false, .. })) if quadro.color == "#48CFFF" && quadro.brightness == 60));
        // Aura parte soltanto dal suo pulsante.
        b.app.luci.in_corso = None;
        b.app.effetti.clear();
        b.clic(id("scheda t") ^ ((2 + 7) << 8));
        assert!(b.app.effetti.is_empty());
        b.clic(id("aura prendi"));
        assert!(matches!(b.app.effetti.last(), Some(Effetto::Luci(crate::luci::Lavoro::Imposta { presa: true, tutti: false, .. }))));
        // Collegata, si spegne un dispositivo alla volta e gli altri effetti restano a disposizione.
        b.app.luci.in_corso = None;
        b.app.luci.tastiera = Some(super::aura_di_prova());
        b.app.effetti.clear();
        b.posa();
        b.clic(idn("aura dispositivo", 1));
        assert_eq!(b.app.effetti.last(), Some(&Effetto::Luci(crate::luci::Lavoro::Dispositivo(1, false))));
    }

    #[test]
    fn scollegato_blocca_i_comandi_e_conserva() {
        let mut b = banco(Sezione::Sensibilita);
        let s = mouse(&mut b).slot(1).unwrap().clone();
        let z = Bozza { frequenza: 6, ..mouse(&mut b).bozza(&s) };
        mouse(&mut b).bozze.insert(1, z);
        mouse(&mut b).assente = Some(Assenza::Scollegato);
        mouse(&mut b).letto.batteria = None;
        b.posa();
        assert_eq!(b.app.stato_memoria(), StatoMemoria::DaScrivere(1, true));
        assert!(b.s.nodo(id("scrivi")).unwrap().spento && b.s.nodo(idn("cursore dpi", 0)).unwrap().spento);
        assert!(b.s.nodi.iter().any(|n| n.nome.contains("scollegato")));
        b.app.sezione = Sezione::Home;
        b.posa();
        assert!(b.s.nodi.iter().any(|n| n.nome == "Non disponibile"), "la batteria non si inventa");
    }

    /// Il contrasto si misura sui pixel che il testo ha davvero sotto, vetro compreso, anche
    /// col vetro del tutto limpido e lo sfondo in movimento.
    #[test]
    fn contrasto_dei_testi_sul_vetro_primi() {
        contrasto(0..TEMI.len() / 2);
    }
    #[test]
    fn contrasto_dei_testi_sul_vetro_ultimi() {
        contrasto(TEMI.len() / 2..TEMI.len());
    }
    /// I testi con meno di 4,5 a 1 contro ciò che hanno davvero sotto, e dove stanno.
    fn poco_leggibili(b: &Banco) -> Vec<(f32, Rett)> {
        let (l, a, px) = b.t.pixel().unwrap();
        let mut v = vec![];
        for (r, c) in b.t.scritti.borrow().iter() {
            // I comandi spenti e le parti che svaniscono non contano.
            if c.0[3] < 0.95 || (b.s.modale && !b.s.nodi.iter().any(|n| n.strato >= 2 && n.r.contiene(r.cx(), r.cy()))) {
                continue;
            }
            let mut q = vec![];
            for y in (r.y.max(0.) as u32..(r.basso() as u32).min(a)).step_by(2) {
                for x in (r.x.max(0.) as u32..(r.destra() as u32).min(l)).step_by(2) {
                    let p = ((y * l + x) * 4) as usize;
                    let f = crate::tema::Colore([px[p + 2], px[p + 1], px[p], 255].map(|v| f32::from(v) / 255.));
                    q.push(c.contrasto(f));
                }
            }
            q.sort_by(f32::total_cmp);
            // Una linea sottile dello sfondo può passare sotto una lettera: conta il 5% peggiore.
            if let Some(k) = q.get(q.len() / 20).filter(|k| **k < 4.5) {
                v.push((*k, *r));
            }
        }
        v
    }
    /// Qualunque foto si scelga i testi si leggono: bianca, nera, a scacchi e coi colori pieni.
    #[test]
    fn con_ogni_foto_i_testi_si_leggono() {
        // La prima tela accende ciò che serve a leggere e scrivere immagini.
        let _tela = Banco::nuovo(200., 200., 1.);
        type Punto = fn(u32, u32) -> [u8; 4];
        let foto: [(&str, Punto); 4] = [
            ("bianca", |_, _| [255; 4]), ("nera", |_, _| [0, 0, 0, 255]),
            ("scacchi", |x, y| if (x / 40 + y / 40) % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] }),
            ("colori", |x, y| [if x < 300 { 255 } else { 0 }, if (200..700).contains(&x) { 255 } else { 0 }, if y > 300 { 255 } else { 0 }, 255]),
        ];
        let mut v = vec![];
        for (nome, punto) in foto {
            let dir = std::env::temp_dir().join(format!("aero-foto-{nome}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let px: Vec<u8> = (0..600u32).flat_map(|y| (0..900u32).flat_map(move |x| punto(x, y))).collect();
            crate::gfx::salva_png(&dir.join("prova.png"), 900, 600, &px).unwrap();
            let copia = crate::gfx::copia_immagine(&dir.join("prova.png"), &dir.join(crate::app::SFONDO_MIO)).unwrap();
            super::scene(1240., 780., &["home", "pulsanti", "informazioni", "impostazioni", "comandi", "tastiera"], |scena, mut b| {
                for scuro in [true, false] {
                    b.tema = TEMI.iter().position(|t| t.scuro == scuro).unwrap();
                    b.app.dati = dir.clone();
                    b.app.metti_immagine(copia.clone());
                    for e in std::mem::take(&mut b.app.effetti) {
                        if let Effetto::Preferenze(p) = e { b.app.pref = *p; }
                    }
                    b.t.senza_testo = true;
                    b.posa();
                    assert!(b.t.ha_immagine());
                    v.extend(poco_leggibili(&b).into_iter().map(|(k, r)| format!("{nome} {scena} scuro={scuro}: {k:.2} a {:.0},{:.0}", r.x, r.y)));
                }
            });
            // La foto dopo prende il posto della copia di prima.
            let nuova = crate::gfx::copia_immagine(&dir.join("prova.png"), &dir.join(crate::app::SFONDO_MIO)).unwrap();
            assert_eq!(std::fs::read_dir(dir.join(crate::app::SFONDO_MIO)).unwrap().count(), 1, "{nuova}");
            assert!(crate::gfx::copia_immagine(&dir.join("non-c-e.png"), &dir).is_err());
            let _ = std::fs::remove_dir_all(&dir);
        }
        assert!(v.is_empty(), "{} testi poco leggibili\n{}", v.len(), v.join("\n"));
    }
    const PAGINE_PRINCIPALI: [&str; 11] = ["home", "informazioni", "pulsanti-assegnati", "sensibilita", "sensibilita-memoria", "macro-pronta", "macro-tempi", "profili", "impostazioni", "impostazioni-vetro", "tastiera"];

    /// Ogni comando che si raggiunge col Tab mostra dove si è: attorno a lui cambia qualcosa, e in modo che si veda.
    #[test]
    fn il_focus_si_vede_su_ogni_comando() {
        let filo = |scuro: bool| std::thread::spawn(move || {
            let _turno = Turno::prendi();
            let mut male = vec![];
            super::scene(1240., 780., &PAGINE_PRINCIPALI, |scena, mut b| {
                b.tema = TEMI.iter().position(|t| t.edizione == "Carbon" && t.scuro == scuro).unwrap();
                // Ciò che si muove da solo cambierebbe i punti anche senza focus.
                b.s.riduci = true;
                b.posa();
                b.s.fuoco = None;
                b.posa();
                let (l, a, fermo) = b.t.pixel().unwrap();
                let mut visti = std::collections::HashSet::new();
                for _ in 0..90 {
                    b.s.fuoco_avanti(false);
                    let Some(k) = b.s.fuoco else { break };
                    if !visti.insert(k) { break }
                    // Due immagini: la prima può far scorrere la pagina, e allora il confronto non varrebbe.
                    let scorri = b.app.scorri_pagina;
                    b.posa();
                    let Some(n) = b.s.nodo(k).cloned() else { continue };
                    if b.app.scorri_pagina != scorri {
                        b.s.fuoco = None;
                        b.app.scorri_pagina = scorri;
                        b.posa();
                        b.s.fuoco = Some(k);
                        continue;
                    }
                    let (_, _, ora) = b.t.pixel().unwrap();
                    let q = n.r.stringi(-8.);
                    let mut cambiati = 0;
                    for y in q.y.max(0.) as u32..(q.basso() as u32).min(a) {
                        for x in q.x.max(0.) as u32..(q.destra() as u32).min(l) {
                            let p = ((y * l + x) * 4) as usize;
                            cambiati += u32::from((0..3).any(|i| fermo[p + i].abs_diff(ora[p + i]) > 40));
                        }
                    }
                    // Un filo di un punto attorno al comando più piccolo ne accende già più di cento.
                    if cambiati < 60 {
                        male.push(format!("{scena} scuro={scuro}: {} ({:?}), {cambiati} punti", n.nome, n.ruolo));
                    }
                }
            });
            male
        });
        let v: Vec<String> = [true, false].map(filo).into_iter().flat_map(|f| f.join().unwrap()).collect();
        assert!(v.is_empty(), "{} comandi senza focus visibile\n{}", v.len(), v.join("\n"));
    }

    /// Chi ascolta invece di guardare: ogni comando ha un nome, e due comandi diversi della stessa pagina non hanno lo stesso.
    #[test]
    fn ogni_comando_ha_un_nome_da_leggere() {
        let _turno = Turno::prendi();
        SOLO_MISURE.set(true);
        let mut male = vec![];
        super::scene(1240., 780., &[], |scena, b| {
            let minimo = if b.s.modale { 2 } else { 0 };
            let mut visti = std::collections::HashMap::new();
            for n in b.s.nodi.iter().filter(|n| n.strato >= minimo && !matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato | Ruolo::Zona)) {
                if n.nome.trim().is_empty() {
                    male.push(format!("{scena}: {:?} senza nome a {:.0},{:.0}", n.ruolo, n.r.x, n.r.y));
                } else if !n.spento && let Some(altro) = visti.insert((n.nome.clone(), format!("{:?}", n.ruolo), n.valore.clone()), n.id) && altro != n.id {
                    male.push(format!("{scena}: due \"{}\" ({:?})", n.nome, n.ruolo));
                }
            }
        });
        SOLO_MISURE.set(false);
        male.sort();
        male.dedup();
        assert!(male.is_empty(), "{}\n{}", male.len(), male.join("\n"));
    }

    /// Col contrasto elevato di Windows ogni testo si legge almeno sette a uno.
    #[test]
    fn col_contrasto_elevato_si_legge_tutto() {
        let _turno = Turno::prendi();
        let mut male = vec![];
        super::scene(1240., 780., &PAGINE_PRINCIPALI, |scena, mut b| {
            (b.contrasto, b.t.vetro, b.app.vetro_no, b.t.senza_testo) = (true, false, true, true);
            b.posa();
            let (l, a, px) = b.t.pixel().unwrap();
            for (r, c) in b.t.scritti.borrow().iter().filter(|x| x.1.0[3] >= 0.95) {
                let mut q = vec![];
                for y in (r.y.max(0.) as u32..(r.basso() as u32).min(a)).step_by(2) {
                    for x in (r.x.max(0.) as u32..(r.destra() as u32).min(l)).step_by(2) {
                        let p = ((y * l + x) * 4) as usize;
                        q.push(c.contrasto(crate::tema::Colore([px[p + 2], px[p + 1], px[p], 255].map(|v| f32::from(v) / 255.))));
                    }
                }
                q.sort_by(f32::total_cmp);
                if let Some(k) = q.get(q.len() / 20).filter(|k| **k < 7.) {
                    male.push(format!("{scena}: {k:.1} a {:.0},{:.0}", r.x, r.y));
                }
            }
        });
        assert!(male.is_empty(), "{}\n{}", male.len(), male.join("\n"));
    }

    /// Nomi lunghissimi, elenchi pieni, numeri al massimo e niente di niente: nessun comando finisce fuori posto o sotto un altro.
    #[test]
    fn regge_i_dati_peggiori() {
        let filo = |lingua: &'static str| std::thread::spawn(move || {
            let _turno = Turno::prendi();
            SOLO_MISURE.set(true);
            let mut male = vec![];
            let lungo = "Donaudampfschifffahrtsgesellschaftskapitänsmützenabzeichenhalter";
            for (l, a) in [(880f32, 600f32), (1240., 780.), (1920., 1040.)] {
                for (caso, quante) in [("lunghi", 3usize), ("tanti", 60), ("vuoto", 0)] {
                    for s in [Sezione::Home, Sezione::Pulsanti, Sezione::Sensibilita, Sezione::Macro, Sezione::Profili, Sezione::Info] {
                        let mut b = Banco::nuovo(l, a, 1.);
                        b.solo_misure = true;
                        crate::lingue::scegli(lingua);
                        let io = b.app.mouse().unwrap().id.clone();
                        let d = &mut b.app.archivio.doc;
                        d.macros = (0..quante).map(|i| Macro { id: format!("m{i}"), name: format!("{i} {lungo}").chars().take(64).collect(), events: super::macro_piena().events.repeat(if caso == "tanti" { 12 } else { 1 }), ..super::macro_piena() }).collect();
                        d.profiles = (0..quante.min(20)).map(|i| crate::macros::ProfiloSoftware { device_id: io.clone(), id: format!("g{i}"), name: format!("{i} {lungo}").chars().take(64).collect(), program: Some(crate::macros::Programma { file: format!("{i}.exe"), name: lungo.into() }) }).collect();
                        if quante > 0 {
                            d.active_profiles.insert(io.clone(), "g0".into());
                            d.bindings = crate::macros::PULSANTI.iter().map(|p| crate::macros::Legame { device_id: io.clone(), profile: "g0".into(), button: p.to_string(), macro_id: "m0".into() }).collect();
                        }
                        b.app.q.profili = (0..quante).map(|i| crate::bozze::Profilo { name: format!("{i} {lungo}").chars().take(60).collect(), dpi: 44000, rate: 6, lod: 1, automatic: false, device_id: io.clone(), levels: None, wired: None }).collect();
                        let m = &mut b.app.q.mouse[0];
                        (m.letto.x, m.letto.y, m.letto.frequenza, m.letto.batteria) = (44000, 44000, 6, Some(if caso == "vuoto" { 0 } else { 100 }));
                        m.livelli.dpi = [44000; 5];
                        b.app.sezione = s;
                        b.posa();
                        // Un nome scritto da una persona può finire coi puntini: tutto il resto no.
                        for n in &mut b.s.nodi {
                            n.tagliato &= !n.nome.contains("Donau") && !n.valore.as_ref().is_some_and(|v| v.contains("Donau"));
                        }
                        male.extend(controlla(&b.s, &b.t).into_iter().map(|d| format!("{lingua} {l}x{a} {caso} {s:?}: {d}")));
                    }
                }
            }
            male
        });
        let mut v: Vec<String> = ["it", "de"].map(filo).into_iter().flat_map(|f| f.join().unwrap()).collect();
        v.dedup();
        assert!(v.is_empty(), "{} difetti\n{}", v.len(), v.join("\n"));
    }

    /// Metà dei temi per prova: con il PC occupato ognuna finisce comunque in fretta.
    fn contrasto(temi: std::ops::Range<usize>) {
        let fili: Vec<_> = temi.map(|i| std::thread::spawn(move || {
            let _turno = Turno::prendi();
            let mut v = vec![];
            for (sfoca, opaco, deriva, tono) in [(0u8, 20u8, 0f32, "auto"), (0, 0, 9., "auto"), (40, 0, 31., "auto"), (0, 0, 9., "light"), (0, 0, 9., "dark")] {
                super::scene(1240., 780., &["home", "informazioni", "pulsanti", "sensibilita", "macro", "macro-tempi", "impostazioni", "impostazioni-vetro", "pulsanti-menu", "profili", "conferma", "tastiera", "tastiera-tasti", "comandi", "tolto"], |nome, mut b| {
                    b.tema = i;
                    (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.t.deriva) = (sfoca, opaco, deriva);
                    b.app.pref.glass_tone = tono.into();
                    b.t.senza_testo = true;
                    // Come esce di serie, e nel caso più difficile: tutto trasparente, riquadri compresi.
                    if deriva == 9. {
                        b.app.pref.glass_off.clear();
                    }
                    b.posa();
                    v.extend(poco_leggibili(&b).into_iter().map(|(k, r)| format!("{} {} {nome} sfoca {sfoca} {tono} opaco {opaco}: {k:.2} a {:.0},{:.0}", TEMI[i].edizione, if TEMI[i].scuro { "scuro" } else { "chiaro" }, r.x, r.y)));
                });
            }
            v
        })).collect();
        let v: Vec<String> = fili.into_iter().flat_map(|f| f.join().unwrap()).collect();
        assert!(v.is_empty(), "{} testi poco leggibili\n{}", v.len(), v.join("\n"));
    }

    /// Ogni schermata e ogni stato, nelle cinque lingue e in quattro misure, senza difetti visibili.
    #[test]
    fn nessun_testo_tagliato_o_sovrapposto() {
        let filo = |lingua: &'static str| std::thread::spawn(move || {
            let _turno = Turno::prendi();
            SOLO_MISURE.set(true);
            let mut difetti = vec![];
            for (l, a) in [(1080f32, 720f32), (880., 600.), (1400., 900.), (1920., 1040.), (2560., 1080.), (1080., 1880.)] {
                let z = crate::finestra::zoom(l, a);
                super::scene(l / z, a / z, &[], |nome, mut b| {
                    crate::lingue::scegli(lingua);
                    b.app.pref.language = lingua.into();
                    b.posa();
                    for d in controlla(&b.s, &b.t) {
                        difetti.push(format!("{lingua} {l}x{a} {nome}: {d}"));
                    }
                });
            }
            difetti
        });
        let v: Vec<String> = ["it", "en", "ro", "fr", "de"].map(filo).into_iter().flat_map(|f| f.join().unwrap()).collect();
        assert!(v.is_empty(), "{} difetti\n{}", v.len(), v.join("\n"));
    }
}

pub fn tastiera_di_prova() -> serde_json::Value {
    serde_json::json!({"id": "falchion-1", "name": "ROG FALCHION ACE", "lighting": {"provider": "hid", "status": "ready", "auraStopped": false, "hidAvailable": true, "usbError": null,
        "sdkInstalled": true, "canRelease": false, "effects": crate::falchion::EFFECTS, "profile": 1, "stored": false, "accepted": null, "saved": {"provider": "hid", "color": "#A879FF", "brightness": 60, "effect": "static"},
        "reportedEffect": "static", "overridden": false}})
}
/// La stessa tastiera con Aura collegata e altri tre dispositivi trovati.
pub fn aura_di_prova() -> serde_json::Value {
    let mut v = tastiera_di_prova();
    let l = &mut v["lighting"];
    (l["provider"], l["status"], l["canRelease"]) = ("aura".into(), "controlled".into(), true.into());
    l["effects"] = serde_json::json!(["static", "breathing", "cycle", "wave", "starryNight", "quicksand", "current", "rainDrop"]);
    l["accepted"] = serde_json::json!({"provider": "aura", "color": "#A879FF", "brightness": 60, "effect": "wave", "random": true});
    l["auraDevices"] = serde_json::json!([{"name": "M602", "kind": 0x80000, "lights": 70, "on": true}, {"name": "ROG STRIX B650E-F GAMING WIFI", "kind": 0x10000, "lights": 5, "on": true}, {"name": "ENE_RGB_For_ASUS0", "kind": 0x70000, "lights": 8, "on": false}, {"name": "AddressableStrip 1", "kind": 0x11000, "lights": 60, "on": true}]);
    v
}


thread_local! {
    static SOLO_MISURE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Una scena per volta, consegnata a `fare`: tenerle tutte vive riempirebbe la scheda grafica.
pub fn scene(l: f32, a: f32, quali: &[&str], mut fare: impl FnMut(&'static str, Banco)) {
    let mut con = |nome: &'static str, f: &dyn Fn(&mut Banco)| {
        if !quali.is_empty() && !quali.contains(&nome) {
            return;
        }
        let mut b = Banco::nuovo(l, a, 1.);
        b.solo_misure = SOLO_MISURE.get();
        b.app.archivio.doc.macros.push(macro_piena());
        b.app.sezione = Sezione::Pulsanti;
        b.posa();
        f(&mut b);
        b.posa();
        fare(nome, b);
    };
    con("home", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Home;
    });
    con("home-mouse", &|b| b.app.sezione = Sezione::Home);
    con("home-ghub", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Home;
        b.app.q.ghub = true;
    });
    con("informazioni", &|b| b.app.sezione = Sezione::Info);
    con("macro-tempi", &|b| {
        b.app.archivio.doc.macros[0].events[1].value = 35;
        b.app.sezione = Sezione::Macro;
    });
    con("macro-registra", &|b| {
        b.app.sezione = Sezione::Macro;
        b.posa();
        b.clic(id("registra"));
    });
    con("vetro-premuto", &|b| {
        b.app.sezione = Sezione::Impostazioni;
        b.app.pagina_imp = 1;
        b.posa();
        let r = b.s.nodo(id("opacita")).unwrap().r;
        b.punta(r.x + r.l * 0.2, r.cy());
        b.evento(Evento::Giu(1, false));
        b.punta(r.x + r.l * 0.55, r.cy());
    });
    for (nome, scuro) in [("goccia-chiaro", false), ("goccia-scuro", true)] {
        con(nome, &|b| {
            b.tema = TEMI.iter().position(|t| t.edizione == "Oled" && t.scuro == scuro).unwrap();
            b.app.pref.edition = "Oled".into();
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = Sezione::Tastiera;
            b.posa();
            b.app.quadro_luci.effetto = 3;
            b.app.quadro_luci.colori = vec![0xf691cf, 0xff3e57, 0x48cfff, 0x50e6a2];
            b.posa();
            let r = b.s.nodo(id("luminosita")).unwrap().r;
            b.punta(r.x + r.l * 0.6, r.cy());
            b.evento(Evento::Giu(1, false));
            for _ in 0..6 {
                b.s.ora += 80.;
                b.punta(r.x + r.l * 0.5, r.cy());
            }
        });
    }
    for (n, aperta, quale) in [("scheda-madre", false, 0u8), ("scheda-madre-ventole", true, 0), ("scheda-madre-bios", true, 1), ("scheda-madre-fissa", true, 2), ("home-tre", false, 9)] {
        con(n, &|b| {
            b.app.sezione = if quale == 9 { Sezione::Home } else { Sezione::Scheda };
            b.app.ventola_qui = quale;
            if quale == 9 {
                b.app.luci.tastiera = Some(tastiera_di_prova());
                b.app.adotta_luci();
            }
            b.app.scheda = Some(crate::scheda_madre::Scheda { nome: "PRIME Z370-P".into(), bios: "BIOS 3004 · 2021-07-12".into() });
            let v = |tipo, profilo: &str, nostra| crate::ventole::Ventola { tipo, profilo: profilo.into(), curva: Some(if tipo == 2 { crate::ventole::fissa(2, 65) } else { [38, 34, 58, 62, 73, 100] }), nostra };
            b.app.ventole = crate::ventole::Quadro { aperta, ventole: if aperta { vec![v(0, "MANUAL", true), v(1, "STANDARD", false), v(2, "MANUAL", true)] } else { vec![] }, ..Default::default() };
        });
    }
    con("scheda-madre-rifiuta", &|b| {
        b.app.sezione = Sezione::Scheda;
        b.app.scheda = Some(crate::scheda_madre::Scheda { nome: "TUF GAMING B650-PLUS WIFI".into(), bios: "BIOS 3602 · 2025-11-13".into() });
        let v = |tipo| crate::ventole::Ventola { tipo, profilo: "STANDARD".into(), curva: None, nostra: false };
        b.app.ventole = crate::ventole::Quadro { aperta: true, ventole: (0..4).map(v).collect(), errore: Some("vModo".into()), dettagli: "0: Err".into(), ..Default::default() };
    });
    con("scheda-madre-muta", &|b| {
        b.app.sezione = Sezione::Scheda;
        b.app.scheda = Some(crate::scheda_madre::Scheda { nome: "TUF GAMING B650-PLUS".into(), bios: "BIOS 3057 · 2024-10-29".into() });
        b.app.ventole = crate::ventole::Quadro { aperta: true, errore: Some("vNessuna".into()), dettagli: "0: Err".into(), ..Default::default() };
    });
    for (n, i) in [("impostazioni-vetro", 1), ("impostazioni-generali", 2), ("impostazioni-lingua", 3)] {
        con(n, &|b| (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, i));
    }
    con("pulsanti", &|_| {});
    con("sensibilita", &|b| b.app.sezione = Sezione::Sensibilita);
    con("sensibilita-memoria", &|b| {
        b.app.sezione = Sezione::Sensibilita;
        b.app.fonte = Some(Fonte::Slot(1));
    });
    con("macro", &|b| b.app.sezione = Sezione::Macro);
    con("comandi", &|b| b.clic(id("comandi")));
    con("comandi-cerca", &|b| {
        b.clic(id("comandi"));
        for c in "ice".chars() {
            b.evento(Evento::Carattere(c));
        }
    });
    con("tolto", &|b| {
        b.app.sezione = Sezione::Macro;
        b.posa();
        b.clic(id("altro macro"));
        b.clic(idn("macro m", 5));
    });
    con("ctrl", &|b| b.app.ctrl = true);
    con("macro-vuota", &|b| {
        b.app.archivio.doc.macros.clear();
        (b.app.bozza_macro, b.app.macro_scelta) = (None, None);
        b.app.sezione = Sezione::Macro;
    });
    con("pulsanti-menu", &|b| b.clic(id("forward")));
    con("pulsanti-elenco", &|b| {
        b.clic(id("right"));
        b.clic(id("tastiera"));
    });
    con("impostazioni", &|b| b.app.sezione = Sezione::Impostazioni);
    for (nome, cambiato, scuro) in [("trasferito", false, true), ("da-aggiornare", true, true), ("trasferito-chiaro", false, false), ("da-aggiornare-chiaro", true, false)] {
        con(nome, &|b| {
            use crate::migra::{Da, DaGhub, LaFuori, Stato};
            b.app.sorgenti = Some((true, true));
            let g = |dpi| vec![DaGhub { modello: "superlight2".into(), nome: "G HUB · Desktop".into(), dpi, frequenza: 1000, lod: 1, ..Default::default() }];
            b.app.luci.tastiera = Some(tastiera_di_prova());
            let id = b.app.q.mouse[0].id.clone();
            b.app.q.profili = vec![crate::bozze::Profilo { name: "G HUB · Desktop".into(), dpi: 800, rate: 3, lod: 1, automatic: false, device_id: id, levels: None, wired: None }];
            b.app.la_fuori = LaFuori::finta(g(if cambiato { 1600 } else { 800 }), Default::default());
            assert_eq!(b.app.stato_di(Da::Ghub, 0.), if cambiato { Stato::Cambiato } else { Stato::Fatto });
            b.tema = TEMI.iter().position(|t| t.edizione == "Ice" && t.scuro == scuro).unwrap();
            b.app.pref.edition = "Ice".into();
            (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 2);
            b.app.scorri_pagina = 9999.;
        });
    }
    for (nome, riga) in [("blocco-win", "bloccaWin"), ("blocco-f4", "bloccaAltF4"), ("blocco-maiusc", "bloccaMaiuscTab")] {
        con(nome, &|b| {
            b.app.luci.tastiera = Some(tastiera_di_prova());
            (b.app.sezione, b.app.scheda_t) = (Sezione::Tastiera, 1);
            b.posa();
            let r = b.s.nodo(id(riga)).unwrap().r;
            b.punta(r.x - 80., r.cy());
        });
    }
    con("tastiera-profili", &|b| {
        let mut k = tastiera_di_prova();
        let f = |e: &str, l: u8| serde_json::json!({"color": "#A879FF", "brightness": l, "effect": e});
        k["lighting"]["profiles"] = serde_json::json!({"1": f("static", 60), "2": f("rainDrop", 100), "3": f("quicksand", 100), "6": f("wave", 100), "5": f("static", 0)});
        b.app.luci.tastiera = Some(k);
        b.app.sezione = Sezione::Tastiera;
        b.posa();
        // In una finestra stretta l'isoletta non c'è: il profilo si cambia dalla pagina Tasti.
        if b.s.nodo(id("isola profilo")).is_some() { b.clic(id("isola profilo")); }
    });
    con("impostazioni-chiaro", &|b| {
        b.app.sezione = Sezione::Impostazioni;
        b.tema = TEMI.iter().position(|t| t.edizione == "Sunset" && !t.scuro).unwrap();
        b.app.pref.edition = "Sunset".into();
        b.app.pref.mode = "light".into();
    });
    con("impostazioni-fondo", &|b| {
        b.app.sezione = Sezione::Impostazioni;
        b.app.scorri_pagina = 9999.;
    });
    con("profili", &|b| {
        b.app.q.profili = vec![crate::bozze::Profilo { name: "Lavoro".into(), dpi: 1600, rate: 3, lod: 1, automatic: false, device_id: "superlight2:PROVA".into(), levels: None, wired: None }];
        b.app.sezione = Sezione::Home;
        b.posa();
        b.clic(idn("memoria", 0));
    });
    con("conferma", &|b| {
        b.app.sezione = Sezione::Sensibilita;
        b.app.fonte = Some(Fonte::Slot(1));
        b.posa();
        b.clic(idn("leva dpi", 4));
        b.clic(idn("livello", 1));
        b.clic(id("scrivi"));
    });
    con("da-scrivere", &|b| {
        b.app.sezione = Sezione::Sensibilita;
        b.app.fonte = Some(Fonte::Slot(1));
        b.posa();
        b.clic(idn("leva dpi", 4));
    });
    con("scrittura-fallita", &|b| {
        b.app.sezione = Sezione::Sensibilita;
        b.app.fonte = Some(Fonte::Slot(1));
        b.app.q.mouse[0].scrittura = Scrittura::Fallita(1, "nonConfermata".into());
    });
    con("ghub", &|b| b.app.q.ghub = true);
    con("ghub-attesa", &|b| {
        b.app.sezione = Sezione::Sensibilita;
        b.app.q.mouse[0].fase = Fase::AttesaGhub;
        b.app.q.mouse[0].sessione = Some(Sessione { dpi: 1600, frequenza: 5, lod: 2 });
    });
    con("scollegato", &|b| {
        b.app.q.mouse[0].assente = Some(Assenza::Scollegato);
        b.app.q.mouse[0].letto.batteria = None;
    });
    con("standby", &|b| {
        b.app.q.mouse[0].assente = Some(Assenza::Standby);
        b.app.q.mouse[0].letto.batteria = None;
        b.app.sezione = Sezione::Sensibilita;
    });
    con("batteria-scarica", &|b| b.app.q.mouse[0].letto.batteria = Some(8));
    con("nessun-mouse", &|b| b.app.q.mouse.clear());
    con("non-risponde", &|b| {
        b.app.q.mouse.clear();
        b.app.q.silenzioso = true;
    });
    con("ricerca", &|b| {
        b.app.q.mouse.clear();
        b.app.q.cercato = false;
    });
    con("modello-parziale", &|b| {
        let m = &mut b.app.q.mouse[0];
        (m.modello, m.nome, m.collegamento, m.memoria_ok, m.ha_memoria, m.slot, m.ha_lod) = ("g502", "G502 HERO", Collegamento::Cavo, false, false, None, false);
        (m.letto.batteria, m.letto.modalita, m.frequenze, m.letto.frequenza) = (None, 0, vec![0, 1, 2, 3], 3);
    });
    con("modello-parziale-dpi", &|b| {
        let m = &mut b.app.q.mouse[0];
        (m.modello, m.nome, m.collegamento, m.memoria_ok, m.ha_memoria, m.slot) = ("g502", "G502 HERO", Collegamento::Cavo, false, false, None);
        m.letto.batteria = None;
        b.app.sezione = Sezione::Sensibilita;
    });
    con("tastiera", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.app.adotta_luci();
    });
    for (e, nome) in crate::falchion::EFFECTS.iter().enumerate().skip(1) {
        let _ = nome;
        con(["", "luci-respiro", "luci-ciclo", "luci-reattivo", "luci-arcobaleno", "luci-onda", "luci-stelle", "luci-sabbia", "luci-corrente", "luci-pioggia"][e], &|b| {
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = Sezione::Tastiera;
            b.app.adotta_luci();
            (b.app.quadro_luci.effetto, b.app.quadro_luci.luce, b.app.quadro_luci.casuale) = (e, 100, e == 4);
            b.app.quadro_luci.colori = vec![0x48cfff, 0xf691cf];
            b.app.quadro_luci.toccata = true;
            let ora = b.s.ora;
            b.app.tasto_fisico(0x22, true, ora);
        });
    }
    con("tavolozza", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.app.adotta_luci();
        b.clic(id("apri tavolozza"));
        b.s.fuoco_visibile = false;
    });
    con("luci-direzione", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        (b.app.quadro_luci.effetto, b.app.quadro_luci.casuale, b.app.quadro_luci.toccata) = (4, true, true);
        b.posa();
        b.clic(id("direzione"));
    });
    con("luci-pioggia", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.app.adotta_luci();
        (b.app.quadro_luci.effetto, b.app.quadro_luci.casuale, b.app.quadro_luci.luce) = (9, true, 100);
    });
    for (n, effetto, casuale, disegno, spessore) in [("tastiera-sfumature", 4, true, 4, 2u8), ("tastiera-onda-colori", 4, false, 0, 0), ("tastiera-increspatura", 5, true, 0, 1)] {
        con(n, &|b| {
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = Sezione::Tastiera;
            b.app.adotta_luci();
            let q = &mut b.app.quadro_luci;
            (q.effetto, q.casuale, q.disegno, q.spessore, q.luce) = (effetto, casuale, disegno, spessore, 100);
            // Resta la scelta fatta qui: la pagina non deve riprendere quella letta dalla tastiera.
            q.toccata = true;
        });
    }
    con("tastiera-tasti", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        (b.app.sezione, b.app.scheda_t) = (Sezione::Tastiera, 1);
    });
    con("home-senza-mouse", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.q.mouse.clear();
        b.app.sezione = Sezione::Home;
    });
    con("gruppi", &|b| {
        b.app.sezione = Sezione::Profili;
        let mouse = b.app.mouse().unwrap().id.clone();
        for (i, (nome, gioco)) in [("Default", None), ("Sparatutto", Some("Fortnite")), ("Lavoro", Some("Adobe Premiere Pro 2026"))].into_iter().enumerate() {
            let program = gioco.map(|g| crate::macros::Programma { file: format!("{i}.exe"), name: g.into() });
            b.app.archivio.doc.profiles.push(crate::macros::ProfiloSoftware { device_id: mouse.clone(), id: format!("g{i}"), name: nome.into(), program });
        }
        b.app.archivio.doc.active_profiles.insert(mouse, "g0".into());
        b.posa();
        b.clic(idn("altro gruppo", 1));
    });
    con("macro-nuova", &|b| {
        b.app.sezione = Sezione::Macro;
        // Senza salvare: la cartella è di tutte le scene.
        let vuota = Macro { id: "vuota".into(), name: "Macro 2".into(), events: vec![], ..macro_piena() };
        b.app.archivio.doc.macros.push(vuota.clone());
        (b.app.macro_scelta, b.app.bozza_macro) = (Some(vuota.id.clone()), Some(vuota));
    });
    con("in-carica", &|b| b.app.q.mouse[0].letto.carica = Carica::Attiva);
    con("stile-mio", &|b| {
        b.app.sezione = Sezione::Impostazioni;
        b.app.pref.edition = "Custom".into();
    });
    con("profili", &|b| b.app.sezione = Sezione::Profili);
    con("aspetto-realistico", &|b| {
        b.app.pref.real_images = true;
        (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 0);
    });
    for (nome, scuro) in [("oro", true), ("oro-chiaro", false), ("oro-imp", true)] {
        con(nome, &|b| {
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.tema = TEMI.iter().position(|t| t.edizione == "Midas" && t.scuro == scuro).unwrap();
            b.app.pref.edition = "Midas".into();
            b.app.sezione = if nome == "oro-imp" { Sezione::Impostazioni } else { Sezione::Home };
        });
    }
    for (nome, scuro) in [("foto-aspetto", true), ("foto-aspetto-chiaro", false)] {
        if quali.contains(&nome) {
            con(nome, &|b| {
                (b.app.senza_foto, b.app.pref.real_images) = (false, true);
                b.app.cartelle_foto = vec![foto_di_qui()];
                b.app.luci.tastiera = Some(tastiera_di_prova());
                b.tema = TEMI.iter().position(|t| t.edizione == "Cherry" && t.scuro == scuro).unwrap();
                b.app.sezione = Sezione::Impostazioni;
            });
        }
    }
    con("pulsanti-realistico", &|b| {
        b.app.pref.real_images = true;
        b.app.sezione = Sezione::Pulsanti;
    });
    // I mouse disegnati da Aero, in ogni colore che sanno dire, realistici e no.
    use crate::mouse::Tinta;
    for (nome, modello, tinta, vero) in [
        ("disegno-g305", "g305", Tinta::Nero, true), ("disegno-g305-bianco", "g305", Tinta::Bianco, true), ("disegno-g305-menta", "g305", Tinta::Menta, true),
        ("disegno-g502", "g502", Tinta::Nero, true), ("disegno-bianco", "superlight2", Tinta::Bianco, true), ("disegno-magenta", "superlight2", Tinta::Magenta, true),
        ("piatto-g305", "g305", Tinta::Nero, false), ("piatto-g502", "g502", Tinta::Nero, false), ("piatto-bianco", "superlight2", Tinta::Bianco, false), ("piatto-nero", "superlight2", Tinta::Nero, false),
    ] {
        con(nome, &|b| {
            b.app.pref.real_images = vero;
            come_modello(&mut b.app.q.mouse[0], modello);
            b.app.q.mouse[0].tinta = tinta;
            b.app.sezione = Sezione::Pulsanti;
        });
    }
    // Con le foto vere di questo PC, se ci sono: serve solo a guardarle.
    for (nome, modello, chiaro) in [("foto-mouse", "superlight2", false), ("foto-mouse-chiaro", "superlight2", true), ("foto-g502", "g502", false), ("foto-g305", "g305", false)] {
        if !quali.contains(&nome) {
            continue;
        }
        con(nome, &|b| {
            b.app.pref.real_images = true;
            b.app.senza_foto = false;
            come_modello(&mut b.app.q.mouse[0], modello);
            b.app.cartelle_foto = vec![foto_di_qui()];
            b.app.sezione = Sezione::Pulsanti;
            if chiaro {
                b.tema = TEMI.iter().position(|t| !t.scuro).unwrap();
                b.app.pref.edition = TEMI[b.tema].edizione.into();
                b.app.pref.mode = "light".into();
            }
        });
    }
    if quali.contains(&"foto-tastiera") {
    con("foto-tastiera", &|b| {
        b.app.pref.real_images = true;
        b.app.senza_foto = false;
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.app.adotta_luci();
    });
    }
    for (nome, pagina) in [("foto-home", Sezione::Home), ("foto-aspetto", Sezione::Impostazioni)] {
        if !quali.contains(&nome) {
            continue;
        }
        con(nome, &|b| {
            b.app.senza_foto = false;
            b.app.cartelle_foto = vec![foto_di_qui()];
            b.app.pref.real_images = pagina == Sezione::Home;
            b.app.luci.tastiera = Some(tastiera_di_prova());
            (b.app.sezione, b.app.pagina_imp) = (pagina, 0);
            b.app.adotta_luci();
        });
    }
    con("home-realistica", &|b| {
        b.app.sezione = Sezione::Home;
        b.app.pref.real_images = true;
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.adotta_luci();
    });
    for (nome, scuro) in [("oled", true), ("oled-chiaro", false)] {
        con(nome, &|b| {
            b.tema = TEMI.iter().position(|t| t.edizione == "Oled" && t.scuro == scuro).unwrap();
            b.app.pref.edition = "Oled".into();
            b.app.pref.mode = if scuro { "dark" } else { "light" }.into();
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = Sezione::Home;
        });
    }
    // Tutto pieno, col tono chiaro e la pillola delle schede tenuta a metà strada: le parole restano sopra.
    con("pillola-piena", &|b| {
        b.app.sezione = Sezione::Sensibilita;
        b.app.pref.glass_off = crate::gfx::VETRI.iter().map(|v| v.to_string()).collect();
        b.posa();
        let v = b.s.nodo(id("scheda") ^ ((1 + 7) << 8)).unwrap().r;
        b.punta(v.cx(), v.cy());
        b.evento(Evento::Giu(1, false));
        b.punta(v.cx() + v.l * 0.55, v.cy());
    });
    for (nome, effetto, reale) in [("colori-sei", 9usize, false), ("colori-due", 4, false), ("luce-reattiva", 3, true), ("luce-onda", 4, true), ("luce-pioggia", 9, true)] {
        con(nome, &|b| {
            b.app.luci.tastiera = Some(tastiera_di_prova());
            (b.app.senza_foto, b.app.pref.real_images) = (!reale, reale);
            b.app.cartelle_foto = vec![foto_di_qui()];
            b.app.sezione = Sezione::Tastiera;
            b.app.adotta_luci();
            let q = &mut b.app.quadro_luci;
            (q.effetto, q.luce, q.casuale) = (effetto, 100, nome == "luce-onda");
            q.colori = [0xffffff, 0x48cfff, 0xff3e57, 0xffdf65, 0x50e6a2, 0xf691cf][..if nome == "colori-sei" { 6 } else { 2 }].to_vec();
            if nome == "luce-reattiva" {
                for (n, i) in [3usize, 19, 30, 36, 50].into_iter().enumerate() {
                    b.app.tocchi.push((i, b.s.ora - 60. - 400. * n as f64, n as u32));
                }
            }
        });
    }
    for (nome, edizione, scuro, sezione) in [("alto-scuro", "Midas", true, Sezione::Impostazioni), ("alto-scuro-chiaro", "Midas", false, Sezione::Impostazioni), ("alto-scuro-schede", "Ice", false, Sezione::Pulsanti)] {
        con(nome, &|b| {
            b.tema = TEMI.iter().position(|t| t.edizione == edizione && t.scuro == scuro).unwrap();
            b.app.pref.edition = edizione.into();
            b.app.pref.glass_tone = "dark".into();
            (b.app.sezione, b.app.pagina_imp) = (sezione, 1);
        });
    }
    for (nome, accesa) in [("profili-pieni", false), ("profili-memoria", true)] {
        con(nome, &|b| {
            b.app.sezione = Sezione::Profili;
            let id = b.app.mouse().unwrap().id.clone();
            let p = |nome: &str, dpi, rate, automatic| crate::bozze::Profilo { name: nome.into(), dpi, rate, lod: 1, automatic, device_id: id.clone(), levels: None, wired: None };
            b.app.q.profili = vec![p("Automatico", 1440, 3, true), p("G HUB · Desktop", 1230, 5, false), p("G HUB · Valorant", 1230, 6, false), p("G HUB · Fortnite", 1200, 5, false)];
            for (i, nome) in ["Default", "Fortnite"].into_iter().enumerate() {
                b.app.archivio.doc.profiles.push(crate::macros::ProfiloSoftware { device_id: id.clone(), id: format!("g{i}"), name: nome.into(), program: None });
            }
            b.app.archivio.doc.active_profiles.insert(id.clone(), "g0".into());
            if accesa {
                let m = b.app.mouse_mut().unwrap();
                (m.letto.modalita, m.attivo) = (1, 1);
            }
        });
    }
    con("sensibilita-in-attesa", &|b| {
        b.app.sezione = Sezione::Sensibilita;
        let m = b.app.mouse_mut().unwrap();
        m.livelli.stage = 2;
        (m.sessione, m.fase) = (Some(Sessione { dpi: 1600, frequenza: 6, lod: 2 }), Fase::Fallita("frequenzaRifiutata".into()));
    });
    con("sensibilita-ghub", &|b| {
        b.app.sezione = Sezione::Sensibilita;
        b.app.q.ghub = true;
        let m = b.app.mouse_mut().unwrap();
        (m.sessione, m.fase) = (Some(Sessione { dpi: 1600, frequenza: 5, lod: 2 }), Fase::AttesaGhub);
    });
    for (nome, uno) in [("home-guida", false), ("home-guida-meta", true)] {
        con(nome, &|b| {
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = Sezione::Home;
            b.app.pref.first_steps = true;
            if uno { b.app.pref.steps_done = vec!["speed".into()]; }
        });
    }
    con("home-a-riposo", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Home;
        b.app.q.mouse[0].assente = Some(Assenza::Standby);
    });
    // I quattro motivi per cui una macro assegnata non parte, e i due avvisi con un rimedio.
    for (nome, sezione, caso) in [("macro-guasta", Sezione::Macro, 0), ("macro-memoria", Sezione::Macro, 1), ("macro-scollegata", Sezione::Macro, 2), ("macro-arresto", Sezione::Macro, 3), ("macro-sfondo", Sezione::Macro, 4),
        ("pulsanti-guasti", Sezione::Pulsanti, 0), ("pulsanti-memoria", Sezione::Pulsanti, 1), ("pulsanti-arresto", Sezione::Pulsanti, 3), ("pulsanti-sfondo", Sezione::Pulsanti, 4)] {
        con(nome, &|b| {
            let mouse = b.app.mouse().unwrap().id.clone();
            let chi = b.app.archivio.doc.macros[0].id.clone();
            let d = &mut b.app.archivio.doc;
            d.profiles.push(crate::macros::ProfiloSoftware { device_id: mouse.clone(), id: "g0".into(), name: "Default".into(), program: None });
            d.active_profiles.insert(mouse.clone(), "g0".into());
            d.bindings.push(crate::macros::Legame { device_id: mouse, profile: "g0".into(), button: "forward".into(), macro_id: chi });
            b.app.sezione = sezione;
            match caso {
                0 => b.app.guasto_macro = Some("InputRejected".into()),
                1 => b.app.q.mouse[0].letto.modalita = 1,
                2 => b.app.q.mouse[0].assente = Some(Assenza::Scollegato),
                3 => b.app.arresto_preso = true,
                _ => {}
            }
            if caso == 4 {
                b.app.tolto = Some((crate::comandi::Tolto::RestaAttiva, f64::INFINITY));
            }
        });
    }
    for (nome, sezione, accese) in [("pulsanti-assegnati", Sezione::Pulsanti, true), ("macro-pronta", Sezione::Macro, true), ("macro-spenta", Sezione::Macro, false)] {
        con(nome, &|b| {
            let mouse = b.app.mouse().unwrap().id.clone();
            let chi = b.app.archivio.doc.macros[0].id.clone();
            // Senza salvare: la cartella è di tutte le scene.
            let d = &mut b.app.archivio.doc;
            d.profiles.push(crate::macros::ProfiloSoftware { device_id: mouse.clone(), id: "g0".into(), name: "Default".into(), program: None });
            d.active_profiles.insert(mouse.clone(), "g0".into());
            d.bindings.push(crate::macros::Legame { device_id: mouse, profile: "g0".into(), button: "forward".into(), macro_id: chi });
            b.app.pref.assignments_on = accese;
            b.app.sezione = sezione;
        });
    }
    // Ogni disegno dello sfondo a tutta finestra e la sua anteprima, da confrontare.
    for (e, scuro) in [("Oled", false), ("Oled", true), ("Cherry", true), ("Ice", false)] {
        for (segno, nome) in crate::tema::SFONDI.iter().take(7) {
            let quale: &'static str = Box::leak(format!("segno-{e}-{}-{nome}", if scuro { "scuro" } else { "chiaro" }).to_lowercase().into_boxed_str());
            con(quale, &|b| {
                b.tema = TEMI.iter().position(|t| t.edizione == e && t.scuro == scuro).unwrap();
                b.app.pref.edition = e.into();
                b.app.pref.backgrounds.insert(e.into(), (*nome).into());
                b.app.luci.tastiera = Some(tastiera_di_prova());
                b.app.sezione = Sezione::Home;
                let _ = segno;
            });
        }
    }
    con("vetro-parti", &|b| (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 1));
    for (nome, opaco, tono) in [("vetro-zero", 0u8, "auto"), ("vetro-chiaro", 0, "light"), ("vetro-scuro", 0, "dark")] {
        con(nome, &|b| {
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = Sezione::Home;
            (b.app.pref.glass_opacity, b.app.pref.glass_tone) = (opaco, tono.into());
        });
    }
    for (nome, sezione, edizione, scuro, tono) in [
        ("vetro-a1", Sezione::Home, "Cherry", true, "dark"), ("vetro-a2", Sezione::Home, "Cherry", true, "light"), ("vetro-a3", Sezione::Home, "Cherry", true, "auto"),
        ("vetro-a4", Sezione::Pulsanti, "Ice", true, "dark"), ("vetro-a5", Sezione::Pulsanti, "Ice", true, "light"), ("vetro-a6", Sezione::Home, "Sunset", false, "dark"),
        ("vetro-a7", Sezione::Home, "Sunset", false, "light"), ("vetro-a8", Sezione::Home, "Sunset", false, "auto"),
    ] {
        con(nome, &|b| {
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = sezione;
            b.tema = TEMI.iter().position(|t| t.edizione == edizione && t.scuro == scuro).unwrap();
            b.app.pref.edition = edizione.into();
            b.app.pref.backgrounds.insert(edizione.into(), if edizione == "Ice" { "Silk" } else { "Crystals" }.into());
            (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.app.pref.glass_tone) = (0, 0, tono.into());
            b.posa();
            if sezione == Sezione::Home { b.clic(id("comandi")); }
        });
    }
    // Lo stile personale con una foto propria: quale, lo dice AERO_FOTO; senza, la casella resta vuota.
    for (nome, sezione, scuro, tono) in [("foto-mia-imp", Sezione::Impostazioni, true, "auto"), ("foto-mia-home", Sezione::Home, true, "dark"), ("foto-mia-pul", Sezione::Pulsanti, true, "light"), ("foto-mia-chiaro", Sezione::Home, false, "auto"), ("foto-mia-vuota", Sezione::Impostazioni, true, "auto")] {
        con(nome, &|b| {
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = sezione;
            b.tema = TEMI.iter().position(|t| t.edizione == "Carbon" && t.scuro == scuro).unwrap();
            b.app.pref.edition = "Custom".into();
            (b.app.pref.glass_opacity, b.app.pref.glass_tone) = (0, tono.into());
            if let Some(f) = std::env::var_os("AERO_FOTO").filter(|_| nome != "foto-mia-vuota") {
                b.app.dati = std::env::temp_dir().join("aero-foto-mia");
                if let Ok(n) = crate::gfx::copia_immagine(Path::new(&f), &b.app.dati.join(crate::app::SFONDO_MIO)) {
                    b.app.pref.custom_image = n;
                    b.app.pref.backgrounds.insert("Custom".into(), "Image".into());
                }
            }
        });
    }
    // La goccia sotto il dito, a metà strada fra due voci: nella barra e in un selettore.
    for (nome, tono, quale) in [("goccia-barra", "dark", "barra"), ("goccia-barra-auto", "auto", "barra"), ("goccia-schede", "dark", "scheda imp"), ("dock-scorre", "dark", ""), ("dock-scorre-auto", "auto", ""), ("dock-scorre-chiaro", "light", "")] {
        con(nome, &|b| {
            b.app.sezione = Sezione::Impostazioni;
            b.tema = TEMI.iter().position(|t| t.edizione == "Cherry" && t.scuro).unwrap();
            b.app.pref.edition = "Cherry".into();
            b.app.pref.backgrounds.insert("Cherry".into(), "Crystals".into());
            (b.app.pref.glass_blur, b.app.pref.glass_opacity, b.app.pref.glass_tone) = (0, 0, tono.into());
            b.app.scorri_pagina = if quale.is_empty() { 10. } else { 40. };
            b.posa();
            if !quale.is_empty() {
                let v = b.s.nodo(id(quale) ^ (7 << 8)).unwrap().r;
                b.punta(v.cx(), v.cy());
                b.evento(Evento::Giu(1, false));
                b.punta(v.cx() + v.l * 0.48, v.cy());
            }
        });
    }
    con("layout-alto", &|b| {
        b.app.sezione = Sezione::Home;
        b.posa();
        b.clic(id("layout in alto"));
    });
    con("layout", &|b| {
        (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 0);
        b.clic(id("apri layout"));
    });
    for (lato, home, tastiera, pulsanti) in [("left", "barra-left", "barra-left-tastiera", "barra-left-pulsanti"), ("right", "barra-right", "barra-right-tastiera", "barra-right-pulsanti")] {
        con(home, &|b| {
            b.app.pref.layout.bar = lato.into();
            b.app.luci.tastiera = Some(tastiera_di_prova());
        });
        con(tastiera, &|b| {
            b.app.pref.layout.bar = lato.into();
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.sezione = Sezione::Tastiera;
            b.app.adotta_luci();
        });
        con(pulsanti, &|b| {
            b.app.pref.layout.bar = lato.into();
            b.app.sezione = Sezione::Pulsanti;
        });
    }
    con("armoury-aperto", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        b.app.sezione = Sezione::Tastiera;
        b.app.adotta_luci();
        b.app.armoury.0 = true;
    });
    con("novita", &|b| b.app.novita = true);
    #[cfg(test)]
    for (n, quale) in [("home-aggiorna", 2), ("home-aggiorna-scarica", 1)] {
        con(n, &|b| {
            b.app.sezione = Sezione::Home;
            b.app.aggiornamento = crate::aggiorna::Stato::finta(quale);
            b.app.aggiorna_subito = quale == 1;
            b.app.luci.tastiera = Some(tastiera_di_prova());
            b.app.adotta_luci();
        });
    }
    con("benvenuto", &|b| {
        b.app.benvenuto = true;
        b.app.sorgenti = Some((true, false));
    });
    con("generali", &|b| {
        (b.app.sezione, b.app.pagina_imp) = (Sezione::Impostazioni, 2);
        b.app.sorgenti = Some((true, true));
    });
    con("icone-stile", &|b| {
        b.app.sezione = Sezione::Impostazioni;
        b.app.pref.edition = "Custom".into();
        b.clic(id("icona stile"));
        b.s.fuoco_visibile = false;
    });
    con("macro-in-mano", &|b| {
        b.app.sezione = Sezione::Pulsanti;
        b.posa();
        if let Some(n) = b.s.nodo(idn("macro pronta", 0)) {
            let r = n.r;
            b.punta(r.cx(), r.cy());
            b.evento(Evento::Giu(1, false));
            let d = b.s.nodo(id("right")).map_or((r.x - 200., r.y - 200.), |n| (n.r.cx(), n.r.cy()));
            b.punta(r.cx() - 20., r.cy() - 20.);
            b.punta(d.0, d.1);
        }
    });
    con("stile-rosso", &|b| {
        b.app.sezione = Sezione::Impostazioni;
        b.app.pref.edition = "Custom".into();
        (b.app.pref.custom_hue, b.app.pref.custom_second_hue, b.app.pref.custom_strength) = (0, 285, 100);
    });
    con("stile-nome-lungo", &|b| {
        b.app.sezione = Sezione::Impostazioni;
        b.app.pref.edition = "Custom".into();
        b.app.pref.custom_name = "W".repeat(24);
    });
    con("tastiera-aura", &|b| {
        b.app.luci.tastiera = Some(tastiera_di_prova());
        (b.app.sezione, b.app.scheda_t) = (Sezione::Tastiera, 2);
    });
    con("tastiera-aura-collegata", &|b| {
        b.app.luci.tastiera = Some(aura_di_prova());
        (b.app.sezione, b.app.scheda_t) = (Sezione::Tastiera, 2);
    });
}
