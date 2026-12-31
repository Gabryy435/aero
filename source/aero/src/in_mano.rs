//! La macro presa dal vassoio: un'etichetta che si stacca dal suo posto come una goccia, segue la mano e, lasciata,
//! entra nel pulsante che la prende oppure torna a casa. Nessun copione a tempo: solo molle, che si possono
//! interrompere in ogni istante e ripartono da dove si trovano.

use crate::gfx::{Rett, rett};
use crate::liquido::{Liquido, ROTTURA};
use crate::tema::Stile;
use crate::ui::*;

type P = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fase {
    Mano,
    /// Lasciata nel vuoto: torna al suo posto.
    Casa,
    /// Presa da un pulsante: ci entra. Il riquadro è il suo, l'altro numero è la sua molla del rinculo.
    Dentro(Rett, Id),
}

/// Ciò che è successo in un passo, per chi deve sentirne il colpo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Colpo {
    Niente,
    /// Il ponte si è rotto: il posto da cui viene trema.
    Strappo,
    /// È rientrata a casa.
    Ritorno,
    Presa(Id),
}

#[derive(Clone, Debug)]
pub struct Etichetta {
    pub chi: String,
    nome: String,
    pub casa: Rett,
    /// Dove la mano l'ha presa, rispetto al centro.
    presa: P,
    finale: f32,
    pub fase: Fase,
    staccata: bool,
    pub centro: P,
    corre: P,
    /// Quanto le manca per raggiungere la mano dopo lo strappo, e quanto corre.
    resto: (P, P),
    largo: (f32, f32),
    /// Un punto che la insegue in ritardo: la distanza fra i due la stira nel verso in cui va.
    scia: (P, P),
    trema: (f32, f32),
    punta: f32,
    /// Quanto è sopra un pulsante che la prende, da 0 a 1.
    pub buono: f32,
    mano: P,
    corsa: P,
    da: f64,
    ora: f64,
}

fn molla((x, v): (f32, f32), meta: f32, rigida: f32, smorza: f32, dt: f32) -> (f32, f32) {
    let v = v + ((meta - x) * rigida - v * smorza) * dt;
    (x + v * dt, v)
}
fn molla2((x, v): (P, P), meta: P, rigida: f32, smorza: f32, dt: f32) -> (P, P) {
    let (a, b) = (molla((x.0, v.0), meta.0, rigida, smorza, dt), molla((x.1, v.1), meta.1, rigida, smorza, dt));
    ((a.0, b.0), (a.1, b.1))
}

/// Finché è attaccata cede meno della mano: si sente che tira.
const CEDE: f32 = 0.62;
/// Quanta strada della mano basta comunque a strapparla, in qualunque verso.
const STRAPPO: f32 = 84.;
/// In quanti millisecondi un pulsante la inghiotte.
const ENTRA: f64 = 230.;

impl Etichetta {
    pub fn nuova(chi: String, nome: String, casa: Rett, da: P, mano: P, finale: f32, ora: f64) -> Self {
        let c = (casa.cx(), casa.cy());
        Self { chi, nome, casa, presa: (da.0 - c.0, da.1 - c.1), finale: finale.min(casa.l), fase: Fase::Mano, staccata: false, centro: c, corre: (0., 0.), resto: ((0., 0.), (0., 0.)), largo: (casa.l, 0.), scia: (c, (0., 0.)), trema: (0., 0.), punta: 0., buono: 0., mano, corsa: (0., 0.), da: ora, ora }
    }
    fn stretta(&self) -> f32 {
        ((self.casa.l - self.largo.0) / (self.casa.l - self.finale).max(1.)).clamp(0., 1.2)
    }
    /// Il centro che vorrebbe la mano. Rimpicciolendo l'etichetta scivola sotto il puntatore, così non resta mai lontana.
    fn meta(&self) -> P {
        let w = self.stretta().min(1.);
        (self.mano.0 - self.presa.0 * (1. - w) + (self.finale / 2. - 22.) * w, self.mano.1 - self.presa.1 * (1. - w))
    }
    pub fn lascia(&mut self, fase: Fase) {
        if self.fase == Fase::Mano {
            // Parte con la velocità che aveva la mano: fra il gesto e la molla non c'è uno scalino.
            self.corre = if self.ora - self.da > 0. { self.corsa } else { (0., 0.) };
            (self.fase, self.staccata, self.da) = (fase, true, self.ora);
        }
    }

    /// Un passo di tutte le molle. Restituisce falso quando non c'è più niente da mostrare.
    pub fn passo(&mut self, ora: f64, mano: P, riduci: bool) -> (bool, Colpo) {
        let mut resta = ((ora - self.ora) / 1000.).clamp(0., 0.05) as f32;
        self.ora = ora;
        if self.fase == Fase::Mano {
            if resta > 0. {
                let q = 1. - (-resta / 0.03).exp();
                self.corsa.0 += ((mano.0 - self.mano.0) / resta - self.corsa.0) * q;
                self.corsa.1 += ((mano.1 - self.mano.1) / resta - self.corsa.1) * q;
            }
            self.mano = mano;
        }
        if riduci {
            (self.largo.0, self.staccata, self.centro) = (self.finale, true, self.mano);
            self.centro = self.meta();
            self.scia.0 = self.centro;
            return match self.fase { Fase::Mano => (true, Colpo::Niente), Fase::Casa => (false, Colpo::Niente), Fase::Dentro(..) => (false, Colpo::Niente) };
        }
        let c = (self.casa.cx(), self.casa.cy());
        let mut colpo = Colpo::Niente;
        while resta > 0. {
            let dt = resta.min(0.004);
            resta -= dt;
            match self.fase {
                Fase::Mano if !self.staccata => {
                    let m = self.meta();
                    let d = (m.0 - c.0, m.1 - c.1);
                    let strada = d.0.hypot(d.1);
                    self.centro = (c.0 + d.0 * CEDE, c.1 + d.1 * CEDE);
                    let piena = self.casa.l - self.finale;
                    self.largo = molla(self.largo, self.casa.l - piena * (strada / 44.).min(1.), 520., 40., dt);
                    if strada > STRAPPO || self.stacco() >= ROTTURA * 0.97 {
                        self.staccata = true;
                        self.resto = ((self.centro.0 - m.0, self.centro.1 - m.1), (0., 0.));
                        (self.trema.1, self.punta) = (5.5, 1.);
                        colpo = Colpo::Strappo;
                    }
                }
                Fase::Mano => {
                    // Recupera la mano di slancio, la passa di un filo e ci si posa: poi la segue al punto.
                    self.resto = molla2(self.resto, (0., 0.), 430., 25., dt);
                    self.largo = molla(self.largo, self.finale, 420., 27., dt);
                    let m = self.meta();
                    self.centro = (m.0 + self.resto.0.0, m.1 + self.resto.0.1);
                }
                Fase::Casa => {
                    (self.centro, self.corre) = molla2((self.centro, self.corre), c, 300., 29., dt);
                    self.largo = molla(self.largo, self.casa.l, 300., 30., dt);
                }
                Fase::Dentro(r, _) => {
                    (self.centro, self.corre) = molla2((self.centro, self.corre), (r.cx(), r.cy()), 520., 42., dt);
                    self.largo = molla(self.largo, self.finale * 0.55, 420., 40., dt);
                }
            }
            self.scia = molla2(self.scia, self.centro, 210., 25., dt);
            self.trema = molla(self.trema, 0., 520., 15., dt);
            self.punta = (self.punta - dt / 0.11).max(0.);
        }
        match self.fase {
            Fase::Casa if (self.centro.0 - c.0).hypot(self.centro.1 - c.1) < 1.2 && self.corre.0.hypot(self.corre.1) < 30. && (self.largo.0 - self.casa.l).abs() < 2. => (false, Colpo::Ritorno),
            Fase::Dentro(_, k) if ora - self.da > ENTRA => (false, Colpo::Presa(k)),
            _ => (true, colpo),
        }
    }

    /// La forma di questo istante: tirata dal lato da cui viene, e più sottile quanto più è lunga.
    pub fn forma(&self) -> Rett {
        let dentro = self.dentro();
        let tira = (self.centro.0 - self.scia.0.0, self.centro.1 - self.scia.0.1);
        let (tx, ty) = (tira.0.clamp(-54., 54.) * 0.5, tira.1.clamp(-54., 54.) * 0.34);
        let t = if self.staccata { 26. * self.trema.0 } else { 0. };
        let (l, a) = (self.largo.0 + t + tx.abs(), 34. - t * 0.5 + ty.abs());
        // La materia è sempre quella: ciò che guadagna in lunghezza lo perde in spessore.
        let (l, a) = (l - ty.abs() * 0.6, (a - tx.abs() * 0.22).max(22.));
        let z = 1. - 0.45 * dentro;
        rett(self.centro.0 - tx / 2. - l * z / 2., self.centro.1 - ty / 2. - a * z / 2., l * z, a * z)
    }
    fn dentro(&self) -> f32 {
        if let Fase::Dentro(..) = self.fase { ((self.ora - self.da) / ENTRA).clamp(0., 1.) as f32 } else { 0. }
    }
    fn liquido(&self) -> Liquido {
        let f = self.forma();
        let q = f.a.min(f.l) / 2.;
        Liquido { madre: (!self.staccata || self.punta > 0.02).then_some(self.casa), figlia: f, raggi: (q, q), attaccate: !self.staccata, coda: self.punta }
    }
    fn stacco(&self) -> f32 {
        self.liquido().attacchi().map_or(0., |a| a.2)
    }
    /// Quanto il suo posto resta vuoto, da 0 a 1.
    pub fn vuoto(&self) -> f32 {
        self.stretta().min(1.)
    }

    pub fn disegna(&self, ui: &mut Ui) {
        let tema = ui.tema;
        let f = self.forma();
        let q = f.a.min(f.l) / 2.;
        let velo = 1. - self.dentro().powi(2);
        if self.staccata {
            for i in 0..5 {
                let e = i as f32 * 2.2;
                ui.t.riempi(f.sposta(0., 5.).stringi(1. - e), q + e, crate::tema::Colore::hex(0).alfa((0.06 - 0.009 * i as f32) * velo));
            }
        }
        let di_vetro = ui.t.di_vetro(crate::gfx::V_PULSANTI);
        ui.t.liquido(&self.liquido(), &tema, velo, 0.09, (!di_vetro).then(|| tema.superficie.verso(tema.testo, 0.1)));
        let pieno = self.buono.max(self.dentro());
        ui.t.riempi(f, q, tema.accento.alfa(pieno * velo));
        // Il nome scivola al suo posto mentre l'etichetta si stringe.
        let w = self.stretta().min(1.);
        let largo = (f.l - 34.).max(20.);
        let p = ui.t.impagina(&self.nome, Stile::Testo, Some(largo.max(self.finale - 35.)), 1);
        let x = f.cx() - p.l / 2. + (self.casa.x + 30. - (self.casa.cx() - p.l / 2.)) * (1. - w);
        ui.t.disegna(&p, x, f.cy() - 10., tema.testo.verso(tema.su_accento, pieno).alfa(velo * (1. - self.dentro()).powi(2)));
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    fn nuova() -> Etichetta {
        Etichetta::nuova("a".into(), "Copia".into(), rett(100., 100., 230., 34.), (160., 117.), (160., 117.), 96., 0.)
    }
    /// Un fotogramma alla volta, controllando che nulla salti.
    fn gira(e: &mut Etichetta, ora: &mut f64, n: usize, mano: impl Fn(usize) -> P) -> Vec<Colpo> {
        let mut v = vec![];
        for i in 0..n {
            *ora += 1000. / 60.;
            let prima = e.centro;
            let m0 = e.mano;
            let m = mano(i);
            let (vive, c) = e.passo(*ora, m, false);
            let passo = (e.centro.0 - prima.0).hypot(e.centro.1 - prima.1);
            assert!(passo <= (m.0 - m0.0).hypot(m.1 - m0.1) * 1.3 + 34., "salto di {passo} al fotogramma {i}");
            let f = e.forma();
            assert!(f.a >= 11. && f.l >= 11. && f.a < 62., "forma impossibile: {f:?}");
            if c != Colpo::Niente { v.push(c); }
            if !vive { break; }
        }
        v
    }

    #[test]
    fn si_stira_poi_si_strappa_una_volta_e_segue_la_mano() {
        let (mut e, mut ora) = (nuova(), 0.);
        assert!(gira(&mut e, &mut ora, 10, |i| (160., 117. - 2. * i as f32)).is_empty() && !e.staccata, "vicino resta attaccata");
        assert!(e.centro.1 > 100., "e cede meno della mano");
        assert_eq!(gira(&mut e, &mut ora, 40, |i| (160. - 4. * i as f32, 97. - 5. * i as f32)), [Colpo::Strappo]);
        gira(&mut e, &mut ora, 90, |_| (4., -98.));
        let f = e.forma();
        assert!(f.contiene(4., -98.) && (f.l - 96.).abs() < 1. && (f.a - 34.).abs() < 1., "ferma è intera, sotto il puntatore: {f:?}");
    }
    #[test]
    fn lasciata_nel_vuoto_torna_e_su_un_pulsante_ci_entra() {
        let (mut e, mut ora) = (nuova(), 0.);
        gira(&mut e, &mut ora, 40, |i| (160. - 6. * i as f32, 117. - 5. * i as f32));
        let mut b = e.clone();
        e.lascia(Fase::Casa);
        let mut quando = ora;
        assert_eq!(gira(&mut e, &mut quando, 90, |_| (0., 0.)), [Colpo::Ritorno]);
        assert!(quando - ora < 900., "in meno di un secondo: {}", quando - ora);
        let r = rett(-300., -200., 150., 44.);
        b.lascia(Fase::Dentro(r, 7));
        assert_eq!(gira(&mut b, &mut ora, 60, |_| (0., 0.)), [Colpo::Presa(7)]);
        assert!(r.contiene(b.centro.0, b.centro.1), "finisce dentro il pulsante: {:?}", b.centro);
    }
    #[test]
    fn con_le_animazioni_ridotte_segue_e_basta() {
        let mut e = nuova();
        assert_eq!(e.passo(16., (40., 40.), true), (true, Colpo::Niente));
        assert!(e.forma().contiene(40., 40.));
        e.lascia(Fase::Casa);
        assert!(!e.passo(32., (40., 40.), true).0);
    }
}
