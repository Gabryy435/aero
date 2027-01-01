//! Token: i soli colori e stili di testo ammessi. Un'edizione è una personalità (colore,
//! atmosfera, segno); chiaro o scuro è una scelta a parte. Nessun componente scrive un colore a mano.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colore(pub [f32; 4]);

impl Colore {
    pub const fn hex(v: u32) -> Self {
        Self([((v >> 16) & 255) as f32 / 255., ((v >> 8) & 255) as f32 / 255., (v & 255) as f32 / 255., 1.])
    }
    pub fn alfa(self, a: f32) -> Self {
        Self([self.0[0], self.0[1], self.0[2], self.0[3] * a])
    }
    pub fn verso(self, altro: Self, t: f32) -> Self {
        let t = t.clamp(0., 1.);
        Self(std::array::from_fn(|i| self.0[i] + (altro.0[i] - self.0[i]) * t))
    }
    pub fn luminanza(self) -> f32 {
        let c = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * c(self.0[0]) + 0.7152 * c(self.0[1]) + 0.0722 * c(self.0[2])
    }
    pub fn contrasto(self, altro: Self) -> f32 {
        let (a, b) = (self.luminanza(), altro.luminanza());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

/// Il disegno dello sfondo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Segno {
    Puntini,
    Onde,
    Cristalli,
    Seta,
    Pieghe,
    Stelle,
    Petali,
    /// Nessun disegno: solo la luce dei colori.
    Niente,
    /// Una foto scelta da chi usa Aero. Solo per lo stile personale.
    Immagine,
}

impl Segno {
    /// Un colore pieno o una foto stanno fermi: non c'è nulla da ridisegnare.
    pub fn si_muove(self) -> bool {
        !matches!(self, Self::Niente | Self::Immagine)
    }
    /// Ogni quanti secondi si rifà il disegno mentre si muove: in quel tempo si sposta di meno di un punto.
    pub fn ogni(self) -> f32 {
        match self { Self::Petali => 1. / 16., Self::Seta => 1. / 12., _ => 1. / 8. }
    }
    /// Si sposta abbastanza da vedersi anche attraverso il vetro.
    pub fn svelto(self) -> bool {
        matches!(self, Self::Petali | Self::Seta | Self::Onde)
    }
}

/// Gli sfondi fra cui scegliere, col nome usato nelle preferenze. Valgono per ogni colore.
pub const SFONDI: [(Segno, &str); 9] = [
    (Segno::Puntini, "Dots"), (Segno::Onde, "Waves"), (Segno::Cristalli, "Crystals"), (Segno::Seta, "Silk"), (Segno::Pieghe, "Folds"), (Segno::Stelle, "Stars"), (Segno::Petali, "Petals"), (Segno::Niente, "None"), (Segno::Immagine, "Image"),
];

/// Una macchia di luce: centro e raggi in frazioni della finestra.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aura {
    pub x: f32,
    pub y: f32,
    pub rx: f32,
    pub ry: f32,
    pub c: Colore,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tema {
    pub edizione: &'static str,
    pub scuro: bool,
    pub sfondo: Colore,
    pub superficie: Colore,
    pub attiva: Colore,
    pub testo: Colore,
    pub secondario: Colore,
    pub bordo: Colore,
    pub accento: Colore,
    pub su_accento: Colore,
    pub ombra: Colore,
    pub errore: Colore,
    pub ambra: Colore,
    /// Una cosa fatta, che non chiede più nulla.
    pub verde: Colore,
    pub aure: [Aura; 3],
    pub segno: Segno,
}

const fn tinta(v: u32, a: f32) -> Colore {
    let Colore([r, g, b, _]) = Colore::hex(v);
    Colore([r, g, b, a])
}
const fn aura(x: f32, y: f32, rx: f32, ry: f32, c: u32, a: f32) -> Aura {
    Aura { x, y, rx, ry, c: tinta(c, a) }
}

const fn tema(edizione: &'static str, scuro: bool, c: [u32; 8], aure: [Aura; 3], segno: Segno) -> Tema {
    Tema {
        edizione,
        scuro,
        sfondo: Colore::hex(c[0]),
        superficie: Colore::hex(c[1]),
        attiva: Colore::hex(c[2]),
        testo: Colore::hex(c[3]),
        secondario: Colore::hex(c[4]),
        bordo: Colore::hex(c[5]),
        accento: Colore::hex(c[6]),
        su_accento: Colore::hex(c[7]),
        ombra: if scuro { tinta(0x000000, 0.5) } else { tinta(c[3], 0.22) },
        errore: Colore::hex(if scuro { 0xff7c8a } else { 0xa51a35 }),
        ambra: Colore::hex(if scuro { 0xf2b84b } else { 0x5f3900 }),
        verde: Colore::hex(if scuro { 0x6fdca4 } else { 0x0f5434 }),
        aure,
        segno,
    }
}

/// Gli stili, e per ultimo quello che ognuno si fa da sé.
pub const EDIZIONI: [&str; 10] = ["Carbon", "Oled", "Ice", "BlackIce", "Rose", "Cherry", "Emerald", "Sunset", "Midas", "Custom"];

/// Come si chiama uno stile, da scuro e da chiaro: sono due atmosfere diverse, e ognuna ha il suo nome.
/// Nelle preferenze resta scritto il nome di `EDIZIONI`, così chi aggiorna ritrova la sua scelta.
pub fn nomi(edizione: &str) -> Option<[&'static str; 2]> {
    Some(match edizione {
        "Carbon" => ["Carbon", "Titanium"],
        "Oled" => ["OLED", "Porcelain"],
        "Ice" => ["Midnight", "Ice"],
        "BlackIce" => ["Black Ice", "Glacier"],
        "Rose" => ["Crimson", "Rose"],
        "Cherry" => ["Cherry", "Sakura"],
        "Emerald" => ["Emerald", "Jade"],
        "Sunset" => ["Sunset", "Sunrise"],
        "Midas" => ["Midas", "Champagne"],
        _ => return None,
    })
}

/// Ogni edizione, prima scura e poi chiara.
pub const TEMI: [Tema; 18] = [
    tema("Carbon", true, [0x0e1012, 0x1a1d20, 0x2a2f34, 0xf3f5f6, 0xb0b7bd, 0x8b949c, 0xf1f3f4, 0x111315],
        [aura(0.12, 0.0, 0.55, 0.7, 0x5b6b7a, 0.42), aura(0.95, 0.9, 0.5, 0.65, 0x4a525c, 0.5), aura(0.6, 0.35, 0.3, 0.4, 0x2c333a, 0.5)], Segno::Puntini),
    tema("Carbon", false, [0xe6e9ec, 0xf8f9fa, 0xd7dce1, 0x14171a, 0x474f56, 0x6a737b, 0x16191c, 0xffffff],
        [aura(0.1, 0.0, 0.5, 0.7, 0xffffff, 0.9), aura(0.95, 0.95, 0.5, 0.6, 0xc3ccd4, 0.8), aura(0.55, 0.4, 0.3, 0.4, 0xffffff, 0.4)], Segno::Puntini),
    // Nero vero: i punti dello schermo che non servono restano spenti. Bianco pieno per ciò che conta.
    tema("Oled", true, [0x000000, 0x0d0d0d, 0x242424, 0xffffff, 0xb8b8b8, 0x858585, 0xffffff, 0x000000],
        [aura(0.5, 0.5, 0.1, 0.1, 0x000000, 0.), aura(0.5, 0.5, 0.1, 0.1, 0x000000, 0.), aura(0.5, 0.5, 0.1, 0.1, 0x000000, 0.)], Segno::Stelle),
    tema("Oled", false, [0xffffff, 0xffffff, 0xe2e2e2, 0x000000, 0x474747, 0x6a6a6a, 0x000000, 0xffffff],
        [aura(0.5, 0.5, 0.1, 0.1, 0xffffff, 0.), aura(0.5, 0.5, 0.1, 0.1, 0xffffff, 0.), aura(0.5, 0.5, 0.1, 0.1, 0xffffff, 0.)], Segno::Stelle),
    tema("Ice", true, [0x050b1d, 0x0f1d3c, 0x1f3763, 0xf0f5ff, 0xb0c2e2, 0x7d97c8, 0x7daaff, 0x061027],
        [aura(0.1, -0.05, 0.6, 0.75, 0x2456c8, 0.5), aura(1.0, 0.95, 0.5, 0.7, 0x1c7fb8, 0.42), aura(0.62, 0.3, 0.28, 0.4, 0x3a5fd0, 0.24)], Segno::Onde),
    tema("Ice", false, [0xdfe9ee, 0xf4f9fb, 0xcadde8, 0x0f2230, 0x364f5e, 0x5d7587, 0x17598f, 0xffffff],
        [aura(0.08, 0.0, 0.55, 0.7, 0xffffff, 0.95), aura(0.98, 0.95, 0.55, 0.65, 0xa9cfe6, 0.85), aura(0.6, 0.3, 0.3, 0.4, 0xd5ecf8, 0.7)], Segno::Onde),
    tema("BlackIce", true, [0x04090d, 0x101e26, 0x1b3d48, 0xeffaff, 0xa6c0cb, 0x6f97a6, 0x80e2eb, 0x04151a],
        [aura(0.06, -0.05, 0.6, 0.65, 0x1f7d96, 0.42), aura(1.0, 1.0, 0.5, 0.6, 0x3fb3c4, 0.3), aura(0.5, 0.45, 0.35, 0.4, 0x0f3a48, 0.5)], Segno::Cristalli),
    tema("BlackIce", false, [0xd4e1e5, 0xeef5f7, 0xb9d6de, 0x0d2630, 0x304c58, 0x55727f, 0x0f5866, 0xffffff],
        [aura(0.05, 0.0, 0.55, 0.65, 0xffffff, 0.9), aura(1.0, 1.0, 0.5, 0.6, 0x8fc6d1, 0.75), aura(0.55, 0.4, 0.35, 0.4, 0xe2f3f7, 0.6)], Segno::Cristalli),
    tema("Rose", true, [0x16090c, 0x2f141b, 0x55232f, 0xfff2f3, 0xdcb8be, 0xb58089, 0xff8fa3, 0x2d060f],
        [aura(0.1, -0.05, 0.6, 0.75, 0xc22f4c, 0.46), aura(1.0, 0.95, 0.5, 0.65, 0xa3283a, 0.5), aura(0.6, 0.3, 0.3, 0.4, 0xe0606f, 0.18)], Segno::Seta),
    tema("Rose", false, [0xf0e4e5, 0xfcf6f6, 0xeccfd2, 0x361b20, 0x67474c, 0x89656a, 0xa82443, 0xffffff],
        [aura(0.08, 0.0, 0.55, 0.7, 0xffffff, 0.95), aura(0.98, 0.95, 0.55, 0.65, 0xf2b0b8, 0.8), aura(0.6, 0.35, 0.3, 0.4, 0xffe7e7, 0.7)], Segno::Seta),
    tema("Cherry", true, [0x140d10, 0x281c21, 0x4a323b, 0xfff4f7, 0xdcc0c9, 0xb08a96, 0xffb4ca, 0x34101e],
        [aura(0.08, -0.05, 0.6, 0.75, 0xd97a97, 0.34), aura(1.0, 0.95, 0.5, 0.65, 0xa85670, 0.36), aura(0.62, 0.3, 0.3, 0.4, 0xffc9d8, 0.1)], Segno::Petali),
    tema("Cherry", false, [0xf6e8ec, 0xfffafb, 0xf2d3dc, 0x3a2029, 0x6b4a55, 0x8d6874, 0xa62f5b, 0xffffff],
        [aura(0.08, 0.0, 0.55, 0.7, 0xffffff, 0.95), aura(0.98, 0.95, 0.55, 0.65, 0xffc4d4, 0.85), aura(0.6, 0.35, 0.3, 0.4, 0xfff0f4, 0.7)], Segno::Petali),
    tema("Emerald", true, [0x04110c, 0x0e2219, 0x1c4031, 0xeffff6, 0xabcdbd, 0x769d8b, 0x62e3a3, 0x042014],
        [aura(0.08, -0.05, 0.6, 0.72, 0x1c9562, 0.42), aura(1.0, 0.98, 0.5, 0.62, 0x1f9f88, 0.36), aura(0.55, 0.4, 0.34, 0.4, 0x0f4a36, 0.45)], Segno::Pieghe),
    tema("Emerald", false, [0xdfece5, 0xf5faf7, 0xc8e1d4, 0x0f2a1e, 0x365847, 0x567866, 0x0e6440, 0xffffff],
        [aura(0.06, 0.0, 0.55, 0.68, 0xffffff, 0.92), aura(1.0, 1.0, 0.52, 0.62, 0x9fd9bd, 0.8), aura(0.56, 0.38, 0.34, 0.4, 0xe4f7ec, 0.65)], Segno::Pieghe),
    tema("Sunset", true, [0x150b06, 0x2b1a10, 0x51311d, 0xfff6ee, 0xdec4b0, 0xb39077, 0xffa860, 0x2c1303],
        [aura(0.1, -0.05, 0.6, 0.72, 0xd45f2a, 0.42), aura(1.0, 0.95, 0.5, 0.65, 0xb23348, 0.4), aura(0.6, 0.3, 0.32, 0.4, 0xf0a244, 0.16)], Segno::Onde),
    tema("Sunset", false, [0xf5e8dd, 0xfdf8f3, 0xefd6c2, 0x352015, 0x674a39, 0x896a57, 0x98400c, 0xffffff],
        [aura(0.08, 0.0, 0.55, 0.7, 0xffffff, 0.92), aura(0.98, 0.95, 0.55, 0.65, 0xffbf97, 0.82), aura(0.6, 0.35, 0.3, 0.4, 0xffeeda, 0.7)], Segno::Onde),
    // Nero caldo e oro champagne: l'oro sta solo in ciò che conta, il resto lo riflette appena.
    tema("Midas", true, [0x0c0a06, 0x1c1910, 0x373120, 0xfdf8ea, 0xcdc3a8, 0x9d9272, 0xecc979, 0x231a04],
        [aura(0.1, -0.05, 0.55, 0.7, 0xa8842f, 0.34), aura(1.0, 0.95, 0.48, 0.62, 0x7d5f1e, 0.4), aura(0.6, 0.32, 0.3, 0.38, 0xe7cf8f, 0.09)], Segno::Seta),
    tema("Midas", false, [0xf0ebdd, 0xfcfaf3, 0xe6dcc0, 0x2a2412, 0x584e34, 0x7b6f50, 0x765610, 0xffffff],
        [aura(0.08, 0.0, 0.55, 0.7, 0xffffff, 0.95), aura(0.98, 0.95, 0.55, 0.65, 0xe6cd8c, 0.75), aura(0.6, 0.35, 0.3, 0.4, 0xfbf3dc, 0.7)], Segno::Seta),
];

/// Colore percepito: luminosità, intensità e tinta in gradi. Se lo schermo non lo sa mostrare si
/// abbassa l'intensità, mai la luminosità, così i contrasti restano quelli calcolati.
pub fn percepito(l: f32, c: f32, h: f32) -> Colore {
    let (sn, cs) = h.to_radians().sin_cos();
    let lineare = |c: f32| {
        let (a, b) = (c * cs, c * sn);
        let m = [l + 0.396_337_78 * a + 0.215_803_76 * b, l - 0.105_561_346 * a - 0.063_854_17 * b, l - 0.089_484_18 * a - 1.291_485_5 * b].map(|v| v * v * v);
        [4.076_741_7 * m[0] - 3.307_711_6 * m[1] + 0.230_969_94 * m[2], -1.268_438 * m[0] + 2.609_757_4 * m[1] - 0.341_319_4 * m[2], -0.004_196_086 * m[0] - 0.703_418_6 * m[1] + 1.707_614_7 * m[2]]
    };
    let sta = |v: [f32; 3]| v.iter().all(|x| (-0.0005..=1.0005).contains(x));
    let mut v = lineare(c);
    if !sta(v) {
        let (mut basso, mut alto) = (0., c);
        for _ in 0..12 {
            let meta = (basso + alto) / 2.;
            if sta(lineare(meta)) { basso = meta } else { alto = meta }
        }
        v = lineare(basso);
    }
    let s = v.map(|x| {
        let x = x.clamp(0., 1.);
        if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1. / 2.4) - 0.055 }
    });
    Colore([s[0], s[1], s[2], 1.])
}

/// La tinta percepita, in gradi, di un colore pieno della ruota: 0 è il rosso puro, 120 il verde.
fn percepita(tinta: f32) -> f32 {
    let l = Colore::hex(crate::tavolozza::da_hsv([tinta / 360., 1., 1.])).0.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let m = [0.412_221_46 * l[0] + 0.536_332_55 * l[1] + 0.051_445_995 * l[2], 0.211_903_5 * l[0] + 0.680_699_5 * l[1] + 0.107_396_96 * l[2], 0.088_302_46 * l[0] + 0.281_718_85 * l[1] + 0.629_978_7 * l[2]].map(f32::cbrt);
    let (a, b) = (1.977_998_5 * m[0] - 2.428_592_2 * m[1] + 0.450_593_7 * m[2], 0.025_904_037 * m[0] + 0.782_771_77 * m[1] - 0.808_675_77 * m[2]);
    b.atan2(a).to_degrees().rem_euclid(360.)
}
/// Il contrario, per chi aveva scelto le tinte con la scala di prima.
pub fn tinta_piena(vecchia: u16) -> u16 {
    let q = f32::from(vecchia);
    (0..360u16).min_by(|a, b| {
        let d = |t: u16| { let d = (percepita(t.into()) - q).rem_euclid(360.); d.min(360. - d) };
        d(*a).total_cmp(&d(*b))
    }).unwrap_or(0)
}
/// Il colore pieno scelto, ritoccato verso `meta` solo quanto serve per leggerci sopra e accanto.
fn accento_puro(tinta: f32, forza: f32, meta: Colore, su: Colore, fondo: Colore) -> Colore {
    let puro = Colore::hex(crate::tavolozza::da_hsv([tinta / 360., forza.powf(0.7), 1.]));
    (0..=50).map(|i| puro.verso(meta, i as f32 / 50.)).find(|c| c.contrasto(fondo) >= 3.05 && c.contrasto(su) >= 4.6).unwrap_or(meta)
}

/// Lo stile personale: due tinte e quanto sono intense. Tutto il resto si calcola.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Misura {
    pub tinta: u16,
    pub seconda: u16,
    pub forza: u8,
}

impl Tema {
    pub fn icona(&self) -> crate::disegno::Icona {
        icona_di(self.edizione)
    }
}
/// Le icone fra cui scegliere per lo stile personale: quelle degli stili, più qualcuna in più.
pub const ICONE_MIE: [(&str, crate::disegno::Icona); 14] = {
    use crate::disegno::Icona::*;
    [("Palette", Tavolozza), ("Star", Stella), ("Heart", Cuore), ("Moon", Luna), ("Crown", Corona), ("Flame", Fiamma), ("Aim", Mirino), ("Bolt", Fulmine),
     ("Carbon", EdCarbon), ("Ice", EdIce), ("BlackIce", EdBlackIce), ("Rose", EdRose), ("Cherry", EdCherry), ("Emerald", EdEmerald)]
};
pub fn icona_mia(nome: &str) -> crate::disegno::Icona {
    ICONE_MIE.iter().find(|i| i.0 == nome).map_or(crate::disegno::Icona::Tavolozza, |i| i.1)
}
pub fn icona_di(edizione: &str) -> crate::disegno::Icona {
    use crate::disegno::Icona::*;
    match edizione {
        "Oled" => EdOled,
        "Ice" => EdIce,
        "BlackIce" => EdBlackIce,
        "Rose" => EdRose,
        "Cherry" => EdCherry,
        "Emerald" => EdEmerald,
        "Sunset" => EdSunset,
        "Midas" => EdMidas,
        "Custom" => Tavolozza,
        _ => EdCarbon,
    }
}

pub fn su_misura(m: Misura, scuro: bool) -> Tema {
    let (h, k) = (percepita(m.tinta.into()), percepita(m.seconda.into()));
    let f = f32::from(m.forza.min(100)) / 100.;
    let c = |l, c, h| percepito(l, c * f, h);
    let mut t = if scuro { TEMI[0] } else { TEMI[1] };
    t.edizione = "Custom";
    t.segno = Segno::Stelle;
    let a = |x, y, rx, ry, q: Colore, v| Aura { x, y, rx, ry, c: q.alfa(v) };
    if scuro {
        (t.sfondo, t.superficie, t.attiva) = (c(0.145, 0.035, h), c(0.225, 0.05, h), c(0.345, 0.075, h));
        (t.testo, t.secondario, t.bordo) = (c(0.975, 0.01, h), c(0.82, 0.045, h), c(0.655, 0.06, h));
        t.su_accento = c(0.17, 0.04, h);
        t.accento = accento_puro(m.tinta.into(), f, Colore::hex(0xffffff), t.su_accento, t.attiva);
        t.aure = [a(0.1, -0.05, 0.6, 0.74, c(0.52, 0.19, h), 0.46), a(1., 0.95, 0.52, 0.66, c(0.52, 0.18, k), 0.44), a(0.6, 0.3, 0.32, 0.4, c(0.62, 0.15, k), 0.16)];
    } else {
        (t.sfondo, t.superficie, t.attiva) = (c(0.93, 0.025, h), c(0.985, 0.008, h), c(0.885, 0.05, h));
        (t.testo, t.secondario, t.bordo) = (c(0.25, 0.04, h), c(0.435, 0.05, h), c(0.55, 0.055, h));
        t.su_accento = Colore::hex(0xffffff);
        t.accento = accento_puro(m.tinta.into(), f, Colore::hex(0), t.su_accento, t.attiva);
        t.aure = [a(0.08, 0., 0.55, 0.7, Colore::hex(0xffffff), 0.93), a(0.98, 0.95, 0.55, 0.65, c(0.84, 0.12, k), 0.85), a(0.6, 0.35, 0.3, 0.4, c(0.95, 0.05, k), 0.7)];
    }
    t.ombra = if scuro { Colore::hex(0).alfa(0.5) } else { t.testo.alfa(0.22) };
    t
}

pub fn scegli(edizione: &str, scuro: bool) -> Tema {
    TEMI.into_iter().find(|t| t.edizione == edizione && t.scuro == scuro).unwrap_or(TEMI[usize::from(!scuro)])
}

impl Tema {
    /// Il fondo di ciò che è scelto, abbastanza leggero da lasciare leggibili i testi piccoli.
    pub fn scelto(&self) -> Colore {
        self.accento.alfa(if !self.scuro { 0.12 } else if self.accento.luminanza() > 0.75 { 0.13 } else { 0.18 })
    }
}

/// Contrasto elevato di Windows: i colori scelti dall'utente nel sistema.
pub fn alto_contrasto(sfondo: Colore, testo: Colore, selezione: Colore, su_selezione: Colore, superficie: Colore) -> Tema {
    let nulla = Aura { x: 0., y: 0., rx: 0., ry: 0., c: sfondo.alfa(0.) };
    Tema {
        edizione: "Contrasto",
        scuro: testo.luminanza() > sfondo.luminanza(),
        sfondo,
        superficie,
        attiva: superficie,
        testo,
        secondario: testo,
        bordo: testo,
        accento: selezione,
        su_accento: su_selezione,
        ombra: sfondo.alfa(0.),
        errore: testo,
        ambra: testo,
        verde: testo,
        aure: [nulla; 3],
        segno: Segno::Puntini,
    }
}

/// Colori dei livelli DPI: scelti da Aero, il mouse non li comunica.
pub const LIVELLI: [Colore; 5] = [Colore::hex(0xe5484d), Colore::hex(0x3b82f6), Colore::hex(0x2a9d55), Colore::hex(0xd07412), Colore::hex(0x14a3b8)];

pub const MARGINE: f32 = 24.;

/// Le sole curvature ammesse: superfici, gruppi dentro una superficie, voci di un elenco.
/// Pulsanti, campi e scelte sono sempre capsule, cioè metà della loro altezza.
pub const TONDO: f32 = 26.;
pub const TONDO_GRUPPO: f32 = 16.;
pub const TONDO_VOCE: f32 = 12.;
/// Il raggio di un riquadro dentro un altro: stesso centro, quindi raggio esterno meno il margine fra i due.
/// Lontano dall'angolo il conto darebbe quasi zero: lì si ferma a un minimo.
pub const fn concentrico(esterno: f32, margine: f32) -> f32 {
    let r = esterno - margine;
    if r < 8. { 8. } else { r }
}

/// Quanto cede un oggetto tirato oltre il suo limite: prima quasi segue, poi sempre meno, e non passa mai `d`.
/// È la curva di Apple per lo scorrimento oltre il bordo.
pub fn elastico(oltre: f32, d: f32) -> f32 {
    oltre.signum() * (1. - 1. / (oltre.abs() * 0.55 / d + 1.)) * d
}

/// Un tratto sottile vale un numero intero di punti dello schermo: a 125% uno, a 150% due.
pub fn sottile(spessore: f32, scala: f32) -> f32 {
    (spessore * scala).round().max(1.) / scala
}

/// Gli usi del testo previsti dal progetto: dimensione, interlinea, peso.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stile {
    /// Il nome di Aero da solo, grande: lo usa l'installatore.
    #[allow(dead_code)]
    Insegna,
    Eroe,
    Grande,
    Marchio,
    /// Il nome di un dispositivo nella sua scheda.
    Dispositivo,
    Nome,
    Titolo,
    Testo,
    Secondario,
}

impl Stile {
    pub const fn misure(self) -> (f32, f32, f32) {
        match self {
            Stile::Insegna => (96., 108., 700.),
            Stile::Eroe => (46., 56., 700.),
            Stile::Grande => (34., 42., 600.),
            Stile::Marchio => (25., 28., 700.),
            Stile::Dispositivo => (27., 34., 600.),
            Stile::Nome => (20., 26., 600.),
            Stile::Titolo => (16., 22., 600.),
            Stile::Testo => (14., 20., 450.),
            Stile::Secondario => (13., 17., 450.),
        }
    }
    pub const fn riga(self) -> f32 {
        self.misure().1
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn l_elastico_cede_sempre_meno() {
        assert_eq!(elastico(0., 18.), 0.);
        let v: Vec<f32> = (0..200).map(|i| elastico(i as f32 * 5., 18.)).collect();
        assert!(v.windows(3).all(|w| w[1] > w[0] && w[2] - w[1] < w[1] - w[0]) && v[199] < 18.);
        assert_eq!(elastico(-30., 18.), -elastico(30., 18.));
    }
    #[test]
    fn i_tratti_sottili_sono_punti_interi() {
        for (scala, punti) in [(1., 1.), (1.25, 1.), (1.5, 2.), (1.75, 2.), (2., 2.), (3., 3.)] {
            assert!((sottile(1., scala) * scala - punti).abs() < 1e-4, "{scala}");
        }
        assert_eq!(sottile(0.2, 1.), 1., "mai meno di un punto");
    }
    #[test]
    fn contrasti_di_ogni_edizione() {
        let mut v = vec![];
        let misure = (0..12).flat_map(|i| [0u8, 45, 100].map(|f| Misura { tinta: i * 30, seconda: (i * 30 + 140) % 360, forza: f })).flat_map(|m| [su_misura(m, true), su_misura(m, false)]);
        for t in TEMI.into_iter().chain(misure) {
            let chi = format!("{} {}", t.edizione, if t.scuro { "scuro" } else { "chiaro" });
            for (dove, fondo) in [("sfondo", t.sfondo), ("superficie", t.superficie), ("attiva", t.attiva)] {
                for (nome, c, minimo) in [("testo", t.testo, 4.5), ("secondario", t.secondario, 4.5), ("errore", t.errore, 4.5), ("ambra", t.ambra, 4.5), ("verde", t.verde, 4.5), ("bordo", t.bordo, 3.), ("accento", t.accento, 3.)] {
                    let q = c.contrasto(fondo);
                    if q < minimo {
                        v.push(format!("{chi}: {nome} su {dove} {q:.2}"));
                    }
                }
            }
            if t.su_accento.contrasto(t.accento) < 4.5 {
                v.push(format!("{chi}: testo su accento"));
            }
        }
        assert!(v.is_empty(), "{}", v.join("\n"));
    }
    #[test]
    fn il_rosso_scelto_e_rosso_vero() {
        for (tinta, quale) in [(0u16, 0usize), (120, 1)] {
            let c = su_misura(Misura { tinta, seconda: 0, forza: 100 }, true).accento.0;
            assert!(c[quale] > 0.99 && (0..3).filter(|i| *i != quale).all(|i| c[i] < 0.2), "{tinta}: {c:?}");
        }
        // Le tinte già scelte con la scala di prima restano quelle che si vedevano.
        for h in (0..360).step_by(15) {
            let d = (percepita(tinta_piena(h).into()) - f32::from(h)).rem_euclid(360.);
            assert!(d.min(360. - d) < 4., "{h}: {d}");
        }
    }
    #[test]
    fn ogni_edizione_in_due_modi() {
        for e in EDIZIONI.into_iter().filter(|e| *e != "Custom") {
            assert!(scegli(e, true).scuro && !scegli(e, false).scuro);
            assert_eq!((scegli(e, true).edizione, scegli(e, false).edizione), (e, e));
        }
        // Un'edizione che non esiste più, come Violet, torna a quella neutra.
        assert_eq!(scegli("Violet", true).edizione, "Carbon");
    }
}
