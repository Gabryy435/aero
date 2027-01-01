//! Controlli costruiti sui token. Nessuno conosce il mouse: ricevono valori e restituiscono scelte.

use crate::disegno::Icona;
use crate::gfx::{Rett, rett};
use crate::tema::{Colore, Stile, TONDO, concentrico, elastico, sottile};
use crate::ui::*;

pub const TOCCO: f32 = 100.;
/// Interruttore: pista e pillola, con le proporzioni di iOS.
pub const LEVA: (f32, f32) = (56., 28.);
const BIANCO: Colore = Colore([1., 1., 1., 1.]);

#[derive(Clone, Copy, PartialEq)]
pub enum Peso {
    Primario,
    Secondario,
    Piano,
    /// Già fatto: verde, resta lì a dirlo.
    Fatto,
    /// C'è qualcosa di nuovo da prendere: ambra.
    Nuovo,
}

/// Lo spazio ai lati di una scritta dentro un comando alto `alto`: il doppio di quello sopra e sotto.
pub const fn lato(alto: f32) -> f32 {
    alto - Stile::Testo.misure().1
}

/// Fin dove può arrivare la goccia di un selettore, che si gonfia e si allunga, con la sua ombra.
pub fn zona_pista(r: Rett) -> Rett {
    rett(r.x - 60., r.y - 30., r.l + 120., r.a + 60.)
}

impl Ui<'_> {
    /// Pannello con titolo. Restituisce l'area interna sotto il titolo.
    pub fn pannello(&mut self, r: Rett, titolo: &str) -> Rett {
        let t = self.tema;
        self.t.lastra(r, TONDO, &t);
        if titolo.is_empty() {
            return r.stringi(24.);
        }
        let p = self.t.impagina(titolo, Stile::Titolo, Some(r.l - 48.), 1);
        self.t.disegna(&p, r.x + 24., r.y + 20., t.testo);
        self.nodo(id(titolo) ^ (r.x as u64 + 3), rett(r.x + 24., r.y + 20., p.l.min(r.l - 48.), 22.), Ruolo::Testo, titolo, Extra::default());
        self.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
        rett(r.x + 24., r.y + 56., r.l - 48., r.a - 80.)
    }

    /// Un velo del colore del testo: pulsanti, campi e piste nascono tutti da qui.
    pub fn velina(&self, a: f32) -> Colore {
        self.tema.testo.alfa(a)
    }
    /// Il tema di ciò che sta sopra un comando in quel punto: scuro se il suo vetro è scuro, anche in una finestra chiara.
    pub fn tema_comando(&self, r: Rett) -> crate::tema::Tema {
        self.scuro.filter(|_| self.strato == 0 && !self.s.modale && self.t.sullo_sfondo(r)).unwrap_or(self.tema)
    }
    /// Pulsanti, campi e selettori: vetro sulla pagina, velo semplice dentro menu e finestre, che sono già vetro.
    pub fn corpo_comando(&mut self, r: Rett, a: f32) {
        let t = self.tema_comando(r);
        let vetro = self.strato == 0 && !self.s.modale;
        self.t.capsula(r, &t, a, vetro);
    }
    /// Il fondo di un campo da scrivere, sempre a capsula.
    pub fn casella(&mut self, k: Id, r: Rett, spento: bool) {
        let v = if spento { 0.5 } else { 1. };
        self.corpo_comando(r, 0.08 * v);
        if self.s.fuoco == Some(k) {
            self.t.bordo(r, r.a / 2., 2., self.tema.accento);
        }
    }
    /// Il filo fra una riga e l'altra dentro un gruppo.
    pub fn filo(&mut self, x: f32, y: f32, l: f32) {
        // Un punto fisico pieno, posato sulla griglia dello schermo: nitido a ogni ingrandimento.
        let s = self.t.scala;
        self.t.riempi(rett(x, (y * s).round() / s, l, sottile(1., s)), 0., self.velina(0.09));
    }

    /// Oltre il limite la mano tira ancora qualcosa, sempre meno: dice "qui finisce", non "sono bloccato".
    fn teso(&self, x: f32, da: f32, a: f32) -> f32 {
        let dentro = crate::gfx::fra(x, da, a);
        if self.s.riduci { dentro } else { dentro + elastico(x - dentro, 18.) }
    }

    /// Il meccanismo comune a selettori e barra: una fila di posti larghi quanto dice `larghi` e una pillola che li
    /// percorre, prendendo la misura di ognuno. Si clicca, si trascina o si usano le frecce. Restituisce la scelta
    /// nuova, la pillola e quanto è premuta.
    #[allow(clippy::too_many_arguments)]
    pub fn pista(&mut self, k: Id, r: Rett, nomi: &[String], larghi: &[f32], scelto: Option<usize>, ruolo: Ruolo, spento: bool) -> (Option<usize>, Option<(Rett, f32)>) {
        let n = nomi.len();
        let da = |i: usize| larghi[..i].iter().sum::<f32>();
        let centro = |i: usize| da(i) + larghi[i] / 2.;
        // Fra un posto e l'altro la pillola passa da una larghezza all'altra insieme al movimento.
        let larga = |x: f32| {
            let i = (0..n - 1).find(|i| x < centro(i + 1)).unwrap_or(n - 1);
            if i == n - 1 { larghi[i] } else { larghi[i] + (larghi[i + 1] - larghi[i]) * ((x - centro(i)) / (centro(i + 1) - centro(i))).clamp(0., 1.) }
        };
        let spento = spento || self.blocca;
        let mut nuovo = None;
        let mut presa = false;
        // Dove sta la pillola adesso, prima che questo evento la muova.
        let era = self.s.molle.get(&(k ^ 2)).map(|m| r.x + m.x * r.l).or(scelto.map(|i| r.x + centro(i)));
        // Conta dove stava andando, non dove si è fermato: un colpo veloce arriva più in là di un trascinamento lento.
        let sotto_mano = |ui: &Self| {
            let x = ui.s.mouse.0 + ui.s.presa_pista.scarto + ui.s.slancio() * 0.15;
            (0..n - 1).find(|i| x - r.x < da(i + 1)).unwrap_or(n - 1)
        };
        for (i, nome) in nomi.iter().enumerate() {
            let ki = k ^ ((i as u64 + 7) << 8);
            let q = rett(r.x + da(i), r.y, larghi[i], r.a);
            let e = self.tocca(ki, q, ruolo, nome, Extra { scelto: Some(scelto == Some(i) || (scelto.is_none() && i == 0 && ruolo == Ruolo::Radio)), spento, ..Default::default() });
            presa |= self.s.attivo == Some(ki);
            if e.premuto {
                // Presa sulla pillola: resta attaccata nel punto in cui la si è toccata. Altrove: raggiunge la mano.
                let manca = era.map_or(0., |c| c - self.s.mouse.0);
                let sopra = manca.abs() <= larghi[i] / 2. && scelto == Some(i);
                self.s.presa_pista = PresaPista { scarto: if sopra { manca } else { 0. }, ..Default::default() };
                self.s.ferma_molla(k ^ 4, if sopra { 0. } else { manca });
            }
            // Chi lancia va anche un po' in diagonale: trascinando si può uscire di sopra o di sotto senza annullare.
            let tirato = (self.s.mouse.0 - self.s.presa.0).abs() > 8.;
            if e.rilascio && tirato && r.stringi(-40.).contiene(r.cx(), self.s.mouse.1) {
                nuovo = Some(sotto_mano(self));
                let v = if self.s.riduci { 0. } else { self.s.slancio().clamp(-3000., 3000.) };
                self.s.presa_pista.lancio = (v.abs() > 200.).then_some(k);
                if let Some(m) = self.s.molle.get_mut(&(k ^ 2)) {
                    m.v = v / r.l;
                }
            } else if e.clic {
                nuovo = Some(i);
            }
            if let Some(tasto) = self.tasto(ki) {
                let v = match tasto.vk {
                    tasti::SINISTRA | tasti::SU => Some(i.saturating_sub(1)),
                    tasti::DESTRA | tasti::GIU => Some((i + 1).min(n - 1)),
                    tasti::INIZIO => Some(0),
                    tasti::FINE => Some(n - 1),
                    _ => None,
                };
                if let Some(j) = v {
                    self.consuma();
                    self.s.fuoco = Some(k ^ ((j as u64 + 7) << 8));
                    nuovo = Some(j);
                }
            }
        }
        // La voce nuova vale subito, anche se chi usa il selettore la fa sua un'immagine dopo: se no la pillola tornerebbe
        // indietro per un istante.
        let ora = self.s.ora;
        if let Some(i) = nuovo.filter(|i| scelto != Some(*i)) {
            self.s.presa_pista.verso = Some((k, i, ora));
        }
        let verso = self.s.presa_pista.verso.filter(|v| v.0 == k);
        if verso.is_some_and(|v| scelto == Some(v.1) || ora - v.2 > 120. || v.1 >= n) {
            self.s.presa_pista.verso = None;
        }
        let punta = self.s.presa_pista.verso.filter(|v| v.0 == k).map(|v| v.1).or(scelto);
        if punta != scelto {
            self.si_muove();
        }
        let meta = if presa { Some(self.teso(self.s.mouse.0 + self.s.presa_pista.scarto, r.x + centro(0), r.x + centro(n - 1)) - r.x) } else { punta.map(centro) };
        let pillola = meta.map(|m| {
            // In frazioni della pista: ridimensionando la finestra la pillola non deve rincorrere.
            let x = if presa {
                // Incollata alla mano, uno a uno. Resta solo da colmare la distanza di quando la si è presa da lontano.
                let (manca, _) = self.molla_fine(k ^ 4, 0., 420., 41., 0.2);
                let x = (m + manca) / r.l;
                self.s.ferma_molla(k ^ 2, x);
                x
            } else {
                // Rimbalza solo ciò che è stato lanciato; dopo un clic si posa e basta.
                let lanciata = self.s.presa_pista.lancio == Some(k);
                self.molla(k ^ 2, m / r.l, 420., if lanciata { 32.8 } else { 41. }).0
            };
            let (p, _) = self.molla(k ^ 3, if presa { 1. } else { 0. }, 460., 27.);
            // Si allunga con la velocità di chi la segue da vicino, che non ha i tremolii della mano.
            let (_, v) = self.molla(k ^ 6, x, 900., 60.);
            let tira = (v.abs() * r.l / 2600.).min(0.28);
            let (pl, pa) = ((larga(x * r.l) + 10. * p) * (1. + tira), (r.a + 10. * p) * (1. - tira * 0.45));
            (rett(r.x + x * r.l - pl / 2., r.cy() - pa / 2., pl, pa), p)
        });
        (nuovo.filter(|i| scelto != Some(*i)), pillola)
    }


    /// Le frecce dentro una griglia di scelte.
    pub fn frecce_griglia(&mut self, ki: Id, i: usize, n: usize, colonne: usize) -> Option<usize> {
        let tasto = self.tasto(ki)?;
        let j = match tasto.vk {
            tasti::SINISTRA => i.checked_sub(1),
            tasti::DESTRA => Some(i + 1),
            tasti::SU => i.checked_sub(colonne),
            tasti::GIU => Some(i + colonne),
            _ => return None,
        };
        self.consuma();
        j.filter(|&j| j < n)
    }


    /// Quanto è largo un pulsante alto 40.
    pub fn larghezza_pulsante(&mut self, testo: &str) -> f32 {
        self.larghezza_alto(testo, 40.)
    }
    /// La regola di Apple: ai lati della scritta c'è il doppio dello spazio che c'è sopra e sotto.
    pub fn larghezza_alto(&mut self, testo: &str, alto: f32) -> f32 {
        (self.t.largo(testo, Stile::Testo) + 2. * lato(alto)).ceil()
    }
    /// La stessa regola per un selettore: vale per la pillola di ogni voce, che sta tre punti dentro la capsula.
    pub fn larghezza_segmenti(&mut self, voci: &[String], alto: f32) -> f32 {
        voci.iter().map(|v| (self.t.largo(v, Stile::Testo) + 2. * lato(alto - 6.)).max(32.)).sum::<f32>().ceil() + 6.
    }
    /// Come si dividono `largo` le voci di un selettore: attorno a ogni scritta lo stesso spazio, corta o lunga che sia.
    /// Se lo spazio non basta si torna a posti uguali.
    fn posti(&mut self, voci: &[String], largo: f32) -> Vec<f32> {
        let n = voci.len() as f32;
        let parole: Vec<f32> = voci.iter().map(|v| self.t.largo(v, Stile::Testo)).collect();
        let aria = (largo - parole.iter().sum::<f32>()) / n;
        if aria < 10. || parole.iter().any(|p| p + aria < 32.) { vec![largo / n; voci.len()] } else { parole.iter().map(|p| p + aria).collect() }
    }

    pub fn pulsante(&mut self, k: Id, r: Rett, testo: &str, peso: Peso, spento: bool) -> bool {
        self.pulsante_con(k, r, testo, None, peso, spento)
    }

    pub fn pulsante_con(&mut self, k: Id, r: Rett, testo: &str, icona: Option<Icona>, peso: Peso, spento: bool) -> bool {
        self.in_zona(r.stringi(-10.), |ui| ui.pulsante_con_qui(k, r, testo, icona, peso, spento))
    }
    fn pulsante_con_qui(&mut self, k: Id, r: Rett, testo: &str, icona: Option<Icona>, peso: Peso, spento: bool) -> bool {
        let q = self.tocca(k, r, Ruolo::Pulsante, testo, Extra { spento, ..Default::default() });
        let spento = self.s.nodi.last().unwrap().spento;
        let caldo = self.anima(k ^ 1, if q.sopra { 1. } else { 0. }, TOCCO);
        // Premuto cede un poco, poi torna con la molla.
        // Se il puntatore esce il pulsante si rilascia; se rientra si riarma.
        let (p, _) = self.molla(k ^ 3, if self.s.attivo == Some(k) && self.s.sopra == Some(k) { 1. } else { 0. }, 520., 26.);
        let t = if peso == Peso::Secondario { self.tema_comando(r) } else { self.tema };
        let velo = if spento { 0.4 } else { 1. };
        let f = r.stringi(1.6 * p);
        let c = match peso {
            Peso::Primario => {
                self.t.riempi(f, f.a / 2., t.accento.verso(t.testo, caldo * 0.12).alfa(velo));
                t.su_accento
            }
            Peso::Secondario => {
                self.corpo_comando(f, (0.1 + 0.07 * caldo) * velo);
                let presa = self.s.presa;
                self.t.tocco(f, f.a / 2., presa, p);
                t.testo
            }
            Peso::Piano => {
                self.t.riempi(f, f.a / 2., self.velina(0.1 * caldo * velo));
                t.testo
            }
            Peso::Fatto | Peso::Nuovo => {
                let c = if peso == Peso::Fatto { t.verde } else { t.ambra };
                self.t.riempi(f, f.a / 2., c.alfa((if t.scuro { 0.15 } else { 0.1 } + 0.06 * caldo) * velo));
                self.t.bordo(f, f.a / 2., 1., c.alfa(0.5 * velo));
                let presa = self.s.presa;
                self.t.tocco(f, f.a / 2., presa, p);
                c
            }
        };
        let di = if icona.is_some() { 26. } else { 0. };
        let i = self.t.impagina(testo, Stile::Testo, Some(r.l - 20. - di), 1);
        if i.tagliato {
            self.s.nodi.last_mut().unwrap().tagliato = true;
        }
        let x = r.x + (r.l - di - i.l.min(r.l - 20. - di)) / 2.;
        if let Some(n) = icona {
            self.t.icona(n, x, r.cy() - 10., c.alfa(velo));
        }
        self.t.disegna(&i, x + di, r.cy() - 10., c.alfa(velo));
        self.anello(k, r, r.a / 2.);
        q.clic
    }

    pub fn icona_pulsante(&mut self, k: Id, r: Rett, i: Icona, nome: &str, aperto: Option<bool>) -> bool {
        self.in_zona(r.stringi(-10.), |ui| ui.icona_pulsante_qui(k, r, i, nome, aperto))
    }
    fn icona_pulsante_qui(&mut self, k: Id, r: Rett, i: Icona, nome: &str, aperto: Option<bool>) -> bool {
        let q = self.tocca(k, r, Ruolo::Pulsante, nome, Extra { aperto, ..Default::default() });
        let spento = self.s.nodi.last().unwrap().spento;
        let caldo = self.anima(k ^ 1, if q.sopra || aperto == Some(true) { 1. } else { 0. }, TOCCO);
        let t = self.tema;
        self.t.riempi(r, r.a / 2., self.velina(0.12 * caldo));
        self.t.icona(i, r.cx() - 10., r.cy() - 10., t.secondario.verso(t.testo, caldo).alfa(if spento { 0.45 } else { 1. }));
        self.anello(k, r, r.a / 2.);
        self.suggerisci(k, r, nome, q.sopra && aperto != Some(true));
        q.clic
    }

    /// Interruttore: la pillola scivola con una molla e sotto il dito diventa vetro.
    pub fn interruttore(&mut self, k: Id, x: f32, y: f32, nome: &str, su: bool, spento: bool) -> bool {
        self.in_zona(rett(x, y, LEVA.0, LEVA.1).stringi(-18.), |ui| ui.interruttore_qui(k, x, y, nome, su, spento))
    }
    fn interruttore_qui(&mut self, k: Id, x: f32, y: f32, nome: &str, su: bool, spento: bool) -> bool {
        let r = rett(x, y, LEVA.0, LEVA.1);
        let area = rett(x - 2., y - 2., LEVA.0 + 4., LEVA.1 + 4.);
        let q = self.tocca(k, area, Ruolo::Interruttore, nome, Extra { scelto: Some(su), spento, ..Default::default() });
        let spento = self.s.nodi.last().unwrap().spento;
        let (s, v) = self.molla(k ^ 1, if su { 1. } else { 0. }, 380., 30.);
        let (p, _) = self.molla(k ^ 3, if self.s.attivo == Some(k) { 1. } else { 0. }, 460., 27.);
        let t = self.tema;
        let velo = if spento { 0.45 } else { 1. };
        let c = self.velina(0.2).verso(t.accento, s.clamp(0., 1.)).alfa(velo);
        self.t.riempi(r, LEVA.1 / 2., c);
        let tira = (v.abs() / 60.).min(0.2);
        let (pl, pa) = (32. * (1. + tira) + 10. * p, 22. * (1. - tira * 0.4) + 10. * p);
        let cx = x + 19. + (LEVA.0 - 38.) * s;
        // Con l'accento bianco acceso vuol dire pista piena e pomello scuro: da spento il pomello è spento anche lui.
        let pomello = if t.accento.luminanza() > 0.75 { t.secondario.verso(t.su_accento, s.clamp(0., 1.)) } else { BIANCO };
        self.t.goccia(rett(cx - pl / 2., r.cy() - pa / 2., pl, pa), p, pomello, &t, velo.max(0.7), |g| g.riempi(r, LEVA.1 / 2., c));
        self.anello(k, r, LEVA.1 / 2.);
        q.clic
    }

    /// Riga di impostazione: nome, una frase che la spiega, interruttore a destra.
    pub fn riga_interruttore(&mut self, k: Id, r: Rett, nome: &str, nota: &str, su: bool, spento: bool) -> bool {
        let q = self.interruttore(k, r.destra() - LEVA.0, r.cy() - LEVA.1 / 2., nome, su, spento);
        let tagliato = self.etichetta(rett(r.x, r.y, r.l - LEVA.0 - 16., r.a), nome, nota, if spento { 0.55 } else { 1. });
        self.s.nodi.last_mut().unwrap().tagliato = tagliato;
        q
    }

    /// Nome e spiegazione di una riga. Dice se qualcosa non ci sta.
    pub fn etichetta(&mut self, r: Rett, nome: &str, nota: &str, velo: f32) -> bool {
        let t = self.tema;
        let p = self.t.impagina(nome, Stile::Testo, Some(r.l), 1);
        if nota.is_empty() {
            self.t.disegna(&p, r.x, r.cy() - 10., t.testo.alfa(velo));
            return p.tagliato;
        }
        let n = self.t.impagina(nota, Stile::Secondario, Some(r.l), 2);
        let y = r.cy() - (22. + n.a) / 2.;
        self.t.disegna(&p, r.x, y, t.testo.alfa(velo));
        self.t.disegna(&n, r.x, y + 22., t.secondario.alfa(velo));
        p.tagliato || n.tagliato
    }

    /// Scelta fra poche voci, in una capsula sola.
    pub fn segmenti(&mut self, k: Id, r: Rett, voci: &[String], scelto: Option<usize>, nome: &str, spento: bool) -> Option<usize> {
        self.in_zona(zona_pista(r), |ui| ui.segmenti_qui(k, r, voci, scelto, nome, spento))
    }
    fn segmenti_qui(&mut self, k: Id, r: Rett, voci: &[String], scelto: Option<usize>, nome: &str, spento: bool) -> Option<usize> {
        let t = self.tema_comando(r);
        let spento = spento || self.blocca;
        let velo = if spento { 0.45 } else { 1. };
        let dentro = r.stringi(3.);
        let nomi: Vec<String> = voci.iter().map(|v| if nome.is_empty() { v.clone() } else { format!("{nome}: {v}") }).collect();
        let fondo = t.testo.alfa(0.08 * velo);
        self.corpo_comando(r, 0.08 * velo);
        let larghi = self.posti(voci, dentro.l);
        let da: Vec<f32> = larghi.iter().scan(dentro.x, |x, l| { let da = *x; *x += l; Some(da) }).collect();
        let (nuovo, pillola) = self.pista(k, dentro, &nomi, &larghi, scelto, if nome.is_empty() { Ruolo::Scheda } else { Ruolo::Radio }, spento);
        // Se la pillola resta piena le parole restano sopra, anche mentre la si tiene premuta.
        let premuto = pillola.map_or(0., |p| self.t.vetro_goccia(p.1));
        // Prima le scritte fuori dalla pillola, poi la pillola, poi quelle che ci stanno sopra. Sotto il dito la pillola
        // diventa una goccia e le ridisegna dentro la sua lente: lì si piegano, fuori si fanno da parte.
        let scritte: Vec<_> = voci.iter().enumerate().map(|(i, v)| {
            let ki = k ^ ((i as u64 + 7) << 8);
            let l = larghi[i];
            let cx = da[i] + l / 2.;
            let p = self.t.impagina(v, Stile::Testo, Some(l - 8.), 1);
            if p.tagliato && let Some(n) = self.s.nodi.iter_mut().rfind(|n| n.id == ki) {
                n.tagliato = true;
            }
            let x = cx - p.l.min(l - 8.) / 2.;
            let coperta = pillola.is_some_and(|(q, _)| q.x <= x - 1. && q.destra() >= x + p.l.min(l - 8.) + 1.);
            (p, x, coperta)
        }).collect();
        let y = r.cy() - 10.;
        for (p, x, coperta) in &scritte {
            if !coperta {
                self.t.disegna(p, *x, y, t.testo.verso(t.secondario, premuto).alfa(velo));
            }
        }
        if let Some((q, p)) = pillola {
            self.t.goccia(q, p, t.accento, &t, velo, |g| {
                g.riempi(r, r.a / 2., fondo);
                scritte.iter().for_each(|(p, x, _)| g.disegna(p, *x, y, t.testo));
            });
            if premuto < 0.99 {
                self.t.dentro_con(q, q.a / 2., 1. - premuto);
                for (p, x, _) in scritte.iter().filter(|(p, x, _)| *x < q.destra() && x + p.l > q.x) {
                    self.t.disegna(p, *x, y, t.su_accento.alfa(velo));
                }
                self.t.fine_velo();
            }
        }
        for i in 0..voci.len() {
            self.anello(k ^ ((i as u64 + 7) << 8), rett(da[i], dentro.y, larghi[i], dentro.a), dentro.a / 2.);
        }
        nuovo
    }

    /// Pulsante che apre un menu e mostra la scelta attuale.
    pub fn tendina(&mut self, k: Id, r: Rett, testo: &str, nome: &str, aperta: bool, spento: bool) -> bool {
        self.in_zona(r.stringi(-10.), |ui| ui.tendina_qui(k, r, testo, nome, aperta, spento))
    }
    fn tendina_qui(&mut self, k: Id, r: Rett, testo: &str, nome: &str, aperta: bool, spento: bool) -> bool {
        let q = self.tocca(k, r, Ruolo::Pulsante, nome, Extra { valore: Some(testo.into()), aperto: Some(aperta), spento, ..Default::default() });
        let t = self.tema_comando(r);
        let velo = if spento || self.blocca { 0.45 } else { 1. };
        let caldo = self.anima(k ^ 1, if q.sopra || aperta { 1. } else { 0. }, TOCCO);
        // Come gli altri pulsanti: cede sotto il clic, si annulla uscendo e si riarma rientrando.
        let (p, _) = self.molla(k ^ 3, if self.s.attivo == Some(k) && self.s.sopra == Some(k) { 1. } else { 0. }, 520., 26.);
        let f = r.stringi(1.6 * p);
        self.corpo_comando(f, (0.08 + 0.07 * caldo) * velo);
        let presa = self.s.presa;
        self.t.tocco(f, f.a / 2., presa, p);
        let scritta = self.t.impagina(testo, Stile::Testo, Some(r.l - 56.), 1);
        self.t.disegna(&scritta, r.x + 18., r.cy() - 10., t.testo.alfa(velo));
        self.t.icona(Icona::Giu, r.destra() - 34., r.cy() - 10., t.secondario.alfa(velo));
        self.anello(k, r, r.a / 2.);
        q.clic
    }

    /// Cursore orizzontale da 0 a 1. Segue la mano senza ritardo.
    pub fn cursore(&mut self, k: Id, r: Rett, nome: &str, v: f32, numero: (f64, f64, f64), pieno: Option<Colore>, spento: bool) -> Corsa {
        let q = self.tocca(k, r, Ruolo::Cursore, nome, Extra { numero: Some(numero), spento, ..Default::default() });
        let spento_ora = self.s.nodi.last().unwrap().spento;
        let mut c = Corsa::default();
        let da_mano = |ui: &Self| ((ui.s.mouse.0 - r.x) / r.l).clamp(0., 1.);
        if q.premuto || q.trascina {
            c.mano = Some(da_mano(self));
        }
        if q.rilascio {
            c.lascia = Some(da_mano(self));
        }
        if let Some(t) = self.tasto(k) {
            c.passi = match t.vk {
                tasti::SINISTRA | tasti::GIU => -1,
                tasti::DESTRA | tasti::SU => 1,
                tasti::PAG_GIU => -10,
                tasti::PAG_SU => 10,
                tasti::INIZIO => -100_000,
                tasti::FINE => 100_000,
                _ => 0,
            };
            if c.passi != 0 {
                self.consuma();
            }
        }
        match self.evento.clone() {
            Evento::Azione(a, Azione::Imposta(n)) if a == k => {
                c.valore = Some(n);
                self.consuma();
            }
            Evento::Azione(a, Azione::Piu) if a == k => {
                c.passi = 1;
                self.consuma();
            }
            Evento::Azione(a, Azione::Meno) if a == k => {
                c.passi = -1;
                self.consuma();
            }
            _ => {}
        }
        let t = self.tema;
        let velo = if spento || spento_ora { 0.45 } else { 1. };
        // Finché è premuto la pillola sta sotto il puntatore, anche se il valore cambia solo al rilascio.
        let tenuto = self.s.attivo == Some(k) && !spento && !spento_ora;
        let v = if tenuto { da_mano(self) } else { v }.clamp(0., 1.);
        let (y, x) = (r.cy(), r.x + v * r.l);
        let (fondo, colore) = (self.velina(0.16 * velo), pieno.unwrap_or(t.accento).alfa(velo));
        let arcobaleno = self.arcobaleno;
        let pista = move |g: &crate::gfx::Tela| {
            if arcobaleno {
                // I colori pieni, dal rosso al rosso, come in ogni tavolozza.
                let punti: [(f32, Colore); 7] = std::array::from_fn(|i| (i as f32 / 6., Colore::hex(crate::tavolozza::da_hsv([i as f32 / 6., 1., 1.])).alfa(velo)));
                g.sfumato(rett(r.x, y - 4., r.l, 8.), 4., (r.x, 0.), (r.destra(), 0.), &punti);
                return;
            }
            g.riempi(rett(r.x, y - 3., r.l, 6.), 3., fondo);
            g.riempi(rett(r.x, y - 3., x - r.x, 6.), 3., colore);
        };
        pista(self.t);
        // La goccia insegue la mano con una molla: la distanza che le manca la allunga.
        let (dietro, _) = self.molla(k ^ 2, v, 700., 40.);
        let (p, _) = self.molla(k ^ 3, if self.s.attivo == Some(k) { 1. } else { 0. }, 460., 25.);
        let caldo = self.anima(k ^ 1, if q.sopra { 1. } else { 0. }, TOCCO);
        // A fine corsa il valore è fermo, ma la pillola cede ancora un poco e poi torna.
        let oltre = if tenuto { self.teso(self.s.mouse.0, r.x, r.destra()) - x } else { 0. };
        let (oltre, _) = self.molla(k ^ 0xe1a5, oltre, 520., 32.);
        let x = x + oltre;
        let resta = if tenuto { ((dietro - v) * r.l).clamp(-40., 40.) } else { 0. };
        let tira = resta.abs() / 40.;
        let (pl, pa) = (32. + 2. * caldo + 14. * p + 16. * tira, 20. + 2. * caldo + 12. * p - 7. * tira);
        let forma = rett(x + resta * 0.18 - pl / 2., y - pa / 2., pl, pa);
        // Con un accento quasi bianco la pillola si stacca dalla pista con un filo scuro.
        if t.accento.luminanza() > 0.75 {
            self.t.riempi(forma.stringi(-2.), pa / 2. + 2., t.superficie.alfa(1. - p.clamp(0., 1.)));
        }
        // Dentro il vetro il colore non finisce di netto: passa piano nel resto della linea.
        let dentro = move |g: &crate::gfx::Tela| {
            if arcobaleno {
                return pista(g);
            }
            g.riempi(rett(r.x, y - 3., r.l, 6.), 3., fondo);
            let (da, a) = (x - 13., x + 13.);
            g.riempi(rett(r.x, y - 3., (da - r.x).max(0.), 6.), 3., colore);
            let inizio = da.max(r.x);
            g.sfumato(rett(inizio - 3., y - 3., (a.min(r.destra()) - inizio + 3.).max(1.), 6.), 3., (da, 0.), (a, 0.), &[(0., colore), (0.5, colore.alfa(colore.0[3] * 0.55)), (1., colore.alfa(0.))]);
        };
        // Spenta è più spenta, mai trasparente: sotto si vedrebbe la pista.
        let pillola = if velo < 1. { BIANCO.verso(t.superficie, 0.35) } else { BIANCO };
        self.t.goccia_su_linea(forma, p, pillola, &t, 1., dentro);
        if self.s.fuoco == Some(k) && self.s.fuoco_visibile {
            self.t.bordo(rett(x - 21., y - 15., 42., 30.), 15., 2., t.accento);
        }
        c
    }

    /// Una voce di menu, alta 32. `freccia` indica che si apre un secondo elenco.
    pub fn voce(&mut self, k: Id, r: Rett, testo: &str, nota: &str, freccia: bool, corrente: bool) -> bool {
        let q = self.tocca(k, r, Ruolo::Voce, testo, Extra { valore: (!nota.is_empty()).then(|| nota.into()), scelto: corrente.then_some(true), ..Default::default() });
        if q.sopra && matches!(self.evento, Evento::Muovi) {
            self.s.fuoco = Some(k);
            self.s.fuoco_visibile = false;
        }
        let t = self.tema;
        let spento = self.s.nodi.last().unwrap().spento;
        let velo = if spento { 0.45 } else { 1. };
        if q.sopra || corrente || (self.s.fuoco == Some(k) && self.s.fuoco_visibile) {
            self.t.riempi(r, concentrico(22., 8.), self.velina(0.1));
        }
        let fine = r.destra() - if freccia { 28. } else { 12. };
        let ln = if nota.is_empty() { 0. } else { self.t.largo(nota, Stile::Secondario).min(r.l * 0.45) };
        let p = self.t.impagina(testo, Stile::Testo, Some(fine - r.x - 20. - ln), 1);
        self.t.disegna(&p, r.x + 12., r.cy() - 10., if corrente { t.accento } else { t.testo }.alfa(velo));
        if ln > 0. {
            let n = self.t.impagina(nota, Stile::Secondario, Some(ln + 0.5), 1);
            self.t.disegna(&n, fine - ln, r.cy() - 8., t.secondario.alfa(velo));
        }
        if freccia {
            self.t.icona(Icona::Avanti, r.destra() - 28., r.cy() - 10., t.secondario);
        }
        if self.s.fuoco == Some(k) && self.s.fuoco_visibile {
            self.t.bordo(r, concentrico(22., 8.), 2., t.accento);
        }
        q.clic
    }

    /// Su e giù scorrono le voci del menu aperto, anche partendo dal campo di ricerca.
    pub fn frecce_menu(&mut self) {
        let Evento::Tasto(t) = self.evento else { return };
        if !matches!(t.vk, tasti::SU | tasti::GIU) {
            return;
        }
        let voci: Vec<Id> = self.s.nodi.iter().filter(|n| n.strato == self.strato && n.ruolo == Ruolo::Voce && !n.spento).map(|n| n.id).collect();
        if voci.is_empty() {
            return;
        }
        let ora = self.s.fuoco.and_then(|f| voci.iter().position(|&v| v == f));
        let i = match (ora, t.vk == tasti::GIU) {
            (None, true) => 0,
            (None, false) => voci.len() - 1,
            (Some(i), true) => (i + 1) % voci.len(),
            (Some(i), false) => (i + voci.len() - 1) % voci.len(),
        };
        self.s.fuoco = Some(voci[i]);
        self.s.fuoco_visibile = true;
        self.consuma();
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Corsa {
    /// Posizione della mano mentre trascina.
    pub mano: Option<f32>,
    /// Posizione al rilascio: qui ci si aggancia al passo più vicino.
    pub lascia: Option<f32>,
    pub passi: i32,
    pub valore: Option<f64>,
}
