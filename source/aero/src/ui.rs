//! Interfaccia immediata, ridisegnata solo su richiesta. Ogni fotogramma elenca i suoi nodi:
//! servono al puntatore, alla tastiera, ai lettori di schermo e alle prove.

use crate::gfx::{Allinea, Rett, Tela, rett};
use crate::tema::{Colore, Stile, Tema};
use std::collections::HashMap;

pub type Id = u64;

pub const fn id(nome: &str) -> Id {
    let b = nome.as_bytes();
    let (mut h, mut i) = (0xcbf29ce484222325u64, 0);
    while i < b.len() {
        h = (h ^ b[i] as u64).wrapping_mul(0x100000001b3);
        i += 1;
    }
    h
}
/// Identificativo di un elemento ripetuto.
pub const fn idn(nome: &str, n: usize) -> Id {
    (id(nome) ^ (n as u64 + 1)).wrapping_mul(0x9e3779b97f4a7c15)
}

pub mod tasti {
    pub const INDIETRO: u16 = 8;
    pub const TAB: u16 = 9;
    pub const INVIO: u16 = 13;
    pub const CTRL: u16 = 17;
    pub const ESC: u16 = 27;
    pub const SPAZIO: u16 = 32;
    pub const PAG_SU: u16 = 33;
    pub const PAG_GIU: u16 = 34;
    pub const FINE: u16 = 35;
    pub const INIZIO: u16 = 36;
    pub const SINISTRA: u16 = 37;
    pub const SU: u16 = 38;
    pub const DESTRA: u16 = 39;
    pub const GIU: u16 = 40;
    pub const CANC: u16 = 46;
    pub const MENU: u16 = 93;
    pub const F10: u16 = 121;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tasto {
    pub vk: u16,
    pub ctrl: bool,
    pub maiusc: bool,
    pub alt: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Azione {
    Clic,
    Fuoco,
    Imposta(f64),
    Testo(String),
    Piu,
    Meno,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Evento {
    Nessuno,
    Muovi,
    /// 1 sinistro, 2 destro, 3 centrale, 4 indietro, 5 avanti.
    Giu(u8, bool),
    Su(u8),
    Rotella(f32, bool),
    Tasto(Tasto),
    Rilascio(Tasto),
    Carattere(char),
    Azione(Id, Azione),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ruolo {
    Pulsante,
    Scheda,
    Cursore,
    Radio,
    Interruttore,
    Voce,
    Campo,
    Testo,
    /// Un testo che apre una parte della pagina: chi usa un lettore ci salta da uno all'altro.
    Titolo,
    Stato,
    Immagine,
    Finestra,
    /// Area cliccabile che ripete un comando già elencato: non riceve il focus.
    Zona,
}

#[derive(Clone, Debug)]
pub struct Nodo {
    pub id: Id,
    pub r: Rett,
    pub ruolo: Ruolo,
    pub nome: String,
    pub valore: Option<String>,
    pub numero: Option<(f64, f64, f64)>,
    pub scelto: Option<bool>,
    pub aperto: Option<bool>,
    pub spento: bool,
    pub strato: u8,
    /// Testo più largo del suo contenitore: le prove lo segnalano.
    pub tagliato: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Puntatore {
    #[default]
    Freccia,
    Testo,
}

#[derive(Clone, Copy)]
pub struct Molla {
    pub x: f32,
    pub v: f32,
    t: f64,
}

#[derive(Clone, Copy)]
pub struct Anima {
    da: f32,
    a: f32,
    inizio: f64,
    durata: f32,
}

/// cubic-bezier(0.2, 0, 0, 1): parte subito e si posa piano.
pub fn curva(t: f32) -> f32 {
    if t <= 0. {
        return 0.;
    }
    if t >= 1. {
        return 1.;
    }
    let bez = |a: f32, b: f32, u: f32| {
        let v = 1. - u;
        3. * v * v * u * a + 3. * v * u * u * b + u * u * u
    };
    let (mut da, mut fino) = (0f32, 1f32);
    for _ in 0..22 {
        let m = (da + fino) / 2.;
        if bez(0.2, 0., m) < t { da = m } else { fino = m }
    }
    bez(0., 1., (da + fino) / 2.)
}

#[derive(Default)]
pub struct Testo {
    pub id: Id,
    pub cursore: usize,
    pub ancora: usize,
    scorri: f32,
}

#[derive(Default)]
pub struct Stato {
    pub mouse: (f32, f32),
    pub sopra: Option<Id>,
    pub attivo: Option<Id>,
    pub presa: (f32, f32),
    pub fuoco: Option<Id>,
    pub fuoco_visibile: bool,
    pub nodi: Vec<Nodo>,
    pub anime: HashMap<Id, Anima>,
    pub molle: HashMap<Id, Molla>,
    pub in_moto: bool,
    /// La zona in cui si muove qualcosa, quando chi si muove sa dire dove; se no `mosso_tutto`.
    pub zona_mossa: Option<Rett>,
    pub mosso_tutto: bool,
    /// Quando rifare un'immagine anche se non si muove nulla.
    pub sveglia: Option<f64>,
    pub ora: f64,
    pub riduci: bool,
    /// Si sta lavorando in un'altra finestra.
    pub riposo: bool,
    pub testo: Testo,
    pub puntatore: Puntatore,
    pub modale: bool,
    pub ridisegna: bool,
    pub appunti_prova: Option<String>,
    pub ritorno: Vec<Id>,
    /// Il clic in corso è il secondo di un doppio clic.
    pub bis: bool,
    /// Il comando premuto e rilasciato in questo evento.
    pub appena: Option<Id>,
    /// Dove è passato il puntatore negli ultimi istanti: serve a sapere con che slancio lascia un comando.
    pub scia: Vec<(f64, f32)>,
    /// La pillola di un selettore mentre la si trascina e appena la si lascia.
    pub presa_pista: PresaPista,
    /// I numeri che cambiano scorrendo: com'era, com'è, da quando.
    pub cifre: HashMap<Id, (String, String, f64)>,
    /// L'icona su cui si è fermi, da quando, e il nome da dire.
    pub sosta: Option<(Id, f64)>,
    pub suggerito: Option<(String, Rett, f64)>,
}

/// Quale parte della finestra va rifatta: si raccoglie fra un'immagine e l'altra.
#[derive(Default, Clone, Copy)]
pub struct Zone {
    /// Su cosa era il puntatore all'immagine prima.
    sopra: Option<Id>,
    tutto: bool,
    zona: Option<Rett>,
}
impl Zone {
    /// Prima di trattare un evento: ciò che si muoveva già, e i comandi che il puntatore lascia e trova.
    pub fn prima(&mut self, s: &Stato, e: &Evento) {
        (self.tutto, self.zona) = (s.mosso_tutto || s.ridisegna || !matches!(e, Evento::Nessuno | Evento::Muovi), s.zona_mossa);
        if *e != Evento::Muovi {
            return;
        }
        // Chi si trascina può cambiare numeri lontani: solo di questi si sa che non succede.
        self.tutto |= s.attivo.is_some_and(|k| s.nodo(k).is_none_or(|n| !matches!(n.ruolo, Ruolo::Scheda | Ruolo::Radio | Ruolo::Pulsante | Ruolo::Interruttore)));
        for k in [std::mem::replace(&mut self.sopra, s.sopra), s.sopra].into_iter().flatten() {
            match s.nodo(k) {
                Some(n) => self.con(n.r),
                None => self.tutto = true,
            }
        }
    }
    /// Dopo che l'evento è stato trattato: ciò che ha messo in moto.
    pub fn dopo(&mut self, s: &Stato) {
        self.tutto |= s.mosso_tutto || s.ridisegna;
        if let Some(r) = s.zona_mossa {
            self.con(r);
        }
    }
    fn con(&mut self, r: Rett) {
        self.zona = Some(self.zona.map_or(r, |z| z.con(r)));
    }
    /// La zona da rifare; nulla se serve la finestra intera.
    pub fn quale(&self) -> Option<Rett> {
        self.zona.filter(|_| !self.tutto).map(|z| z.stringi(-12.))
    }
}

/// Una sola per volta: di mani ce n'è una.
#[derive(Default, Clone, Copy)]
pub struct PresaPista {
    /// Quanto dista il centro della pillola dal punto in cui la si è afferrata.
    pub scarto: f32,
    /// Il selettore appena lasciato, la voce scelta e quando: finché chi lo usa non la conferma la pillola punta già lì.
    pub verso: Option<(Id, usize, f64)>,
    /// Il selettore lasciato di slancio: solo lui può rimbalzare.
    pub lancio: Option<Id>,
}

impl Stato {
    /// Quanto corre il puntatore in orizzontale, in punti al secondo; zero se si è fermato prima di lasciare.
    /// Conta l'ultimo movimento: chi va avanti e poi torna indietro sta andando indietro.
    pub fn slancio(&self) -> f32 {
        let v = &self.scia;
        let Some(b) = v.last().filter(|b| self.ora - b.0 < 50.) else { return 0. };
        let (mut a, mut verso) = (*b, 0f32);
        for p in v.iter().rev().skip(1) {
            let passo = a.1 - p.1;
            if b.0 - p.0 > 60. || passo * verso < 0. {
                break;
            }
            if passo != 0. {
                verso = passo.signum();
            }
            a = *p;
        }
        if b.0 - a.0 < 4. { 0. } else { (b.1 - a.1) / ((b.0 - a.0) / 1000.) as f32 }
    }
    /// L'elemento più in alto sotto il puntatore.
    pub fn colpito(&self) -> Option<Id> {
        let (x, y) = self.mouse;
        let minimo = if self.modale { 2 } else { 0 };
        let mut trovato: Option<&Nodo> = None;
        for n in &self.nodi {
            if n.strato >= minimo && !matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato | Ruolo::Immagine) && n.r.contiene(x, y) && trovato.is_none_or(|t| n.strato >= t.strato) {
                trovato = Some(n);
            }
        }
        trovato.filter(|n| !n.spento && n.ruolo != Ruolo::Finestra).map(|n| n.id)
    }

    pub fn nodo(&self, id: Id) -> Option<&Nodo> {
        self.nodi.iter().find(|n| n.id == id)
    }

    fn raggiungibili(&self) -> Vec<Id> {
        let minimo = if self.modale { 2 } else { 0 };
        self.nodi
            .iter()
            .filter(|n| n.strato >= minimo && !n.spento && !matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato | Ruolo::Immagine | Ruolo::Finestra | Ruolo::Zona))
            // In un gruppo di scelte si entra su quella selezionata, poi si usano le frecce.
            .filter(|n| !(matches!(n.ruolo, Ruolo::Radio) && n.scelto == Some(false)))
            .map(|n| n.id)
            .collect()
    }

    pub fn fuoco_avanti(&mut self, indietro: bool) {
        let v = self.raggiungibili();
        if v.is_empty() {
            return;
        }
        let ora = self.fuoco.and_then(|f| v.iter().position(|&i| i == f));
        let n = v.len();
        let i = match (ora, indietro) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.fuoco = Some(v[i]);
        self.fuoco_visibile = true;
    }

    /// Qualcosa si muove e non si sa dire dove: la prossima immagine si rifà intera.
    pub fn muove_tutto(&mut self) {
        (self.in_moto, self.mosso_tutto) = (true, true);
    }
    pub fn ferma_molla(&mut self, id: Id, x: f32) {
        self.molle.insert(id, Molla { x, v: 0., t: self.ora });
    }

    #[cfg(test)]
    pub fn valore(&self, id: Id) -> f32 {
        self.anime.get(&id).map_or(0., |a| if a.durata <= 0. { a.a } else { a.da + (a.a - a.da) * curva(((self.ora - a.inizio) as f32 / a.durata).clamp(0., 1.)) })
    }

    pub fn ferma(&mut self, id: Id, valore: f32) {
        self.anime.insert(id, Anima { da: valore, a: valore, inizio: self.ora, durata: 0. });
    }

    /// Apre qualcosa di modale ricordando dove tornare.
    pub fn apri(&mut self, primo: Option<Id>) {
        self.ritorno.push(self.fuoco.unwrap_or(0));
        self.fuoco = primo;
        self.testo.id = 0;
    }
    pub fn chiudi(&mut self) {
        if let Some(f) = self.ritorno.pop() {
            self.fuoco = (f != 0).then_some(f);
        }
        self.attivo = None;
    }
}

pub struct Ui<'a> {
    pub t: &'a mut Tela,
    pub s: &'a mut Stato,
    pub tema: Tema,
    pub evento: Evento,
    pub strato: u8,
    pub blocca: bool,
    /// Il prossimo cursore sceglie una tinta: la sua pista mostra tutto l'arcobaleno.
    pub arcobaleno: bool,
    /// Il tema scuro per i comandi di vetro scuro in una finestra chiara; nulla quando non serve.
    pub scuro: Option<Tema>,
    /// Dove si vede ciò che anima chi sta disegnando adesso.
    pub zona: Option<Rett>,
    /// Qui passare su un comando cambia anche cose lontane da lui: si rifà tutto.
    pub sparso: bool,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Risposta {
    pub clic: bool,
    pub destro: bool,
    pub doppio: bool,
    pub sopra: bool,
    pub premuto: bool,
    pub fuoco: bool,
    pub trascina: bool,
    pub rilascio: bool,
}

#[derive(Default)]
pub struct Extra {
    pub valore: Option<String>,
    pub numero: Option<(f64, f64, f64)>,
    pub scelto: Option<bool>,
    pub aperto: Option<bool>,
    pub spento: bool,
}

impl<'a> Ui<'a> {
    pub fn nuova(t: &'a mut Tela, s: &'a mut Stato, tema: Tema, evento: Evento) -> Self {
        s.nodi.clear();
        (s.in_moto, s.mosso_tutto, s.zona_mossa, s.sveglia) = (false, false, None, None);
        s.appena = None;
        s.modale = false;
        s.puntatore = Puntatore::Freccia;
        if matches!(evento, Evento::Muovi) {
            let (ora, x) = (s.ora, s.mouse.0);
            s.scia.retain(|p| ora - p.0 < 100. && ora >= p.0);
            s.scia.push((ora, x));
        }
        Self { t, s, tema, evento, strato: 0, blocca: false, arcobaleno: false, scuro: None, zona: None, sparso: false }
    }

    /// Per rifare un pezzo della finestra senza che sia successo niente: ciò che c'è di toccabile resta com'era.
    pub fn quieta(t: &'a mut Tela, s: &'a mut Stato, tema: Tema, scuro: Option<Tema>) -> Self {
        Self { t, s, tema, evento: Evento::Nessuno, strato: 0, blocca: false, arcobaleno: false, scuro, zona: None, sparso: false }
    }

    /// Chiude il fotogramma. Tab non usato da nessuno sposta il focus.
    pub fn finisci(self) {
        if let Evento::Tasto(Tasto { vk: tasti::TAB, maiusc, ctrl: false, alt: false }) = self.evento {
            self.s.fuoco_avanti(maiusc);
        }
        if !self.t.muta
            && let Some(f) = self.s.fuoco
            && !self.s.nodi.iter().any(|n| n.id == f && !n.spento)
        {
            self.s.fuoco = None;
        }
        if !matches!(self.evento, Evento::Nessuno) && matches!(self.evento, Evento::Su(_)) {
            self.s.attivo = None;
        }
    }

    /// Ciò che `f` anima si vede solo dentro `r`: mentre si muove si rifà quella zona e non tutta la finestra.
    pub fn in_zona<R>(&mut self, r: Rett, f: impl FnOnce(&mut Self) -> R) -> R {
        let prima = self.zona.replace(r);
        let q = f(self);
        self.zona = prima;
        q
    }
    /// `di`: la chiave di ciò che si muove. Se viene dall'ultimo comando dichiarato (la sua, con qualche bit cambiato) si vede lì.
    fn si_muove_di(&mut self, di: Id) {
        let prima = self.zona;
        if prima.is_none() && !self.sparso {
            self.zona = self.s.nodi.last().filter(|n| n.id ^ di < 256).map(|n| n.r.stringi(-16.));
        }
        self.si_muove();
        self.zona = prima;
    }
    pub fn si_muove(&mut self) {
        self.s.in_moto = true;
        match self.zona {
            Some(r) => self.s.zona_mossa = Some(self.s.zona_mossa.map_or(r, |q| q.con(r))),
            None => self.s.mosso_tutto = true,
        }
    }
    /// Valore animato, interrompibile: riparte sempre da dove si trova.
    pub fn anima(&mut self, id: Id, verso: f32, ms: f32) -> f32 {
        let ora = self.s.ora;
        let valore = |a: &Anima| if a.durata <= 0. { a.a } else { a.da + (a.a - a.da) * curva(((ora - a.inizio) as f32 / a.durata).clamp(0., 1.)) };
        let e = self.s.anime.entry(id).or_insert(Anima { da: verso, a: verso, inizio: ora, durata: 0. });
        if e.a != verso {
            *e = Anima { da: valore(e), a: verso, inizio: ora, durata: ms };
        }
        let v = valore(e);
        if e.durata > 0. && ((ora - e.inizio) as f32) < e.durata {
            self.si_muove_di(id);
        }
        v
    }
    /// Una molla vera: posizione e velocità continuano da dove sono, anche se la meta cambia a metà.
    pub fn molla(&mut self, id: Id, meta: f32, rigida: f32, smorza: f32) -> (f32, f32) {
        self.molla_fine(id, meta, rigida, smorza, 0.002)
    }
    /// La stessa molla, che si ferma solo quando manca meno di `fine`: per ciò che muove superfici grandi,
    /// dove due millesimi sarebbero già uno scattino.
    pub fn molla_fine(&mut self, id: Id, meta: f32, rigida: f32, smorza: f32, fine: f32) -> (f32, f32) {
        let (ora, riduci) = (self.s.ora, self.s.riduci);
        let m = self.s.molle.entry(id).or_insert(Molla { x: meta, v: 0., t: ora });
        if riduci {
            *m = Molla { x: meta, v: 0., t: ora };
            return (meta, 0.);
        }
        // Una molla ferma non ha tempo da recuperare: riparte da un'immagine sola, anche dopo minuti di sosta.
        let massimo = if m.v == 0. { 1. / 60. } else { 0.6 };
        let mut resta = ((ora - m.t) / 1000.).clamp(0., massimo) as f32;
        m.t = ora;
        while resta > 0. {
            let dt = resta.min(0.004);
            m.v += ((meta - m.x) * rigida - m.v * smorza) * dt;
            m.x += m.v * dt;
            resta -= dt;
        }
        if (meta - m.x).abs() < fine && m.v.abs() < fine * 25. {
            (m.x, m.v) = (meta, 0.);
        } else {
            let q = (m.x, m.v);
            self.si_muove_di(id);
            return q;
        }
        (m.x, m.v)
    }
    /// Un colpo a una molla ferma: parte con questa velocità e torna da sola al suo posto.
    pub fn urta(&mut self, id: Id, velocita: f32) {
        let ora = self.s.ora;
        let m = self.s.molle.entry(id).or_insert(Molla { x: 0., v: 0., t: ora });
        (m.v, m.t) = (velocita, ora);
    }
    /// Movimento: con le animazioni ridotte arriva subito.
    pub fn sposta(&mut self, id: Id, verso: f32, ms: f32) -> f32 {
        let ms = if self.s.riduci { 0. } else { ms };
        self.anima(id, verso, ms)
    }
    pub fn ferma(&mut self, id: Id, valore: f32) {
        self.s.ferma(id, valore);
    }

    /// Un comando senza scritta dice come si chiama a chi ci si ferma sopra. Dopo un clic tace.
    pub fn suggerisci(&mut self, k: Id, r: Rett, nome: &str, sopra: bool) {
        let ora = self.s.ora;
        if !sopra {
            self.s.sosta = self.s.sosta.filter(|s| s.0 != k);
            return;
        }
        let da = match self.s.sosta { Some((c, da)) if c == k => da, _ => ora };
        let da = if self.s.attivo == Some(k) { f64::INFINITY } else { da };
        self.s.sosta = Some((k, da));
        if da.is_finite() {
            self.s.suggerito = Some((nome.into(), r, da));
        }
    }

    pub fn nodo(&mut self, id: Id, r: Rett, ruolo: Ruolo, nome: &str, e: Extra) {
        let n = Nodo {
            id, r, ruolo, nome: nome.into(), valore: e.valore, numero: e.numero, scelto: e.scelto, aperto: e.aperto,
            spento: e.spento || (self.blocca && !matches!(ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato | Ruolo::Immagine)),
            strato: self.strato, tagliato: false,
        };
        self.s.nodi.push(n);
    }

    pub fn tocca(&mut self, id: Id, r: Rett, ruolo: Ruolo, nome: &str, e: Extra) -> Risposta {
        self.nodo(id, r, ruolo, nome, e);
        let spento = self.s.nodi.last().unwrap().spento;
        let mut q = Risposta { sopra: self.s.sopra == Some(id) && !spento, fuoco: self.s.fuoco == Some(id), ..Default::default() };
        if spento {
            return Risposta { fuoco: false, sopra: false, ..q };
        }
        match self.evento.clone() {
            Evento::Giu(b, doppio) if q.sopra && (b == 1 || b == 2) => {
                self.s.attivo = Some(id);
                self.s.bis = doppio;
                self.s.presa = self.s.mouse;
                self.s.fuoco = Some(id);
                self.s.fuoco_visibile = false;
                q.fuoco = true;
                q.premuto = b == 1;
                q.doppio = doppio && b == 1;
            }
            Evento::Su(b) if self.s.attivo == Some(id) => {
                q.rilascio = b == 1;
                // Un pulsante fa una cosa sola: il doppio clic non la ripete.
                q.clic = b == 1 && q.sopra && !(self.s.bis && ruolo == Ruolo::Pulsante);
                q.destro = b == 2 && q.sopra;
                self.s.attivo = None;
                self.s.appena = q.sopra.then_some(id);
            }
            Evento::Muovi if self.s.attivo == Some(id) => q.trascina = true,
            Evento::Tasto(t) if q.fuoco && !t.ctrl && !t.alt && ruolo != Ruolo::Campo => {
                if t.vk == tasti::INVIO || t.vk == tasti::SPAZIO {
                    q.clic = true;
                    self.s.appena = Some(id);
                    self.consuma();
                } else if t.vk == tasti::MENU || (t.vk == tasti::F10 && t.maiusc) {
                    q.destro = true;
                    self.consuma();
                }
            }
            Evento::Azione(a, Azione::Clic) if a == id => {
                q.clic = true;
                self.s.appena = Some(id);
                self.consuma();
            }
            Evento::Azione(a, Azione::Fuoco) if a == id => {
                self.s.fuoco = Some(id);
                self.s.fuoco_visibile = true;
                self.consuma();
            }
            _ => {}
        }
        q
    }

    pub fn consuma(&mut self) {
        self.evento = Evento::Nessuno;
    }
    pub fn tasto(&self, id: Id) -> Option<Tasto> {
        match self.evento {
            Evento::Tasto(t) if self.s.fuoco == Some(id) => Some(t),
            _ => None,
        }
    }
    pub fn premuto(&self, vk: u16) -> bool {
        matches!(self.evento, Evento::Tasto(t) if t.vk == vk)
    }
    /// Un clic fuori dall'area indicata.
    pub fn clic_fuori(&self, r: Rett) -> bool {
        matches!(self.evento, Evento::Giu(..)) && !r.contiene(self.s.mouse.0, self.s.mouse.1)
    }

    pub fn anello(&mut self, id: Id, r: Rett, raggio: f32) {
        if self.s.fuoco == Some(id) && self.s.fuoco_visibile {
            self.t.bordo(rett(r.x - 4., r.y - 4., r.l + 8., r.a + 8.), raggio + 4., 2., self.tema.accento);
        }
    }

    /// Un numero che, quando cambia, fa scorrere solo le cifre diverse: in su se cresce, in giù se cala.
    pub fn cifre(&mut self, k: Id, x: f32, y: f32, testo: &str, s: Stile, c: Colore) -> f32 {
        let (ora, riduci) = (self.s.ora, self.s.riduci);
        let e = self.s.cifre.entry(k).or_insert_with(|| (testo.into(), testo.into(), -1e9));
        if e.1 != testo {
            *e = (std::mem::take(&mut e.1), testo.into(), if riduci { -1e9 } else { ora });
        }
        let (prima, _, da) = e.clone();
        let passati = (ora - da) as f32;
        let dopo: Vec<char> = testo.chars().collect();
        let vecchie: Vec<char> = prima.chars().collect();
        if passati >= 340. + 28. * dopo.len() as f32 {
            return self.testo(x, y, testo, s, c, Allinea::Inizio);
        }
        self.s.muove_tutto();
        let l = self.t.largo(testo, s);
        self.nodo(id(testo) ^ self.s.nodi.len() as u64, rett(x, y, l, s.riga()), Ruolo::Testo, testo, Extra::default());
        let valore = |v: &[char]| v.iter().filter(|c| c.is_ascii_digit()).collect::<String>().parse::<u64>().unwrap_or(0);
        let verso = if valore(&dopo) >= valore(&vecchie) { 1. } else { -1. };
        let h = s.riga();
        self.t.ritaglia(rett(x - 1., y, l + 2., h));
        for (i, n) in dopo.iter().enumerate() {
            // Le cifre si confrontano da destra: le unità con le unità. Partono una dopo l'altra, dalle unità.
            let r = dopo.len() - 1 - i;
            let era = vecchie.len().checked_sub(r + 1).map(|j| vecchie[j]);
            let px = x + if i > 0 { self.t.largo(&dopo[..i].iter().collect::<String>(), s) } else { 0. };
            if era == Some(*n) {
                self.t.testo(&n.to_string(), px, y, s, c, Allinea::Inizio);
                continue;
            }
            let q = curva(((passati - 28. * r as f32) / 340.).clamp(0., 1.));
            if let Some(v) = era {
                self.t.testo(&v.to_string(), px, y - verso * h * q, s, c.alfa(c.0[3] * (1. - q)), Allinea::Inizio);
            }
            self.t.testo(&n.to_string(), px, y + verso * h * (1. - q), s, c.alfa(c.0[3] * q), Allinea::Inizio);
        }
        self.t.fine_ritaglio();
        l
    }

    pub fn testo(&mut self, x: f32, y: f32, testo: &str, s: Stile, c: Colore, a: Allinea) -> f32 {
        let l = self.t.testo(testo, x, y, s, c, a);
        let da = match a {
            Allinea::Inizio => x,
            Allinea::Centro => x - l / 2.,
            Allinea::Fine => x - l,
        };
        let ruolo = if matches!(s, Stile::Titolo | Stile::Grande | Stile::Dispositivo) { Ruolo::Titolo } else { Ruolo::Testo };
        self.nodo(id(testo) ^ self.s.nodi.len() as u64, rett(da, y, l, s.riga()), ruolo, testo, Extra::default());
        l
    }

    /// Testo su più righe. Restituisce l'altezza usata.
    pub fn paragrafo(&mut self, r: Rett, testo: &str, s: Stile, c: Colore, righe: u32, a: Allinea) -> f32 {
        let t = self.t.impagina(testo, s, Some(r.l), righe);
        // DirectWrite impagina a sinistra: per centrare si sposta il blocco di una riga sola.
        let dx = match a {
            Allinea::Inizio => 0.,
            Allinea::Centro => (r.l - t.l).max(0.) / 2.,
            Allinea::Fine => (r.l - t.l).max(0.),
        };
        if a == Allinea::Centro && t.righe > 1 {
            self.t.centra(&t);
            self.t.disegna(&t, r.x, r.y, c);
        } else {
            self.t.disegna(&t, r.x + dx, r.y, c);
        }
        self.nodo(id(testo) ^ self.s.nodi.len() as u64, rett(r.x + dx, r.y, t.l, t.a), Ruolo::Testo, testo, Extra::default());
        if t.tagliato {
            self.s.nodi.last_mut().unwrap().tagliato = true;
        }
        t.a
    }

    /// Campo di testo su una riga. `modifica` decide quali caratteri entrano.
    pub fn campo(&mut self, k: Id, r: Rett, valore: &mut String, o: &Campo) -> Esito {
        let mut e = Esito::default();
        let q = self.tocca(k, r, Ruolo::Campo, o.nome, Extra { valore: Some(valore.clone()), spento: o.spento, ..Default::default() });
        if q.sopra {
            self.s.puntatore = Puntatore::Testo;
        }
        let x0 = r.x + o.bordo_x;
        let spazio = r.l - o.bordo_x - o.bordo_dx;
        let lung = |v: &str| v.encode_utf16().count();
        if q.fuoco && self.s.testo.id != k {
            // Chi entra in un campo di solito lo vuole riscrivere.
            self.s.testo = Testo { id: k, cursore: lung(valore), ancora: 0, scorri: 0. };
            e.entra = true;
        }
        if self.s.testo.id == k && !q.fuoco {
            self.s.testo.id = 0;
            e.esce = true;
        }
        let largo = self.t.largo(valore, o.stile);
        let parte = |s: &Stato| match o.allinea {
            Allinea::Centro => x0 + ((spazio - largo) / 2.).max(0.) - s.testo.scorri,
            _ => x0 - s.testo.scorri,
        };
        if q.fuoco && !e.entra {
            let px = self.s.mouse.0 - parte(self.s);
            if q.premuto {
                let i = self.t.indice(valore, o.stile, px) as usize;
                (self.s.testo.cursore, self.s.testo.ancora) = if q.doppio { (lung(valore), 0) } else { (i, i) };
            } else if q.trascina {
                self.s.testo.cursore = self.t.indice(valore, o.stile, px) as usize;
            }
        }
        if q.fuoco {
            self.modifica(valore, o, &mut e);
        }
        if let Evento::Azione(a, Azione::Testo(v)) = &self.evento
            && *a == k
        {
            *valore = v.clone();
            e.cambiato = true;
            self.consuma();
        }
        // Disegno.
        let mostra = if valore.is_empty() { o.segnaposto } else { valore.as_str() };
        let c = if valore.is_empty() { self.tema.secondario } else { o.colore.unwrap_or(self.tema.testo) };
        let y = r.y + (r.a - o.stile.riga()) / 2.;
        let (cx, sx) = if q.fuoco {
            let n = lung(valore);
            self.s.testo.cursore = self.s.testo.cursore.min(n);
            self.s.testo.ancora = self.s.testo.ancora.min(n);
            (self.t.posizione(valore, o.stile, self.s.testo.cursore as u32), self.t.posizione(valore, o.stile, self.s.testo.ancora as u32))
        } else {
            (0., 0.)
        };
        let largo = self.t.largo(valore, o.stile);
        if q.fuoco && largo > spazio {
            let s = &mut self.s.testo.scorri;
            *s = s.clamp((cx - spazio + 2.).max(0.), cx.max(0.));
        } else if q.fuoco {
            self.s.testo.scorri = 0.;
        }
        let x = match o.allinea {
            Allinea::Centro => x0 + ((spazio - self.t.largo(mostra, o.stile)) / 2.).max(0.) - if q.fuoco { self.s.testo.scorri } else { 0. },
            _ => x0 - if q.fuoco { self.s.testo.scorri } else { 0. },
        };
        self.t.ritaglia(rett(x0 - 1., r.y, spazio + 2., r.a));
        if q.fuoco && cx != sx {
            let (a, b) = (cx.min(sx), cx.max(sx));
            self.t.riempi(rett(x + a, y, b - a, o.stile.riga()), 2., self.tema.accento.alfa(0.28));
        }
        self.t.testo(mostra, x, y, o.stile, c, Allinea::Inizio);
        if q.fuoco && cx == sx {
            self.t.riempi(rett(x + cx, y + 1., 1.5, o.stile.riga() - 2.), 0., self.tema.testo);
        }
        self.t.fine_ritaglio();
        e.fuoco = q.fuoco;
        e
    }

    fn modifica(&mut self, valore: &mut String, o: &Campo, e: &mut Esito) {
        let mut u: Vec<u16> = valore.encode_utf16().collect();
        let (mut c, mut a) = (self.s.testo.cursore.min(u.len()), self.s.testo.ancora.min(u.len()));
        let mut inserisci: Option<String> = None;
        let mut cancella = false;
        match self.evento.clone() {
            Evento::Carattere(ch) if !ch.is_control() => {
                if o.solo_cifre && !ch.is_ascii_digit() {
                    self.consuma();
                    return;
                }
                inserisci = Some(ch.into());
            }
            Evento::Tasto(t) => {
                let muovi = |c: &mut usize, a: &mut usize, v: usize| {
                    *c = v;
                    if !t.maiusc {
                        *a = v;
                    }
                };
                match t.vk {
                    tasti::INVIO => e.invio = true,
                    tasti::ESC => {
                        // Chi contiene il campo può ancora usarlo per chiudersi.
                        e.annulla = true;
                        return;
                    }
                    tasti::SINISTRA if !t.alt => {
                        let v = if c != a && !t.maiusc { c.min(a) } else if t.ctrl { 0 } else { c.saturating_sub(1) };
                        muovi(&mut c, &mut a, v);
                    }
                    tasti::DESTRA if !t.alt => {
                        let v = if c != a && !t.maiusc { c.max(a) } else if t.ctrl { u.len() } else { (c + 1).min(u.len()) };
                        muovi(&mut c, &mut a, v);
                    }
                    tasti::INIZIO => muovi(&mut c, &mut a, 0),
                    tasti::FINE => muovi(&mut c, &mut a, u.len()),
                    tasti::INDIETRO | tasti::CANC => {
                        if c == a {
                            if t.vk == tasti::INDIETRO { a = c.saturating_sub(1) } else { a = (c + 1).min(u.len()) }
                        }
                        cancella = c != a;
                    }
                    0x41 if t.ctrl && !t.alt => (a, c) = (0, u.len()),
                    0x43 | 0x58 if t.ctrl && !t.alt => {
                        if c != a {
                            let testo = String::from_utf16_lossy(&u[c.min(a)..c.max(a)]);
                            if self.s.appunti_prova.is_some() { self.s.appunti_prova = Some(testo) } else { crate::sistema::scrivi_appunti(&testo) }
                            cancella = t.vk == 0x58;
                        }
                    }
                    0x56 if t.ctrl && !t.alt => {
                        let testo = self.s.appunti_prova.clone().or_else(crate::sistema::leggi_appunti).unwrap_or_default();
                        inserisci = Some(testo.chars().filter(|ch| if o.solo_cifre { ch.is_ascii_digit() } else { !ch.is_control() }).collect());
                    }
                    // Su, giù, Tab e i comandi globali restano a chi contiene il campo.
                    _ => return,
                }
            }
            _ => return,
        }
        if inserisci.is_some() || cancella {
            u.drain(c.min(a)..c.max(a));
            c = c.min(a);
            if let Some(t) = inserisci {
                let posto = o.massimo.saturating_sub(u.len());
                let nuovo: Vec<u16> = t.encode_utf16().take(posto).collect();
                let n = nuovo.len();
                u.splice(c..c, nuovo);
                c += n;
            }
            a = c;
            let nuovo = String::from_utf16_lossy(&u);
            e.cambiato = nuovo != *valore;
            *valore = nuovo;
        }
        (self.s.testo.cursore, self.s.testo.ancora) = (c, a);
        self.consuma();
    }
}

pub struct Campo<'a> {
    pub nome: &'a str,
    pub segnaposto: &'a str,
    pub stile: Stile,
    pub allinea: Allinea,
    pub bordo_x: f32,
    pub bordo_dx: f32,
    pub massimo: usize,
    pub solo_cifre: bool,
    pub spento: bool,
    pub colore: Option<Colore>,
}

impl Default for Campo<'_> {
    fn default() -> Self {
        Self { nome: "", segnaposto: "", stile: Stile::Testo, allinea: Allinea::Inizio, bordo_x: 12., bordo_dx: 12., massimo: 64, solo_cifre: false, spento: false, colore: None }
    }
}

#[derive(Default, Debug)]
pub struct Esito {
    pub cambiato: bool,
    pub invio: bool,
    pub annulla: bool,
    pub entra: bool,
    pub esce: bool,
    pub fuoco: bool,
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn la_curva_parte_e_arriva() {
        assert_eq!((curva(0.), curva(1.)), (0., 1.));
        let v: Vec<f32> = (0..=20).map(|i| curva(i as f32 / 20.)).collect();
        assert!(v.windows(2).all(|w| w[1] >= w[0]));
        // Uscita morbida: a metà tempo il movimento è quasi concluso.
        assert!(curva(0.5) > 0.8);
    }
}
