//! Profili nella memoria integrata: settori da 255 byte con controllo di integrità.
//! Si cambiano solo i byte necessari, tutto il resto del settore resta com'è.

pub const MISURA: usize = 255;

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub settore: u8,
    pub abilitato: bool,
    pub nome: String,
    pub frequenza: u8,
    pub frequenza_cavo: u8,
    pub predefinito: u8,
    pub cambio: u8,
    pub x: [u16; 5],
    pub y: [u16; 5],
    pub lod: [u8; 5],
    pub grezzo: Vec<u8>,
}

/// Ciò che l'utente può cambiare in un profilo. Un livello a 0 non è usato.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Valori {
    pub livelli: [u16; 5],
    pub predefinito: u8,
    pub frequenza: u8,
    /// Con il cavo collegato il mouse usa un valore a parte.
    pub cavo: u8,
    pub lod: u8,
}

impl Valori {
    pub fn quanti(&self) -> usize {
        self.livelli.iter().filter(|&&v| v != 0).count()
    }
}

impl Slot {
    pub fn valori(&self) -> Valori {
        Valori { livelli: self.x, predefinito: self.predefinito, frequenza: self.frequenza, cavo: self.frequenza_cavo, lod: self.lod[self.predefinito as usize] }
    }
}

pub fn crc(byte: &[u8]) -> u16 {
    byte.iter().fold(0xffff, |mut c, &b| {
        c ^= u16::from(b) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 };
        }
        c
    })
}

pub fn controlla(b: &[u8]) -> Result<(), String> {
    if b.len() != MISURA || crc(&b[..253]).to_be_bytes() != b[253..] {
        return Err("integrita".into());
    }
    Ok(())
}

fn sigilla(b: &mut [u8]) {
    let c = crc(&b[..253]).to_be_bytes();
    b[253..].copy_from_slice(&c);
}

pub fn decodifica(settore: u8, abilitato: bool, b: Vec<u8>) -> Result<Slot, String> {
    controlla(&b)?;
    let (mut x, mut y, mut lod) = ([0; 5], [0; 5], [0; 5]);
    for i in 0..5 {
        let p = 4 + 5 * i;
        x[i] = u16::from_le_bytes([b[p], b[p + 1]]);
        y[i] = u16::from_le_bytes([b[p + 2], b[p + 3]]);
        lod[i] = b[p + 4];
    }
    let d = b[2] as usize;
    if b[0] > 6 || b[1] > 6 || d > 4 || b[3] > 4 || x[d] == 0 || !(1..=3).contains(&lod[d]) {
        return Err("struttura".into());
    }
    let unita: Vec<u16> = b[160..208].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let nome = String::from_utf16_lossy(&unita).trim_end_matches(['\0', '\u{ffff}']).to_owned();
    Ok(Slot { settore, abilitato, nome: nome.trim().into(), frequenza: b[0], frequenza_cavo: b[1], predefinito: b[2], cambio: b[3], x, y, lod, grezzo: b })
}

/// Il settore con i nuovi valori. Identico all'originale se non cambia nulla.
pub fn modifica(s: &Slot, v: &Valori) -> Result<Vec<u8>, String> {
    controlla(&s.grezzo)?;
    let d = v.predefinito as usize;
    let usati = v.quanti();
    if d > 4 || v.livelli[d] < 1 || v.frequenza > 6 || v.cavo > 6 || !(1..=3).contains(&v.lod) || v.livelli.iter().any(|&l| l != 0 && l < 100) {
        return Err("valori".into());
    }
    // Il mouse scorre i livelli in ordine: quelli usati stanno in testa, senza buchi.
    if v.livelli != s.x && v.livelli[..usati].contains(&0) {
        return Err("valori".into());
    }
    let mut b = s.grezzo.clone();
    let lod_nuovo = v.lod != s.lod[s.predefinito as usize];
    (b[0], b[1], b[2]) = (v.frequenza, v.cavo, v.predefinito);
    for i in 0..5 {
        let p = 4 + 5 * i;
        let dpi = v.livelli[i];
        if dpi != s.x[i] || (i == d && s.y[i] != dpi) {
            b[p..p + 2].copy_from_slice(&dpi.to_le_bytes());
            b[p + 2..p + 4].copy_from_slice(&dpi.to_le_bytes());
        }
        if dpi != 0 && (lod_nuovo || i == d || s.x[i] == 0) {
            b[p + 4] = v.lod;
        }
    }
    // Il cambio temporaneo non può puntare a un livello appena tolto.
    let c = s.cambio as usize;
    if s.x[c] != 0 && v.livelli[c] == 0 {
        b[3] = v.predefinito;
    }
    if b[..253] == s.grezzo[..253] {
        return Ok(b);
    }
    let n = u16::from_le_bytes([b[35], b[36]]);
    let n = if n == 65535 { 1 } else { (n + 1).min(65534) };
    b[35..37].copy_from_slice(&n.to_le_bytes());
    sigilla(&mut b);
    Ok(b)
}

#[cfg(test)]
pub mod prove {
    use super::*;

    /// Un settore come quello del Superlight 2: cinque livelli, byte sconosciuti riempiti.
    pub fn settore(livelli: [u16; 5], predefinito: u8, frequenza: u8, nome: &str) -> Vec<u8> {
        let mut b: Vec<u8> = (0..255u16).map(|i| (i * 7 + 3) as u8).collect();
        b[..4].copy_from_slice(&[frequenza, 3, predefinito, 0]);
        for (i, l) in livelli.iter().enumerate() {
            let p = 4 + 5 * i;
            b[p..p + 2].copy_from_slice(&l.to_le_bytes());
            b[p + 2..p + 4].copy_from_slice(&l.to_le_bytes());
            b[p + 4] = 2;
        }
        b[35..37].copy_from_slice(&5u16.to_le_bytes());
        b[160..208].fill(0);
        for (i, u) in nome.encode_utf16().enumerate() {
            b[160 + 2 * i..162 + 2 * i].copy_from_slice(&u.to_le_bytes());
        }
        sigilla(&mut b);
        b
    }
    fn slot() -> Slot {
        decodifica(1, true, settore([800, 1200, 1600, 2400, 3200], 0, 3, "Profilo 1")).unwrap()
    }

    #[test]
    fn crc_noto_e_decodifica() {
        assert_eq!(crc(b"123456789"), 0x29b1);
        let s = slot();
        assert_eq!((s.nome.as_str(), s.x, s.frequenza, s.lod[0]), ("Profilo 1", [800, 1200, 1600, 2400, 3200], 3, 2));
        let mut rotto = s.grezzo.clone();
        rotto[20] ^= 1;
        assert!(decodifica(1, true, rotto).is_err());
    }

    #[test]
    fn senza_modifiche_nessun_byte_cambia() {
        let s = slot();
        assert_eq!(modifica(&s, &s.valori()).unwrap(), s.grezzo);
    }

    #[test]
    fn cambiano_solo_i_byte_previsti() {
        let s = slot();
        let v = Valori { livelli: [800, 1230, 1600, 2400, 3200], predefinito: 1, frequenza: 6, cavo: 2, lod: 1 };
        let b = modifica(&s, &v).unwrap();
        let n = decodifica(1, true, b.clone()).unwrap();
        assert_eq!(n.valori(), v);
        assert_eq!((n.y[1], n.lod, n.grezzo[35]), (1230, [1; 5], 6));
        let permessi = |i: usize| i < 4 || (4..29).contains(&i) || matches!(i, 35 | 36 | 253 | 254);
        assert!((0..255).all(|i| permessi(i) || b[i] == s.grezzo[i]));
    }

    #[test]
    fn un_solo_livello_lascia_intatti_gli_altri() {
        let mut g = settore([800, 1200, 1600, 2400, 3200], 0, 3, "X");
        g[4 + 5 * 3 + 2..4 + 5 * 3 + 4].copy_from_slice(&2000u16.to_le_bytes());
        sigilla(&mut g);
        let s = decodifica(1, true, g).unwrap();
        let n = decodifica(1, true, modifica(&s, &Valori { livelli: [900, 1200, 1600, 2400, 3200], ..s.valori() }).unwrap()).unwrap();
        // L'asse Y diverso di un livello non toccato resta com'era.
        assert_eq!((n.x[3], n.y[3], n.y[0]), (2400, 2000, 900));
    }

    #[test]
    fn togliere_un_livello() {
        let mut g = settore([800, 1200, 1600, 2400, 3200], 0, 3, "X");
        g[3] = 4;
        sigilla(&mut g);
        let s = decodifica(1, true, g).unwrap();
        let n = decodifica(1, true, modifica(&s, &Valori { livelli: [800, 1200, 1600, 2400, 0], ..s.valori() }).unwrap()).unwrap();
        assert_eq!((n.x[4], n.y[4], n.lod[4], n.cambio), (0, 0, 2, 0));
        // Niente buchi, niente profilo vuoto, niente predefinito inesistente.
        for l in [[800, 0, 1600, 2400, 3200], [0; 5]] {
            assert!(modifica(&s, &Valori { livelli: l, ..s.valori() }).is_err());
        }
        assert!(modifica(&s, &Valori { livelli: [800, 0, 0, 0, 0], predefinito: 1, ..s.valori() }).is_err());
        for lod in [0, 4] {
            assert!(modifica(&s, &Valori { lod, ..s.valori() }).is_err());
        }
    }

    #[test]
    fn il_profilo_con_un_livello_solo_ne_accetta_un_altro() {
        let s = decodifica(5, true, settore([1230, 0, 0, 0, 0], 0, 5, "default")).unwrap();
        let v = Valori { livelli: [1230, 1600, 0, 0, 0], ..s.valori() };
        let n = decodifica(5, true, modifica(&s, &v).unwrap()).unwrap();
        assert_eq!((n.x, n.y[1], n.lod[1]), ([1230, 1600, 0, 0, 0], 1600, 2));
    }
}
