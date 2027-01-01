//! Come si comporta ogni effetto della Falchion Ace, tasto per tasto, per le anteprime.
//!
//! I tempi e le forme sono misurati su riprese di una Falchion Ace HFX vera (video di PCEkspertTV,
//! "lighting options and controls"), leggendo il colore di ogni tasto ogni 60-150 millesimi, e
//! confrontati con la dimostrazione sul sito ASUS. Valgono per la velocità normale; le altre
//! velocità sono una stima. La tastiera resta l'unica a comandare i suoi LED.

use crate::luci::{ALTA, LARGA};
use crate::tastiera_vista::Cornice;
use crate::tema::Colore;

/// Quanto corre il tempo: uno è la velocità normale di Armoury Crate, quella delle riprese. Le altre stanno a lei come i
/// ritardi che la tastiera riceve.
pub fn corsa(effetto: usize, velocita: u8) -> f32 {
    crate::falchion::rate(crate::falchion::EFFECTS[effetto.min(9)], velocita)
}

/// A che punto sono gli effetti: l'istante da dare a `colore` perché, cambiando velocità, continuino da dove sono invece
/// di saltare. Ce n'è uno solo, per la tastiera e per le anteprime. `comanda`: chi chiama decide la velocità, l'altro la segue.
pub fn istante(effetto: usize, velocita: u8, t: f64, comanda: bool) -> f64 {
    static RITMO: std::sync::Mutex<(f64, f64, f32)> = std::sync::Mutex::new((0., 0., 0.));
    if cfg!(test) {
        return t;
    }
    let mut r = RITMO.lock().unwrap();
    let mia = corsa(effetto, velocita);
    if r.2 == 0. {
        *r = (t, t * f64::from(mia), mia);
    } else if comanda && r.2 != mia {
        *r = segue(*r, t, mia);
    }
    (r.1 + (t - r.0) * f64::from(r.2)) / f64::from(mia)
}
/// Il ritmo nuovo, dallo stesso punto in cui era arrivato quello vecchio.
fn segue((da, fase, corsa): (f64, f64, f32), t: f64, nuova: f32) -> (f64, f64, f32) {
    (t, fase + (t - da) * f64::from(corsa), nuova)
}

/// Due colori mescolati come fa la luce, non come fa la vernice: a metà strada non diventano grigi né si scuriscono.
fn mescola(a: Colore, b: Colore, q: f32) -> Colore {
    let v: [f32; 3] = std::array::from_fn(|k| (a.0[k].max(0.).powf(1.6) * (1. - q) + b.0[k].max(0.).powf(1.6) * q).powf(0.625));
    Colore([v[0], v[1], v[2], 1.])
}

/// Un tasto premuto da poco: dove, da quanti secondi, e il suo numero d'ordine.
pub type Tocco = (f32, f32, f32, u32);

fn caso(i: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9e37_79b1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca77);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae3d);
    ((h ^ (h >> 16)) >> 8) as f32 / (1 << 24) as f32
}
/// Una tinta dell'arcobaleno, da 0 a 1, coi colori pieni di un LED RGB.
pub fn tinta(h: f32) -> Colore {
    let h = h.rem_euclid(1.) * 6.;
    let c = |n: f32| {
        let k = (n + h).rem_euclid(6.);
        1. - k.min(4. - k).clamp(0., 1.)
    };
    // Un LED schiarisce i mezzi toni: l'anteprima li mostra così, e la correzione che Aero applica
    // prima di mandarli alla tastiera (vedi `falchion::led`) li riporta ai colori pieni della ruota.
    Colore([c(5.), c(3.), c(1.), 1.].map(|v| v.powf(0.625)))
}
/// Le fermate di un'onda: quelle pronte di Armoury Crate o i colori scelti, alla stessa distanza dal primo all'ultimo.
pub fn fermate(c: &Cornice) -> Vec<crate::falchion::Stop> {
    if c.casuale {
        return crate::falchion::pattern(c.disegno);
    }
    let mut v: Vec<[u8; 3]> = c.colori.iter().map(|v| [(v >> 16) as u8, (v >> 8) as u8, *v as u8]).collect();
    // Con un colore solo l'onda va da quello al buio, altrimenti non si muoverebbe nulla.
    if v.len() < 2 {
        v.push([0; 3]);
    }
    crate::falchion::evenly(&v)
}
/// Il colore a un punto del giro, da 0 a 1. Come nella tastiera le fermate vanno dal 14 al 100 per cento: nel primo tratto
/// l'ultimo colore torna al primo.
pub fn sfuma(f: &[crate::falchion::Stop], p: f32) -> Colore {
    let p = p.rem_euclid(1.);
    let posto = |i: usize| 0.14 + 0.0086 * f[i].0;
    let dopo = (0..f.len()).find(|&i| posto(i) >= p).unwrap_or(f.len() - 1);
    let (a, da) = if dopo == 0 { (f.len() - 1, 0.) } else { (dopo - 1, posto(dopo - 1)) };
    let q = ((p - da) / (posto(dopo) - da).max(0.001)).clamp(0., 1.);
    let v: [f32; 3] = std::array::from_fn(|k| (f32::from(f[a].1[k]) * (1. - q) + f32::from(f[dopo].1[k]) * q) / 255.);
    let alto = v[0].max(v[1]).max(v[2]);
    if alto <= 0. {
        return Colore::hex(0);
    }
    // A schermo i mezzi toni salgono come su un LED; `falchion::led` li riporta ai colori di ASUS.
    let v = v.map(|x| alto * (x / alto).powf(0.625));
    Colore([v[0], v[1], v[2], 1.])
}
/// L'arcobaleno di Armoury Crate: sette fermate alla stessa distanza, l'ultima si riattacca alla prima.
#[cfg(test)]
pub fn arcobaleno(p: f32) -> Colore {
    sfuma(&crate::falchion::pattern(0), p)
}
/// Da zero a uno senza spigoli.
fn dolce(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
/// I centri dei tasti di ogni fila, da sinistra a destra. L'Invio sta in quella di mezzo.
fn file() -> &'static [Vec<f32>; 5] {
    static F: std::sync::OnceLock<[Vec<f32>; 5]> = std::sync::OnceLock::new();
    F.get_or_init(|| std::array::from_fn(|y| {
        let mut v: Vec<f32> = crate::luci::tasti().iter().filter(|k| k.y as usize == y).map(|k| k.x + k.l / 2.).chain((y == 2).then_some(crate::luci::CENTRO_INVIO)).collect();
        v.sort_by(f32::total_cmp);
        v
    }))
}

/// Un tasto acceso di colpo che si spegne in `dura` secondi, prima piano e poi più in fretta.
fn spegne(t: f32, dura: f32) -> f32 {
    if (0. ..dura).contains(&t) { 1. - (t / dura).powf(1.7) } else { 0. }
}

/// Il colore di un tasto e quanto è acceso, da 0 a 1. `x` e `y` sono il suo centro e `m` metà della
/// sua larghezza, in tasti; `t` in secondi; `tocchi` i tasti premuti da poco: posizione e secondi trascorsi.
pub fn colore(c: &Cornice, x: f32, y: f32, m: f32, t: impl Into<f64>, tocchi: &[Tocco]) -> (Colore, f32) {
    let c3 = Colore::hex(c.fondo);
    let n_colori = c.colori.len().max(1);
    let di = |i: usize| c.colori.get(i % n_colori).map_or(Colore::hex(0), |v| Colore::hex(*v));
    let c1 = di(0);
    let corsa = corsa(c.effetto, c.velocita);
    // In doppia precisione: Aero resta aperto per giorni, e il movimento deve restare liscio.
    let t = t.into() * f64::from(corsa);
    // Un giro di `periodo` secondi: quanti ne sono passati, e a che punto è questo da 0 a 1.
    let ciclo = |periodo: f64, fase: f32| {
        let g = t / periodo + f64::from(fase);
        (g.floor() as u32, (g - g.floor()) as f32)
    };
    let fila = y.floor();
    let chi = (x * 7.3) as u32 * 31 + (y * 3.1) as u32 * 977 + 1;
    // Ogni scia, goccia o stella nasce con un colore solo, e lo tiene finché si spegne. I colori
    // scelti si danno il cambio nell'ordine in cui sono in fila.
    let alterna = |i: u32| if c.casuale { tinta(caso(i.wrapping_mul(7) + 3)) } else { di(i as usize) };
    let nasce = |i: u32| if c.casuale { tinta(caso(i.wrapping_mul(7) + 3)) } else { di((caso(i.wrapping_mul(11) + 5) * n_colori as f32) as usize) };
    let vince = |v: &mut dyn Iterator<Item = (Colore, f32)>| v.max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((c1, 0.));
    let fondo = |(v, f): (Colore, f32)| if c.casuale || c.fondo == 0 { (v, f) } else { (c3.verso(v, f), 0.55 + 0.45 * f) };
    let (q, f) = match c.effetto {
        // Respiro: la curva di un respiro vero, che si ferma un attimo a polmoni vuoti; lì cambia colore, senza che si veda.
        1 => {
            let (n, p) = ciclo(4., 0.);
            let v = if c.casuale { tinta(caso(n + 9)) } else { di(n as usize) };
            let e = std::f32::consts::E;
            (v, (((p * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2).sin().exp() - 1. / e) / (e - 1. / e)).clamp(0., 1.))
        }
        // Ciclo: tutta la tastiera ha lo stesso colore e fa il giro della ruota in otto secondi.
        2 => (tinta(ciclo(8., 0.).1), 1.),
        // Reattivo: il tasto premuto si accende subito e si spegne in un secondo circa.
        3 => vince(&mut tocchi.iter().filter(|p| (p.0 - x).abs() < 0.3 && (p.1 - y).abs() < 0.3).map(|p| (alterna(p.3), spegne(p.2 * corsa * 2., 1.)))),
        // Arcobaleno: una ruota intera di colori, larga poco più della tastiera, che passa in sei secondi.
        // Le fasce non sono dritte: ogni fila più in basso è indietro di circa un tasto (misurato sul video).
        4 => {
            // Lo spessore: largo è quello di serie, misurato; medio e sottile sono una stima.
            let passo = [6.5, 11., 17.][usize::from(c.spessore.min(2))];
            let traverso = (x + 1.1 * y) / passo;
            // In diagonale i colori vanno verso un angolo; "dal centro" li apre verso i due lati.
            // Per queste cinque il passo è lo stesso delle altre: ASUS non ne pubblica le misure.
            let storto = |dx: f32, dy: f32| -(dx * x + dy * y) / passo;
            let s = match c.direzione {
                0 => traverso,
                2 => y / (passo * 6. / 17.),
                3 => -y / (passo * 6. / 17.),
                4 => storto(-1., -1.),
                5 => storto(1., -1.),
                6 => storto(-1., 1.),
                7 => storto(1., 1.),
                8 => -(x - LARGA / 2.).abs() / passo,
                _ => -traverso,
            } + ciclo(5.9, 0.).1;
            (sfuma(&fermate(c), -s), 1.)
        }
        // Onda: dal tasto premuto parte un anello che corre veloce e rallenta appena, come nell'acqua. Il fronte è netto ma
        // non a scatti, dietro lascia una scia morbida, e allargandosi perde forza. I colori scelti si susseguono strada
        // facendo. Se due onde si incrociano le luci si sommano.
        5 => {
            let (mut somma, mut buio, mut peso) = ([0f32; 3], 1f32, 0f32);
            for p in tocchi {
                let eta = p.2 * corsa;
                let raggio = 26. * eta / (1. + 0.35 * eta);
                let d = (p.0 - x).hypot((p.1 - y) * 1.05);
                let dietro = raggio - d;
                let largo = [0.5, 0.75, 1.][usize::from(c.spessore.min(2))];
                let profilo = if dietro < 0. { (-(dietro / (0.95 * largo)).powi(2)).exp() } else { (-(dietro / (1.9 * largo)).powi(2)).exp() };
                let f = profilo * (1. - dolce((raggio - 5.) / 14.)) * dolce(eta / 0.03 + 0.4);
                if f < 0.004 {
                    continue;
                }
                let strada = (raggio / 15.).min(1.);
                let v = if c.casuale { tinta(caso(p.3.wrapping_mul(7) + 3) + strada * 0.35) } else {
                    let g = strada * (n_colori - 1) as f32;
                    mescola(di(g as usize), di((g as usize + 1).min(n_colori - 1)), g.fract())
                };
                for k in 0..3 { somma[k] += v.0[k] * f; }
                peso += f;
                buio *= 1. - f;
            }
            if peso <= 0. { (c1, 0.) } else { (Colore([somma[0] / peso, somma[1] / peso, somma[2] / peso, 1.]), 1. - buio) }
        }
        // Stelle: tasti sparsi che sbocciano in un attimo e sfumano in poco più di un secondo.
        6 => {
            let (n, p) = ciclo(7., caso(chi));
            let parte = caso(chi.wrapping_add(n.wrapping_mul(131))) * 5.8;
            let eta = p * 7. - parte;
            fondo((nasce(chi.wrapping_add(n.wrapping_mul(17))), spegne(eta, 1.3) * dolce(eta / 0.12)))
        }
        // Sabbia: ogni fila ha il suo colore, sempre lo stesso se i colori sono scelti: la prima ha il
        // primo, la seconda il secondo e così via, come nella lista che la tastiera riceve.
        // Le file si aprono dal centro in alto come un imbuto che
        // si riempie, restano piene un attimo e si spengono tutte insieme.
        7 => {
            let (n, p) = ciclo(2.25, 0.);
            let s = p * 2.25;
            let sotto = if c.direzione == 2 { ALTA - 1. - fila } else { fila };
            let aperta = s * 15. - 0.4 - sotto;
            let piena = dolce(aperta + 1. - (x - LARGA / 2.).abs());
            let v = if c.casuale { tinta(caso(n * 5 + fila as u32 + 200)) } else { di(fila as usize) };
            (v, piena * (1. - dolce((s - 1.) / 0.8)))
        }
        // Corrente: quattro tasti vicini della stessa fila si accendono uno dopo l'altro, verso destra o
        // sinistra. Ognuno sale e scende piano, così per un attimo sono accesi tutti e quattro.
        8 => fondo(vince(&mut (0..3u32).map(|k| {
            let (n, p) = ciclo(1.8, k as f32 / 3.);
            let (n, s) = (n * 3 + k, p * 1.8);
            let riga = (caso(n + 700) * ALTA) as usize;
            let v = &file()[riga];
            let da = (caso(n + 600) * (v.len() - 3) as f32) as usize;
            let posto = if fila as usize == riga { v.iter().position(|c| (c - x).abs() < 0.01) } else { None };
            let f = posto.filter(|p| (da..da + 4).contains(p)).map_or(0., |p| {
                let i = if caso(n + 500) > 0.5 { p - da } else { da + 3 - p };
                let s = s - i as f32 * 0.18;
                dolce(s / 0.35) * (1. - dolce((s - 0.8) / 0.45))
            });
            (alterna(n + 800), f)
        }))),
        // Pioggia: una linea alla volta scende dall'alto in basso, una fila ogni 85 millesimi,
        // e svanisce dall'alto. Prima che sparisca ne è già partita un'altra.
        9 => fondo(vince(&mut (0..3u32).map(|k| {
            let (n, p) = ciclo(1.65, k as f32 / 3.);
            let (n, s) = (n * 3 + k, p * 1.65);
            let dove = 0.3 + caso(n + 900) * (LARGA - 0.6);
            let eta = s - fila * 0.085;
            (alterna(n + 950), if dove >= x - m && dove < x + m { spegne(eta, 1.2) * dolce(eta / 0.07) } else { 0. })
        }))),
        _ => (c1, 1.),
    };
    (q, f.clamp(0., 1.) * f32::from(c.luce) / 100.)
}

/// I colori da mandare alla tastiera in questo istante, tasto per tasto: gli stessi che le anteprime
/// disegnano. Vuoto quando non c'è niente da muovere: colore fisso o luce spenta. `tocchi`: i tasti premuti da poco,
/// per gli effetti che ne nascono.
pub fn dipingi(quadro: &crate::keyboard::Frame, t: f64, tocchi: &[Tocco]) -> Vec<[u8; 4]> {
    let c = Cornice::da(quadro);
    if c.luce == 0 || c.effetto == 0 {
        return vec![];
    }
    crate::falchion::led_ids().into_iter().enumerate().map(|(i, id)| {
        let v = accendi(&c, crate::tastiera_vista::centro_tasto(i), t, tocchi);
        [id, v[0], v[1], v[2]]
    }).collect()
}

/// Indica alcuni tasti sulla tastiera vera: quelli in bianco pieno, gli altri quasi spenti ma ancora del loro colore.
/// `quanto` va da 0 a 1 mentre la luce si sposta.
pub fn indica(quadro: &crate::keyboard::Frame, t: f64, tasti: &[usize], quanto: f32) -> Vec<[u8; 4]> {
    let c = Cornice::da(quadro);
    crate::falchion::led_ids().into_iter().enumerate().map(|(i, id)| {
        let v = accendi(&c, crate::tastiera_vista::centro_tasto(i), t, &[]).map(f32::from);
        let meta = if tasti.contains(&i) { [255.; 3] } else { v.map(|x| x * 0.06) };
        let [r, g, b] = std::array::from_fn(|k| (v[k] + (meta[k] - v[k]) * quanto).round() as u8);
        [id, r, g, b]
    }).collect()
}

/// Il colore da mandare a un LED che sta in quel punto della tastiera.
fn accendi(c: &Cornice, (x, y, m): (f32, f32, f32), t: f64, tocchi: &[Tocco]) -> [u8; 3] {
    let luce = f32::from(c.luce) / 100.;
    if luce == 0. {
        return [0; 3];
    }
    let (q, f) = colore(c, x, y, m, t, tocchi);
    // Un LED acceso a metà sembra molto più che mezzo acceso: la dissolvenza va al quadrato,
    // così un tasto si spegne sulla tastiera con lo stesso passo che ha a schermo.
    let forza = luce * (f / luce).clamp(0., 1.).powi(2);
    let pieno = crate::falchion::led([0, 1, 2].map(|k| (q.0[k].clamp(0., 1.) * 255.).round() as u8));
    pieno.map(|v| (f32::from(v) * forza).round() as u8)
}

/// Lo stesso istante per tutti i dispositivi Aura, sei cifre per luce. La tastiera ha i suoi tasti;
/// gli altri si stendono sopra la stessa pianta, così un effetto li attraversa tutti insieme.
pub fn dipingi_aura(quadro: &crate::keyboard::Frame, t: f64, dispositivi: &[crate::aura_protocol::AuraDevice]) -> Vec<String> {
    let c = Cornice::da(quadro);
    dispositivi.iter().map(|d| {
        let v: Vec<[u8; 3]> = (0..d.lights).map(|i| accendi(&c, posto_aura(d, i), t, &[])).collect();
        v.iter().map(|[r, g, b]| format!("{r:02X}{g:02X}{b:02X}")).collect()
    }).collect()
}

/// Dove cade una luce di un dispositivo Aura sulla pianta della tastiera.
fn posto_aura(d: &crate::aura_protocol::AuraDevice, i: usize) -> (f32, f32, f32) {
    use crate::tastiera_vista::centro_tasto;
    let tasti = crate::luci::tasti();
    let largo = if d.width == 0 || d.height == 0 { d.lights.max(1) } else { d.width as usize };
    let alto = d.lights.div_ceil(largo).max(1);
    let (col, riga) = (i % largo, i / largo);
    // I codici di Aura sono quelli di Windows: un byte, con 80 in più per i tasti estesi; Fn è 100.
    let di_aura = |c: u16| if c == 0 { 0x100 } else { c & 0xff | if c > 0xff { 0x80 } else { 0 } };
    if let Some(k) = d.keys.iter().find(|k| (k.1, k.2) == (col as i32, riga as i32)) {
        // Sulla pianta europea Aura dà un codice suo ai due tasti in più, accanto a Invio e a Maiusc.
        let codice = match k.0 { 0xF0 => 0x2B, 0xF1 => 0x56, 0x2B if d.keys.iter().any(|k| k.0 == 0xF0) => crate::luci::INVIO, c => c };
        if codice == crate::luci::INVIO {
            return centro_tasto(tasti.len());
        }
        if let Some(n) = tasti.iter().position(|t| di_aura(t.codice) == codice) {
            return centro_tasto(n);
        }
    }
    // Ogni luce prende il tasto più vicino: anche gli effetti che vivono sui singoli tasti si vedono.
    let (x, y) = ((col as f32 + 0.5) * LARGA / largo as f32, (riga as f32 + 0.5) * ALTA / alto as f32);
    let lontano = |n: &usize| { let (a, b, _) = centro_tasto(*n); (a - x).powi(2) + (b - y).powi(2) * 4. };
    centro_tasto((0..=tasti.len()).min_by(|a, b| lontano(a).total_cmp(&lontano(b))).unwrap_or(0))
}

/// Tocchi finti per le anteprime degli effetti che rispondono ai tasti: cadono su tasti veri, e tanto più di rado
/// quanto più l'effetto è lento, così ognuno fa in tempo a finire.
pub fn tocchi_finti(t: impl Into<f64>, velocita: u8) -> Vec<Tocco> {
    let ogni = 2.4 / f64::from(corsa(3, velocita));
    let t = t.into();
    let p = crate::luci::tasti();
    (0..3u32).map(|k| {
        let giro = t / ogni + f64::from(k) / 3.;
        let n = giro.floor() as u32 * 3 + k;
        let i = &p[(caso(n + 60) * p.len() as f32) as usize % p.len()];
        (i.x + i.l / 2., i.y + 0.5, ((giro - giro.floor()) * ogni) as f32, n)
    }).collect()
}

#[cfg(test)]
mod prove {
    use super::*;
    /// Le prove ragionano coi tempi misurati sulle riprese; la velocità scelta li allunga.
    fn colore(c: &Cornice, x: f32, y: f32, m: f32, t: impl Into<f64>, tocchi: &[Tocco]) -> (Colore, f32) {
        let k = corsa(c.effetto, c.velocita);
        let tocchi: Vec<Tocco> = tocchi.iter().map(|p| (p.0, p.1, p.2 / k, p.3)).collect();
        super::colore(c, x, y, m, t.into() / f64::from(k), &tocchi)
    }
    fn c(effetto: usize) -> Cornice {
        Cornice { effetto, luce: 100, casuale: true, ..Default::default() }
    }
    /// I tasti di una fila accesi in un istante, da sinistra a destra.
    fn fila(e: usize, y: usize, t: f32) -> Vec<bool> {
        crate::luci::tasti().iter().filter(|k| k.y as usize == y).map(|k| colore(&c(e), k.x + k.l / 2., k.y + 0.5, k.l / 2., t, &[]).1 > 0.15).collect()
    }
    #[test]
    fn il_ciclo_ha_un_colore_solo_e_l_arcobaleno_no() {
        for t in [0., 3.3, 9.1] {
            let v = |e, x, y| colore(&c(e), x, y, 0.5, t, &[]).0;
            assert_eq!(v(2, 0.5, 0.5), v(2, 15., 4.5), "tutta la tastiera insieme");
            assert_ne!(v(4, 0.5, 0.5), v(4, 8., 0.5));
        }
        // E fra un istante e l'altro il colore scivola, non salta.
        let v = |t| colore(&c(2), 3., 2., 0.5, t, &[]).0.0;
        for i in 0..400 {
            let (a, b) = (v(i as f32 * 0.05), v((i + 1) as f32 * 0.05));
            assert!((0..3).all(|k| (a[k].powf(2.2) - b[k].powf(2.2)).abs() < 0.07), "{i}: {a:?} {b:?}");
        }
    }
    #[test]
    fn le_fasce_dell_arcobaleno_sono_inclinate() {
        // Lo stesso colore si ritrova una fila più giù e circa un tasto più a sinistra.
        let v = |x, y| colore(&c(4), x, y, 0.5, 2., &[]).0;
        assert_eq!(v(8., 1.5), v(6.9, 2.5));
        assert_ne!(v(8., 1.5), v(8., 2.5));
    }
    #[test]
    fn reattivo_e_onda_partono_dal_tasto_premuto() {
        let v = |e, x, tocchi: &[Tocco]| colore(&c(e), x, 2.5, 0.5, 1., tocchi).1;
        assert_eq!(v(3, 4.5, &[]), 0.);
        assert!(v(3, 4.5, &[(4.5, 2.5, 0.05, 0)]) > 0.9 && v(3, 7.5, &[(4.5, 2.5, 0.05, 0)]) == 0.);
        // Poco dopo il fronte è lontano dal tasto, e lì dove è nato è già buio.
        assert!(v(5, 14., &[(4.5, 2.5, 0.45, 0)]) > 0.3 && v(5, 4.5, &[(4.5, 2.5, 0.45, 0)]) < 0.02);
    }
    /// Ripremere un tasto non ferma l'onda di prima: a ogni velocità arriva in fondo, uguale a se stessa.
    #[test]
    fn un_onda_arriva_in_fondo_anche_se_si_ripreme_il_tasto() {
        for velocita in [0, 40, 100] {
            let c = Cornice { velocita, ..c(5) };
            let v = |x: f32, tocchi: &[Tocco]| super::colore(&c, x, 2.5, 0.5, 1., tocchi).1;
            let k = corsa(5, velocita);
            for i in 1..100 {
                let eta = i as f32 * 0.01 / k;
                let sola = v(14., &[(4.5, 2.5, eta, 0)]);
                let due = v(14., &[(4.5, 2.5, eta, 0), (4.5, 2.5, eta * 0.3, 1)]);
                assert!(due >= sola - 1e-4, "{velocita} {eta}: {sola} {due}");
            }
            // Quando Aero dimentica il tasto non c'è più nulla da vedere.
            let eta = crate::luci::RICORDA as f32;
            assert!((0..17).all(|x| v(x as f32, &[(0.5, 2.5, eta, 0)]) < 0.01), "{velocita}");
        }
    }
    #[test]
    fn la_pioggia_cade_in_linee_verticali() {
        // In ogni istante, in ogni fila, al massimo tre tasti accesi: uno per linea, mai macchie.
        let mut lunghe = 0;
        for i in 0..400 {
            let t = i as f32 * 0.05;
            let righe: Vec<usize> = (0..5).map(|y| fila(9, y, t).iter().filter(|v| **v).count()).collect();
            assert!(righe.iter().all(|n| *n <= 3), "{t}: {righe:?}");
            lunghe += usize::from(righe.iter().filter(|n| **n > 0).count() >= 4);
        }
        assert!(lunghe > 200, "quasi sempre si vede almeno una linea intera: {lunghe}");
    }
    #[test]
    fn la_corrente_corre_lungo_una_fila() {
        for i in 0..400 {
            let t = i as f32 * 0.05;
            let accese = (0..5).filter(|y| fila(8, *y, t).contains(&true)).count();
            assert!(accese <= 3, "{t}: una scia sta in una fila sola");
        }
        // Quattro tasti attaccati, che si accendono in modo morbido.
        let (mut quattro, mut prima) = (0, vec![]);
        for i in 0..600 {
            let t = i as f32 * 0.033;
            let ora: Vec<f32> = file().iter().enumerate().flat_map(|(y, v)| v.iter().map(move |x| colore(&c(8), *x, y as f32 + 0.5, 0.5, t, &[]).1)).collect();
            quattro += usize::from(file().iter().enumerate().any(|(y, v)| v.windows(4).any(|w| w.iter().all(|x| colore(&c(8), *x, y as f32 + 0.5, 0.5, t, &[]).1 > 0.4))));
            assert!(prima.iter().zip(&ora).all(|(a, b): (&f32, &f32)| (a - b).abs() < 0.25), "{t}: scatto");
            prima = ora;
        }
        assert!(quattro > 100, "la scia intera si vede: {quattro}");
    }
    #[test]
    fn la_sabbia_ha_un_colore_per_fila_e_si_apre_dal_centro() {
        let v = |x, y, t| colore(&c(7), x, y, 0.5, t, &[]);
        assert_eq!(v(1.5, 2.5, 0.9).0, v(14., 2.5, 0.9).0);
        assert!(v(8., 0.5, 0.2).1 > 0.9 && v(1.5, 0.5, 0.2).1 == 0. && v(8., 4.5, 0.2).1 == 0.);
        assert!((0..5).all(|y| v(1., y as f32 + 0.5, 0.95).1 > 0.9 && v(1., y as f32 + 0.5, 2.).1 == 0.));
    }
    /// Coi colori scelti l'anteprima segue ciò che la tastiera riceve, senza inventare nulla.
    #[test]
    fn i_colori_scelti_stanno_dove_li_mette_la_tastiera() {
        let c = |effetto| Cornice { effetto, luce: 100, colori: vec![0xff9c42, 0xf691cf], casuale: false, velocita: 70, ..Default::default() };
        let (primo, secondo) = (Colore::hex(0xff9c42), Colore::hex(0xf691cf));
        // Sabbia: la fila in alto è sempre del primo colore, a ogni giro.
        for i in 0..400 {
            for y in 0..5 {
                let v = colore(&c(7), 8., y as f32 + 0.5, 0.5, i as f32 * 0.05, &[]).0;
                assert_eq!(v, if y % 2 == 0 { primo } else { secondo }, "fila {y}");
            }
        }
        // Pioggia e Corrente: uno e poi l'altro, mai due volte di fila lo stesso.
        for e in [8, 9] {
            let mut visti = [false; 2];
            for i in 0..400 {
                for k in crate::luci::tasti() {
                    let (v, f) = colore(&c(e), k.x + k.l / 2., k.y + 0.5, k.l / 2., i as f32 * 0.02, &[]);
                    assert!(f == 0. || v == primo || v == secondo);
                    visti[usize::from(v == secondo)] |= f > 0.;
                }
            }
            assert_eq!(visti, [true; 2]);
        }
    }
    #[test]
    fn indicare_accende_solo_quei_tasti() {
        use crate::keyboard::Frame;
        for (effetto, luce) in [("static", 60), ("static", 0), ("wave", 100), ("reactive", 100)] {
            let q = Frame { color: "#FF0000".into(), brightness: luce, effect: effetto.into(), color2: None, color3: None, more: vec![], random: false, speed: 2, pace: None, direction: "right".into(), width: None, pattern: None };
            let v = indica(&q, 3., &[4, 30], 1.);
            assert_eq!(v.len(), 69);
            for (i, l) in v.iter().enumerate() {
                assert_eq!(l[1..] == [255; 3], i == 4 || i == 30, "{effetto} {i}");
                assert!(i == 4 || i == 30 || l[1..].iter().all(|x| *x < 20));
            }
        }
    }
    /// Con più di due colori Reattivo lo accende Aero: ogni tasto premuto prende il colore dopo, gli altri restano spenti.
    #[test]
    fn reattivo_usa_tutti_i_colori_scelti() {
        use crate::keyboard::Frame;
        let scelti = ["#FF0000", "#00FF00", "#0000FF", "#FFFF00"];
        let q = Frame { color: scelti[0].into(), brightness: 100, effect: "reactive".into(), color2: Some(scelti[1].into()), color3: None, more: scelti[2..].iter().map(|c| c.to_string()).collect(), random: false, speed: 2, pace: None, direction: "right".into(), width: None, pattern: None };
        assert!(q.wants_touches() && Frame { effect: "ripple".into(), ..q.clone() }.wants_touches() && !Frame { effect: "wave".into(), ..q.clone() }.wants_touches());
        let tasti = [3usize, 20, 40, 60, 10];
        let tocchi: Vec<Tocco> = tasti.iter().enumerate().map(|(n, &i)| { let (x, y, _) = crate::tastiera_vista::centro_tasto(i); (x, y, 0.02, n as u32) }).collect();
        let led = dipingi(&q, 5., &tocchi);
        let acceso = |i: usize| [led[i][1], led[i][2], led[i][3]].map(|v| v > 100);
        assert_eq!(tasti.map(acceso), [[true, false, false], [false, true, false], [false, false, true], [true, true, false], [true, false, false]]);
        assert_eq!(led.iter().filter(|l| l[1..] != [0, 0, 0]).count(), 5, "gli altri tasti restano spenti");
        assert!(dipingi(&q, 5., &[]).iter().all(|l| l[1..] == [0, 0, 0]));
    }
    #[test]
    fn la_tastiera_riceve_gli_stessi_colori_dell_anteprima() {
        use crate::keyboard::Frame;
        let q = |effect: &str, random| Frame { color: "#FF0000".into(), brightness: 100, effect: effect.into(), color2: Some("#0000FF".into()), color3: None, more: vec![], random, speed: 2, pace: None, direction: "right".into(), width: None, pattern: None };
        // Solo il colore fisso, che non si muove, resta alla tastiera.
        assert!(dipingi(&q("static", false), 3., &[]).is_empty() && !dipingi(&q("ripple", false), 3., &[]).is_empty());
        assert!(dipingi(&Frame { brightness: 0, ..q("wave", true) }, 3., &[]).is_empty());
        for e in ["breathing", "cycle", "wave", "starryNight", "quicksand", "current", "rainDrop"] {
            for i in 0..200 {
                let t = 0.37 * f64::from(i);
                let (led, c) = (dipingi(&q(e, false), t, &[]), Cornice::da(&q(e, false)));
                assert_eq!(led.len(), 69, "{e}");
                for (k, l) in led.iter().enumerate() {
                    let (x, y, m) = crate::tastiera_vista::centro_tasto(k);
                    let (colore, forza) = super::colore(&c, x, y, m, t, &[]);
                    // Spento a schermo vuol dire spento sulla tastiera, e acceso vuol dire acceso.
                    let buio = colore.0[..3] == [0.; 3];
                    assert!(forza > 0.02 || l[1..] == [0, 0, 0], "{e} {t} tasto {k}: {l:?} {forza}");
                    assert!(forza < 0.2 || buio || l[1..] != [0, 0, 0], "{e} {t} tasto {k}: {l:?} {forza}");
                    // Coi due colori scelti, rosso e blu, il verde non si accende mai.
                    assert!(l[2] == 0 || e == "cycle", "{e} {l:?}");
                }
            }
        }
        // Il verde pieno della ruota arriva alla tastiera come verde pieno.
        assert_eq!(crate::falchion::led([0, 1, 2].map(|k| (tinta(1. / 3.).0[k] * 255.).round() as u8)), [0, 255, 0]);
        // E dopo un mese di Aero aperto un trentesimo di secondo si distingue ancora.
        let mese = 30. * 86400.;
        assert_ne!(dipingi(&q("wave", true), mese, &[]), dipingi(&q("wave", true), mese + 1. / 30., &[]));
    }
    #[test]
    fn l_arcobaleno_ha_i_colori_di_armoury() {
        use crate::falchion::{RAINBOW, led};
        for (i, c) in RAINBOW.iter().enumerate() {
            let v = led([0, 1, 2].map(|k| (arcobaleno(0.14 + 0.86 * i as f32 / 6.).0[k] * 255.).round() as u8));
            assert!((0..3).all(|k| v[k].abs_diff(c[k]) <= 2), "{i}: {v:?} {c:?}");
        }
        // Il giro si chiude senza salti.
        for i in 0..700 {
            let (a, b) = (arcobaleno(i as f32 / 700.), arcobaleno((i + 1) as f32 / 700.));
            assert!((0..3).all(|k| (a.0[k].powf(1.6) - b.0[k].powf(1.6)).abs() < 0.03), "{i}");
        }
    }
    #[test]
    fn ogni_direzione_porta_i_colori_dove_dice() {
        // Il colore che ora sta in un punto, un attimo dopo si ritrova più avanti in quella direzione.
        for (d, dx, dy) in [(0, -1f32, 0f32), (1, 1., 0.), (2, 0., -1.), (3, 0., 1.), (4, -1., -1.), (5, 1., -1.), (6, -1., 1.), (7, 1., 1.)] {
            let v = |x: f32, y: f32, t: f32| colore(&Cornice { direzione: d, ..c(4) }, x, y, 0.5, t, &[]).0;
            // Un quinto di tasto più in là, dopo il tempo che serve ad arrivarci: è lo stesso colore.
            let passo = 0.2 * if dx == 0. { 1. / 6. } else { (dx.abs() + dy.abs()) / 17. };
            let (prima, dopo) = (v(8., 2.5, 1.), v(8. + 0.2 * dx, 2.5 + 0.2 * dy, 1. + 5.9 * passo));
            assert!((0..3).all(|k| (prima.0[k] - dopo.0[k]).abs() < 0.01), "direzione {d}: {prima:?} {dopo:?}");
            assert_ne!(prima, v(8. - 0.2 * dx, 2.5 - 0.2 * dy, 1. + 5.9 * passo));
        }
        let v = |x| colore(&Cornice { direzione: 8, ..c(4) }, x, 2.5, 0.5, 1., &[]).0;
        let (a, b) = (v(LARGA / 2. - 3.), v(LARGA / 2. + 3.));
        assert!((0..3).all(|k| (a.0[k] - b.0[k]).abs() < 0.001), "dal centro è uguale ai due lati");
    }
    #[test]
    fn aura_riceve_un_colore_per_ogni_luce_di_ogni_dispositivo() {
        use crate::aura_protocol::AuraDevice;
        use crate::keyboard::Frame;
        let q = |effect: &str, brightness| Frame { color: "#FF0000".into(), brightness, effect: effect.into(), color2: None, color3: None, more: vec![], random: true, speed: 2, pace: None, direction: "right".into(), width: None, pattern: None };
        // Una tastiera con due soli tasti noti, una RAM a striscia e un dispositivo che non sa la sua misura.
        let d = [
            AuraDevice { name: "M602".into(), kind: 0x80000, width: 15, height: 6, lights: 90, keys: vec![(0x01, 0, 0), (0xD2, 14, 0)] },
            AuraDevice { name: "RAM".into(), kind: 0x70000, width: 8, height: 1, lights: 8, keys: vec![] },
            AuraDevice { name: "?".into(), lights: 3, ..Default::default() },
        ];
        for e in ["static", "breathing", "cycle", "wave", "starryNight", "quicksand", "current", "rainDrop"] {
            for t in 0..60 {
                let v = dipingi_aura(&q(e, 100), f64::from(t) * 0.31, &d);
                assert_eq!(v.iter().map(String::len).collect::<Vec<_>>(), [540, 48, 18], "{e}");
            }
            assert!(dipingi_aura(&q(e, 0), 1., &d).iter().all(|v| v.bytes().all(|b| b == b'0')), "{e} spento");
        }
        // I tasti noti hanno lo stesso colore che la tastiera avrebbe via USB.
        let (aura, usb) = (dipingi_aura(&q("wave", 100), 3.3, &d), dipingi(&q("wave", 100), 3.3, &[]));
        let hex = |v: [u8; 4]| format!("{:02X}{:02X}{:02X}", v[1], v[2], v[3]);
        assert_eq!((&aura[0][..6], &aura[0][84..90]), (&*hex(usb[0]), &*hex(usb[14])));
        assert_eq!(dipingi_aura(&q("static", 100), 1., &d)[1], "FF0000".repeat(8));
    }
    /// Letto da Aura sulla tastiera vera il 31 dicembre 2026: codice, colonna, riga.
    const M602: [(u16, i32, i32); 70] = [
        (0x01, 0, 0), (0x02, 1, 0), (0x03, 2, 0), (0x04, 3, 0), (0x05, 4, 0), (0x06, 5, 0), (0x07, 6, 0), (0x08, 7, 0), (0x09, 8, 0), (0x0A, 9, 0),
        (0x0B, 10, 0), (0x0C, 11, 0), (0x0D, 12, 0), (0x0E, 13, 0), (0x0F, 0, 1), (0x10, 1, 1), (0x11, 2, 1), (0x12, 3, 1), (0x13, 4, 1), (0x14, 5, 1),
        (0x15, 6, 1), (0x16, 7, 1), (0x17, 8, 1), (0x18, 9, 1), (0x19, 10, 1), (0x1A, 11, 1), (0x1B, 12, 1), (0x1C, 13, 2), (0x1D, 0, 4), (0x1E, 1, 2),
        (0x1F, 2, 2), (0x20, 3, 2), (0x21, 4, 2), (0x22, 5, 2), (0x23, 6, 2), (0x24, 7, 2), (0x25, 8, 2), (0x26, 9, 2), (0x27, 10, 2), (0x28, 11, 2),
        (0x2A, 0, 3), (0x2B, 13, 1), (0x2C, 2, 3), (0x2D, 3, 3), (0x2E, 4, 3), (0x2F, 5, 3), (0x30, 6, 3), (0x31, 7, 3), (0x32, 8, 3), (0x33, 9, 3),
        (0x34, 10, 3), (0x35, 11, 3), (0x36, 12, 3), (0x38, 2, 4), (0x39, 6, 4), (0x3A, 0, 2), (0x9D, 11, 4), (0xB8, 9, 4), (0xC8, 13, 3), (0xC9, 14, 2),
        (0xCB, 12, 4), (0xCD, 14, 4), (0xD0, 13, 4), (0xD1, 14, 3), (0xD2, 14, 0), (0xD3, 14, 1), (0xDB, 1, 4), (0xF0, 12, 2), (0xF1, 1, 3), (0x100, 10, 4),
    ];
    #[test]
    fn ogni_tasto_vero_trova_la_sua_luce_di_aura() {
        let d = crate::aura_protocol::AuraDevice { name: "M602".into(), kind: 0x80000, width: 18, height: 8, lights: 144, keys: M602.to_vec() };
        let mut visti: Vec<usize> = M602.iter().map(|k| {
            let p = posto_aura(&d, (k.2 * 18 + k.1) as usize);
            (0..=crate::luci::tasti().len()).find(|i| crate::tastiera_vista::centro_tasto(*i) == p).unwrap()
        }).collect();
        visti.sort_unstable();
        visti.dedup();
        assert_eq!(visti, (0..69).collect::<Vec<_>>(), "69 tasti, ognuno col suo posto");
    }
    #[test]
    fn nessun_effetto_esce_dai_limiti() {
        for e in 0..10 {
            for i in 0..600 {
                let t = i as f32 * 0.11;
                let (q, f) = colore(&c(e), (i % 16) as f32, (i % 5) as f32, 0.5, t, &tocchi_finti(t, 40));
                assert!((0. ..=1.).contains(&f) && q.0.iter().all(|v| (-0.001..=1.001).contains(v)), "{e} {q:?} {f}");
            }
        }
    }
    #[test]
    fn ogni_colore_aggiunto_si_vede_e_uno_solo_non_ne_porta_altri() {
        let tinte = [0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff];
        for e in [1, 4, 6, 7, 8, 9] {
            for quanti in 1..=6 {
                let c = Cornice { effetto: e, luce: 100, casuale: false, colori: tinte[..quanti].to_vec(), ..Default::default() };
                let mut visti = std::collections::HashSet::new();
                for i in 0..900 {
                    for k in crate::luci::tasti().iter().step_by(if matches!(e, 6 | 8 | 9) { 1 } else { 5 }) {
                        let (v, f) = colore(&c, k.x + k.l / 2., k.y + 0.5, k.l / 2., i as f32 * 0.043, &[]);
                        if f > 0.05 && let Some(n) = tinte.iter().position(|t| { let t = Colore::hex(*t); (0..3).all(|j| (t.0[j] - v.0[j]).abs() < 0.12) }) {
                            visti.insert(n);
                        }
                    }
                }
                // La sabbia ha cinque file: il sesto colore non ha dove stare.
                let attesi = if e == 7 { quanti.min(5) } else { quanti };
                assert!((0..attesi).all(|n| visti.contains(&n)), "effetto {e} con {quanti}: {visti:?}");
                assert!(e == 4 || visti.len() == attesi, "effetto {e} con {quanti}: {visti:?}");
            }
        }
    }
    /// Le tre velocità di Armoury Crate stanno fra loro come i ritardi che la tastiera riceve, e fuori si va oltre.
    #[test]
    fn le_velocita_sono_quelle_di_armoury() {
        let [lenta, normale, veloce] = crate::falchion::PACES;
        let giri = [lenta, normale, veloce].map(|v| 5.9 / corsa(4, v));
        assert!((giri[0] - 5.9 * 85. / 62.).abs() < 0.01 && giri[1] == 5.9 && (giri[2] - 5.9 * 35. / 62.).abs() < 0.01, "{giri:?}");
        for e in 1..10 {
            assert!((0..100).all(|v| corsa(e, v + 1) >= corsa(e, v)) && corsa(e, 0) < corsa(e, lenta) && corsa(e, 100) > corsa(e, veloce), "{e}");
        }
    }
    /// Ogni sfumatura pronta ha ai suoi posti i suoi colori, e lo spessore cambia quante fasce si vedono insieme.
    #[test]
    fn sfumature_e_spessore_si_vedono() {
        for n in 0..8u8 {
            let f = crate::falchion::pattern(n);
            for (posto, v) in &f {
                let q = crate::falchion::led(sfuma(&f, 0.14 + 0.0086 * posto).0[..3].iter().map(|x| (x * 255.).round() as u8).collect::<Vec<_>>().try_into().unwrap());
                assert!((0..3).all(|k| q[k].abs_diff(v[k]) <= 4), "{n} {posto}: {q:?} {v:?}");
            }
        }
        // Lungo una fila il rosso pieno torna tanto più spesso quanto più le fasce sono strette.
        let giri = |spessore: u8| {
            let c = Cornice { spessore, direzione: 1, ..c(4) };
            let v: Vec<bool> = (0..160).map(|i| { let q = colore(&c, i as f32 * 0.1, 0.5, 0.5, 1., &[]).0; q.0[1] > 0.95 && q.0[0] < 0.2 }).collect();
            v.windows(2).filter(|w| !w[0] && w[1]).count()
        };
        assert!(giri(0) > giri(2), "{} {}", giri(0), giri(2));
    }
    /// Cambiando velocità gli effetti continuano da dove sono, anche dopo giorni che Aero è aperta.
    #[test]
    fn cambiare_velocita_non_fa_saltare_niente() {
        let mut r = (0f64, 0f64, corsa(4, 40));
        let fase = |r: (f64, f64, f32), t: f64| r.1 + (t - r.0) * f64::from(r.2);
        let mut t = 400_000.;
        for v in [41u8, 90, 3, 100, 0, 55] {
            let prima = fase(r, t);
            r = segue(r, t, corsa(4, v));
            assert!((fase(r, t) - prima).abs() < 1e-6);
            assert!((fase(r, t + 1.) - prima - f64::from(corsa(4, v))).abs() < 1e-4);
            t += 7.3;
        }
    }
    /// L'onda corre, si allarga e muore: mai uno scatto da un'immagine all'altra, e due onde si sommano.
    #[test]
    fn l_onda_scorre_liscia_e_si_spegne() {
        let c = Cornice { effetto: 5, luce: 100, colori: vec![0x3080ff, 0xff40a0], casuale: false, velocita: 40, ..Default::default() };
        let accesi = |eta: f32| -> Vec<f32> { crate::luci::tasti().iter().map(|k| colore(&c, k.x + k.l / 2., k.y + 0.5, 0.5, 1., &[(2., 2.5, eta * corsa(c.effetto, c.velocita), 0)]).1).collect() };
        // La prima luce è immediata apposta: il dito deve sentire la risposta. Da lì in poi scorre.
        let mut prima = accesi(0.1);
        // Alla velocità vera della tastiera, a centoventi immagini al secondo.
        for i in 13..600 {
            let ora = accesi(i as f32 / 120.);
            let peggio = prima.iter().zip(&ora).map(|(a, b)| (a - b).abs()).fold(0., f32::max);
            assert!(peggio < 0.3, "scatto di {peggio} all'immagine {i}");
            prima = ora;
        }
        assert!(prima.iter().all(|f| *f < 0.02), "alla fine è spenta");
        let uno = colore(&c, 6., 2.5, 0.5, 1., &[(2., 2.5, 0.4, 0)]).1;
        let due = colore(&c, 6., 2.5, 0.5, 1., &[(2., 2.5, 0.4, 0), (10., 2.5, 0.4, 1)]).1;
        assert!(due >= uno);
    }
}
