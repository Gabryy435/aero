//! Due gocce di vetro che si staccano, calcolate punto per punto come una superficie sola.
//!
//! Ogni forma è una distanza dal suo bordo. Unendole con un minimo morbido la goccia madre si gonfia dove esce la
//! figlia, il collo si raccorda a tutte e due e la luce sul bordo gira attorno all'insieme senza interrompersi.
//! Il collo segue la fisica dello strappo: il suo raggio va come lo spazio che manca alla rottura elevato a due terzi,
//! quindi cede piano e poi di colpo. Dopo, le due punte si ritirano e la gocciolina rimasta in mezzo viene ripresa.

use crate::gfx::Rett;

type P = (f32, f32);

/// Quanto si allontanano, in punti, prima che il collo si spezzi.
pub const ROTTURA: f32 = 26.;

/// Com'è il liquido in questo istante. Tutto in punti.
#[derive(Clone, Copy, Debug)]
pub struct Liquido {
    /// Il comando da cui esce, a capsula. Nulla quando la figlia è lontana e non lo riguarda più.
    pub madre: Option<Rett>,
    pub figlia: Rett,
    /// I raggi degli angoli della figlia, in orizzontale e in verticale: a metà misura è un ovale.
    pub raggi: P,
    pub attaccate: bool,
    /// Dopo lo strappo, quanto resta delle due punte e della gocciolina, da 1 a 0.
    pub coda: f32,
}

/// Il risultato, su una griglia di pixel che comincia in `x`, `y`.
pub struct Campo {
    pub x: f32,
    pub y: f32,
    pub l: usize,
    pub a: usize,
    /// Quanto copre ogni pixel, da 0 a 1.
    pub copre: Vec<f32>,
    /// Distanza dal bordo in punti (positiva dentro) e direzione verso fuori.
    pub dentro: Vec<f32>,
    pub verso: Vec<P>,
    /// Quanto spostarsi, in punti, per non guardare il bordo del comando attraverso il collo.
    pub scansa: Vec<P>,
}

fn liscio(da: f32, a: f32, x: f32) -> f32 {
    let t = ((x - da) / (a - da)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Il minimo morbido: fuori dalla fascia `k` è il minimo e basta.
fn fonde(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.01 { return a.min(b) }
    let h = (k - (a - b).abs()).max(0.) / k;
    a.min(b) - h * h * h * k / 6.
}
fn capsula(r: Rett, (x, y): P) -> f32 {
    riquadro(r, (r.a.min(r.l) / 2., r.a.min(r.l) / 2.), (x, y))
}
/// Un riquadro con gli angoli a ellisse. Con raggi pari a metà misura è un'ellisse intera.
fn riquadro(r: Rett, (rx, ry): P, (x, y): P) -> f32 {
    let (px, py) = ((x - r.cx()).abs(), (y - r.cy()).abs());
    let (rx, ry) = (rx.clamp(0.5, r.l / 2.), ry.clamp(0.5, r.a / 2.));
    let (qx, qy) = (px - (r.l / 2. - rx), py - (r.a / 2. - ry));
    if qx <= 0. && qy <= 0. {
        return (px - r.l / 2.).max(py - r.a / 2.);
    }
    let (qx, qy) = (qx.max(0.), qy.max(0.));
    let k0 = (qx / rx).hypot(qy / ry);
    let k1 = (qx / (rx * rx)).hypot(qy / (ry * ry));
    k0 * (k0 - 1.) / k1.max(1e-4)
}
/// Un fuso lungo un segmento, col raggio deciso da `quanto` a ogni punto della strada, da 0 a 1.
fn fuso(p: P, a: P, b: P, quanto: impl Fn(f32) -> f32) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-4 { 0. } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0., 1.) };
    (p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dy * t) - quanto(t)
}

impl Liquido {
    /// I due punti dei bordi che si guardano, e la distanza fra loro.
    pub fn attacchi(&self) -> Option<(P, P, f32)> {
        let m = self.madre?;
        let f = self.figlia;
        let r1 = m.a.min(m.l) / 2.;
        let c1 = (crate::gfx::fra(f.cx(), m.x + r1, m.destra() - r1), crate::gfx::fra(f.cy(), m.y + r1, m.basso() - r1));
        let (dx, dy) = (f.cx() - c1.0, f.cy() - c1.1);
        let d = dx.hypot(dy).max(0.01);
        let (vx, vy) = (dx / d, dy / d);
        // Dal centro della figlia si torna indietro finché non se ne esce: vale per un cerchio come per un pannello.
        let (mut da, mut a) = (0., d);
        for _ in 0..14 {
            let q = (da + a) / 2.;
            if riquadro(f, self.raggi, (f.cx() - vx * q, f.cy() - vy * q)) < 0. { da = q } else { a = q }
        }
        let (p, q) = ((c1.0 + vx * r1, c1.1 + vy * r1), (f.cx() - vx * da, f.cy() - vy * da));
        let stacco = (q.0 - p.0) * vx + (q.1 - p.1) * vy;
        Some((p, q, stacco))
    }

    fn distanza(&self, p: P, att: &Option<(P, P, f32)>) -> (f32, f32) {
        let df = riquadro(self.figlia, self.raggi, p);
        let (Some(m), Some((a, b, stacco))) = (self.madre, att) else { return (df, f32::MAX) };
        let dm = capsula(m, p);
        let grosso = (self.figlia.l.min(self.figlia.a) * 0.3).clamp(2., 11.);
        if self.attaccate {
            let q = (stacco / ROTTURA).clamp(0., 1.);
            let vita = grosso * (1. - q).powf(2. / 3.);
            let k = 15. - 5. * q;
            // Il collo: sottile a metà, largo ai due attacchi, dove diventa parte delle gocce.
            let dn = if *stacco > 0. { fuso(p, *a, *b, |t| { let z = (2. * t - 1.).abs(); vita + (grosso * (1. - 0.45 * q) - vita).max(0.) * z * z }) * 0.92 } else { f32::MAX };
            return (fonde(fonde(dm, dn, k), df, k), dm);
        }
        let c = self.coda.clamp(0., 1.);
        if c <= 0.02 {
            return (dm.min(df), dm);
        }
        // Le due punte si accorciano e si allargano rientrando nella propria goccia.
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let d = dx.hypot(dy).max(0.01);
        let (vx, vy) = (dx / d, dy / d);
        let lunga = ROTTURA * 0.34 * c;
        let punta = |t: f32| 0.6 + (grosso * 0.5 * (0.5 + 0.5 * c)) * (1. - t) * (1. - t);
        let da = fuso(p, *a, (a.0 + vx * lunga, a.1 + vy * lunga), punta);
        let db = fuso(p, *b, (b.0 - vx * lunga, b.1 - vy * lunga), punta);
        // La gocciolina nasce a metà del collo e torna verso la figlia.
        let z = 0.5 + 0.5 * (1. - c);
        let g = (a.0 + (b.0 - a.0) * z, a.1 + (b.1 - a.1) * z);
        let ds = (p.0 - g.0).hypot(p.1 - g.1) - 2.3 * c.sqrt();
        (fonde(dm, da, 9.).min(fonde(fonde(df, db, 9.), ds, 5.)), dm)
    }

    pub fn campo(&self, scala: f32) -> Campo {
        let att = self.attacchi();
        let f = self.figlia.stringi(-3.);
        let (mut x0, mut y0, mut x1, mut y1) = (f.x, f.y, f.destra(), f.basso());
        if let Some((a, ..)) = att.filter(|_| self.attaccate || self.coda > 0.02) {
            // Attorno all'attacco la madre si gonfia: serve anche quel pezzo.
            (x0, y0, x1, y1) = (x0.min(a.0 - 40.), y0.min(a.1 - 14.), x1.max(a.0 + 40.), y1.max(a.1 + 14.));
        }
        let (ox, oy) = ((x0 * scala).floor(), (y0 * scala).floor());
        let (l, a) = (((x1 * scala).ceil() - ox).max(1.) as usize, ((y1 * scala).ceil() - oy).max(1.) as usize);
        // Un pixel in più per lato, per avere la pendenza anche sull'orlo.
        let (lg, ag) = (l + 2, a + 2);
        let mut d = vec![(0f32, 0f32); lg * ag];
        for y in 0..ag {
            for x in 0..lg {
                let p = ((ox + x as f32 - 0.5) / scala, (oy + y as f32 - 0.5) / scala);
                d[y * lg + x] = self.distanza(p, &att);
            }
        }
        let n = l * a;
        let mut c = Campo { x: ox / scala, y: oy / scala, l, a, copre: vec![0.; n], dentro: vec![0.; n], verso: vec![(0., 0.); n], scansa: vec![(0., 0.); n] };
        for y in 0..a {
            for x in 0..l {
                let g = (y + 1) * lg + x + 1;
                let (q, dm) = d[g];
                let i = y * l + x;
                c.dentro[i] = -q;
                let copre = (0.5 - q * scala).clamp(0., 1.);
                if copre <= 0. {
                    continue;
                }
                // La madre è già disegnata: si ridisegna soltanto dove la figlia le cambia il bordo, mai sulla scritta.
                let suo = if dm == f32::MAX { 1. } else { liscio(0.08, 0.7, dm - q) * liscio(-6., -3., dm) };
                c.copre[i] = copre * suo;
                let (nx, ny) = (d[g + 1].0 - d[g - 1].0, d[g + lg].0 - d[g - lg].0);
                let h = nx.hypot(ny);
                if h > 1e-5 {
                    c.verso[i] = (nx / h, ny / h);
                }
                if dm < 3.5 {
                    let (mx, my) = (d[g + 1].1 - d[g - 1].1, d[g + lg].1 - d[g - lg].1);
                    let h = mx.hypot(my).max(1e-5);
                    c.scansa[i] = (mx / h * (3.5 - dm), my / h * (3.5 - dm));
                }
            }
        }
        c
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::gfx::rett;

    const MADRE: Rett = Rett { x: 100., y: 20., l: 130., a: 40. };
    fn goccia(giu: f32, attaccate: bool, coda: f32) -> Liquido {
        Liquido { madre: Some(MADRE), figlia: rett(165. - 20., 40. + giu - 20., 40., 40.), raggi: (20., 20.), attaccate, coda }
    }
    /// Quanto è largo il liquido a quest'altezza.
    fn largo(c: &Campo, y: f32) -> f32 {
        let r = ((y - c.y) * 2.) as usize;
        c.dentro[r * c.l..(r + 1) * c.l].iter().filter(|d| **d > 0.).count() as f32 / 2.
    }

    #[test]
    fn il_collo_si_assottiglia_e_cede_di_colpo() {
        let vita = |stacco: f32| { let c = goccia(40. + stacco, true, 0.).campo(2.); largo(&c, 60. + stacco / 2.) };
        let v: Vec<f32> = [2., 8., 14., 20., 24., 25.8].map(vita).to_vec();
        assert!(v.windows(2).all(|w| w[1] < w[0]), "{v:?}");
        assert!(v[0] > 18. && v[5] < 5., "da largo a un filo: {v:?}");
        // Gli ultimi punti di strada tolgono più dei precedenti: è così che si strappa.
        assert!((v[4] - v[5]) / 1.8 > (v[1] - v[2]) / 6., "{v:?}");
    }
    #[test]
    fn la_madre_si_gonfia_ma_la_sua_scritta_non_si_tocca() {
        let l = goccia(46., true, 0.);
        let c = l.campo(2.);
        let copre = |x: f32, y: f32| c.copre[((y - c.y) * 2.) as usize * c.l + ((x - c.x) * 2.) as usize];
        // Sotto il bordo, di fianco al collo, c'è già liquido: la madre si è allungata.
        assert!(copre(165., 61.) > 0.99 && copre(165. - 12., 60.6) > 0.5);
        // Il bordo della madre sparisce dove passa il collo, e resta suo altrove.
        assert!(copre(165., 59.6) > 0.9 && copre(127., 59.6) < 0.05);
        assert!((0..40).all(|i| copre(130. + i as f32 * 1.8, 50.) == 0.), "la scritta");
    }
    #[test]
    fn strappate_sono_due_e_le_punte_rientrano() {
        let c = goccia(40. + 27., false, 1.).campo(2.);
        // Fra punta, gocciolina e punta: due vuoti veri.
        let vuoti = (0..54).filter(|i| largo(&c, 60.5 + *i as f32 * 0.5) == 0.).count();
        assert!(vuoti >= 4, "fra le due si vede il vuoto: {vuoti}");
        let lunghezza = |coda: f32| { let c = goccia(80., false, coda).campo(2.); (0..40).filter(|i| largo(&c, 60.5 + *i as f32 * 0.5) > 0.).count() };
        assert!(lunghezza(1.) > lunghezza(0.5) && lunghezza(0.5) > lunghezza(0.) && lunghezza(0.) <= 1);
    }
}
