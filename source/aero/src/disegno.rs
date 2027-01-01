//! Tracciati: il mouse visto dall'alto (millimetri, 125 x 63) e le icone da 20 px.
//! Gli stessi numeri dei disegni approvati nella fase 2.

/// Un segmento di tracciato in coordinate assolute.
#[derive(Clone, Copy, Debug)]
pub enum Tratto {
    Muovi(f32, f32),
    Linea(f32, f32),
    Cubica([f32; 6]),
    Chiudi,
}
pub type Tracciato = Vec<Tratto>;

/// Legge la parte di SVG usata dai disegni: M L H V Q C Z, più h e v relative.
pub fn leggi(d: &str) -> Tracciato {
    let mut out = Vec::new();
    let b = d.as_bytes();
    let (mut i, mut cmd, mut x, mut y) = (0, b'M', 0f32, 0f32);
    let numero = |i: &mut usize| -> Option<f32> {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
            *i += 1;
        }
        let da = *i;
        let mut punto = false;
        while *i < b.len() {
            match b[*i] {
                b'0'..=b'9' => {}
                b'-' if *i == da => {}
                b'.' if !punto => punto = true,
                _ => break,
            }
            *i += 1;
        }
        d[da..*i].parse().ok()
    };
    while i < b.len() {
        if b[i] == b' ' || b[i] == b',' {
            i += 1;
            continue;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if cmd == b'Z' {
                out.push(Tratto::Chiudi);
                continue;
            }
        }
        let mut n = || numero(&mut i).expect("tracciato non valido");
        match cmd {
            b'M' => {
                (x, y) = (n(), n());
                out.push(Tratto::Muovi(x, y));
                cmd = b'L';
                continue;
            }
            b'L' => (x, y) = (n(), n()),
            b'H' => x = n(),
            b'V' => y = n(),
            b'h' => x += n(),
            b'v' => y += n(),
            b'Q' => {
                let (cx, cy, fx, fy) = (n(), n(), n(), n());
                out.push(Tratto::Cubica([
                    x + (cx - x) * 2. / 3.,
                    y + (cy - y) * 2. / 3.,
                    fx + (cx - fx) * 2. / 3.,
                    fy + (cy - fy) * 2. / 3.,
                    fx,
                    fy,
                ]));
                (x, y) = (fx, fy);
                continue;
            }
            b'C' => {
                let p = [n(), n(), n(), n(), n(), n()];
                out.push(Tratto::Cubica(p));
                (x, y) = (p[4], p[5]);
                continue;
            }
            _ => panic!("comando non previsto"),
        }
        out.push(Tratto::Linea(x, y));
    }
    out
}

/// Il centro dell'ingombro di un tracciato e il centro del suo peso, cioè di tutta la linea disegnata.
pub fn ingombro(d: &Tracciato) -> ((f32, f32), (f32, f32)) {
    let (mut ora, mut da) = ((0f32, 0f32), (0f32, 0f32));
    let (mut min, mut max) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    let (mut peso, mut sx, mut sy) = (0f32, 0f32, 0f32);
    let mut passo = |a: (f32, f32), b: (f32, f32)| {
        for p in [a, b] {
            (min, max) = ((min.0.min(p.0), min.1.min(p.1)), (max.0.max(p.0), max.1.max(p.1)));
        }
        let l = (b.0 - a.0).hypot(b.1 - a.1);
        (peso, sx, sy) = (peso + l, sx + l * (a.0 + b.0) / 2., sy + l * (a.1 + b.1) / 2.);
    };
    for t in d {
        match *t {
            Tratto::Muovi(x, y) => (ora, da) = ((x, y), (x, y)),
            Tratto::Linea(x, y) => {
                passo(ora, (x, y));
                ora = (x, y);
            }
            Tratto::Cubica(c) => {
                let inizio = ora;
                for i in 1..=16 {
                    let (t, u) = (i as f32 / 16., 1. - i as f32 / 16.);
                    let v = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d;
                    let p = (v(inizio.0, c[0], c[2], c[4]), v(inizio.1, c[1], c[3], c[5]));
                    passo(ora, p);
                    ora = p;
                }
            }
            Tratto::Chiudi => {
                passo(ora, da);
                ora = da;
            }
        }
    }
    (((min.0 + max.0) / 2., (min.1 + max.1) / 2.), (sx / peso, sy / peso))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Parte {
    Sinistro,
    Destro,
    Rotella,
    Anteriore,
    Posteriore,
}
pub const PARTI: [Parte; 5] = [Parte::Sinistro, Parte::Destro, Parte::Rotella, Parte::Anteriore, Parte::Posteriore];

const LATO: [[f32; 2]; 19] = [
    [28.3, 14.2], [29.6, 17.6], [30.4, 22.], [30.7, 29.], [30.5, 38.], [30.2, 47.], [29.8, 56.], [29.7, 62.],
    [29.95, 69.], [30.6, 75.5], [31.2, 82.], [31.5, 89.], [31.25, 95.], [30.3, 100.3], [28.4, 106.3],
    [24.8, 112.5], [18.5, 118.7], [10.5, 123.1], [0., 125.],
];

pub fn guscio() -> Tracciato {
    let mut p: Vec<[f32; 2]> = LATO.to_vec();
    p.extend(LATO.iter().rev().skip(1).map(|[x, y]| [-x, *y]));
    // Catmull-Rom convertita in Bézier, come nel disegno.
    let mut d = vec![Tratto::Muovi(p[0][0], p[0][1])];
    for i in 0..p.len() - 1 {
        let (b, c) = (p[i], p[i + 1]);
        let a = if i == 0 { b } else { p[i - 1] };
        let e = *p.get(i + 2).unwrap_or(&c);
        d.push(Tratto::Cubica([
            b[0] + (c[0] - a[0]) / 6., b[1] + (c[1] - a[1]) / 6.,
            c[0] - (e[0] - b[0]) / 6., c[1] - (e[1] - b[1]) / 6., c[0], c[1],
        ]));
    }
    // La forma dietro i tasti: la chiusura riparte dall'ultimo punto del lato.
    let coda = leggi("M-28.3 14.2C-28.8 26 -27.6 39 -26.4 53Q-26.1 57.5 -22.8 57.5L22.8 57.5Q26.1 57.5 26.4 53C27.6 39 28.8 26 28.3 14.2Z");
    d.extend(coda.into_iter().skip(1));
    d
}

pub fn tasto(s: f32) -> Tracciato {
    let mut d = leggi("M.6 0C12 0 24 6.75 27.2 12.4C27.7 25 26.5 39 25.3 53Q25 56.3 22.2 56.3L.6 56.3L.6 37.4Q6.2 37.4 6.2 32.6L6.2 17.4Q6.2 12.6 .6 12.6Z");
    for t in &mut d {
        match t {
            Tratto::Muovi(x, _) | Tratto::Linea(x, _) => *x *= s,
            Tratto::Cubica(p) => (p[0], p[2], p[4]) = (p[0] * s, p[2] * s, p[4] * s),
            Tratto::Chiudi => {}
        }
    }
    d
}

pub fn parte(p: Parte) -> Tracciato {
    match p {
        Parte::Sinistro => tasto(-1.),
        Parte::Destro => tasto(1.),
        Parte::Rotella => leggi("M-1.5 15.2H1.5Q3.5 15.2 3.5 17.2V32.8Q3.5 34.8 1.5 34.8H-1.5Q-3.5 34.8 -3.5 32.8V17.2Q-3.5 15.2 -1.5 15.2Z"),
        Parte::Anteriore => leggi("M-30.5 39.6Q-31.5 39.9 -31.6 41.5Q-31.8 48.5 -31.1 55.6Q-30.9 57.3 -29.8 57.3Q-28.8 57.2 -28.8 56L-29.4 40.8Q-29.5 39.6 -30.5 39.6Z"),
        Parte::Posteriore => leggi("M-29.9 59Q-30.8 59.3 -30.8 60.8Q-30.9 67 -30.1 73.4Q-29.8 76 -28.8 76.1Q-27.8 76 -27.9 74.6L-28.7 60.2Q-28.9 59 -29.9 59Z"),
    }
}

pub fn zigrino() -> Tracciato {
    [19.02, 21.52, 24.02, 26.52, 29.02, 31.52]
        .iter()
        .flat_map(|&y| [Tratto::Muovi(-2., y), Tratto::Linea(2., y)])
        .collect()
}

/// I pezzi dei mouse disegnati solo nell'insieme, in millimetri dal centro della cima: 0 guscio, 1 tasto sinistro, 2 destro,
/// 3 canale della rotella, 4 rotella, 5 e 6 pulsanti dietro la rotella, 7 e 8 pulsanti di lato, 9 piega o appoggio.
/// Il G502 ne ha altri: 10 vano della rotella, 11 e 12 G8 e G7, 13 la lama di lato, 14 i solchi, 15 le spie.
/// Ridisegnati da zero guardando le proporzioni vere; niente marchi.
pub fn pezzo(modello: u8, i: u8) -> Tracciato {
    leggi(match (modello, i) {
        // G305: un uovo simmetrico, coi tasti staccati dal dorso da una piega che scende verso i lati.
        (0, 0) => "M0 0C9 0 18 3.4 26.4 8.2Q29.6 10 30.2 14L33.4 52C36 84 28 125 0 125C-28 125 -36 84 -33.4 52L-30.2 14Q-29.6 10 -26.4 8.2C-18 3.4 -9 0 0 0Z",
        (0, 1) => "M-5.6 .9C-12.6 1.9 -19.6 5.2 -26 9Q-28.9 10.8 -29.4 14.4L-32.5 52.4L-32.6 58.6L-5.6 47.4Z",
        (0, 2) => "M5.6 .9C12.6 1.9 19.6 5.2 26 9Q28.9 10.8 29.4 14.4L32.5 52.4L32.6 58.6L5.6 47.4Z",
        (0, 3) => "M-4.9 .4Q0 -.2 4.9 .4V54Q4.9 58.6 0 58.6Q-4.9 58.6 -4.9 54Z",
        (0, 4) => "M-2 13.5H2Q4 13.5 4 15.5V32.5Q4 34.5 2 34.5H-2Q-4 34.5 -4 32.5V15.5Q-4 13.5 -2 13.5Z",
        (0, 5) => "M0 39.4Q2.7 39.4 2.7 42V46Q2.7 48.6 0 48.6Q-2.7 48.6 -2.7 46V42Q-2.7 39.4 0 39.4Z",
        (0, 6) => "M0 51.2Q.8 51.2 .8 52Q.8 52.8 0 52.8Q-.8 52.8 -.8 52Q-.8 51.2 0 51.2Z",
        (0, 7) => "M-33.2 41.5Q-35 42 -35.1 44L-35.6 57Q-35.6 58.8 -34.4 58.8L-33.4 58.6L-32.6 42Z",
        (0, 8) => "M-34 60.6L-35.4 60.6Q-35.8 68 -35.3 74.6Q-35 77 -33.8 77.2L-33.2 76Z",
        (0, _) => "M-32.6 59.6L-5.6 48.6M5.6 48.6L32.6 59.6",
        // G502: asimmetrico. Due ali davanti, il muso in mezzo, la pinna del pollice, e il dorso spezzato da due solchi.
        (1, 0) => "M4 0L12.6 4.8L21.2 10.6Q24.4 13.6 25.3 16.6Q27.7 24.6 28.2 36L28 54Q28.3 66 30.3 86.6Q30.5 88.4 29.9 89.6Q29.4 91.4 29.7 94Q30.1 98 27.9 104.4Q23.4 115.4 14.4 120.9Q9 124.1 4.5 125Q3.6 125 3.3 124Q.6 121.4 -2.3 124Q-2.9 125 -4.4 124.8Q-12 123.6 -17.6 119Q-20 116.6 -21.7 112.6Q-25 106 -28 100.6Q-33 92.8 -38.3 87.8Q-40.6 85.4 -40.8 82Q-41 72 -39.5 63.8Q-38.4 58.4 -34.6 55.5L-33.2 54.2L-33.3 47.2L-32.5 40.4L-31.2 39.2L-32.4 34.7L-30.4 30.2L-26.6 16.8L-24.5 12.5L-22.4 11L-5.8 2.1L-5.9 11.3H4.9Z",
        (1, 1) => "M-6.1 3.4L-21.5 11.7Q-22.4 30 -22.8 45L-23.3 53.4L-20.8 68.8L-3.7 61.2L-5 49Q-6.7 30 -6.3 16Z",
        (1, 2) => "M4.5 1.3L12.3 5.6L20.6 11.2Q23.1 21 23.9 33Q24.7 47 23.9 62.8L6.7 57.6Q7.9 44 7.5 32Q6.9 17 4.5 1.3Z",
        (1, 3) => "M-5.6 12H4.9L5.9 18Q7.2 32 7 44L6.3 57.8L6.6 63.9L-2.9 67.7L-4.4 52L-5.7 42Q-6.4 26 -5.6 12Z",
        (1, 4) => "M-.9 21.6H2Q3.7 21.6 3.7 23.4V39.6Q3.7 41.4 2 41.4H-.9Q-2.6 41.4 -2.6 39.6V23.4Q-2.6 21.6 -.9 21.6Z",
        (1, 5) => "M-2 45.9H3.9Q4.6 45.9 4.5 46.6L4.3 50.5Q4.3 51.2 3.6 51.2H-1.5Q-2.1 51.2 -2.2 50.5L-2.6 46.6Q-2.6 45.9 -2 45.9Z",
        (1, 6) => "M-1.4 54.4H3.8Q4.4 54.4 4.3 55L3.9 60.6Q3.8 61.2 3.2 61.4L-.6 62.3Q-1.1 62.4 -1.2 61.8L-1.9 55Q-2 54.4 -1.4 54.4Z",
        // I due pulsanti di lato sono le strisce lunghe sopra il pollice: davanti Avanti, dietro Indietro.
        (1, 7) => "M-30.2 45.2L-31.9 45.5L-33 47.2L-31 64.2L-29.4 65.8L-27.5 65.9Z",
        (1, 8) => "M-27.2 67.6L-29.2 67.9L-30.3 69.6L-27.7 84.3L-25.6 86L-24 85.9L-26.4 76Z",
        // La parte scura della pinna.
        (1, 9) => "M-33.4 54.9Q-38.4 58.2 -39.4 64Q-40.5 74 -40.1 82Q-39.8 85 -38.3 87.2V76Q-38 68 -36.8 65.4L-33.5 61.6Z",
        // Il vano della rotella.
        (1, 10) => "M-1.5 20.5H2.7Q5 20.5 5 22.9V39.6Q5 42 2.7 42H-1.5Q-3.9 42 -3.9 39.6V22.9Q-3.9 20.5 -1.5 20.5Z",
        // G8 e G7, accanto al tasto sinistro.
        (1, 11) => "M-22.9 12L-24.2 12.8L-29.4 29.8L-24.7 31.9H-23.6L-23.2 20Z",
        (1, 12) => "M-23.7 33.4H-24.7L-28.5 34.6L-24.1 52.4L-23.8 48Z",
        // La lama fra il tasto e i pulsanti di lato, con le tre spie dei DPI.
        (1, 13) => "M-30.1 43.3L-29.3 43.1L-21.6 69.3L-26.5 72.4L-28.4 60Z",
        // I solchi del dorso e il fianco destro.
        (1, 14) => "M-26.1 77.2L6.8 64.5L21.2 66.9Q22.6 67.1 22.4 68.6L21.3 82.4Q21.3 84.4 22.9 85.5Q26.8 88.8 29.5 93.4M-26.1 77.2L-24 86Q-22 91.6 -18.6 94.1Q-12 97.7 -1.6 100.8Q.9 102 1.6 105Q3 114 3.4 123.8M-25.6 86.6Q-24 92.6 -19 95.5Q-12 99.6 -3.2 102.3Q-1.7 102.9 -1.7 105.4Q-1.8 114 -2.5 123.8M21.4 11.4Q23.9 22 24.7 36Q25.2 50 23.9 72L23 80Q22.9 82 24.2 82.8L30.1 88",
        (1, _) => "M-27.9 56.4L-27.3 59.2M-27.1 60.9L-26.5 63.7M-26.3 65.4L-25.7 68.2",
        _ => "M0 0Z",
    })
}

/// Sagoma neutra per i modelli senza un disegno: un mouse generico, nessun modello riconoscibile.
pub fn sagoma() -> [Tracciato; 3] {
    [
        leggi("M0 0C20 0 30 14 30 40L30 85C30 110 18 125 0 125C-18 125 -30 110 -30 85L-30 40C-30 14 -20 0 0 0Z"),
        leggi("M-30 52H30M0 0V16M0 36V52"),
        leggi("M-1 16H1Q3.5 16 3.5 19V33Q3.5 36 1 36H-1Q-3.5 36 -3.5 33V19Q-3.5 16 -1 16Z"),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icona {
    Imposta, Layout, Riduci, Ingrandisci, Ripristina, Chiudi, Giu, Avanti, Indietro, Cerca, Attenzione, Punti, Topo, Volta, Tieni, Alterna, Coda, Luce, Casa, Info, Matita, Chip, Registra, Piu, Tavolozza, Immagine, EdCarbon, EdOled, EdIce, EdBlackIce, EdRose, EdCherry, EdEmerald, EdSunset, EdMidas, Fulmine, Spunta, Stella, Cuore, Luna, Corona, Fiamma, Mirino,
}

/// Quanto spostare un disegno perché all'occhio stia nel mezzo: conta l'ingombro, ma anche dove pesa.
/// A mezzi punti, così le linee restano posate sulla griglia come sono state disegnate.
fn ottico(d: &Tracciato) -> (f32, f32) {
    let (i, p) = ingombro(d);
    let v = |i: f32, p: f32| ((10. - (0.7 * i + 0.3 * p)) * 2.).round() / 2.;
    (v(i.0, p.0), v(i.1, p.1))
}

/// Un'icona da 20 punti, già centrata a occhio.
pub fn icona(i: Icona) -> Tracciato {
    let mut d = disegnata(i);
    let (x, y) = ottico(&d);
    for t in &mut d {
        match t {
            Tratto::Muovi(a, b) | Tratto::Linea(a, b) => (*a, *b) = (*a + x, *b + y),
            Tratto::Cubica(c) => c.iter_mut().enumerate().for_each(|(i, v)| *v += if i % 2 == 0 { x } else { y }),
            Tratto::Chiudi => {}
        }
    }
    d
}

fn disegnata(i: Icona) -> Tracciato {
    use Icona::*;
    match i {
        Imposta => {
            let mut d = Vec::new();
            for k in 0..8 {
                for (a, r) in [(-0.2, 6.1), (-0.13, 8.1), (0.13, 8.1), (0.2, 6.1f32)] {
                    let t: f32 = k as f32 * std::f32::consts::FRAC_PI_4 + a - std::f32::consts::FRAC_PI_2;
                    let (x, y) = (10. + r * t.cos(), 10. + r * t.sin());
                    d.push(if d.is_empty() { Tratto::Muovi(x, y) } else { Tratto::Linea(x, y) });
                }
            }
            d.push(Tratto::Chiudi);
            d.extend(cerchio(10., 10., 2.6));
            d
        }
        Riduci => leggi("M4 10H16"),
        Ingrandisci => leggi("M6 4.5H14Q15.5 4.5 15.5 6V14Q15.5 15.5 14 15.5H6Q4.5 15.5 4.5 14V6Q4.5 4.5 6 4.5Z"),
        Ripristina => leggi("M5.5 7.5H11Q12.5 7.5 12.5 9V14Q12.5 15.5 11 15.5H6Q4.5 15.5 4.5 14V9Q4.5 7.5 6 7.5M7.5 4.5H14Q15.5 4.5 15.5 6V12.5"),
        Chiudi => leggi("M4.5 4.5L15.5 15.5M15.5 4.5L4.5 15.5"),
        Giu => leggi("M6 8L10 12L14 8"),
        Avanti => leggi("M8 6L12 10L8 14"),
        Indietro => leggi("M12 6L8 10L12 14"),
        Cerca => {
            let mut d = cerchio(9., 9., 4.75);
            d.extend(leggi("M12.5 12.5L16 16"));
            d
        }
        Attenzione => leggi("M10 3.5L17.5 16.5H2.5ZM10 8.5V12M10 14V14.2"),
        Topo => leggi("M10 2.5C13.6 2.5 15.5 5 15.5 8.5V12C15.5 15.5 13.3 17.5 10 17.5C6.7 17.5 4.5 15.5 4.5 12V8.5C4.5 5 6.4 2.5 10 2.5ZM10 5.5V8.5"),
        Volta => leggi("M4 10H15M11.5 6.5L15 10L11.5 13.5"),
        Tieni => leggi("M16.2 8C15.2 5.3 12.8 3.6 10 3.6C6.4 3.6 3.6 6.4 3.6 10C3.6 13.6 6.4 16.4 10 16.4C12.8 16.4 15.2 14.7 16.2 12M16.4 4.2V8H12.6"),
        Alterna => leggi("M7 5.5H13C15.6 5.5 17.5 7.5 17.5 10C17.5 12.5 15.6 14.5 13 14.5H7C4.4 14.5 2.5 12.5 2.5 10C2.5 7.5 4.4 5.5 7 5.5ZM13 8V12"),
        Coda => leggi("M3.5 5.5H16.5M3.5 10H12.5M3.5 14.5H8.5"),
        Luce => {
            let mut d = cerchio(10., 10., 3.25);
            d.extend(leggi("M10 2.5V4.5M10 15.5V17.5M2.5 10H4.5M15.5 10H17.5M4.7 4.7L6.1 6.1M13.9 13.9L15.3 15.3M4.7 15.3L6.1 13.9M13.9 6.1L15.3 4.7"));
            d
        }
        Layout => leggi("M6 3.5H14Q16.5 3.5 16.5 6V14Q16.5 16.5 14 16.5H6Q3.5 16.5 3.5 14V6Q3.5 3.5 6 3.5ZM8.5 3.5V16.5M8.5 9.5H16.5"),
        Casa => leggi("M3.5 9.2L10 3.5L16.5 9.2V15.5Q16.5 16.5 15.5 16.5H12V11.5H8V16.5H4.5Q3.5 16.5 3.5 15.5Z"),
        Info => {
            let mut d = cerchio(10., 10., 7.25);
            d.extend(leggi("M10 9.2V13.6M10 6.3V6.5"));
            d
        }
        Matita => leggi("M9 4H5.5Q4 4 4 5.5V14.5Q4 16 5.5 16H14.5Q16 16 16 14.5V11M8 12L8.6 9.4L14.6 3.4Q15.4 2.6 16.2 3.4L16.6 3.8Q17.4 4.6 16.6 5.4L10.6 11.4Z"),
        Chip => leggi("M6.5 5H13.5Q15 5 15 6.5V13.5Q15 15 13.5 15H6.5Q5 15 5 13.5V6.5Q5 5 6.5 5ZM8.2 8.2H11.8V11.8H8.2ZM8 2.5V5M12 2.5V5M8 15V17.5M12 15V17.5M2.5 8H5M2.5 12H5M15 8H17.5M15 12H17.5"),
        Registra => {
            let mut d = cerchio(10., 10., 7.);
            d.extend(cerchio(10., 10., 3.));
            d
        }
        Piu => leggi("M10 4V16M4 10H16"),
        // Una foto: cornice, sole e due colline.
        Immagine => {
            let mut d = leggi("M5.5 4H14.5Q16.5 4 16.5 6V14Q16.5 16 14.5 16H5.5Q3.5 16 3.5 14V6Q3.5 4 5.5 4ZM3.8 13.6L7.6 9.8L11.2 13.4L13.2 11.6L16.3 14.2");
            d.extend(cerchio(12.6, 7.6, 1.2));
            d
        }
        Tavolozza => {
            let mut d = leggi("M10 2.75C14.2 2.75 17.25 5.6 17.25 9.2C17.25 11.6 15.6 12.6 13.8 12.6H12.4C11.2 12.6 10.8 13.8 11.4 14.7C12.1 15.8 11.6 17.25 10 17.25C5.9 17.25 2.75 14 2.75 10C2.75 6 5.9 2.75 10 2.75Z");
            for (x, y) in [(6.6, 9.4), (8.6, 6.4), (12.2, 6.6)] {
                d.extend(cerchio(x, y, 0.7));
            }
            d
        }
        // Ogni stile ha il suo segno: metà ombra, neve, cristallo, rosa, ciliegio, smeraldo, tramonto.
        EdCarbon => {
            let mut d = cerchio(10., 10., 7.25);
            d.extend(leggi("M10 2.75V17.25M10 6.2H16.1M10 10H17.2M10 13.8H16.1"));
            d
        }
        EdIce => leggi("M10 2.5V17.5M3.5 6.25L16.5 13.75M16.5 6.25L3.5 13.75M8 3.8L10 5.6L12 3.8M8 16.2L10 14.4L12 16.2M3.9 8.9L6.2 7.9L5.9 5.3M16.1 11.1L13.8 12.1L14.1 14.7M16.1 8.9L13.8 7.9L14.1 5.3M3.9 11.1L6.2 12.1L5.9 14.7"),
        EdBlackIce => leggi("M10 2.5L13.5 6.5V14L10 17.5L6.5 14V6.5ZM10 8.5V17.5M6.5 6.5L10 8.5L13.5 6.5M6.5 9.5L3.5 11.5V15L7.5 15.2M13.5 9.5L16.5 11.5V15L12.5 15.2"),
        EdRose => leggi("M10 8.6C8.4 8.6 8.2 6.6 9.6 6.2C11.6 5.6 13 7.6 12 9.4C10.8 11.4 7.4 11 6.8 8.4C6.2 5.4 8.6 3.2 11 3.4C14 3.6 15.6 6.4 14.8 9C14 11.6 12 12.6 10 12.6C7.4 12.6 5.4 11.2 5 8.6M10 12.6V17.5M10 15.8C11.4 13.9 13.4 13.8 14.8 14.2C14 16 12 16.8 10 15.8"),
        EdCherry => {
            let mut d = leggi("M9.4 17.5C10.2 14.8 9.6 13.4 8 11.4M9.9 14.4C10.5 12.6 11.7 11.8 13 11.2M7.2 17.5H12.4M5 11.6C2.8 11.4 2.2 8.8 4 7.8C3.4 5.4 6.2 4 7.8 5.2C8.8 2.6 12.4 2.6 13.2 5.2C15.4 4.6 17.2 6.8 16 8.6C17.6 9.8 16.6 12 14.8 11.8");
            for (x, y) in [(7.2, 8.2), (10.8, 6.8), (13.4, 8.8)] {
                d.extend(cerchio(x, y, 0.6));
            }
            d
        }
        EdEmerald => leggi("M6.5 3H13.5L17 6.5V13.5L13.5 17H6.5L3 13.5V6.5ZM8 6.5H12L13.5 8V12L12 13.5H8L6.5 12V8ZM6.5 3L8 6.5M13.5 3L12 6.5M17 6.5L13.5 8M17 13.5L13.5 12M13.5 17L12 13.5M6.5 17L8 13.5M3 13.5L6.5 12M3 6.5L6.5 8"),
        EdOled => {
            let mut d = cerchio(10., 10., 7.);
            d.extend(cerchio(10., 10., 2.6));
            d
        }
        EdSunset => leggi("M4.5 12.5C4.5 9.4 7 7 10 7C13 7 15.5 9.4 15.5 12.5M2.5 12.5H17.5M5 15.2H15M7.5 17.5H12.5M10 2.5V4.4M4 5.6L5.3 6.9M16 5.6L14.7 6.9"),
        // Un lingotto, visto un poco dall'alto.
        EdMidas => leggi("M5.8 8.2H12.6L15.4 15H3ZM5.8 8.2L8 5H14.6L12.6 8.2M14.6 5L17.4 11.6L15.4 15"),
        Fulmine => leggi("M11 2.75L5 11H9.5L9 17.25L15 9H10.5Z"),
        Stella => leggi("M10 2.8L12.2 7.4L17.2 8.1L13.6 11.6L14.5 16.6L10 14.2L5.5 16.6L6.4 11.6L2.8 8.1L7.8 7.4Z"),
        Cuore => leggi("M10 16.6C10 16.6 3 12.6 3 7.7C3 5.4 4.8 3.7 6.9 3.7C8.2 3.7 9.3 4.4 10 5.5C10.7 4.4 11.8 3.7 13.1 3.7C15.2 3.7 17 5.4 17 7.7C17 12.6 10 16.6 10 16.6Z"),
        Luna => leggi("M16.4 11.9C15.5 12.3 14.5 12.5 13.5 12.5C9.9 12.5 7 9.6 7 6C7 5 7.2 4.1 7.6 3.3C5 4.3 3.2 6.8 3.2 9.8C3.2 13.6 6.3 16.7 10.1 16.7C13 16.7 15.5 14.7 16.4 11.9Z"),
        Corona => leggi("M3.6 14.2L2.9 6.6L6.8 9.6L10 4.6L13.2 9.6L17.1 6.6L16.4 14.2ZM4.2 16.8H15.8"),
        Fiamma => leggi("M10 17.2C6.9 17.2 4.8 15 4.8 12.3C4.8 9.5 7 8.2 7.6 5.5C9 6.3 9.6 7.7 9.6 9C10.9 7.7 11.4 5.3 10.6 2.9C13.6 4.7 15.2 8 15.2 11.7C15.2 14.8 13.1 17.2 10 17.2Z"),
        Mirino => leggi("M15 10C15 12.8 12.8 15 10 15C7.2 15 5 12.8 5 10C5 7.2 7.2 5 10 5C12.8 5 15 7.2 15 10ZM10 2.6V6.4M10 13.6V17.4M2.6 10H6.4M13.6 10H17.4"),
        Spunta => leggi("M5 10.5L8.5 14L15 6.5"),
        Punti => leggi("M10 5V5.1M10 10V10.1M10 15V15.1"),
    }
}

fn cerchio(cx: f32, cy: f32, r: f32) -> Tracciato {
    let k = r * 0.5523;
    vec![
        Tratto::Muovi(cx + r, cy),
        Tratto::Cubica([cx + r, cy + k, cx + k, cy + r, cx, cy + r]),
        Tratto::Cubica([cx - k, cy + r, cx - r, cy + k, cx - r, cy]),
        Tratto::Cubica([cx - r, cy - k, cx - k, cy - r, cx, cy - r]),
        Tratto::Cubica([cx + k, cy - r, cx + r, cy - k, cx + r, cy]),
        Tratto::Chiudi,
    ]
}

/// Invio ISO in unità di tasto: 1,24 sopra, 0,99 sotto, allineato a destra. Il piede del tasto, largo come quello degli altri.
pub fn invio() -> Tracciato {
    leggi("M.175 .055H1.065Q1.185 .055 1.185 .175V1.825Q1.185 1.945 1.065 1.945H.425Q.305 1.945 .305 1.825V1.01Q.305 .945 .24 .945H.175Q.055 .945 .055 .825V.175Q.055 .055 .175 .055Z")
}
/// La sua faccia, più stretta e spostata in alto: sotto si vede il fianco, come negli altri tasti.
pub fn invio_faccia() -> Tracciato {
    leggi("M.235 .06H1.005Q1.115 .06 1.115 .17V1.69Q1.115 1.8 1.005 1.8H.485Q.375 1.8 .375 1.69V.87Q.375 .8 .305 .8H.235Q.125 .8 .125 .69V.17Q.125 .06 .235 .06Z")
}

/// Un petalo, largo 10 e alto 14, centrato.
pub fn petalo() -> Vec<Tratto> {
    leggi("M0 7C-5 3 -5 -3 -1.6 -6.4L0 -5L1.6 -6.4C5 -3 5 3 0 7Z")
}

/// Quanto è larga una lettera della tastiera: maiuscole 6, minuscole 4,4.
pub fn passo_glifo(c: char) -> f32 {
    match c {
        'l' | 'i' | 'I' => 0.4,
        't' | 'r' => 3.4,
        c if c.is_ascii_lowercase() => 4.4,
        _ => 6.,
    }
}

/// I caratteri della Falchion, squadrati, su una griglia larga 6 e alta 7.
pub fn glifo(c: char) -> Vec<Tratto> {
    leggi(match c {
        'A' => "M0 7V0H6V7M0 3.9H6",
        'B' => "M0 0H5V3.4H0M5 3.4H6V7H0V0",
        'C' => "M6 0H0V7H6",
        'D' => "M0 0H4.6L6 1.4V5.6L4.6 7H0Z",
        'E' => "M6 0H0V7H6M0 3.5H5",
        'F' => "M6 0H0V7M0 3.5H5",
        'G' => "M6 0H0V7H6V3.6H3.2",
        'H' => "M0 0V7M6 0V7M0 3.5H6",
        'I' => "M0.2 0V7",
        'J' => "M6 0V7H0V4.8",
        'K' => "M0 0V7M6 0L1.4 3.5L6 7M0 3.5H1.4",
        'L' => "M0 0V7H6",
        'M' => "M0 7V0H6V7M3 0V5",
        'N' => "M0 7V0L6 7V0",
        'O' | '0' => "M0 0H6V7H0Z",
        'P' => "M0 7V0H6V3.9H0",
        'Q' => "M0 0H6V7H0ZM3.8 4.8L6.8 8",
        'R' => "M0 7V0H6V3.9H0M2.8 3.9L6 7",
        'S' | '5' => "M6 0H0V3.5H6V7H0",
        'T' => "M0 0H6M3 0V7",
        'U' => "M0 0V7H6V0",
        'V' => "M0 0L3 7L6 0",
        'W' => "M0 0V7H6V0M3 2V7",
        'X' => "M0 0L6 7M6 0L0 7",
        'Y' => "M0 0L3 3.4L6 0M3 3.4V7",
        'Z' => "M0 0H6L0 7H6",
        '1' => "M1.4 0H3.2V7",
        '2' => "M0 0H6V3.5H0V7H6",
        '3' => "M0 0H6V7H0M1 3.5H6",
        '4' => "M0 0V3.9H6M6 0V7",
        '6' => "M6 0H0V7H6V3.5H0",
        '7' => "M0 0H6V7",
        '8' => "M0 0H6V7H0ZM0 3.5H6",
        '9' => "M6 3.5H0V0H6V7H0",
        's' => "M4.4 2.2H0V4.6H4.4V7H0",
        'c' => "M4.4 2.2H0V7H4.4",
        'a' => "M0 2.2H4.4V7H0V4.6H4.4",
        'p' => "M0 9V2.2H4.4V7H0",
        't' => "M0.8 0.4V7H3.4M0 2.2H3.4",
        'r' => "M0 7V2.2H3.4",
        'l' => "M0.2 0V7",
        'n' => "M0 7V2.2H4.4V7",
        'g' => "M4.4 7H0V2.2H4.4V9H0",
        '!' => "M3 0V4.4M3 6.4V7",
        '"' => "M2 0V2M4 0V2",
        '£' => "M6 0H2V7M0 3.5H4.6M0 7H6",
        '$' => "M6 1H0V3.5H6V6H0M3 -0.4V7.4",
        '%' => "M5.6 0L0.4 7M0.6 0.4V2M5.4 5V6.6",
        '&' => "M5 0H1V2.6L6 7M1 2.6L0 3.8V7H4L6 4.4",
        '/' => "M5 0L1 7",
        '(' => "M4.2 0L2.4 1.7V5.3L4.2 7",
        ')' => "M1.8 0L3.6 1.7V5.3L1.8 7",
        '=' => "M0.5 2.4H5.5M0.5 4.8H5.5",
        '?' => "M0 1.2V0H6V3.5H3V4.8M3 6.5V7",
        '\'' => "M3 0V2.2",
        '^' => "M1 2.4L3 0L5 2.4",
        ',' => "M3.4 5.8V7L2.4 8.4",
        ';' => "M3.2 2.6V3.2M3.4 5.8V7L2.4 8.4",
        '.' => "M3 6.4V7",
        ':' => "M3 2.4V3M3 6.4V7",
        '-' => "M1 3.5H5",
        '_' => "M0 7H6",
        '+' => "M0.4 3.5H5.6M3 0.9V6.1",
        '*' => "M3 1V5M1.2 2L4.8 4M4.8 2L1.2 4",
        '<' | '←' => "M4.6 1L1.6 3.5L4.6 6",
        '>' | '→' => "M1.4 1L4.4 3.5L1.4 6",
        '↑' => "M0.6 5L3 2L5.4 5",
        '↓' => "M0.6 2L3 5L5.4 2",
        'ò' => "M0.6 2.6H5.2V7H0.6ZM1.6 0L3.6 1",
        'à' => "M0.6 2.6H5.2V7H0.6V4.8H5.2M1.6 0L3.6 1",
        'ù' => "M0.6 2.6V7H5.2V2.6M1.6 0L3.6 1",
        'è' => "M5.2 7H0.6V2.6H5.2V4.8H0.6M1.6 0L3.6 1",
        'é' => "M5.2 7H0.6V2.6H5.2V4.8H0.6M4 0L2 1",
        'ì' => "M3 2.6V7M1.8 0L3.8 1",
        'ç' => "M5.2 2.2H0.6V6.4H5.2M2.8 6.4V8.2",
        '°' => "M2 0H4V2.2H2Z",
        '§' => "M5 0H1V2.2H5V4.8H1M1 2.2V4.8M5 4.8V7H1",
        '⇧' => "M3 0.2L6.2 3.6H4.5V6.8H1.5V3.6H-0.2Z",
        '⇥' => "M8.6 1.7H-0.8M1.4 0L-0.8 1.7L1.4 3.4M-2.6 5.5H6.8M4.6 3.8L6.8 5.5L4.6 7.2",
        '⌫' => "M10.5 3.5H-4.5M-1.8 1.4L-4.5 3.5L-1.8 5.6",
        '↵' => "M7.6 0V4.4H-1.4M1 2.4L-1.4 4.4L1 6.4",
        '⊞' => "M0 0.3H2.6V2.9H0ZM3.6 0.3H6.2V2.9H3.6ZM0 3.9H2.6V6.5H0ZM3.6 3.9H6.2V6.5H3.6Z",
        '␣' => "M-3 3.5H9",
        _ => "M1 3.5H5",
    })
}


#[cfg(test)]
mod misura_icone {
    use super::*;
    #[test]
    fn ogni_icona_sta_nel_mezzo_a_occhio() {
        use Icona::*;
        for i in [Imposta, Layout, Riduci, Ingrandisci, Ripristina, Chiudi, Giu, Avanti, Indietro, Cerca, Attenzione, Punti, Topo, Volta, Tieni, Alterna, Coda, Luce, Casa, Info, Matita, Chip, Registra, Piu, Tavolozza, Immagine, EdCarbon, EdOled, EdIce, EdBlackIce, EdRose, EdCherry, EdEmerald, EdSunset, EdMidas, Fulmine, Spunta, Stella, Cuore, Luna, Corona, Fiamma, Mirino] {
            let d = icona(i);
            assert_eq!(ottico(&d), (0., 0.), "{i:?}");
            // E non esce mai dai suoi venti punti.
            let ((x, y), _) = ingombro(&d);
            assert!((x - 10.).abs() <= 1. && (y - 10.).abs() <= 1., "{i:?}: {x} {y}");
        }
    }
}
