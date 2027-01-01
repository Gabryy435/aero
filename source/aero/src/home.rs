//! La Home dell'Aero originale, coi disegni al posto delle fotografie, e la pagina Informazioni.

use crate::app::{App, Pannello, Sezione};
use crate::componenti::Peso;
use crate::disegno::Icona;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{numero, t};
use crate::luci::Lavoro;
use crate::motore::{Assenza, Comando, MouseQ};
use crate::mouse::Collegamento;
use crate::tema::{Colore, Stile, TONDO, concentrico};
use crate::ui::*;

const STACCO: f32 = 16.;
/// Dove comincia la seconda colonna del riquadro dei numeri.
const META: f32 = 134.;

/// Quanto occupano i file di una cartella, senza scendere troppo in profondità.
fn peso_cartella(c: &std::path::Path, fondo: u8) -> u64 {
    let Ok(voci) = std::fs::read_dir(c) else { return 0 };
    voci.flatten().map(|v| match v.metadata() {
        Ok(m) if m.is_dir() && fondo > 0 => peso_cartella(&v.path(), fondo - 1),
        Ok(m) if m.is_file() => m.len(),
        _ => 0,
    }).sum()
}

impl App {

    pub fn vista_home(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let tema = ui.tema;
        let r = self.area(l, a);
        let largo = r.l.min(1120.);
        let x = ((l - largo) / 2.).round();
        let testa = 40.;
        let tastiera = self.luci.tastiera.is_some();
        if tastiera && self.accesa.is_none() {
            self.accesa = Some(ui.s.ora);
        }
        let scheda_madre = self.scheda.is_some() && self.pref.layout.visibili("home").contains(&2);
        let n = (self.q.mouse.len() + usize::from(tastiera)).max(1) + usize::from(scheda_madre);
        // C'è la tastiera ma non il mouse: una riga lo dice e offre di cercarlo, senza prendersi una scheda intera.
        let manca = tastiera && self.q.mouse.is_empty() && self.q.cercato && self.pref.layout.visibili("home").contains(&0);
        let passi = self.primi_passi();
        let guida = if passi.is_empty() { 0. } else { 68. + STACCO };
        let nuova = self.aggiornamento.nuova().map(|n| n.versione.clone());
        let avviso = if nuova.is_some() { 68. + STACCO } else { 0. };
        let riga = avviso + guida + if manca { 84. + STACCO } else { 0. };
        let spazio = r.a - testa - riga - STACCO * (n as f32 - 1.);
        let (basso, alto) = self.pref.layout.schede_home();
        let h = (spazio / n as f32).clamp(basso, alto);
        let tot = testa + riga + h * n as f32 + STACCO * (n as f32 - 1.);
        // Con molti dispositivi l'elenco scorre; di solito sta tutto al centro.
        let massimo = (tot - r.a).max(0.);
        if let Evento::Rotella(d, _) = ui.evento {
            self.scorri_pagina -= d * 72.;
        }
        self.scorri_pagina = self.scorri_pagina.clamp(0., massimo);
        if massimo > 0. {
            ui.t.ritaglia(rett(0., r.y - 4., l, r.a + 8.));
        }
        let mut y = (r.y + ((r.a - tot) / 2.).max(0.) * 0.9).round() - self.scorri_pagina;
        // Se in una finestra stretta il mouse cede spazio ai suoi pulsanti lo cede anche la tastiera: i nomi restano in colonna.
        let scheda = rett(x, y, largo, h);
        self.largo_quadro = Self::quadro_scheda(scheda).l;
        if !self.q.mouse.is_empty() && self.pref.layout.visibili("home").contains(&0) {
            let a = h - 24.;
            let pulsanti = ui.larghezza_pulsante(t("modifica")) + ui.larghezza_pulsante(t("memoria")) + 60.;
            self.largo_quadro = self.largo_quadro.min(largo - 24. - self.largo_dati(scheda) - 24. - pulsanti - 12.).max(a.min(self.largo_quadro));
        }
        if let Some(v) = nuova {
            self.riga_nuova(ui, rett(x, y, largo, 68.), &v);
            y += avviso;
        }
        if guida > 0. {
            self.riga_guida(ui, rett(x, y, largo, 68.), &passi);
            y += guida;
        }
        ui.testo(x + 4., y + 4., t("collegati"), Stile::Titolo, tema.testo, Allinea::Inizio);
        y += testa;
        for chi in self.pref.layout.visibili("home") {
            if chi == 0 {
                for (i, m) in self.q.mouse.clone().iter().enumerate() {
                    self.scheda_mouse(ui, rett(x, y, largo, h), i, m);
                    y += h + STACCO;
                }
                if manca {
                    self.riga_senza_mouse(ui, rett(x, y, largo, 84.));
                    y += riga - guida - avviso;
                }
            } else if chi == 2 {
                if scheda_madre {
                    self.scheda_asus(ui, rett(x, y, largo, h));
                    y += h + STACCO;
                }
            } else if tastiera {
                self.scheda_tastiera(ui, rett(x, y, largo, h));
                y += h + STACCO;
            }
        }
        if self.q.mouse.is_empty() && !tastiera {
            self.scheda_vuota(ui, rett(x, y, largo, h));
        }
        if massimo > 0. {
            ui.t.fine_ritaglio();
        }
    }

    /// Le parti comuni di ogni scheda: riquadro del disegno, nomi, stato. Restituisce dove mettere i pulsanti.
    #[allow(clippy::too_many_arguments)]
    pub fn scheda(&mut self, ui: &mut Ui, r: Rett, q: Rett, sopra: &str, nome: &str, stato: &str, acceso: bool) -> (Rett, f32, f32) {
        let tema = ui.tema;
        ui.t.lastra(r, TONDO, &tema);
        ui.t.lastrina(q, concentrico(TONDO, 12.), &tema);
        let x = q.destra() + 24.;
        // Una scheda che c'è è collegata: lo stato si scrive solo quando qualcosa manca.
        let alta = r.a >= 180. && !acceso;
        let nomi = Stile::Dispositivo.riga();
        let tot = 16. + 4. + nomi + 16. + 40. + if alta { 38. } else { 0. };
        let mut y = r.cy() - tot / 2.;
        let c = if acceso { tema.accento } else { tema.secondario };
        if alta || acceso {
            ui.testo(x, y, sopra, Stile::Secondario, tema.secondario, Allinea::Inizio);
        } else {
            // Nella scheda bassa lo stato sta sulla prima riga.
            ui.t.cerchio(x + 4., y + 8., 4., c);
            ui.testo(x + 16., y, &format!("{stato}, {sopra}"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        }
        y += 20.;
        let spazio = r.destra() - 12. - self.largo_dati(r) - x - 12.;
        let stile = if ui.t.largo(nome, Stile::Dispositivo) <= spazio { Stile::Dispositivo } else { Stile::Nome };
        ui.testo(x - if stile == Stile::Dispositivo { 1.5 } else { 0. }, y, nome, stile, tema.testo, Allinea::Inizio);
        y += nomi + 16.;
        if alta {
            y -= 4.;
            let ls = ui.t.largo(stato, Stile::Secondario);
            ui.t.riempi(rett(x, y, ls + 36., 28.), 14., c.alfa(0.16));
            ui.t.cerchio(x + 14., y + 14., 4., c);
            ui.testo(x + 24., y + 6., stato, Stile::Secondario, tema.testo, Allinea::Inizio);
            y += 42.;
        }
        (q, x, y)
    }

    /// Il riquadro del disegno: largo uguale per tutti, così i nomi cominciano sulla stessa linea.
    fn quadro_scheda(r: Rett) -> Rett {
        let a = r.a - 24.;
        rett(r.x + 12., r.y + 12., (a * 1.85).min(r.l * 0.36).max(a), a)
    }
    pub fn dato(ui: &mut Ui, x: f32, cy: f32, nome: &str, valore: &str, c: Colore) {
        let tema = ui.tema;
        ui.testo(x, cy - 23., nome, Stile::Secondario, tema.secondario, Allinea::Inizio);
        ui.cifre(id(nome) ^ 0x51f0 ^ (cy as u64), x, cy - 5., valore, Stile::Nome, c);
    }

    /// Dormire e non esserci sono due cose diverse: la prima passa muovendo il mouse.
    fn stato_mouse(m: &MouseQ) -> &'static str {
        t(match m.assente { None => "connesso", Some(Assenza::Standby) => "aRiposo", Some(Assenza::Scollegato) => "assente" })
    }
    fn scheda_mouse(&mut self, ui: &mut Ui, r: Rett, i: usize, m: &MouseQ) {
        let tema = ui.tema;
        let via = t(if m.collegamento == Collegamento::Cavo { "cavo" } else { "ricevitore" });
        let qui = m.assente.is_none();
        let q = rett(r.x + 12., r.y + 12., self.largo_quadro, r.a - 24.);
        let (q, x, y) = self.scheda(ui, r, q, via, m.nome, Self::stato_mouse(m), qui);
        let s = (q.a - 20.) / 125.;
        let o = if qui { 1. } else { 0.5 };
        let scelto = self.mouse().is_some_and(|x| x.id == m.id);
        if scelto {
            self.casa_mouse = (q.cx(), q.y + 10., s);
        }
        if !(scelto && self.vola(self.volo)) {
            self.ombra_mouse(ui, m.modello, q.cx(), q.y + 10., s, o);
            self.figura_mouse(ui, m.modello, q.cx(), q.y + 10., s, [0.; 5], o);
        }
        let lm = ui.larghezza_pulsante(t("modifica")) + 26.;
        if ui.pulsante_con(idn("modifica", i), rett(x, y, lm, 40.), t("modifica"), Some(Icona::Matita), Peso::Primario, false) {
            self.apri_mouse(i);
        }
        let dati = self.largo_dati(r);
        let li = ui.larghezza_pulsante(t("memoria")) + 26.;
        if x + lm + 8. + li < r.destra() - 12. - dati && ui.pulsante_con(idn("memoria", i), rett(x + lm + 8., y, li, 40.), t("memoria"), Some(Icona::Chip), Peso::Secondario, false) {
            self.scelto = Some(m.id.clone());
            if m.memoria_ok && qui {
                self.chiedi(Comando::LeggiMemoria(m.id.clone()));
            }
            self.vai(Sezione::Profili);
        }
        let ll = ui.larghezza_pulsante(t("illuminazione")) + 26.;
        let xl = x + lm + 8. + li + 8.;
        if !m.zone.is_empty() && xl + ll < r.destra() - 12. - dati && ui.pulsante_con(idn("luci mouse", i), rett(xl, y, ll, 40.), t("illuminazione"), Some(Icona::Luce), Peso::Secondario, false) {
            self.scelto = Some(m.id.clone());
            self.apri_pannello(ui, Pannello::Illuminazione);
        }
        if dati == 0. {
            return;
        }
        // I tre numeri che contano, leggibili da lontano.
        let d = rett(r.destra() - 12. - dati, r.y + 12., dati, r.a - 24.);
        ui.t.lastrina(d, concentrico(TONDO, 12.), &tema);
        let (c1, c2) = (d.y + d.a * 0.27, d.y + d.a * 0.75);
        let c = tema.testo.alfa(o);
        Self::dato(ui, d.x + 18., c1, t("sensibilita"), &format!("{} DPI", numero(m.letto.x)), c);
        Self::dato(ui, d.x + META, c1, t("polling"), &format!("{} Hz", 125u32 << m.letto.frequenza), c);
        ui.filo(d.x + 18., d.cy(), d.l - 36.);
        let (batteria, livello) = match m.letto.batteria {
            Some(b) => (format!("{b}%"), Some(f32::from(b) / 100.)),
            None if m.collegamento == Collegamento::Cavo => (t("conFilo").into(), None),
            None => (t("nonDisponibile").into(), None),
        };
        // Anche qui il nome sopra e il valore sotto, sulla stessa riga del disegno della batteria.
        // Un mouse col filo non ha batteria: resta una riga sola, senza quel nome.
        let giu = if m.collegamento == Collegamento::Cavo && livello.is_none() { -8. } else { 0. };
        if giu == 0. {
            ui.testo(d.x + 18., c2 - 23., t("batteria"), Stile::Secondario, tema.secondario, Allinea::Inizio);
        }
        let x = if livello.is_some() {
            crate::pulsanti_vista::batteria(ui, id(&m.id), d.x + 18., c2, 1.35, m, tema.testo);
            d.x + 18. + 50.
        } else {
            d.x + 18.
        };
        ui.testo(x, c2 - 5. + giu, &batteria, Stile::Nome, c, Allinea::Inizio);
        if livello.is_some() {
            ui.s.nodi.last_mut().unwrap().nome = format!("{} {batteria}", t("batteria"));
        }
        // Quanto manca, coi consumi dichiarati alla frequenza che sta usando adesso. In carica non avrebbe senso.
        if let Some(ore) = Self::autonomia(m) {
            Self::dato(ui, d.x + META, c2, t("autonomia"), &ore, c);
        }
    }
    /// Una stima, e lo si vede: "≈ 19 h", oppure in giorni quando sono tanti.
    pub fn autonomia(m: &MouseQ) -> Option<String> {
        if m.assente.is_some() || !matches!(m.letto.carica, crate::mouse::Carica::No) {
            return None;
        }
        let ore = crate::mouse::ore_rimaste(m.modello, m.letto.batteria?, m.letto.frequenza)?;
        Some(if ore == 0 { "< 1 h".into() } else { format!("≈ {ore} h") })
    }

    /// Il riquadro dei numeri a destra di una scheda, se c'è posto e se non lo si è nascosto.
    pub fn largo_dati(&self, r: Rett) -> f32 {
        if r.l >= 800. && self.pref.layout.si("numeri") { 248. } else { 0. }
    }

    fn scheda_tastiera(&mut self, ui: &mut Ui, r: Rett) {
        let q = rett(r.x + 12., r.y + 12., self.largo_quadro, r.a - 24.);
        let (q, x, y) = self.scheda(ui, r, q, "ASUS, USB-C", "ROG FALCHION ACE", t("connessa"), true);
        self.tastiera_piccola(ui, q.stringi(12.));
        // Con l'elenco che scorre la scheda può essere tagliata: allora si rifà tutto.
        if self.scorri_pagina == 0. {
            self.vive.push(crate::app::Viva::Casa(r, q));
        }
        let nome = t("illuminazione");
        let li = ui.larghezza_pulsante(nome) + 26.;
        if ui.pulsante_con(id("apri tastiera"), rett(x, y, li, 40.), nome, Some(Icona::Luce), Peso::Primario, false) {
            self.vai(Sezione::Tastiera);
        }
        let dati = self.largo_dati(r);
        if dati == 0. {
            return;
        }
        // Come per il mouse, ciò che è acceso adesso: l'effetto, quanto e di che colore.
        let tema = ui.tema;
        let d = rett(r.destra() - 12. - dati, r.y + 12., dati, r.a - 24.);
        ui.t.lastrina(d, concentrico(TONDO, 12.), &tema);
        let c = self.quadro_luci.clone();
        let (c1, c2) = (d.y + d.a * 0.27, d.y + d.a * 0.75);
        let effetto = t(&format!("keyboard.{}", if c.luce == 0 { "off" } else { crate::falchion::EFFECTS[c.effetto] }));
        let effetto = ui.t.entro(effetto, Stile::Nome, d.l - 36.);
        Self::dato(ui, d.x + 18., c1, t("effetto"), &effetto, tema.testo);
        ui.filo(d.x + 18., d.cy(), d.l - 36.);
        Self::dato(ui, d.x + 18., c2, t("keyboard.brightness"), &format!("{}%", c.luce), tema.testo);
        if c.luce > 0 {
            ui.testo(d.x + META, c2 - 23., t("keyboard.color"), Stile::Secondario, tema.secondario, Allinea::Inizio);
            let colori = c.colori_visti();
            let passo = ((d.l - 18. - META - 16.) / (colori.len() as f32 - 1.).max(1.)).min(22.);
            for (i, v) in colori.iter().enumerate() {
                let x = d.x + META + 8. + i as f32 * passo;
                ui.t.cerchio(x, c2 + 8., 8., Colore::hex(*v));
                ui.t.anello_sottile(x, c2 + 8., 8., 1., ui.velina(0.3));
            }
        }
    }

    fn cerca_di_nuovo(&mut self) {
        self.q.cercato = false;
        self.chiedi(Comando::Cerca);
        self.effetti.push(crate::app::Effetto::Luci(Lavoro::Cerca));
    }
    /// Ciò che conviene fare la prima volta, coi dispositivi che ci sono: testo, se è già fatto, dove si fa. Vuoto quando non serve.
    fn primi_passi(&self) -> Vec<(&'static str, bool, Sezione)> {
        if !self.pref.first_steps {
            return vec![];
        }
        let fatto = |k: &str| self.pref.steps_done.iter().any(|x| x == k);
        let mut v = vec![];
        if let Some(m) = self.mouse() {
            v.push(("guidaPulsante", self.archivio.quante(&m.id) > 0, Sezione::Pulsanti));
            v.push(("guidaVelocita", fatto("speed"), Sezione::Sensibilita));
        }
        if self.luci.tastiera.is_some() {
            v.push(("guidaLuce", fatto("light"), Sezione::Tastiera));
        }
        if v.iter().all(|p| p.1) { vec![] } else { v }
    }
    /// Una riga sola: si impara facendo. Ogni passo porta dove si fa e prende la spunta quando è fatto davvero.
    /// È uscita una versione nuova: la riga intera è il tasto. Un clic scarica, installa e riavvia.
    fn riga_nuova(&mut self, ui: &mut Ui, r: Rett, versione: &str) {
        use crate::aggiorna::{Lavoro, Stato};
        let tema = ui.tema;
        let k = id("versione nuova");
        let in_corso = self.aggiorna_subito;
        let titolo = crate::lingue::con("nuovaVersione", versione);
        let e = ui.tocca(k, r, Ruolo::Pulsante, &format!("{titolo}. {}", t("aggiornaDa")), Extra { spento: in_corso, ..Default::default() });
        let caldo = ui.anima(k ^ 1, f32::from(e.sopra), 120.);
        let (giu, _) = ui.molla(k ^ 2, f32::from(ui.s.attivo == Some(k)), 520., 26.);
        ui.t.lastra(r, TONDO, &tema);
        ui.t.riempi(r, TONDO, tema.accento.alfa(0.08 + 0.05 * caldo));
        ui.t.bordo(r, TONDO, 1., tema.accento.alfa(0.45 + 0.25 * caldo));
        ui.t.icona(Icona::Attenzione, r.x + 24., r.cy() - 10., tema.accento);
        let testo = match &self.aggiornamento {
            Stato::Scarica(_, p) if in_corso => format!("{p}%"),
            _ => t("aggiornaDa").to_string(),
        };
        let lp = ui.larghezza_pulsante(&testo).max(ui.larghezza_pulsante(t("aggiornaDa")));
        let b = rett(r.destra() - 24. - lp, r.cy() - 20., lp, 40.).stringi(1.6 * giu);
        ui.t.riempi(b, b.a / 2., tema.accento.alfa(if in_corso { 0.45 } else { 1. }));
        ui.t.testo(&testo, b.cx(), b.cy() - 10., Stile::Testo, tema.su_accento, Allinea::Centro);
        let p = ui.t.impagina(&titolo, Stile::Titolo, Some(b.x - 20. - (r.x + 56.)), 1);
        ui.t.disegna(&p, r.x + 56., r.cy() - 11., tema.testo);
        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
        ui.anello(k, r, TONDO);
        if e.clic {
            match &self.aggiornamento {
                Stato::Pronta(_) => self.effetti.push(crate::app::Effetto::Aggiorna(Lavoro::Riavvia)),
                Stato::Disponibile(n) => {
                    self.effetti.push(crate::app::Effetto::Aggiorna(Lavoro::Scarica(n.clone())));
                    self.aggiorna_subito = true;
                }
                // Sta già scaricando da sola: appena finisce si riavvia.
                _ => self.aggiorna_subito = true,
            }
        }
    }
    fn riga_guida(&mut self, ui: &mut Ui, r: Rett, passi: &[(&'static str, bool, Sezione)]) {
        let tema = ui.tema;
        ui.t.lastra(r, TONDO, &tema);
        let larghi: Vec<f32> = passi.iter().map(|p| ui.larghezza_pulsante(t(p.0)) + if p.1 { 26. } else { 0. }).collect();
        let tot = larghi.iter().sum::<f32>() + 8. * (larghi.len() as f32 - 1.);
        let via = rett(r.destra() - 18. - 32., r.cy() - 16., 32., 32.);
        let lt = ui.t.largo(t("guidaTitolo"), Stile::Titolo);
        // Dove è stretto il titolo lascia il posto ai passi, che si spiegano da soli.
        if lt + 24. + tot <= via.x - 12. - (r.x + 24.) {
            ui.testo(r.x + 24., r.cy() - 11., t("guidaTitolo"), Stile::Titolo, tema.testo, Allinea::Inizio);
        }
        let mut x = via.x - 12. - tot;
        for (i, (k, fatto, dove)) in passi.iter().enumerate() {
            let q = rett(x, r.cy() - 20., larghi[i], 40.);
            if ui.pulsante_con(idn("guida", i), q, t(k), fatto.then_some(Icona::Spunta), if *fatto { Peso::Fatto } else { Peso::Secondario }, false) {
                self.vai(*dove);
            }
            x += larghi[i] + 8.;
        }
        if ui.icona_pulsante(id("guida via"), via, Icona::Chiudi, t("guidaVia"), None) {
            self.cambia_pref(|p| p.first_steps = false);
        }
    }
    /// La stessa notizia della scheda vuota, in una riga: il disegno, cosa manca, cosa fare.
    fn riga_senza_mouse(&mut self, ui: &mut Ui, r: Rett) {
        let tema = ui.tema;
        ui.t.lastra(r, TONDO, &tema);
        let s = (r.a - 24.) / 125.;
        ui.t.sagoma(r.x + 24. + 31.5 * s, r.y + 12., s, &tema, 0.6);
        let (titolo, nota) = if self.q.silenzioso { ("nonRispondeTitolo", "nonRispondeNota") } else { ("nessunMouse", "nessunMouseNota") };
        let lp = ui.larghezza_pulsante(t("cercaAncora"));
        let x = r.x + 24. + 63. * s + 20.;
        let tagliato = ui.etichetta(rett(x, r.y, r.destra() - 24. - lp - 16. - x, r.a), t(titolo), t(nota), 1.);
        ui.nodo(id("manca mouse"), rett(x, r.cy() - 20., r.destra() - 40. - lp - x, 40.), Ruolo::Stato, &format!("{}. {}", t(titolo), t(nota)), Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = tagliato;
        if ui.pulsante(id("cerca"), rett(r.destra() - 24. - lp, r.cy() - 20., lp, 40.), t("cercaAncora"), Peso::Secondario, false) {
            self.cerca_di_nuovo();
        }
    }

    /// Nessun dispositivo, oppure lo si sta ancora cercando: stessa scheda, stesso posto.
    fn scheda_vuota(&mut self, ui: &mut Ui, r: Rett) {
        let tema = ui.tema;
        ui.t.lastra(r, TONDO, &tema);
        let q = Self::quadro_scheda(r);
        ui.t.lastrina(q, concentrico(TONDO, 12.), &tema);
        ui.t.sagoma(q.cx(), q.y + 10., (q.a - 20.) / 125., &tema, 0.6);
        let x = q.destra() + 24.;
        if !self.q.cercato {
            // Mentre cerca si vede la forma di ciò che arriverà, non una rotella.
            let o = if ui.s.riduci { 0.1 } else { 0.1 + 0.05 * (ui.s.ora as f32 / 420.).sin() };
            if !ui.s.riduci {
                ui.s.muove_tutto();
            }
            for (dy, l, h) in [(-46., 110., 12.), (-22., 210., 20.), (22., 130., 32.)] {
                ui.t.riempi(rett(x, r.cy() + dy, l, h), h / 2., ui.velina(o));
            }
            ui.testo(r.destra() - 24., r.cy() - 8., t("ricerca"), Stile::Secondario, tema.secondario, Allinea::Fine);
            ui.s.nodi.last_mut().unwrap().ruolo = Ruolo::Stato;
            return;
        }
        let (titolo, nota) = if self.q.silenzioso { ("nonRispondeTitolo", "nonRispondeNota") } else { ("nessunMouse", "nessunMouseNota") };
        ui.testo(x, r.cy() - 52., t(titolo), Stile::Nome, tema.testo, Allinea::Inizio);
        ui.paragrafo(rett(x, r.cy() - 20., r.destra() - x - 24., 20.), t(nota), Stile::Testo, tema.secondario, 1, Allinea::Inizio);
        let lp = ui.larghezza_pulsante(t("cercaAncora"));
        if ui.pulsante(id("cerca"), rett(x, r.cy() + 14., lp, 40.), t("cercaAncora"), Peso::Primario, false) {
            self.cerca_di_nuovo();
        }
    }

    /// Chi è Aero, cosa ha collegato, quanto pesa e dove tiene i dati: fatti letti adesso, mai inventati.
    pub fn vista_info(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let r = self.area(l, a);
        let largo = r.l.min(1120.);
        let area = rett(((l - largo) / 2.).round(), r.y, largo, r.a);
        self.scorrevole(ui, area, |io, ui, q| io.pagina_info(ui, q, area.a));
    }

    /// Due riquadri di peso diverso: a sinistra che cos'è, a destra come sta. Dentro, sezioni con un titolo e le righe.
    fn pagina_info(&mut self, ui: &mut Ui, q: Rett, spazio: f32) -> f32 {
        let tema = ui.tema;
        // Se avanza spazio, il blocco sta al centro.
        let giu = if self.scorri_pagina == 0. && self.alta_info > 0. { ((spazio - self.alta_info) / 2.).clamp(0., 90.).round() } else { 0. };
        let cima = q.y + giu;

        // Ogni sezione è un elenco: a sinistra cosa, a destra quanto. Una riga senza valore è una nota.
        type Righe = Vec<(String, String)>;
        let nota = |s: &str| (s.to_string(), String::new());
        let mut collegati: Righe = self.q.mouse.iter().map(|m| {
            let stato = match (m.assente, m.letto.batteria) {
                (Some(_), _) => Self::stato_mouse(m).to_string(),
                (None, Some(b)) => format!("{b}%  ·  {} DPI", numero(m.letto.x)),
                (None, None) => format!("{} DPI", numero(m.letto.x)),
            };
            (m.nome.to_string(), stato)
        }).collect();
        if let Some(k) = &self.luci.tastiera {
            let effetto = k["lighting"]["accepted"]["effect"].as_str().or(k["lighting"]["reportedEffect"].as_str()).filter(|e| *e != "direct");
            collegati.push(("ROG FALCHION ACE".into(), effetto.map_or("USB-C".into(), |e| t(&format!("keyboard.{e}")).to_string())));
        }
        if collegati.is_empty() {
            collegati.push(nota(t("nessunDispositivo")));
        }
        let peso = match self.peso_dati {
            Some((quando, n)) if ui.s.ora - quando < 6000. => n,
            _ => {
                let n = peso_cartella(&self.dati, 3);
                self.peso_dati = Some((ui.s.ora, n));
                n
            }
        };
        let consumo = self.consumo;
        let o = |v: Option<String>| v.unwrap_or_else(|| "…".into());
        // Nell'ordine del layout, che ne ricorda i numeri.
        let sezioni: [(&str, Righe); 6] = [
            ("infoCollegati", collegati),
            ("consumoTitolo", vec![
                (t("processore").into(), o(consumo.map(|c| format!("{}%", crate::lingue::decimale(c.cpu))))),
                (t("memoriaRam").into(), o(consumo.map(|c| format!("{} MB", c.ram)))),
                (t("schedaVideo").into(), o(consumo.and_then(|c| c.gpu).map(|g| format!("{g:.0}%")))),
                (t("memoriaVideo").into(), o(consumo.and_then(|c| c.vram).map(|g| format!("{g} MB")))),
            ]),
            ("infoDati", vec![
                (t("macro").into(), self.archivio.doc.macros.iter().filter(|m| m.action_key.is_none()).count().to_string()),
                (t("profiliPc").into(), self.q.profili.iter().filter(|p| !p.automatic).count().to_string()),
                (t("spazioPc").into(), if peso < 1_048_576 { format!("{} KB", peso.div_ceil(1024)) } else { format!("{} MB", crate::lingue::decimale(peso as f32 / 1_048_576.)) }),
            ]),
            ("infoVersione", vec![nota(&self.aggiornamento.frase())]),
            ("infoDispositivi", ["PRO X SUPERLIGHT 2", "G502 HERO, G305", "ROG FALCHION ACE"].map(nota).to_vec()),
            ("infoPc", vec![nota(t("infoPiattaforma")), nota(t("nonAffiliata"))]),
        ];
        const RIGA: f32 = 26.;
        const TITOLO: f32 = 34.;
        const FRA: f32 = 22.;
        let ordine = self.pref.layout.visibili("info");
        // Con le note la prima colonna è la più lunga: la compatibilità, che è corta, sta nell'altra.
        let (che, come): (Vec<usize>, Vec<usize>) = ordine.iter().copied().partition(|&i| i == 3 || i == 4);
        let affiancati = q.l >= 780. && !come.is_empty();
        let l1 = if affiancati { ((q.l - STACCO) * 0.56).round() } else { q.l };
        let l2 = if affiancati { q.l - STACCO - l1 } else { q.l };
        // Sotto la versione, che cosa porta: le note che Aero mostra una volta sola dopo l'aggiornamento, qui da rileggere.
        let note: Vec<_> = crate::novita::voci().map(|(titolo, testo)| (titolo, testo, ui.t.impagina(titolo, Stile::Secondario, Some(l1 - 56.), 2), ui.t.impagina(testo, Stile::Secondario, Some(l1 - 56.), 6))).collect();
        const FRA_NOTE: f32 = 14.;
        // Una riga di solo testo che non ci sta va a capo: quanto è più alta di una riga sola.
        let mut a_capo = [0f32; 6];
        for (i, (_, righe)) in sezioni.iter().enumerate() {
            let largo = if i == 3 || i == 4 { l1 } else { l2 } - 56.;
            a_capo[i] = righe.iter().filter(|r| r.1.is_empty()).map(|r| ui.t.impagina(&r.0, Stile::Secondario, Some(largo), 2).a - ui.t.impagina(&r.0, Stile::Secondario, Some(largo), 1).a).sum();
        }
        let sotto = |i: usize| a_capo[i] + match i {
            2 => 48.,
            3 => note.iter().map(|n| FRA_NOTE + n.2.a + 2. + n.3.a).sum(),
            _ => 0.,
        };
        let alte = |v: &[usize]| v.iter().map(|&i| TITOLO + sezioni[i].1.len() as f32 * RIGA + sotto(i)).sum::<f32>() + FRA * (v.len() as f32 - 1.).max(0.);
        // In cima a sinistra il nome e a cosa serve, detto con le sue parole.
        let testo = ui.t.impagina(t("infoTesto"), Stile::Testo, Some(l1 - 56.), 4);
        let capo = 60. + testo.a + if che.is_empty() { 0. } else { 26. };
        let (a1, a2) = (capo + alte(&che) + 50., alte(&come) + 46.);
        let (a1, a2) = if affiancati { (a1.max(a2), a1.max(a2)) } else { (a1, a2) };
        let b = rett(q.x, cima, l1, a1);
        ui.t.lastra(b, TONDO, &tema);
        let lm = ui.t.testo("aero", b.x + 28., b.y + 16., Stile::Eroe, tema.testo, Allinea::Inizio);
        ui.t.testo(".", b.x + 28. + lm, b.y + 16., Stile::Eroe, tema.accento, Allinea::Inizio);
        ui.paragrafo(rett(b.x + 28., b.y + 84., l1 - 56., 0.), t("infoTesto"), Stile::Testo, tema.secondario, 4, Allinea::Inizio);
        let mut fine = b.basso();
        let mut blocchi = vec![(rett(b.x + 28., b.y + 24. + capo, l1 - 56., 0.), che)];
        if !come.is_empty() {
            let c = if affiancati { rett(b.destra() + STACCO, cima, l2, a2) } else { rett(q.x, b.basso() + STACCO, l2, a2) };
            ui.t.lastra(c, TONDO, &tema);
            fine = c.basso().max(fine);
            blocchi.push((rett(c.x + 28., c.y + 22., l2 - 56., 0.), come));
        }
        for (x, quali) in blocchi {
            let mut y = x.y;
            for i in quali {
                let (titolo, righe) = &sezioni[i];
                ui.testo(x.x, y, t(titolo), Stile::Titolo, tema.testo, Allinea::Inizio);
                y += TITOLO;
                for (nome, valore) in righe {
                    if valore.is_empty() {
                        let una = ui.t.impagina(nome, Stile::Secondario, Some(x.l), 1).a;
                        let p = ui.t.impagina(nome, Stile::Secondario, Some(x.l), 2);
                        ui.t.disegna(&p, x.x, y, tema.secondario);
                        ui.nodo(id(nome) ^ (y as u64), rett(x.x, y, p.l.min(x.l), p.a), Ruolo::Testo, nome, Extra::default());
                        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
                        y += p.a - una;
                    } else {
                        // Il valore si legge sempre intero; è il nome, se serve, ad accorciarsi.
                        let lv = ui.t.largo(valore, Stile::Secondario).min(x.l * 0.7);
                        let v = ui.t.entro(valore, Stile::Secondario, lv + 0.5);
                        let n = ui.t.entro(nome, Stile::Secondario, x.l - lv - 14.);
                        ui.testo(x.x, y, &n, Stile::Secondario, tema.secondario, Allinea::Inizio);
                        ui.testo(x.destra(), y, &v, Stile::Secondario, tema.testo, Allinea::Fine);
                    }
                    y += RIGA;
                }
                if i == 2 {
                    let lp = ui.larghezza_alto(t("apriCartella"), 36.).min(x.l);
                    if ui.pulsante(id("apri cartella"), rett(x.x, y + 6., lp, 36.), t("apriCartella"), Peso::Secondario, false) {
                        self.effetti.push(crate::app::Effetto::ApriCartella);
                    }
                    y += 48.;
                }
                if i == 3 {
                    for (n, (titolo, testo, pt, pn)) in note.iter().enumerate() {
                        y += FRA_NOTE;
                        ui.t.disegna(pt, x.x, y, tema.testo);
                        ui.t.disegna(pn, x.x, y + pt.a + 2., tema.secondario);
                        let alta = pt.a + 2. + pn.a;
                        ui.nodo(idn("nota versione", n), rett(x.x, y, x.l, alta), Ruolo::Testo, &format!("{titolo}. {testo}"), Extra::default());
                        ui.s.nodi.last_mut().unwrap().tagliato = pt.tagliato || pn.tagliato;
                        y += alta;
                    }
                }
                y += FRA;
            }
        }
        if (fine - cima - self.alta_info).abs() > 0.5 {
            self.alta_info = fine - cima;
            ui.s.ridisegna = true;
        }
        fine
    }
}
