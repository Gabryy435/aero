//! Impostazioni dell'app, e soltanto dell'app. Come nelle Impostazioni di Apple: a sinistra le
//! voci, a destra gruppi di righe, ogni riga con una frase che la spiega.

use crate::app::{App, Effetto};
use crate::componenti::{Peso, TOCCO};
use crate::disegno::Icona;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{NOMI, con, t};
use crate::preferenze::{LINGUE, MODI, NOME_MASSIMO, Preferenze, TONI};
use crate::tema::{EDIZIONI, SFONDI, Segno, Stile, TONDO, TONDO_GRUPPO, TONDO_VOCE, concentrico};
use crate::ui::*;

/// Le voci stanno in alto, in fila, come le pagine di un dispositivo.
pub const PAGINE: [&str; 4] = ["aspetto", "vetroNome", "generali", "lingua"];
const RIGA: f32 = 64.;

/// I programmi che Aero sa tenere chiusi, con nome e spiegazione della riga.
const PROGRAMMI: [(crate::sistema::Programma, &str, &str); 2] = [(crate::sistema::Programma::Ghub, "bloccaGhub", "bloccaGhubNota"), (crate::sistema::Programma::Armoury, "bloccaArmoury", "bloccaArmouryNota")];
/// I colori che si possono scegliere a mano; il primo lascia dire al mouse.
pub const COLORI_MOUSE: [(&str, &str); 4] = [("", "automatico"), ("black", "c_000000"), ("white", "c_ffffff"), ("magenta", "magenta")];

impl App {
    /// La foto è arrivata: diventa lo sfondo dello stile personale, che è quello in uso.
    pub fn metti_immagine(&mut self, nome: String) {
        self.cambia_pref(|p| {
            p.custom_image = nome;
            p.edition = "Custom".into();
            p.backgrounds.insert("Custom".into(), "Image".into());
        });
    }

    pub fn cambia_pref(&mut self, f: impl FnOnce(&mut Preferenze)) {
        let mut p = self.pref.clone();
        f(&mut p);
        self.effetti.push(Effetto::Preferenze(Box::new(p)));
    }

    pub fn vista_impostazioni(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let r = self.area(l, a);
        let largo = r.l.min(1120.);
        // Il contenuto, che scorre solo se la finestra è piccola.
        let area = rett(((l - largo) / 2.).round(), r.y, largo, r.a);
        self.scorrevole(ui, area, |io, ui, q| match io.pagina_imp {
            0 => io.pagina_aspetto(ui, q),
            1 => io.pagina_vetro(ui, q),
            2 => io.pagina_generali(ui, q),
            _ => io.pagina_lingua(ui, q),
        });
    }

    /// Una pagina più lunga dello spazio scorre; ciò che è scorso via non si vede e non si tocca.
    /// `contenuto` disegna a partire dal rettangolo che riceve e dice dove è arrivato.
    pub fn scorrevole(&mut self, ui: &mut Ui, area: Rett, contenuto: impl FnOnce(&mut Self, &mut Ui, Rett) -> f32) {
        if let Evento::Rotella(d, _) = ui.evento
            && self.menu.is_none()
        {
            self.scorri_pagina -= d * 72.;
            ui.consuma();
        }
        let prima = ui.s.nodi.len();
        // Dove la pagina continua il contenuto svanisce; se ci sta tutta il bordo resta com'è.
        let sfuma = self.massimo_pagina > 0.;
        // In basso invece prosegue sotto la barra fino al bordo della finestra: il vetro ha qualcosa da piegare.
        let fondo = if sfuma { ui.t.misure().1 } else { area.basso() + 4. };
        let taglio = rett(area.x - 8., area.y - 4., area.l + 32., fondo - area.y + 4.);
        if sfuma {
            ui.t.ritaglia_sfumato(taglio, (self.scorri_pagina / 24.).clamp(0., 1.), 0.);
        } else {
            ui.t.ritaglia(taglio);
        }
        let q = rett(area.x, area.y - self.scorri_pagina, area.l, 0.);
        let fine = contenuto(self, ui, q);
        if sfuma { ui.t.fine_ritaglio_sfumato() } else { ui.t.fine_ritaglio() }
        let tot = fine - q.y;
        let massimo = (tot - area.a).max(0.);
        if (massimo > 0.) != sfuma {
            ui.s.ridisegna = true;
        }
        self.massimo_pagina = massimo;
        let mut scorri = self.scorri_pagina.clamp(0., massimo);
        if ui.s.fuoco_visibile
            && let Some(n) = ui.s.fuoco.and_then(|f| ui.s.nodi[prima..].iter().find(|n| n.id == f))
        {
            if n.r.y < area.y + 8. {
                scorri -= area.y + 8. - n.r.y;
            } else if n.r.basso() > area.basso() - 8. {
                scorri += n.r.basso() - area.basso() + 8.;
            }
        }
        scorri = scorri.clamp(0., massimo);
        // Ciò che è scorso via non si può cliccare per sbaglio.
        for n in &mut ui.s.nodi[prima..] {
            let (su, giu) = (n.r.y.max(area.y - 4.), n.r.basso().min(fondo));
            if giu - su < n.r.a.min(32.) {
                n.r.y = -9999.;
            } else {
                (n.r.y, n.r.a) = (su, giu - su);
            }
        }
        if scorri != self.scorri_pagina {
            self.scorri_pagina = scorri;
            ui.s.ridisegna = true;
        }
        if massimo > 0. {
            let h = (area.a * area.a / tot).max(32.);
            ui.t.riempi(rett(area.destra() + 8., area.y + (area.a - h) * self.scorri_pagina / massimo, 4., h), 2., ui.velina(0.3));
        }
    }

    fn pagina_aspetto(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        let tema = ui.tema;
        // I contorni restano dentro la parte che si vede, anche quando la pagina scorre.
        let (l, a) = ui.t.misure();
        let vista = self.area(l, a);
        let dove = rett(x.x - 8., vista.y - 4., x.l + 16., if self.massimo_pagina > 0. { a - vista.y + 4. } else { vista.a + 8. });
        // Lo stile e, sotto, lo sfondo di quello scelto: due scelte separate nello stesso riquadro.
        let mio = self.pref.edition == "Custom";
        let ht = if mio { 66. } else { 0. };
        let ht = ui.sposta(id("tinte aperte"), ht, 260.);
        // Con le tinte aperte le anteprime si abbassano quanto serve: la pagina resta intera, senza scorrere.
        let (hc, hs) = (120. - 23. * ht / 66., 78f32);
        let testa = if mio { 16. } else { 36. };
        // Il riquadro dello sfondo dista 12 da tre lati: solo così il suo angolo è concentrico a quello del pannello.
        let r = rett(x.x, x.y, x.l, 46. + 2. * hc + 12. + 14. + testa + ht + hs + 18.);
        let q = ui.pannello(r, t("stile"));
        let y = r.y + 48.;
        let lc = (q.l - 48.) / 5.;
        let posto = |i: usize| rett(q.x + (i % 5) as f32 * (lc + 12.), y + (i / 5) as f32 * (hc + 12.), lc, hc);
        for (i, e) in EDIZIONI.iter().enumerate() {
            self.anteprima(ui, posto(i), i, e);
        }
        let scelta = EDIZIONI.iter().position(|e| *e == self.pref.edition).unwrap_or(0);
        self.contorno(ui, "anello stile", Self::riquadro(posto(scelta)), TONDO_GRUPPO, dove);

        let ys = y + 2. * hc + 12. + 12.;
        let g = rett(q.x - 12., ys, q.l + 24., testa + ht + hs + 6.);
        ui.t.lastrina(g, concentrico(TONDO, 12.), &tema);
        if !mio {
            ui.testo(q.x + 4., ys + 11., &con("sfondoPer", self.pref.nome_edizione(&self.pref.edition, self.scuro)), Stile::Secondario, tema.testo, Allinea::Inizio);
        }
        let mut yt = ys + testa;
        if ht > 30. {
            let ln = ((q.l - 8.) * 0.25).min(230.);
            self.nome_stile(ui, rett(q.x + 4., yt - 4., ln, 58.));
            self.tinte(ui, rett(q.x + 28. + ln, yt - 4., q.l - 32. - ln, 58.));
        }
        yt += ht;
        // La foto propria c'è solo nello stile personale.
        let n = SFONDI.len() - usize::from(!mio);
        let ls = (q.l - (n as f32 - 1.) * 10.) / n as f32;
        let ora = self.pref.sfondo(&self.pref.edition);
        let casella = |i: usize| rett(q.x + i as f32 * (ls + 10.), yt, ls, hs - 4.);
        for (i, (segno, chiave)) in SFONDI.iter().enumerate().take(n) {
            let c = casella(i);
            let (k, qui) = (idn("sfondo", i), ora == *segno);
            // La casella della foto: vuota la chiede, già in uso la cambia.
            let foto = *segno == Segno::Immagine;
            let vuota = foto && !ui.t.ha_immagine();
            let nome = if foto && qui && !vuota { t("cambiaImmagine") } else { t(&format!("s_{chiave}")) };
            let e = ui.tocca(k, c, Ruolo::Radio, nome, Extra { scelto: Some(qui), ..Default::default() });
            let caldo = ui.anima(k ^ 1, if e.sopra { 1. } else { 0. }, TOCCO);
            let su = ui.anima(k ^ 2, if qui { 1. } else { 0. }, 200.);
            let d = rett(c.x + 3., c.y + 3., c.l - 6., c.a - 28.);
            let mut v = tema;
            v.segno = *segno;
            ui.t.quadro(d, TONDO_VOCE, &v);
            if foto {
                // Con la foto già scelta l'icona torna solo passandoci sopra: vuol dire che si può cambiare.
                let vedo = if vuota { 0.75 + 0.25 * caldo } else { caldo };
                ui.t.riempi(d, TONDO_VOCE, tema.sfondo.alfa(if vuota { 0. } else { 0.45 * caldo }));
                ui.t.icona(Icona::Immagine, d.cx() - 10., d.cy() - 10., tema.testo.alfa(vedo));
            }
            ui.t.bordo(d, TONDO_VOCE, 1., ui.velina(0.12 + 0.25 * caldo));
            let p = ui.t.impagina(nome, Stile::Secondario, Some(c.l), 1);
            ui.t.disegna(&p, c.cx() - p.l.min(c.l) / 2., c.basso() - 18., tema.secondario.verso(tema.testo, su.max(caldo)));
            ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
            ui.anello(k, d, TONDO_VOCE);
            let nuovo = ui.frecce_griglia(k, i, n, n);
            if let Some(j) = nuovo {
                ui.s.fuoco = Some(idn("sfondo", j));
            }
            if foto && e.clic && (vuota || qui) {
                self.effetti.push(Effetto::Immagine);
                continue;
            }
            // Con le frecce sulla casella vuota ci si ferma soltanto: la finestra dei file si apre con Invio.
            if let Some(j) = nuovo.filter(|j| SFONDI[*j].0 != Segno::Immagine || ui.t.ha_immagine()).or((e.clic && !qui).then_some(i)) {
                let suo = self.pref.edizione(&self.pref.edition, true).segno == SFONDI[j].0;
                self.cambia_pref(|p| {
                    // Lo sfondo originale non si scrive: così resta quello dello stile.
                    if suo { p.backgrounds.remove(&p.edition) } else { p.backgrounds.insert(p.edition.clone(), SFONDI[j].1.into()) };
                });
            }
        }
        let qui = casella(SFONDI.iter().position(|s| s.0 == ora).unwrap_or(0));
        self.contorno(ui, "anello sfondo", rett(qui.x, qui.y, qui.l, qui.a - 22.), TONDO_VOCE + 3., dove);

        // Luce e movimento.
        // Affiancate, così tutta la pagina si vede senza scorrere; una sotto l'altra se è stretta.
        let largo = x.l >= 940.;
        let r = rett(x.x, r.basso() + 12., x.l, if largo { 68. } else { 2. * 58. + 10. });
        ui.t.lastra(r, TONDO, &tema);
        let tutta = rett(r.x + 24., r.y + 5., r.l - 48., 58.);
        let q = if largo { rett(tutta.x, tutta.y, tutta.l * 0.52, 58.) } else { tutta };
        let voci: Vec<String> = MODI.iter().map(|m| t(&format!("m_{m}")).into()).collect();
        let lm = ui.larghezza_segmenti(&voci, 40.);
        ui.etichetta(rett(q.x, q.y, q.l - lm - 16., q.a), t("modalita"), t("modalitaNota"), 1.);
        if let Some(i) = ui.segmenti(id("modalita"), rett(q.destra() - lm, q.cy() - 20., lm, 40.), &voci, MODI.iter().position(|m| *m == self.pref.mode), t("modalita"), false) {
            self.cambia_pref(|p| p.mode = MODI[i].into());
        }
        let q = if largo {
            ui.t.linea((q.destra() + 24., q.y + 12.), (q.destra() + 24., q.basso() - 12.), 1., ui.velina(0.12));
            rett(q.destra() + 48., q.y, tutta.destra() - q.destra() - 48., q.a)
        } else {
            ui.filo(q.x, q.basso(), q.l);
            q.sposta(0., q.a)
        };
        if ui.riga_interruttore(id("movimento"), q, t("movimento"), t("movimentoNota"), self.pref.moving_background, ui.s.riduci) {
            self.cambia_pref(|p| p.moving_background ^= true);
        }
        // Che aspetto hanno mouse e tastiera, e il layout: due riquadri separati, sulla stessa riga se c'è posto.
        let y = r.basso() + 12.;
        let la = ((x.l - 12.) * 0.58).round();
        let (ra, rb) = if largo { (rett(x.x, y, la, 68.), rett(x.x + la + 12., y, x.l - la - 12., 68.)) } else { (rett(x.x, y, x.l, 68.), rett(x.x, y + 80., x.l, 68.)) };
        ui.t.lastra(ra, TONDO, &tema);
        self.scelta_disegni(ui, rett(ra.x + 24., ra.y + 5., ra.l - 48., 58.), dove);
        ui.t.lastra(rb, TONDO, &tema);
        let q = rett(rb.x + 24., rb.y + 5., rb.l - 48., 58.);
        let lp = ui.larghezza_pulsante(t("personalizza"));
        ui.etichetta(rett(q.x, q.y, q.l - lp - 16., q.a), t("layout"), t("layoutBreve"), 1.);
        let b = rett(q.destra() - lp, q.cy() - 20., lp, 40.);
        if ui.pulsante(id("apri layout"), b, t("personalizza"), Peso::Secondario, false) {
            self.apri_pannello_da(ui, crate::app::Pannello::Layout, b);
        }
        // Di solito il mouse dice da solo di che colore è: la scelta si mostra quando non lo dice, o a chi l'ha già fatta.
        let serve = self.mouse().is_some_and(|m| m.modello != "g502" && m.tinta == crate::mouse::Tinta::Ignota) || !self.pref.mouse_color.is_empty();
        if !serve {
            return rb.basso();
        }
        let r = rett(x.x, rb.basso() + 12., x.l, 68.);
        ui.t.lastra(r, TONDO, &tema);
        let q = rett(r.x + 24., r.y + 5., r.l - 48., 58.);
        let voci: Vec<String> = COLORI_MOUSE.iter().map(|c| t(c.1).into()).collect();
        let ls = ui.larghezza_segmenti(&voci, 40.);
        ui.etichetta(rett(q.x, q.y, q.l - ls - 16., q.a), t("coloreMouse"), t("coloreMouseNota"), 1.);
        if let Some(i) = ui.segmenti(id("colore mouse"), rett(q.destra() - ls, q.cy() - 20., ls, 40.), &voci, COLORI_MOUSE.iter().position(|c| c.0 == self.pref.mouse_color), t("coloreMouse"), false) {
            self.cambia_pref(|p| p.mouse_color = COLORI_MOUSE[i].0.into());
        }
        r.basso()
    }

    /// La parte illustrata di una scheda, quella che il contorno abbraccia.
    fn riquadro(r: Rett) -> Rett {
        rett(r.x, r.y, r.l, r.a - 27.)
    }

    /// Il contorno di ciò che è scelto non salta: scivola come una goccia, allungandosi verso la meta.
    fn contorno(&mut self, ui: &mut Ui, nome: &str, meta: Rett, raggio: f32, dove: Rett) {
        let k = id(nome);
        // Relativo alla pagina, così scorrendo o ridimensionando non insegue nulla.
        let (ox, oy) = (dove.x, meta.y);
        let _ = oy;
        let su = self.scorri_pagina;
        let (x, vx) = ui.molla(k ^ 1, meta.cx() - ox, 210., 23.);
        let (y, vy) = ui.molla(k ^ 2, meta.cy() + su, 210., 23.);
        let (l, _) = ui.molla(k ^ 3, meta.l, 260., 26.);
        let (tx, ty) = ((vx.abs() * 0.035).min(34.), (vy.abs() * 0.035).min(22.));
        let r = rett(x + ox - (l + tx - ty * 0.35) / 2., y - su - (meta.a + ty - tx * 0.3) / 2., l + tx - ty * 0.35, meta.a + ty - tx * 0.3);
        self.anelli.push((r, raggio + 2., dove));
    }

    /// Stilizzati o realistici: due miniature col mouse e la tastiera come sarebbero, e il contorno su quella
    /// scelta. Si sceglie guardando; il nome di ciò che è scelto si legge accanto.
    fn scelta_disegni(&mut self, ui: &mut Ui, q: Rett, dove: Rett) {
        use crate::luci::{ALTA, LARGA};
        let tema = ui.tema;
        let lt = (((q.l - 150.) - 10.) / 2.).clamp(96., 176.);
        let posto = |i: usize| rett(q.destra() - (2 - i) as f32 * lt - (1 - i) as f32 * 10., q.cy() - 25., lt, 50.);
        let ora = usize::from(self.pref.real_images);
        let nomi = ["dStilizzati", "dRealistici"];
        ui.etichetta(rett(q.x, q.y, q.l - 2. * lt - 10. - 20., q.a), t("disegni"), t(nomi[ora]), 1.);
        let modello = self.mouse().map_or("superlight2", |m| m.modello);
        // Dentro le miniature la tastiera sta ferma sul suo colore: qui si sceglie l'aspetto, non l'effetto.
        let (vero, luci, anima) = (self.pref.real_images, self.quadro_luci.clone(), self.anima_pagina);
        (self.quadro_luci.effetto, self.foto_piccole) = (0, true);
        let mut scelta = None;
        for (i, nome) in nomi.into_iter().enumerate() {
            let (d, k, qui, nome) = (posto(i), idn("disegni", i), i == ora, t(nome));
            let e = ui.tocca(k, d.stringi(-3.), Ruolo::Radio, nome, Extra { scelto: Some(qui), ..Default::default() });
            let caldo = ui.anima(k ^ 1, f32::from(e.sopra), TOCCO);
            let su = ui.anima(k ^ 2, f32::from(qui), 200.);
            ui.t.lastrina(d, TONDO_VOCE, &tema);
            self.pref.real_images = i == 1;
            let s = (d.a - 10.) / 125.;
            let u = ((d.a - 14.) / ALTA).min((d.l - 63. * s - 34.) / LARGA);
            let x0 = d.cx() - (63. * s + 14. + LARGA * u) / 2.;
            ui.t.dentro(d, TONDO_VOCE);
            self.figura_mouse(ui, modello, x0 + 31.5 * s, d.y + 5., s, [0.; 5], 1.);
            self.tastiera_viva(ui, x0 + 63. * s + 14., d.cy() - ALTA * u / 2., u, false);
            ui.t.fine_velo();
            ui.t.bordo(d, TONDO_VOCE, 1., ui.velina(0.1 + 0.25 * caldo * (1. - su)));
            ui.anello(k, d, TONDO_VOCE);
            ui.suggerisci(k, d, nome, e.sopra && !qui);
            let nuovo = ui.frecce_griglia(k, i, 2, 2);
            if let Some(j) = nuovo {
                ui.s.fuoco = Some(idn("disegni", j));
            }
            if let Some(j) = nuovo.or((e.clic && !qui).then_some(i)) {
                scelta = Some(j == 1);
            }
        }
        (self.pref.real_images, self.quadro_luci, self.anima_pagina, self.foto_piccole) = (vero, luci, anima, false);
        if let Some(v) = scelta {
            self.cambia_pref(|p| p.real_images = v);
        }
        self.contorno(ui, "anello disegni", posto(ora).stringi(-3.), TONDO_VOCE + 3., dove);
    }

    /// Solo lo stile personale ha un nome da scegliere: è quello che si legge in basso a sinistra.
    fn nome_stile(&mut self, ui: &mut Ui, r: Rett) {
        let tema = ui.tema;
        let k = id("nome stile");
        ui.t.testo(t("stileNome"), r.x, r.y, Stile::Secondario, tema.secondario, Allinea::Inizio);
        // A sinistra l'icona dello stile: un tocco e se ne sceglie un'altra.
        let b = rett(r.x - 4., r.y + 20., 34., 34.);
        let kb = id("icona stile");
        let aperto = matches!(self.menu, Some((crate::app::Menu::Icone, _)));
        let e = ui.tocca(kb, b, Ruolo::Pulsante, t("iconaStile"), Extra { aperto: Some(aperto), ..Default::default() });
        let caldo = ui.anima(kb ^ 1, f32::from(e.sopra || aperto), 100.);
        ui.t.riempi(b, 17., ui.velina(0.08 + 0.08 * caldo));
        ui.t.icona(crate::tema::icona_mia(&self.pref.custom_icon), b.cx() - 10., b.cy() - 10., tema.accento);
        ui.anello(kb, b, 17.);
        if e.clic {
            let ora = crate::tema::ICONE_MIE.iter().position(|i| i.0 == self.pref.custom_icon).unwrap_or(0);
            self.apri_menu(ui, crate::app::Menu::Icone, b, Some(idn("icona mia", ora)));
        }
        let c = rett(b.destra() + 8., r.y + 20., r.l - 38., 34.);
        ui.casella(k, c, false);
        let mut nome = self.pref.custom_name.clone();
        let e = ui.campo(k, c, &mut nome, &Campo { nome: t("stileNome"), segnaposto: t("stileMio"), massimo: NOME_MASSIMO, bordo_x: 16., bordo_dx: 12., ..Default::default() });
        // Si salva a ogni lettera: il nome cambia mentre si scrive e chiudendo non si perde.
        if e.cambiato {
            self.pref.custom_name = nome;
            self.cambia_pref(|_| {});
        }
    }

    /// Lo stile personale: due tinte e quanto sono vive. Si vede tutto cambiare mentre si trascina.
    fn tinte(&mut self, ui: &mut Ui, r: Rett) {
        let tema = ui.tema;
        let l = (r.l - 48.) / 3.;
        for i in 0..3 {
            let q = rett(r.x + i as f32 * (l + 24.), r.y, l, r.a);
            let (nome, massimo) = [("tintaPrima", 359.), ("tintaSeconda", 359.), ("tintaForza", 100.)][i];
            let k = idn("tinta", i);
            let v = [f32::from(self.pref.custom_hue), f32::from(self.pref.custom_second_hue), f32::from(self.pref.custom_strength)][i];
            ui.t.testo(t(nome), q.x, q.y, Stile::Secondario, tema.secondario, Allinea::Inizio);
            ui.arcobaleno = i < 2;
            let c = ui.cursore(k, rett(q.x, q.y + 20., l, 32.), t(nome), v / massimo, (v.into(), 0., massimo.into()), None, false);
            ui.arcobaleno = false;
            let nuovo = c.mano.or(c.lascia).map(|v| v * massimo).or(c.valore.map(|v| v as f32)).or((c.passi != 0).then_some(v + 4. * c.passi as f32));
            let Some(n) = nuovo else { continue };
            let n = n.round().clamp(0., massimo) as u16;
            match i {
                0 => self.pref.custom_hue = n,
                1 => self.pref.custom_second_hue = n,
                _ => self.pref.custom_strength = n as u8,
            }
            // Mentre si trascina cambia solo ciò che si vede; si salva al rilascio.
            if c.mano.is_none() {
                self.cambia_pref(|_| {});
            }
        }
    }

    fn pagina_vetro(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        let tema = ui.tema;
        let su = self.pref.transparency;
        let r = rett(x.x, x.y, x.l, 4. * RIGA + 12.);
        ui.t.lastra(r, TONDO, &tema);
        let q = rett(r.x + 24., r.y + 6., r.l - 48., RIGA);
        if ui.riga_interruttore(id("trasparenza"), q, t("vetroNome"), t(if su && self.vetro_no { "trasparenzaNo" } else { "glassNota" }), su, false) {
            self.cambia_pref(Preferenze::commuta_vetro);
        }
        for (i, (k, v)) in [("sfocatura", self.pref.glass_blur), ("opacita", self.pref.glass_opacity)].into_iter().enumerate() {
            let q = q.sposta(0., RIGA * (i + 1) as f32);
            ui.filo(q.x, q.y, q.l);
            let spento = !su || self.vetro_no;
            let mano = match self.mano {
                Some((h, v)) if h == id(k) => Some((v * 100.).round() as u8),
                _ => None,
            };
            let ln = (q.l * 0.42).min(260.);
            ui.etichetta(rett(q.x, q.y, ln, RIGA), t(k), t(&format!("{k}Nota")), if spento { 0.5 } else { 1. });
            ui.t.testo(&format!("{}%", mano.unwrap_or(v)), q.destra(), q.cy() - 10., Stile::Testo, tema.secondario.alfa(if spento { 0.5 } else { 1. }), Allinea::Fine);
            let c = ui.cursore(id(k), rett(q.x + ln + 32., q.cy() - 16., q.l - ln - 32. - 64., 32.), t(k), f32::from(v) / 100., (v.into(), 0., 100.), None, spento);
            if let Some(m) = c.mano {
                // Il vetro cambia mentre si trascina; si salva al rilascio.
                self.mano = Some((id(k), m));
                let n = (m * 100.).round() as u8;
                if i == 0 { self.pref_viva.0 = n } else { self.pref_viva.1 = n }
            }
            let nuovo = c.lascia.map(|v| (v * 100.).round() as i32).or(c.valore.map(|v| v as i32)).or((c.passi != 0).then_some(i32::from(v) + c.passi * 5));
            if let Some(n) = nuovo {
                self.mano = None;
                let n = n.clamp(0, 100) as u8;
                self.cambia_pref(|p| if i == 0 { p.glass_blur = n } else { p.glass_opacity = n });
            }
        }
        // Vetro chiaro o vetro scuro, a parte dal tema.
        {
            let q = q.sposta(0., RIGA * 3.);
            ui.filo(q.x, q.y, q.l);
            let spento = !su || self.vetro_no;
            let voci: Vec<String> = TONI.iter().map(|v| t(&format!("vt_{v}")).into()).collect();
            let ls = ui.larghezza_segmenti(&voci, 40.).min(q.l * 0.6);
            ui.etichetta(rett(q.x, q.y, q.l - ls - 16., RIGA), t("vetroTono"), t("vetroTonoNota"), if spento { 0.5 } else { 1. });
            if let Some(i) = ui.segmenti(id("vetroTono"), rett(q.destra() - ls, q.cy() - 20., ls, 40.), &voci, Some(usize::from(self.pref.tono_vetro())), t("vetroTono"), spento) {
                self.cambia_pref(|p| p.glass_tone = TONI[i].into());
            }
        }
        // Cosa è di vetro: ogni parte si accende e si spegne da sola. Su due colonne, se c'è posto.
        let y = r.basso() + 24.;
        ui.testo(x.x + 24., y, t("vetroDove"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        // Nove regolazioni: chi si è perso torna al vetro di partenza, e può ripensarci.
        let (base, p) = (Preferenze::default(), self.pref.clone());
        let suo = (base.glass_blur, base.glass_opacity, base.glass_tone, base.glass_off);
        let ora = (p.glass_blur, p.glass_opacity, p.glass_tone, p.glass_off);
        if suo != ora && !self.vetro_no {
            let lp = ui.larghezza_alto(t("layoutBase"), 32.);
            if ui.pulsante(id("vetro base"), rett(x.destra() - lp, y - 14., lp, 32.), t("layoutBase"), Peso::Secondario, false) {
                self.pref_viva = (suo.0, suo.1);
                self.cambia_pref(|p| (p.glass_blur, p.glass_opacity, p.glass_tone, p.glass_off) = suo);
                self.togli(ui, crate::comandi::Tolto::Vetro(ora.0, ora.1, ora.2, ora.3));
            }
        }
        let parti = crate::gfx::VETRI;
        let colonne = if x.l >= 900. { 2 } else { 1 };
        let righe = parti.len().div_ceil(colonne);
        let r = rett(x.x, y + 24., x.l, righe as f32 * RIGA + 12.);
        ui.t.lastra(r, TONDO, &tema);
        let lc = (r.l - 48. - (colonne as f32 - 1.) * 48.) / colonne as f32;
        // Con tutto spento ogni parte si può riaccendere da qui, e il generale la segue.
        let tutte_spente = self.pref.niente_vetro();
        for (i, k) in parti.iter().enumerate() {
            let (c, riga) = (i / righe, i % righe);
            let q = rett(r.x + 24. + c as f32 * (lc + 48.), r.y + 6. + riga as f32 * RIGA, lc, RIGA);
            if riga > 0 {
                ui.filo(q.x, q.y, q.l);
            }
            if c > 0 && riga == 0 {
                ui.t.linea((q.x - 24., r.y + 18.), (q.x - 24., r.basso() - 18.), 1., ui.velina(0.12));
            }
            let acceso = !self.pref.glass_off.iter().any(|v| v == k);
            if ui.riga_interruttore(id(k), q, t(k), t(&format!("{k}Nota")), acceso, self.vetro_no || (!su && !tutte_spente)) {
                self.cambia_pref(|p| p.commuta_parte(k));
            }
        }
        r.basso()
    }

    fn pagina_generali(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        let tema = ui.tema;
        let p = self.pref.clone();
        let mut y = x.y;
        type Voce = (&'static str, bool, bool, fn(&mut Preferenze));
        let gruppi: [(&str, Vec<Voce>); 2] = [
            ("comportamento", vec![
                ("avvioWindows", p.start_windows, false, |p| p.start_windows ^= true),
                ("avvioBackground", p.start_minimized, !p.start_windows, |p| p.start_minimized ^= true),
                ("restaAttivo", p.run_background, false, |p| p.run_background ^= true),
                ("riduciTray", p.minimize_tray, false, |p| p.minimize_tray ^= true),
            ]),
            ("movimentoTitolo", vec![("animazioni", p.reduced_motion, false, |p| p.reduced_motion ^= true)]),
        ];
        for (titolo, righe) in gruppi {
            ui.testo(x.x + 24., y, t(titolo), Stile::Secondario, tema.secondario, Allinea::Inizio);
            y += 24.;
            let r = rett(x.x, y, x.l, righe.len() as f32 * RIGA + 12.);
            ui.t.lastra(r, TONDO, &tema);
            for (i, (k, su, spento, f)) in righe.into_iter().enumerate() {
                let q = rett(r.x + 24., r.y + 6. + i as f32 * RIGA, r.l - 48., RIGA);
                if i > 0 {
                    ui.filo(q.x, q.y, q.l);
                }
                if ui.riga_interruttore(id(k), q, t(k), t(&format!("{k}Nota")), su, spento) {
                    self.cambia_pref(f);
                }
            }
            y = r.basso() + 24.;
        }
        // Le versioni nuove: da sole, oppure quando lo si chiede.
        ui.testo(x.x + 24., y, t("aggiornamenti"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        y += 24.;
        let r = rett(x.x, y, x.l, 2. * RIGA + 12.);
        ui.t.lastra(r, TONDO, &tema);
        let q = rett(r.x + 24., r.y + 6., r.l - 48., RIGA);
        let (testo, lavoro) = self.aggiornamento.tasto();
        let lp = ui.larghezza_pulsante(&testo);
        let peso = if matches!(self.aggiornamento, crate::aggiorna::Stato::Disponibile(_) | crate::aggiorna::Stato::Pronta(_)) { Peso::Primario } else { Peso::Secondario };
        if ui.pulsante(id("cerca aggiornamenti"), rett(q.destra() - lp, q.cy() - 20., lp, 40.), &testo, peso, lavoro.is_none()) && let Some(l) = lavoro {
            self.effetti.push(Effetto::Aggiorna(l));
        }
        let frase = self.aggiornamento.frase();
        let ln = ui.larghezza_pulsante(t("novita"));
        if ui.pulsante(id("apri novita"), rett(q.destra() - lp - 8. - ln, q.cy() - 20., ln, 40.), t("novita"), Peso::Secondario, false) {
            self.apri_novita(ui);
        }
        let lp = lp + 8. + ln;
        ui.etichetta(rett(q.x, q.y, q.l - lp - 16., q.a), t("aggVersione"), &frase, 1.);
        ui.nodo(id("stato aggiornamenti"), rett(q.x, q.cy(), q.l - lp - 16., 20.), Ruolo::Stato, &frase, Extra::default());
        let q = q.sposta(0., RIGA);
        ui.filo(q.x, q.y, q.l);
        if ui.riga_interruttore(id("aggAuto"), q, t("aggAuto"), t("aggAutoNota"), self.pref.auto_update, false) {
            self.cambia_pref(|p| p.auto_update ^= true);
        }
        y = r.basso() + 24.;
        // Gli altri programmi, tenuti chiusi per sempre. Lo stato è quello di Windows, riletto ogni tanto.
        if ui.s.ora - self.blocchi.1 > 2000. {
            self.blocchi = (PROGRAMMI.map(|p| crate::blocca::stato(p.0)), ui.s.ora);
        }
        let ci_sono: Vec<usize> = (0..2).filter(|i| self.blocchi.0[*i] != crate::blocca::Stato::Assente).collect();
        if !ci_sono.is_empty() {
            ui.testo(x.x + 24., y, t("altriProgrammi"), Stile::Secondario, tema.secondario, Allinea::Inizio);
            y += 24.;
            let r = rett(x.x, y, x.l, ci_sono.len() as f32 * RIGA + 12.);
            ui.t.lastra(r, TONDO, &tema);
            for (n, i) in ci_sono.into_iter().enumerate() {
                let q = rett(r.x + 24., r.y + 6. + n as f32 * RIGA, r.l - 48., RIGA);
                if n > 0 {
                    ui.filo(q.x, q.y, q.l);
                }
                let ((p, nome, nota), su) = (PROGRAMMI[i], self.blocchi.0[i] == crate::blocca::Stato::Bloccato);
                let nota = if self.bloccando == Some(p) { t("attesaPermesso") } else { t(nota) };
                if ui.riga_interruttore(idn("blocca", i), q, t(nome), nota, su, self.bloccando.is_some()) {
                    self.bloccando = Some(p);
                    self.effetti.push(Effetto::Blocca(p, !su));
                }
            }
            y = r.basso() + 24.;
        }
        // Il permesso di amministratore, una volta per tutte. Lo stato è quello di Windows.
        if ui.s.ora - self.permessi.1 > 2000. {
            self.permessi = (crate::permessi::stato(), ui.s.ora);
        }
        ui.testo(x.x + 24., y, t("windows"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        y += 24.;
        let r = rett(x.x, y, x.l, RIGA + 12.);
        ui.t.lastra(r, TONDO, &tema);
        let su = self.permessi.0 != crate::permessi::Stato::No;
        let nota = if self.dando { "attesaPermesso" } else if self.permessi.0 == crate::permessi::Stato::Vecchi { "permessiVecchi" } else { "permessiNota" };
        if ui.riga_interruttore(id("permessi"), rett(r.x + 24., r.y + 6., r.l - 48., RIGA), t("permessi"), t(nota), su, self.dando) {
            self.dando = true;
            self.effetti.push(Effetto::Permessi(!su));
        }
        y = r.basso() + 24.;
        // Ciò che si era impostato negli altri programmi, portato qui con un tasto.
        ui.testo(x.x + 24., y, t("trasferimento"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        let r = rett(x.x, y + 24., x.l, 2. * RIGA + 12.);
        ui.t.lastra(r, TONDO, &tema);
        self.righe_trasferimento(ui, rett(r.x + 24., r.y + 6., r.l - 48., RIGA));
        r.basso()
    }

    fn pagina_lingua(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        let tema = ui.tema;
        let r = rett(x.x, x.y, x.l, NOMI.len() as f32 * 52. + 12.);
        ui.t.lastra(r, TONDO, &tema);
        for (i, n) in NOMI.iter().enumerate() {
            let q = rett(r.x + 12., r.y + 6. + i as f32 * 52., r.l - 24., 52.);
            let (k, qui) = (idn("lingua", i), LINGUE[i] == self.pref.language);
            if i > 0 {
                ui.filo(q.x + 12., q.y, q.l - 24.);
            }
            let e = ui.tocca(k, q, Ruolo::Radio, n, Extra { scelto: Some(qui), ..Default::default() });
            let caldo = ui.anima(k ^ 1, if e.sopra { 1. } else { 0. }, TOCCO);
            ui.t.riempi(rett(q.x, q.y + 4., q.l, q.a - 8.), concentrico(TONDO, 12.), ui.velina(0.07 * caldo));
            ui.t.testo(n, q.x + 12., q.cy() - 10., Stile::Testo, tema.testo, Allinea::Inizio);
            if qui {
                ui.t.icona(Icona::Spunta, q.destra() - 34., q.cy() - 10., tema.accento);
            }
            ui.anello(k, q.stringi(4.), concentrico(TONDO, 12.));
            let nuovo = ui.frecce_griglia(k, i, NOMI.len(), 1);
            if let Some(j) = nuovo {
                ui.s.fuoco = Some(idn("lingua", j));
            }
            if let Some(j) = nuovo.or((e.clic && !qui).then_some(i)) {
                self.cambia_pref(|p| p.language = LINGUE[j].into());
            }
        }
        r.basso()
    }

    /// Un pezzo di Aero in miniatura: stesso sfondo, stesso vetro, stesso accento.
    fn anteprima(&mut self, ui: &mut Ui, r: Rett, i: usize, e: &str) {
        let tema = ui.tema;
        let qui = self.pref.edition == e;
        let k = idn("edizione", i);
        let nome = &ui.t.entro(&self.pref.nome_edizione(e, self.scuro), Stile::Testo, r.l - 8.);
        let s = ui.tocca(k, r, Ruolo::Radio, nome, Extra { scelto: Some(qui), ..Default::default() });
        let caldo = ui.anima(k ^ 1, if s.sopra { 1. } else { 0. }, TOCCO);
        let su = ui.anima(k ^ 2, if qui { 1. } else { 0. }, 200.);
        let mut v = self.pref.edizione(e, tema.scuro);
        v.segno = self.pref.sfondo(e);
        let c = Self::riquadro(r).stringi(3.);
        ui.t.quadro(c, TONDO_GRUPPO, &v);
        let m = rett(c.x + 12., c.y + 12., c.l * 0.52, c.a - 24.);
        ui.t.riempi(m, 10., v.superficie.alfa(0.62));
        ui.t.bordo(m, 10., 1., v.testo.alfa(0.22));
        for (j, w) in [0.7, 0.5].into_iter().enumerate() {
            ui.t.riempi(rett(m.x + 9., m.y + 11. + j as f32 * 9., (m.l - 18.) * w, 3.5), 1.75, v.testo.alfa(0.75 - 0.35 * j as f32));
        }
        ui.t.riempi(rett(m.x + 9., m.basso() - 15., (m.l - 18.) * 0.62, 5.), 2.5, v.accento);
        let lp = c.l * 0.2;
        ui.t.riempi(rett(c.destra() - 14. - lp, c.basso() - 26., lp, 14.), 7., v.accento);
        ui.t.bordo(c.stringi(-3.), TONDO_GRUPPO + 3., 2., tema.accento.alfa(0.35 * caldo * (1. - su)));
        ui.t.testo(nome, r.cx(), r.basso() - 21., Stile::Testo, tema.secondario.verso(tema.testo, su.max(caldo)), Allinea::Centro);
        ui.anello(k, c, TONDO_GRUPPO);
        let nuovo = ui.frecce_griglia(k, i, EDIZIONI.len(), 5);
        if let Some(j) = nuovo {
            ui.s.fuoco = Some(idn("edizione", j));
        }
        if let Some(j) = nuovo.or((s.clic && !qui).then_some(i)) {
            self.cambia_pref(|p| p.edition = EDIZIONI[j].into());
        }
    }
}
