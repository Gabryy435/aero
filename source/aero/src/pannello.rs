//! Pannello laterale di vetro: regolazioni del mouse e illuminazione del G502.

use crate::app::{App, Effetto, Fonte, Menu, Pannello};
use crate::componenti::Peso;
use crate::disegno::Icona;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{con, errore, numero, t};
use crate::motore::Comando;
use crate::tema::{Stile, concentrico, TONDO};
use crate::ui::*;

const LARGO: f32 = 384.;

impl App {
    pub fn disegna_pannello(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let aperto = self.pannello.is_some();
        let quale = self.pannello_ultimo;
        // Il layout nasce dal comando che lo apre, come i menu; gli altri scivolano dal bordo.
        let nasce = quale == Pannello::Layout;
        let layout = self.pannello == Some(Pannello::Layout);
        self.bolla_pannello = self.bolla_pannello.muovi(ui, id("pannello bolla"), id("rinculo layout"), layout);
        let p = if nasce { f32::from(self.bolla_pannello.si_vede()) } else { ui.sposta(id("pannello"), f32::from(aperto), if aperto { 260. } else { 180. }) };
        if p <= 0.001 {
            return;
        }
        let r = rett(l - (LARGO + 12.) * if nasce { 1. } else { p }, 60., LARGO, a - 72.);
        let (nodi, e) = (ui.s.nodi.len(), if aperto { None } else { Some((std::mem::replace(&mut ui.evento, Evento::Nessuno), ui.s.fuoco.take())) });
        if aperto {
            ui.s.modale = true;
        }
        let opaco = if ui.s.riduci { ui.anima(id("pannello o"), if aperto { 1. } else { 0. }, 120.) } else { 1. };
        if nasce {
            self.bolla_pannello = self.bolla(ui, self.pannello_da, r, 28., self.bolla_pannello, opaco);
        } else {
            ui.t.vetro(r, 28., &ui.tema.clone(), opaco);
        }
        let titolo = t(match quale {
            Pannello::Profili => "memoria",
            Pannello::Illuminazione => "illuminazione",
            Pannello::Layout => "layout",
        });
        ui.nodo(id("pannello"), r, Ruolo::Finestra, titolo, Extra::default());
        ui.testo(r.x + 24., r.y + 20., titolo, Stile::Titolo, ui.tema.testo, Allinea::Inizio);
        let chiudi = ui.icona_pulsante(id("pannello chiudi"), rett(r.destra() - 46., r.y + 15., 32., 32.), Icona::Chiudi, &format!("{}: {titolo}", t("chiudi")), None);
        let area = rett(r.x, r.y + 60., r.l, r.a - 68.);
        // Il contenuto scorre: l'altezza vera si conosce dopo averlo disegnato.
        if let Evento::Rotella(d, _) = ui.evento
            && self.menu.is_none()
            && r.contiene(ui.s.mouse.0, ui.s.mouse.1)
        {
            self.scorri -= d * 64.;
            ui.consuma();
        }
        // Dove l'elenco continua il contenuto svanisce, come nelle pagine.
        let sfuma = self.massimo_pannello > 0.;
        if sfuma {
            ui.t.ritaglia_sfumato(area, (self.scorri / 24.).clamp(0., 1.), ((self.massimo_pannello - self.scorri) / 24.).clamp(0., 1.));
        } else {
            ui.t.ritaglia(area);
        }
        let x = rett(r.x + 24., area.y - self.scorri, r.l - 48., 0.);
        let prima = ui.s.nodi.len();
        let fine = match quale {
            Pannello::Profili => self.pannello_profili(ui, x),
            Pannello::Illuminazione => self.pannello_luci(ui, x),
            Pannello::Layout => self.pannello_layout(ui, x),
        };
        if sfuma { ui.t.fine_ritaglio_sfumato() } else { ui.t.fine_ritaglio() }
        let tot = fine + self.scorri - area.y + 16.;
        let massimo = (tot - area.a).max(0.);
        if (massimo > 0.) != sfuma {
            ui.s.ridisegna = true;
        }
        self.massimo_pannello = massimo;
        let mut scorri = self.scorri.clamp(0., massimo);
        // Il focus da tastiera porta in vista il controllo raggiunto.
        if ui.s.fuoco_visibile
            && let Some(n) = ui.s.fuoco.and_then(|f| ui.s.nodi[prima..].iter().find(|n| n.id == f))
        {
            if n.r.y < area.y + 8. {
                scorri -= area.y + 8. - n.r.y;
            } else if n.r.basso() > area.basso() - 8. {
                scorri += n.r.basso() - area.basso() + 8.;
            }
        }
        // Ciò che è fuori dall'area non si può cliccare per sbaglio.
        for n in &mut ui.s.nodi[prima..] {
            if n.r.basso() <= area.y || n.r.y >= area.basso() {
                n.r.y = -9999. + n.r.y.min(0.);
            }
        }
        scorri = scorri.clamp(0., massimo);
        if scorri != self.scorri {
            self.scorri = scorri;
            ui.s.ridisegna = true;
        }
        if massimo > 0. {
            let h = (area.a * area.a / tot).max(24.);
            ui.t.riempi(rett(r.destra() - 6., area.y + (area.a - h) * self.scorri / massimo, 3., h), 1.5, ui.tema.bordo.alfa(0.7));
        }
        if nasce {
            ui.t.fine_velo();
        }
        if let Some((e, f)) = e {
            ui.s.nodi.truncate(nodi);
            (ui.evento, ui.s.fuoco) = (e, f);
            return;
        }
        if self.menu.is_none() && (chiudi || ui.premuto(tasti::ESC) || (ui.clic_fuori(r) && ui.s.sopra.is_none_or(|k| ui.s.nodo(k).is_none_or(|n| n.strato != 3)))) {
            ui.consuma();
            self.chiudi_pannello(ui);
        }
    }

    pub fn gruppo(ui: &mut Ui, x: Rett, y: f32, testo: &str) -> f32 {
        ui.testo(x.x, y, testo, Stile::Secondario, ui.tema.secondario, Allinea::Inizio);
        y + 24.
    }

    fn pannello_profili(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        let y = self.memoria_integrata(ui, x) + 28.;
        let y = Self::gruppo(ui, x, y, t("profiliPc"));
        let y = self.valori_salvati(ui, rett(x.x, y, x.l, 0.)) + 32.;
        let y = Self::gruppo(ui, x, y, t("assegnazioni"));
        self.gruppi_pulsanti(ui, rett(x.x, y, x.l, 0.))
    }

    /// La scheda Profili, dalla domanda più importante in giù: chi comanda il mouse, poi i valori da rimettere con un
    /// clic e i gruppi di pulsanti, affiancati se c'è posto.
    pub fn vista_profili(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let r = self.area(l, a);
        let largo = r.l.min(1120.);
        let area = rett(((l - largo) / 2.).round(), r.y, largo, r.a);
        self.scorrevole(ui, area, |io, ui, q| {
            const STACCO: f32 = 16.;
            let chi = io.pref.layout.visibili("profili");
            // La memoria sta sempre da sola: le altre due sono dello stesso peso.
            let coppia = q.l >= 780. && chi.iter().filter(|&&c| c != 0).count() == 2;
            let testa = |c: usize| if c == 0 { 14. } else { 62. };
            let alto = |io: &Self, c: usize| io.alti_profili[c] + testa(c) + if c == 0 { 16. } else { 24. };
            let pari = alto(io, 1).max(alto(io, 2));
            let mut posti = vec![];
            let (mut y, mut prima) = (q.y, None);
            for &c in &chi {
                if c == 0 || !coppia {
                    posti.push((c, rett(q.x, y, q.l, alto(io, c))));
                    y += alto(io, c) + STACCO;
                } else if let Some(alta) = prima {
                    posti.push((c, rett(q.x + (q.l + STACCO) / 2., alta, (q.l - STACCO) / 2., pari)));
                } else {
                    posti.push((c, rett(q.x, y, (q.l - STACCO) / 2., pari)));
                    prima = Some(y);
                    y += pari + STACCO;
                }
            }
            let titoli = ["", t("profiliPc"), t("assegnazioni")];
            for (c, posto) in posti {
                let dentro = if c == 0 {
                    ui.t.lastra(posto, TONDO, &ui.tema.clone());
                    rett(posto.x + 24., 0., posto.l - 48., 0.)
                } else {
                    ui.pannello(posto, titoli[c])
                };
                let x = rett(dentro.x, posto.y + testa(c), dentro.l, 0.);
                let fine = match c {
                    0 => io.memoria_integrata(ui, x),
                    1 => io.valori_salvati(ui, x),
                    _ => io.gruppi_pulsanti(ui, x),
                };
                if c == 1 {
                    let k = rett(posto.destra() - 52., posto.y + 14., 32., 32.);
                    if ui.icona_pulsante(id("altro valori"), k, Icona::Punti, t("altreAzioni"), Some(matches!(io.menu, Some((Menu::ValoriAltro, _))))) {
                        io.apri_menu(ui, Menu::ValoriAltro, k, None);
                    }
                }
                let alto = (fine - x.y).max(40.);
                if (alto - io.alti_profili[c]).abs() > 0.5 {
                    io.alti_profili[c] = alto;
                    ui.s.ridisegna = true;
                }
            }
            y - STACCO
        });
    }

    /// Una scelta in un elenco dove ne vale una sola: il pallino, il nome, sotto cosa contiene. `destra` resta libera.
    /// `vera`: è già così, non solo chiesta. Finché non lo è il pallino resta vuoto.
    #[allow(clippy::too_many_arguments)]
    fn scelta(ui: &mut Ui, k: Id, r: Rett, nome: &str, nota: &str, qui: bool, vera: bool, destra: f32, spento: bool) -> bool {
        let tema = ui.tema;
        let zona = rett(r.x, r.y, r.l - destra, r.a);
        let q = ui.tocca(k, zona, Ruolo::Radio, nome, Extra { valore: (!nota.is_empty()).then(|| nota.into()), scelto: Some(qui), spento, ..Default::default() });
        // La riga si accende tutta, anche sotto il tasto che ha a destra.
        let (caldo, su, pieno) = ui.in_zona(r.stringi(-8.), |ui| (ui.anima(k ^ 1, f32::from(q.sopra), 100.), ui.anima(k ^ 2, f32::from(qui), 160.), ui.anima(k ^ 4, f32::from(qui && vera), 160.)));
        let velo = if spento { 0.45 } else { 1. };
        let tondo = concentrico(TONDO, 12.);
        ui.t.riempi(r, tondo, ui.velina(0.05 * caldo * (1. - su)));
        ui.t.riempi(r, tondo, tema.scelto().alfa(su * velo));
        let (cx, cy) = (r.x + 22., r.cy());
        ui.t.anello_sottile(cx, cy, 8.5, 1.5, tema.secondario.verso(tema.accento, su).alfa(velo));
        ui.t.cerchio(cx, cy, 4.5 * pieno, tema.accento.alfa(velo));
        let tagliato = ui.etichetta(rett(r.x + 44., r.y, zona.l - 52., r.a), nome, nota, velo);
        ui.s.nodi.last_mut().unwrap().tagliato = tagliato;
        ui.anello(k, zona.stringi(2.), tondo);
        q.clic && !qui
    }

    /// Accesa, il mouse usa ciò che ha dentro; spenta, comanda Aero. Un clic su un profilo lo usa, "Modifica" lo apre.
    fn memoria_integrata(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        const RIGA: f32 = 56.;
        let Some(m) = self.mouse().cloned() else { return x.y };
        let tema = ui.tema;
        let mut y = x.y;
        let miei: Vec<_> = m.slot.iter().flatten().filter(|s| s.abilitato).cloned().collect();
        if miei.is_empty() {
            ui.testo(x.x, y + 6., t("memoria"), Stile::Titolo, tema.testo, Allinea::Inizio);
            // Se la memoria c'è ma non si è letta, il motivo è un altro.
            let testo = m.errore_memoria.as_deref().filter(|_| m.memoria_ok).map_or(t("memoriaNo"), errore);
            return y + 34. + ui.paragrafo(rett(x.x, y + 34., x.l, 0.), testo, Stile::Secondario, tema.secondario, 0, Allinea::Inizio) + 6.;
        }
        let (su, fermo) = (m.a_bordo(), m.assente.is_some());
        let usa = if miei.iter().any(|s| s.settore == m.attivo) { m.attivo } else { miei[0].settore };
        if ui.riga_interruttore(id("memoria integrata"), rett(x.x, y, x.l, RIGA), t("memoria"), t(if su { "memoriaAccesa" } else { "memoriaSpenta" }), su, fermo) {
            self.usa_memoria((!su).then_some(usa));
        }
        y += RIGA + 10.;
        y = Self::gruppo(ui, x, y, t("nelMouse"));
        let lm = ui.larghezza_alto(t("modifica"), 32.);
        for (i, s) in miei.iter().enumerate() {
            let r = rett(x.x - 12., y, x.l + 24., RIGA - 4.);
            let livelli: Vec<String> = s.x.iter().filter(|v| **v > 0).map(|v| numero((*v).into())).collect();
            let nota = format!("{} DPI  ·  {} Hz", livelli.join(", "), 125u32 << s.frequenza);
            if Self::scelta(ui, idn("fonte", i), r, &Self::nome_slot(s), &nota, su && m.attivo == s.settore, true, lm + 24., fermo) {
                self.usa_memoria(Some(s.settore));
            }
            let apre = ui.pulsante(idn("modifica profilo", i), rett(r.destra() - 12. - lm, r.cy() - 16., lm, 32.), t("modifica"), Peso::Secondario, false);
            // Chi ascolta deve sapere quale: a schermo lo dice la riga.
            ui.s.nodi.last_mut().unwrap().nome = format!("{}: {}", t("modifica"), Self::nome_slot(s));
            if apre {
                self.fonte = Some(Fonte::Slot(s.settore));
                self.vai(crate::app::Sezione::Sensibilita);
            }
            y += RIGA;
        }
        y - 4.
    }

    /// DPI, frequenza e sollevamento messi da parte con un nome.
    fn valori_salvati(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        const RIGA: f32 = 52.;
        let Some(m) = self.mouse().cloned() else { return x.y };
        let tema = ui.tema;
        let mut y = x.y;
        let bordo = m.a_bordo();
        // Con la memoria accesa comanda il mouse: invece di pulsanti morti si dice cosa fare.
        y += ui.paragrafo(rett(x.x, y, x.l, 0.), t(if bordo { "valoriMemoria" } else { "valoriSpiega" }), Stile::Secondario, if bordo { tema.ambra } else { tema.secondario }, 0, Allinea::Inizio) + 14.;
        let ora = Self::sessione(&m);
        let miei: Vec<(usize, crate::bozze::Profilo)> = self.q.profili.iter().cloned().enumerate().filter(|(_, p)| p.device_id == m.id && !p.automatic).collect();
        if miei.is_empty() {
            y += ui.paragrafo(rett(x.x, y, x.l, 0.), t("nessunProfilo"), Stile::Testo, tema.secondario, 0, Allinea::Inizio) + 16.;
        }
        for (i, p) in &miei {
            let r = rett(x.x - 12., y, x.l + 24., RIGA);
            let uguale = |dpi: u32, frequenza: u8, lod: u8| dpi == p.dpi as u32 && i32::from(frequenza) == p.rate && (!m.ha_lod || i32::from(lod) == p.lod + 1);
            let qui = !bordo && uguale(ora.dpi, ora.frequenza, ora.lod);
            // Scelto da chi usa Aero e confermato dal mouse sono due momenti: in mezzo lo si dice.
            let vera = uguale(m.letto.x, m.letto.frequenza, m.letto.lod);
            let valori = format!("{} DPI  ·  {} Hz", numero(p.dpi as u32), numero(125 << p.rate));
            let nota = if qui && !vera { format!("{valori}  ·  {}", t("inAttesa")) } else { valori };
            let adatto = p.adatto(&m.id, &m.dpis, &m.frequenze) && !bordo && m.assente.is_none();
            if Self::scelta(ui, idn("applica", *i), r, &p.name, &nota, qui, vera, 48., !adatto) {
                self.chiedi(Comando::ApplicaProfilo(m.id.clone(), *i));
            }
            if ui.icona_pulsante(idn("elimina p", *i), rett(r.destra() - 12. - 32., r.cy() - 16., 32., 32.), Icona::Chiudi, &format!("{}: {}", t("elimina"), p.name), None) {
                self.chiedi(Comando::EliminaProfilo(*i, p.clone()));
                self.togli(ui, crate::comandi::Tolto::Profilo(*i, p.clone()));
            }
            y += RIGA + 4.;
        }
        y += 10.;
        // Il nome è facoltativo: senza, bastano i numeri.
        let lp = ui.larghezza_pulsante(t("salvaProfilo"));
        let r = rett(x.x, y, x.l - lp - 8., 40.);
        ui.casella(id("nome profilo"), r, false);
        let mut nome = std::mem::take(&mut self.nome_profilo);
        let e = ui.campo(id("nome profilo"), r, &mut nome, &Campo { nome: t("nomeProfilo"), segnaposto: t("nomeProfilo"), bordo_x: 18., massimo: 60, ..Default::default() });
        self.nome_profilo = nome;
        if ui.pulsante(id("salva profilo"), rett(x.destra() - lp, y, lp, 40.), t("salvaProfilo"), Peso::Secondario, false) || e.invio {
            let n = std::mem::take(&mut self.nome_profilo);
            let n = if n.trim().is_empty() { format!("{} DPI, {} Hz", numero(ora.dpi), 125u32 << ora.frequenza) } else { n };
            self.chiedi(Comando::SalvaProfilo(m.id.clone(), n));
        }
        y + 40.
    }

    /// Più gruppi di pulsanti per lo stesso mouse, uno per gioco.
    fn gruppi_pulsanti(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        let Some(m) = self.mouse().cloned() else { return x.y };
        let mut y = x.y + ui.paragrafo(rett(x.x, x.y, x.l, 0.), t("assegnazioniSpiega"), Stile::Secondario, ui.tema.secondario, 0, Allinea::Inizio) + 14.;
        let ora = self.archivio.gruppo_ora(&m.id).cloned();
        let miei: Vec<crate::macros::ProfiloSoftware> = self.archivio.doc.profiles.iter().filter(|p| p.device_id == m.id).cloned().collect();
        let mut nuovo = None;
        if miei.is_empty() {
            // Finché non si assegna nulla il gruppo non esiste ancora, ma è lì che finirà la prima scelta.
            Self::scelta(ui, idn("software", 0), rett(x.x - 12., y, x.l + 24., 44.), t("gruppoPrimo"), "", true, true, 0., false);
            y += 48.;
        }
        for (i, p) in miei.iter().enumerate() {
            let nota = p.program.as_ref().map_or(String::new(), |x| con("gruppoCon", &x.name));
            let r = rett(x.x - 12., y, x.l + 24., if nota.is_empty() { 44. } else { 52. });
            let rk = rett(r.destra() - 12. - 32., r.cy() - 16., 32., 32.);
            if self.rinomina.as_ref().is_some_and(|x| x.0 == p.id) {
                self.campo_gruppo(ui, rett(r.x + 32., r.cy() - 20., rk.x - r.x - 40., 40.), p);
            } else if Self::scelta(ui, idn("software", i), r, Self::nome_gruppo(p), &nota, Some(&p.id) == ora.as_ref(), true, 48., false) {
                nuovo = Some((p.id.clone(), None));
            }
            let aperto = matches!(self.menu, Some((Menu::Gruppo(j) | Menu::GruppoProgramma(j), _)) if j == i);
            if ui.icona_pulsante(idn("altro gruppo", i), rk, Icona::Punti, &format!("{}: {}", Self::nome_gruppo(p), t("altreAzioni")), Some(aperto)) {
                self.apri_menu(ui, Menu::Gruppo(i), rk, None);
            }
            y += r.a + 4.;
        }
        y += 10.;
        if self.pulsante_secondario(ui, "nuovo software", x.x, y, t("nuovoProfilo"), false) {
            // Il gruppo di partenza si crea adesso, se non c'era: senza, il nuovo sarebbe l'unico.
            let _ = self.archivio.profilo(&m.id);
            let quanti = self.archivio.doc.profiles.iter().filter(|p| p.device_id == m.id).count();
            nuovo = Some((crate::macros::nuovo_id().replace('-', ""), Some(format!("{} {}", t("gruppo"), quanti + 1))));
            // Nasce già pronto per ricevere il nome del gioco.
            self.rinomina = nuovo.as_ref().map(|(chi, nome)| (chi.clone(), nome.clone().unwrap_or_default()));
            ui.s.fuoco = Some(id("nome gruppo"));
        }
        if let Some((chi, nome)) = nuovo {
            let r = self.archivio.cambia(|d| {
                if let Some(nome) = nome {
                    d.profiles.push(crate::macros::ProfiloSoftware { device_id: m.id.clone(), id: chi.clone(), name: nome, program: None });
                }
                d.active_profiles.insert(m.id.clone(), chi);
            });
            // Una scelta fatta a mano vale più del programma che c'era davanti.
            self.archivio.dal_programma = None;
            match r {
                Ok(()) => self.effetti.push(Effetto::Attiva(true)),
                Err(e) => self.avvisa(ui.s.ora, errore(&e), true),
            }
        }
        y + 40.
    }

    pub fn nome_gruppo(p: &crate::macros::ProfiloSoftware) -> &str {
        if p.name == "Default" { t("gruppoPrimo") } else { &p.name }
    }

    /// Il nome si cambia al suo posto, nella riga. Vuoto resta quello di prima.
    fn campo_gruppo(&mut self, ui: &mut Ui, r: Rett, p: &crate::macros::ProfiloSoftware) {
        let k = id("nome gruppo");
        ui.casella(k, r, false);
        let mut nome = self.rinomina.take().map(|x| x.1).unwrap_or_default();
        let e = ui.campo(k, r, &mut nome, &Campo { nome: t("rinomina"), segnaposto: Self::nome_gruppo(p), bordo_x: 16., massimo: 40, ..Default::default() });
        if !(e.esce || e.invio || e.annulla) {
            self.rinomina = Some((p.id.clone(), nome));
            return;
        }
        let nome = nome.trim().to_string();
        if !e.annulla && !nome.is_empty() && nome != Self::nome_gruppo(p) {
            let r = self.archivio.cambia(|d| d.profiles.iter_mut().filter(|x| x.id == p.id && x.device_id == p.device_id).for_each(|x| x.name = nome.clone()));
            if let Err(e) = r {
                self.avvisa(ui.s.ora, errore(&e), true);
            }
        }
        if e.invio || e.annulla {
            ui.s.fuoco = None;
        }
    }

    /// Le azioni dei tre puntini di un gruppo.
    pub fn azione_gruppo(&mut self, ui: &mut Ui, i: usize, azione: usize) {
        let Some(m) = self.mouse().map(|m| m.id.clone()) else { return };
        let Some((posto, p)) = self.archivio.doc.profiles.iter().cloned().enumerate().filter(|(_, p)| p.device_id == m).nth(i) else { return };
        match azione {
            0 => {
                self.rinomina = Some((p.id.clone(), Self::nome_gruppo(&p).to_string()));
                ui.s.fuoco = Some(id("nome gruppo"));
            }
            1 => {
                self.programmi = crate::sistema::programmi_aperti();
                let r = ui.s.nodo(idn("altro gruppo", i)).map_or(rett(0., 0., 0., 0.), |n| n.r);
                self.apri_menu(ui, Menu::GruppoProgramma(i), r, None);
            }
            _ => {
                let legami = self.archivio.doc.bindings.iter().filter(|b| b.device_id == m && b.profile == p.id).cloned().collect();
                let era_scelto = self.archivio.doc.active_profiles.get(&m) == Some(&p.id);
                let r = self.archivio.cambia(|d| {
                    d.profiles.remove(posto);
                    d.bindings.retain(|b| !(b.device_id == m && b.profile == p.id));
                    if era_scelto && let Some(altro) = d.profiles.iter().find(|x| x.device_id == m).map(|x| x.id.clone()) {
                        d.active_profiles.insert(m.clone(), altro);
                    }
                });
                match r {
                    Ok(()) => {
                        self.togli(ui, crate::comandi::Tolto::Gruppo { p, posto, legami, era_scelto });
                        self.effetti.push(Effetto::Attiva(true));
                    }
                    Err(e) => self.avvisa(ui.s.ora, errore(&e), true),
                }
            }
        }
    }
    /// `quale` conta dall'elenco dei programmi aperti; nulla toglie il legame.
    pub fn lega_programma(&mut self, ora: f64, i: usize, quale: Option<crate::macros::Programma>) {
        let Some(m) = self.mouse().map(|m| m.id.clone()) else { return };
        let Some(chi) = self.archivio.doc.profiles.iter().filter(|p| p.device_id == m).nth(i).map(|p| p.id.clone()) else { return };
        let r = self.archivio.cambia(|d| {
            for p in d.profiles.iter_mut().filter(|p| p.device_id == m) {
                if p.id == chi {
                    p.program = quale.clone();
                } else if quale.is_some() && p.program.as_ref().map(|x| &x.file) == quale.as_ref().map(|x| &x.file) {
                    // Un programma accende un gruppo solo.
                    p.program = None;
                }
            }
        });
        if let Err(e) = r {
            self.avvisa(ora, errore(&e), true);
        }
    }

    fn pannello_luci(&mut self, ui: &mut Ui, x: Rett) -> f32 {
        let tema = ui.tema;
        let Some(m) = self.mouse().cloned() else { return x.y };
        let mut y = x.y;
        if m.zone.is_empty() {
            return y + ui.paragrafo(rett(x.x, y, x.l, 0.), t("luceNo"), Stile::Testo, tema.secondario, 0, Allinea::Inizio) + 12.;
        }
        for z in m.zone.iter().filter(|z| z.fisso || z.spegnibile) {
            let i = usize::from(z.indice);
            let nome = if z.posto == 2 { "Logo".into() } else { con("zona", i + 1) };
            let su = z.effetto != 0;
            if ui.riga_interruttore(idn("luce", i), rett(x.x, y, x.l, 40.), &nome, "", su, !(z.fisso && z.spegnibile)) {
                self.chiedi(Comando::Luce(m.id.clone(), z.indice, !su, z.rgb));
            }
            y += 48.;
            for (j, c) in crate::tastiera_vista::COLORI.iter().enumerate() {
                let rgb = [(c >> 16) as u8, (c >> 8) as u8, *c as u8];
                if crate::tastiera_vista::campione(ui, idn("colore luce", i * 16 + j), x.x + j as f32 * 36., y, *c, su && z.rgb == rgb, false) {
                    self.chiedi(Comando::Luce(m.id.clone(), z.indice, true, rgb));
                }
            }
            y += 48.;
        }
        y + ui.paragrafo(rett(x.x, y, x.l, 0.), t("luceSessione"), Stile::Secondario, tema.secondario, 0, Allinea::Inizio) + 12.
    }
}
