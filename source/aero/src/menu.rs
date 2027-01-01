//! Menu di vetro: dispositivi, profili, livelli, conferma di scrittura, macro.

use crate::app::{App, Cosa, Effetto, Fonte, Menu};
use crate::componenti::Peso;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{con, numero, t};
use crate::macros::{self, Tipo, passo};
use crate::motore::Comando;
use crate::tema::{MARGINE, Stile};
use crate::ui::*;

const RIGA: f32 = 36.;
/// La molla del rinculo di un pulsante del mouse, accanto alle altre sue.
pub const RINCULO: Id = 9;

struct V {
    k: Id,
    testo: String,
    nota: String,
    qui: bool,
    spento: bool,
    stacco: bool,
}
fn v(k: Id, testo: impl Into<String>) -> V {
    V { k, testo: testo.into(), nota: String::new(), qui: false, spento: false, stacco: false }
}

fn liscio(da: f32, a: f32, x: f32) -> f32 {
    let t = ((x - da) / (a - da)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Una goccia che si stacca da un comando e diventa la sua superficie. Nessun copione a tempo: ogni parte ha la
/// sua molla, e ognuna parte quando un'altra è arrivata abbastanza avanti. Così la si può richiamare in ogni
/// momento e riparte da dove si trova, con la velocità che ha. Il vetro è solo la materia: spento, la goccia si muove
/// uguale ed è piena.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bolla {
    /// Quanto è uscita dal comando, e quanto corre.
    via: f32,
    corre: f32,
    /// Quanto è cresciuta in larghezza e in altezza verso la forma finale.
    x: f32,
    y: f32,
    /// Il tremito dopo lo strappo, e la punta che ognuna delle due ritira.
    trema: f32,
    coda: f32,
    apre: bool,
    staccata: bool,
    strappo: bool,
    fusione: bool,
}

impl Bolla {
    /// Già aperta del tutto.
    pub fn intera() -> Self {
        Self { via: 1., x: 1., y: 1., apre: true, staccata: true, ..Default::default() }
    }
    /// Uscita, larghezza e altezza: ciò che si muove, per controllare che non scatti.
    #[cfg(test)]
    pub fn passi(&self) -> [f32; 3] {
        [self.via, self.x, self.y]
    }
    pub fn si_vede(&self) -> bool {
        self.apre || self.via > 0.004 || self.x.max(self.y) > 0.002
    }

    /// Un passo di tutte le molle. `rinculo` è quella del comando, che sente lo strappo e il ritorno.
    pub fn muovi(mut self, ui: &mut Ui, k: Id, rinculo: Id, apre: bool) -> Self {
        self.apre = apre;
        if ui.s.riduci {
            let v = f32::from(apre);
            for i in 1..4 {
                ui.s.ferma_molla(k ^ i, v);
            }
            return Self { via: v, x: v, y: v, apre, staccata: apre, ..Default::default() };
        }
        // Il ponte che si spezza dà un colpo a tutte e due; tornando, il comando la inghiotte e si gonfia.
        if std::mem::take(&mut self.strappo) {
            ui.urta(k ^ 4, 5.5);
            ui.urta(rinculo, -2.4);
            ui.s.ferma_molla(k ^ 5, 1.);
        }
        if std::mem::take(&mut self.fusione) {
            ui.urta(rinculo, 2.8);
        }
        let grande = self.x.max(self.y);
        let (meta_via, meta) = if apre { (1., if self.staccata { liscio(0.8, 1., self.via) } else { 0. }) } else { (liscio(0.03, 0.4, grande), 0.) };
        // Aprendo cede un filo oltre e torna; chiudendo rientra svelta e senza rimbalzi.
        let (v, x, y) = if apre { ((250., 23.), (210., 22.5), (280., 26.5)) } else { ((330., 33.), (400., 40.), (330., 36.)) };
        (self.via, self.corre) = ui.molla_fine(k ^ 1, meta_via, v.0, v.1, 0.0015);
        self.x = ui.molla_fine(k ^ 2, meta, x.0, x.1, 0.0004).0;
        self.y = ui.molla_fine(k ^ 3, meta, y.0, y.1, 0.0004).0;
        self.trema = ui.molla_fine(k ^ 4, 0., 520., 15., 0.003).0;
        self.coda = ui.molla_fine(k ^ 5, 0., 420., 38., 0.004).0.clamp(0., 1.);
        self
    }
}

impl App {
    /// La superficie di un menu: si stacca dal comando che lo apre, qualunque sia.
    pub fn esce(&mut self, ui: &mut Ui, anc: Rett, r: Rett, raggio: f32, o: f32) {
        self.bolla_menu = self.bolla(ui, anc, r, raggio, self.bolla_menu, o);
    }

    pub fn disegna_menu(&mut self, ui: &mut Ui, l: f32, a: f32) {
        // La ricerca ha la sua goccia, che nasce dalla pillola in alto; tutti gli altri menu usano questa.
        let rinculo = match self.menu.as_ref().or(self.uscita.as_ref()).map(|m| &m.0) {
            Some(Menu::Pulsante { quale, .. }) => id(quale) ^ RINCULO,
            _ => id("rinculo menu"),
        };
        let aperto = self.menu.as_ref().is_some_and(|m| !matches!(m.0, Menu::Comandi(_)));
        self.bolla_menu = self.bolla_menu.muovi(ui, id("menu bolla"), rinculo, aperto);
        if let Some((m, anc)) = self.menu.clone() {
            // Il clic che apre il menu non deve anche chiuderlo o sceglierne una voce.
            ui.s.modale = true;
            if ui.anima(id("menu apre"), 1., 230.) == 0. && matches!(ui.evento, Evento::Su(_)) {
                ui.consuma();
            }
            let o = ui.anima(id("menu apre"), 1., 230.);
            let r = self.un_menu(ui, l, a, m, anc, true, o);
            if ui.premuto(tasti::ESC) {
                ui.consuma();
                self.chiudi_menu(ui);
                self.comandi_subito(ui, false);
            } else if self.menu.is_some() && ui.clic_fuori(r) && ui.s.sopra.is_none_or(|k| ui.s.nodo(k).is_none_or(|n| n.strato != 3)) {
                self.chiudi_menu(ui);
            }
        } else if let Some((m, anc)) = self.uscita.clone() {
            // La ricerca torna nel suo pulsante come una goccia: le serve un attimo in più.
            let o = ui.anima(id("menu esce"), 0., if matches!(m, Menu::Comandi(_)) { 300. } else { 150. });
            // La ricerca ha finito quando la sua goccia è rientrata, non a un tempo fissato.
            let goccia = if matches!(m, Menu::Comandi(_)) { self.bolla_cerca } else { self.bolla_menu };
            if o <= 0.01 && (ui.s.riduci || !goccia.si_vede()) {
                self.uscita = None;
                return;
            }
            // Mentre svanisce si vede ma non esiste più per puntatore, tastiera e lettori.
            let n = ui.s.nodi.len();
            let (e, f) = (std::mem::replace(&mut ui.evento, Evento::Nessuno), ui.s.fuoco.take());
            let scorri = self.scorri;
            self.un_menu(ui, l, a, m, anc, false, o);
            self.scorri = scorri;
            ui.s.nodi.truncate(n);
            (ui.evento, ui.s.fuoco) = (e, f);
        }
    }

    /// Un menu nasce dal pulsante che lo apre: la superficie cresce da lì fino alla sua forma, come
    /// una goccia che si allarga, e ciò che contiene compare quando c'è posto. Chiudendo torna indietro.
    pub fn nasce(&mut self, ui: &mut Ui, anc: Rett, r: Rett, raggio: f32, o: f32) {
        let tema = ui.tema;
        if ui.s.riduci || o >= 1. {
            ui.t.vetro(r, raggio, &tema, o);
            ui.t.dentro_con(r, raggio, o);
            return;
        }
        // Un filo oltre la misura, poi torna: è ciò che la fa sembrare viva e non una tendina.
        let p = o + 0.07 * (o * std::f32::consts::PI).sin();
        let da = if anc.l <= 0. && anc.a <= 0. { rett(r.cx() - 30., r.y, 60., 36.) } else { rett(anc.x, anc.y, anc.l.max(8.), anc.a.max(8.)) };
        let m = |a: f32, b: f32| a + (b - a) * p;
        let forma = rett(m(da.x, r.x), m(da.y, r.y), m(da.l, r.l), m(da.a, r.a));
        let tondo = m((da.a / 2.).min(raggio.max(18.)), raggio).min(forma.a / 2.).min(forma.l / 2.);
        ui.t.vetro(forma, tondo, &tema, (o * 3.).min(1.));
        ui.t.dentro_con(forma, tondo, ((o - 0.3) / 0.7).clamp(0., 1.));
    }

    /// Come `nasce`, ma la superficie si stacca dal comando come una goccia da un'altra: vedi `Bolla`.
    pub fn bolla(&mut self, ui: &mut Ui, anc: Rett, r: Rett, raggio: f32, mut b: Bolla, o: f32) -> Bolla {
        if ui.s.riduci || anc.l <= 0. || anc.a <= 0. {
            self.nasce(ui, anc, r, raggio, if ui.s.riduci { o } else { b.x.min(b.y).clamp(0., 1.) });
            return b;
        }
        use crate::gfx::fra;
        use crate::liquido::{Liquido, ROTTURA};
        let tema = ui.tema;
        let r1 = (anc.a / 2.).min(anc.l / 2.);
        // Da dove esce: il punto del comando più vicino alla meta. Da una pillola lunga mai proprio dallo spigolo.
        let orlo = r1 + (anc.l - 2. * r1) * 0.25;
        let c1 = (fra(r.cx(), anc.x + orlo, anc.destra() - orlo), anc.cy());
        // Cade soprattutto in giù, piegando appena verso la meta: così non passa sopra i comandi accanto.
        let dy = fra(c1.1, r.y + raggio, r.basso() - raggio) - c1.1;
        let dx = (fra(c1.0, r.x + raggio, r.destra() - raggio) - c1.0).clamp(-0.4 * dy.abs(), 0.4 * dy.abs());
        let lontano = dx.hypot(dy).max(1.);
        let (vx, vy) = (dx / lontano, dy / lontano);
        // La goccia: cresce uscendo, e in corsa si allunga nel verso in cui va, sempre con la stessa quantità di materia.
        let r2 = r1 * (0.55 + 0.6 * liscio(0., 1., b.via));
        let via = (r1 + r1 * 1.15 + ROTTURA + 14.) * b.via;
        let goccia = (c1.0 + vx * via, c1.1 + vy * via);
        let cresce = b.x.min(b.y).clamp(0., 1.);
        let lunga = 1. + (b.corre.abs() * 0.032).min(0.26) * (1. - cresce);
        let verso = vy * vy - vx * vx;
        let (gl, ga) = (r2 * lunga.powf(-verso), r2 * lunga.powf(verso));
        // Larghezza e altezza arrivano ognuna coi suoi tempi: è questo che la fa sembrare molle e non ritagliata.
        let m = |da: f32, a: f32, p: f32| da + (a - da) * p;
        // Il tremito dello strappo la schiaccia e la allunga di pochi punti, quanto basta su una goccia come su un pannello.
        let t = 40. * b.trema;
        let (l, a) = ((m(2. * gl, r.l, b.x) + t).max(8.), (m(2. * ga, r.a, b.y) - t).max(8.));
        let (cx, cy) = (m(goccia.0, r.cx(), b.x), m(goccia.1, r.cy(), b.y));
        let forma = rett(cx - l / 2., cy - a / 2., l, a);
        // Resta tonda finché è una goccia, poi prende gli angoli della sua forma.
        let mezzo = l.min(a) / 2.;
        let tondo = m(mezzo, raggio.min(mezzo), liscio(0.15, 0.95, cresce));
        // Finché è goccia è un ovale: il cerchio che combacia con la sua punta è quello a cui si attacca il ponte.
        let uovo = 1. - liscio(0., 0.14, cresce);
        let raggi = (m(tondo, l / 2., uovo), m(tondo, a / 2., uovo));
        let mut corpo = Liquido { madre: Some(anc), figlia: forma, raggi, attaccate: !b.staccata, coda: b.coda };
        let stacco = corpo.attacchi().map_or(0., |a| a.2);
        // Strappata non si riattacca crescendo; rientrando invece il ponte torna appena le due si avvicinano.
        if b.apre && !b.staccata && stacco >= ROTTURA * 0.97 || b.apre && cresce > 0.2 {
            if !b.staccata {
                b.strappo = true;
            }
            b.staccata = true;
        } else if !b.apre && b.staccata && cresce < 0.12 && stacco < ROTTURA * 0.9 {
            (b.staccata, b.fusione) = (false, true);
        }
        corpo.attaccate = !b.staccata;
        // Finché è goccia è fatta come il comando da cui esce; allargandosi diventa la materia dei menu.
        let vero = liscio(0.16, 0.5, cresce);
        let di_vetro = ui.t.di_vetro(crate::gfx::V_PULSANTI) || ui.t.di_vetro(crate::gfx::V_MENU);
        let menu = tema.superficie.verso(tema.attiva, 0.35);
        let pieno = (!di_vetro).then(|| tema.sfondo.verso(tema.testo, 0.17).verso(menu, liscio(0., 0.3, cresce)));
        // Una materia piena non si mescola con un'altra: resta sotto finché l'altra non l'ha coperta.
        let resta = if ui.t.di_vetro(crate::gfx::V_MENU) { 1. - vero } else { f32::from(vero < 1.) };
        ui.t.liquido(&corpo, &tema, resta, 0.12 * (1. - liscio(0., 0.3, cresce)), pieno);
        ui.t.vetro(forma, tondo, &tema, vero);
        ui.t.dentro_con(forma, tondo, liscio(0.62, 0.95, cresce));
        b
    }

    fn un_menu(&mut self, ui: &mut Ui, l: f32, a: f32, m: Menu, anc: Rett, vivo: bool, o: f32) -> Rett {
        match m {
            Menu::Pulsante { quale, pagina, cerca } => self.menu_pulsante(ui, l, a, anc, quale, pagina, cerca, vivo, o),
            Menu::Colore => self.menu_colore(ui, l, a, anc, o),
            Menu::Icone => self.menu_icone(ui, l, a, anc, o),
            Menu::Conferma => self.menu_conferma(ui, l, a, anc, vivo, o),
            Menu::Comandi(cerca) => self.menu_comandi(ui, l, a, cerca, vivo, o),
            _ => self.menu_semplice(ui, l, a, m, anc, vivo, o),
        }
    }

    /// Prima le quattro di sempre, poi le diagonali e quella dal centro.
    fn voci_direzione(&self) -> Vec<V> {
        use crate::tastiera_vista::VERSI;
        VERSI.iter().enumerate().map(|(i, (freccia, nome))| V { nota: (*freccia).into(), qui: self.quadro_luci.direzione == i, stacco: i == 4, ..v(idn("direzione m", i), t(nome)) }).collect()
    }

    fn voci_spessore(&self) -> Vec<V> {
        crate::tastiera_vista::SPESSORI.iter().enumerate().map(|(i, n)| V { qui: usize::from(self.quadro_luci.spessore) == i, ..v(idn("spessore m", i), t(n)) }).collect()
    }

    /// Il predefinito e i cinque profili, ognuno con la luce che Aero ricorda; in fondo il salvataggio nella tastiera.
    /// La luce che Armoury Crate aveva in questo profilo, se è diversa da quella di adesso.
    fn luce_di_armoury(&self) -> Option<crate::keyboard::Frame> {
        let n = self.profilo_ora()?;
        let sua = self.la_fuori.armoury.get(&n)?;
        let uguale = serde_json::from_value::<crate::keyboard::Frame>(self.luce_k()["profiles"][n.to_string()].clone()).is_ok_and(|f| crate::keyboard::Frame { pace: None, ..f } == *sua);
        (!uguale).then(|| sua.clone())
    }
    fn voci_profilo_tastiera(&self) -> Vec<V> {
        let lu = self.luce_k();
        let ora = self.profilo_ora();
        let luce = |n: u8| Self::luce_del_profilo(&lu, n);
        [6u8, 1, 2, 3, 4, 5].into_iter().map(|n| V { nota: luce(n), qui: ora == Some(n), ..v(idn("profilo t", n.into()), crate::tastiera_vista::nome_profilo(n)) })
            .chain([V { stacco: true, spento: lu["accepted"].is_null() || lu["stored"] == true, ..v(idn("profilo t", 9), t(if lu["stored"] == true { "salvataTastiera" } else { "salvaTastiera" })) }])
            .chain((!self.la_fuori.armoury.is_empty()).then(|| V { spento: self.luce_di_armoury().is_none(), ..v(idn("profilo t", 8), t("riprendiArmoury")) })).collect()
    }

    fn voci_menu(&self, m: &Menu) -> Vec<V> {
        let Some(mouse) = self.mouse() else {
            return match m {
                Menu::MacroAltro => self.voci_macro_altro(),
                Menu::Direzione => self.voci_direzione(),
                Menu::Spessore => self.voci_spessore(),
                Menu::ProfiloTastiera => self.voci_profilo_tastiera(),
                _ => vec![],
            };
        };
        match m {
            Menu::Livello(i) => {
                let liv = self.livelli(mouse);
                let acceso = liv.enabled[*i];
                let mut e = vec![];
                match self.fonte_ora(mouse) {
                    Fonte::App => e.push(V { spento: !acceso || self.riga_in_uso(mouse, &liv) == Some(*i), ..v(idn("livello m", 0), t("usaLivello")) }),
                    Fonte::Slot(n) => {
                        e.push(V { spento: !acceso || liv.in_uso() == *i, ..v(idn("livello m", 0), t("predefinito")) });
                        let s = mouse.slot(n).unwrap();
                        let o = crate::bozze::Livelli::da_slot(s, mouse.spenti.get(&n));
                        e.push(V { nota: numero(o.dpi[*i].into()), spento: o.dpi[*i] == liv.dpi[*i] && o.enabled[*i] == acceso, ..v(idn("livello m", 1), t("ripristinaLivello")) });
                    }
                }
                e.push(V { stacco: true, ..v(idn("livello m", 2), t(if acceso { "spegniLivello" } else { "accendiLivello" })) });
                e
            }
            Menu::Direzione => self.voci_direzione(),
            Menu::Spessore => self.voci_spessore(),
            Menu::ProfiloTastiera => self.voci_profilo_tastiera(),
            Menu::MacroAltro => self.voci_macro_altro(),
            Menu::MacroAggiungi => vec![v(idn("aggiungi", 0), t("aggTasto")), v(idn("aggiungi", 1), t("aggClic")), v(idn("aggiungi", 2), t("aggPausa"))],
            Menu::Evento(i) => {
                let Some(m) = &self.bozza_macro else { return vec![] };
                let Some(p) = m.events.get(*i) else { return vec![] };
                let mut e = vec![];
                if p.kind.clic() {
                    for (j, n) in macros::PULSANTI.iter().enumerate() {
                        e.push(V { qui: p.value == j as i32 + 1, ..v(idn("clic evento", j), t(&format!("m.{n}"))) });
                    }
                } else if p.kind != Tipo::Pausa {
                    e.push(v(idn("evento", 0), t("cambiaTasto")));
                }
                let b = crate::macro_vista::blocchi(&m.events);
                e.push(V { stacco: p.kind.clic(), spento: b.first().is_some_and(|b| b.da == *i), ..v(idn("evento", 1), t("spostaSx")) });
                e.push(V { spento: b.last().is_some_and(|b| b.da == *i), ..v(idn("evento", 2), t("spostaDx")) });
                e.push(V { nota: t("tastoCanc").into(), stacco: true, ..v(idn("evento", 3), t("elimina")) });
                e
            }
            Menu::Gruppo(_) => {
                let quanti = self.archivio.doc.profiles.iter().filter(|p| p.device_id == mouse.id).count();
                vec![v(idn("gruppo m", 0), t("rinomina")), v(idn("gruppo m", 1), t("gruppoProgramma")), V { stacco: true, spento: quanti < 2, ..v(idn("gruppo m", 2), t("elimina")) }]
            }
            Menu::GruppoProgramma(i) => {
                let suo = self.archivio.doc.profiles.iter().filter(|p| p.device_id == mouse.id).nth(*i).and_then(|p| p.program.clone());
                // Il programma già legato resta in elenco anche se adesso è chiuso.
                let mut e = vec![V { qui: suo.is_none(), ..v(idn("programma", 0), t("nessunProgramma")) }];
                e.extend(self.scelte_programma(suo.as_ref()).iter().enumerate().map(|(j, p)| V { qui: suo.as_ref().is_some_and(|s| s.file == p.file), stacco: j == 0, ..v(idn("programma", j + 1), p.name.clone()) }));
                e.push(V { stacco: true, spento: true, ..v(idn("programma", 99), t("apriProgramma")) });
                e
            }
            Menu::ValoriAltro => {
                let miei = self.q.profili.iter().any(|p| p.device_id == mouse.id && !p.automatic);
                vec![v(idn("valori m", 0), t("importa")), V { spento: !miei, ..v(idn("valori m", 1), t("esporta")) }]
            }
            _ => vec![],
        }
    }

    fn scelte_programma(&self, suo: Option<&macros::Programma>) -> Vec<macros::Programma> {
        let mut v = self.programmi.clone();
        v.truncate(9);
        if let Some(s) = suo.filter(|s| !v.iter().any(|p| p.file == s.file)) {
            v.insert(0, s.clone());
        }
        v
    }

    fn voci_macro_altro(&self) -> Vec<V> {
        let ha = self.macro_scelta.is_some();
        vec![
            V { nota: format!("{} Z", t("tastoCtrl")), spento: !self.archivio.puo_annullare(), ..v(idn("macro m", 0), t("disfa")) },
            V { nota: format!("{} Y", t("tastoCtrl")), spento: !self.archivio.puo_ripetere(), ..v(idn("macro m", 1), t("ripeti")) },
            V { stacco: true, ..v(idn("macro m", 2), t("importa")) },
            v(idn("macro m", 3), t("esporta")),
            V { stacco: true, spento: !ha, ..v(idn("macro m", 4), t("duplica")) },
            V { spento: !ha, ..v(idn("macro m", 5), t("eliminaMacro")) },
        ]
    }

    fn menu_semplice(&mut self, ui: &mut Ui, l: f32, a: f32, m: Menu, anc: Rett, vivo: bool, o: f32) -> Rett {
        let voci = self.voci_menu(&m);
        if voci.is_empty() {
            self.menu = None;
            return anc;
        }
        let largo = voci.iter().map(|x| ui.t.largo(&x.testo, Stile::Testo) + if x.nota.is_empty() { 0. } else { ui.t.largo(&x.nota, Stile::Secondario).min(160.) + 24. }).fold(0., f32::max);
        // Largo almeno quanto il comando che lo apre, anche quando quello supera la misura solita.
        let largo = (largo + 32. + 16.).min(380.).max(anc.l.clamp(200., 460.));
        let stacchi = voci.iter().filter(|x| x.stacco).count() as f32;
        let alto = 16. + voci.len() as f32 * RIGA + stacchi * 9.;
        let x = if anc.l > 0. && anc.cx() > l / 2. { anc.destra() - largo } else { anc.x }.clamp(MARGINE, (l - MARGINE - largo).max(MARGINE));
        let y = if anc.basso() + 8. + alto <= a - 16. { anc.basso() + 8. } else { (anc.y - 8. - alto).max(16.) };
        let r = rett(x, y - 4. * (1. - o), largo, alto);
        self.esce(ui, anc, r, 22., o);
        ui.nodo(id("menu"), r, Ruolo::Finestra, "menu", Extra::default());
        let mut scelta = None;
        let mut y = r.y + 8.;
        for x in &voci {
            if x.stacco {
                ui.t.linea((r.x + 16., y + 4.5), (r.destra() - 16., y + 4.5), 1., ui.tema.bordo.alfa(0.3));
                y += 9.;
            }
            let b = std::mem::replace(&mut ui.blocca, x.spento);
            if ui.voce(x.k, rett(r.x + 8., y, r.l - 16., RIGA), &x.testo, &x.nota, false, x.qui) {
                scelta = Some(x.k);
            }
            ui.blocca = b;
            y += RIGA;
        }
        ui.t.fine_velo();
        ui.frecce_menu();
        if vivo && let Some(k) = scelta {
            self.chiudi_menu(ui);
            self.scegli(ui, &m, k);
        }
        r
    }

    fn scegli(&mut self, ui: &mut Ui, m: &Menu, k: Id) {
        let quale = |n: &str| (0..256).find(|&i| idn(n, i) == k);
        let ora = ui.s.ora;
        match m {
            Menu::Livello(i) => {
                let Some(mouse) = self.mouse().cloned() else { return };
                let prima = self.livelli(&mouse);
                let mut l = prima;
                match quale("livello m") {
                    Some(0) => l.stage = *i as u8,
                    Some(1) => {
                        if let Fonte::Slot(n) = self.fonte_ora(&mouse) {
                            let o = crate::bozze::Livelli::da_slot(mouse.slot(n).unwrap(), mouse.spenti.get(&n));
                            (l.dpi[*i], l.enabled[*i]) = (o.dpi[*i], o.enabled[*i]);
                        }
                    }
                    _ => l.enabled[*i] = !l.enabled[*i],
                }
                self.prova_livelli(ui, l, prima, quale("livello m") == Some(0));
            }
            Menu::Spessore => {
                if let Some(d) = quale("spessore m") {
                    self.quadro_luci.spessore = d as u8;
                    self.manda_luci(false);
                }
            }
            Menu::Direzione => {
                if let Some(d) = quale("direzione m") {
                    self.quadro_luci.direzione = d;
                    self.manda_luci(false);
                }
            }
            Menu::ProfiloTastiera => match quale("profilo t") {
                Some(n @ 1..=6) if self.profilo_ora() != Some(n as u8) => self.effetti.push(Effetto::Luci(crate::luci::Lavoro::Profilo(n as u8))),
                Some(9) => self.effetti.push(Effetto::Luci(crate::luci::Lavoro::Salva)),
                Some(8) => if let Some(f) = self.luce_di_armoury() {
                    self.riprendi_luce(&f);
                },
                _ => {}
            },
            Menu::MacroAltro => match quale("macro m") {
                Some(n @ (0 | 1)) => self.storia(n == 1, ora),
                Some(2) => self.effetti.push(Effetto::Importa(Cosa::Macro)),
                Some(3) => self.effetti.push(Effetto::Esporta(Cosa::Macro)),
                Some(4) => self.duplica_macro(ora),
                _ => self.elimina_macro(ui),
            },
            Menu::MacroAggiungi => {
                let nuovi = match quale("aggiungi") {
                    Some(0) => vec![passo(Tipo::TastoGiu, 65), passo(Tipo::TastoSu, 65)],
                    Some(1) => vec![passo(Tipo::ClicGiu, 1), passo(Tipo::ClicSu, 1)],
                    _ => vec![passo(Tipo::Pausa, 100)],
                };
                let tasto = quale("aggiungi") == Some(0);
                if let Some(m) = &mut self.bozza_macro {
                    let i = m.events.len();
                    m.events.extend(nuovi);
                    // Un tasto appena aggiunto aspetta subito di sapere quale sia.
                    self.cambia_tasto = tasto.then_some(i);
                    if tasto {
                        ui.s.fuoco = Some(idn("passo", i));
                    }
                    self.salva_macro(ora);
                }
            }
            Menu::Evento(i) => {
                if let Some(n) = quale("clic evento") {
                    self.cambia_valore(*i, n as i32 + 1, ora);
                } else {
                    match quale("evento") {
                        Some(0) => {
                            self.cambia_tasto = Some(*i);
                            ui.s.fuoco = Some(idn("passo", *i));
                        }
                        Some(n @ (1 | 2)) => {
                            let m = self.bozza_macro.as_ref().map(|m| crate::macro_vista::blocchi(&m.events)).unwrap_or_default();
                            if let Some(j) = m.iter().position(|b| b.da == *i) {
                                self.sposta_blocco(ui, j, if n == 1 { -1 } else { 1 });
                            }
                        }
                        _ => self.togli_blocco(*i, ora),
                    }
                }
            }
            Menu::Gruppo(i) => {
                if let Some(n) = quale("gruppo m") {
                    self.azione_gruppo(ui, *i, n);
                }
            }
            Menu::GruppoProgramma(i) => {
                let suo = self.mouse().and_then(|m| self.archivio.doc.profiles.iter().filter(|p| p.device_id == m.id).nth(*i)).and_then(|p| p.program.clone());
                if let Some(n) = quale("programma") {
                    let scelto = n.checked_sub(1).and_then(|n| self.scelte_programma(suo.as_ref()).get(n).cloned());
                    self.lega_programma(ora, *i, scelto);
                }
            }
            Menu::ValoriAltro => {
                use crate::app::Cosa;
                self.effetti.push(if quale("valori m") == Some(0) { Effetto::Importa(Cosa::Profili) } else { Effetto::Esporta(Cosa::Profili) });
            }
            _ => {}
        }
    }

    /// Prima di scrivere si vede esattamente cosa cambia nel mouse.
    pub fn righe_conferma(&self) -> Option<(String, Vec<(String, String)>)> {
        let m = self.mouse()?;
        let n = self.slot_da_scrivere(m)?;
        let s = m.slot(n)?;
        let (b, o) = (m.bozza(s), Bozza::da_slot(s, None));
        use crate::bozze::Bozza;
        let dpi = |l: &crate::bozze::Livelli, i: usize| if l.enabled[i] { numero(l.dpi[i].into()) } else { t("confSpento").into() };
        let mut v = vec![];
        for i in 0..5 {
            let (x, y) = (dpi(&o.livelli, i), dpi(&b.livelli, i));
            if x != y {
                v.push((con("confLivello", i + 1), format!("{x} → {y}")));
            }
        }
        if o.livelli.stage != b.livelli.stage {
            v.push((t("confPredefinito").into(), format!("{} → {}", o.livelli.stage + 1, b.livelli.stage + 1)));
        }
        let hz = |c: u8| numero(125 << c);
        if o.cavo != b.cavo {
            v.push((t("conCavo").into(), format!("{} → {} Hz", hz(o.cavo), hz(b.cavo))));
        }
        if o.frequenza != b.frequenza {
            v.push((t("senzaFili").into(), format!("{} → {} Hz", hz(o.frequenza), hz(b.frequenza))));
        }
        let lod = |l: u8| t(["bassa", "media", "alta"][(l.clamp(1, 3) - 1) as usize]);
        if o.lod != b.lod {
            v.push((t("sollevamento").into(), format!("{} → {}", lod(o.lod), lod(b.lod))));
        }
        Some((Self::nome_slot(s), v))
    }

    fn menu_conferma(&mut self, ui: &mut Ui, l: f32, _a: f32, anc: Rett, vivo: bool, o: f32) -> Rett {
        let Some((nome, righe)) = self.righe_conferma() else {
            self.menu = None;
            return anc;
        };
        let largo = 320.;
        let nota = ui.t.impagina(t("confermaNota"), Stile::Secondario, Some(largo - 32.), 0);
        let alto = 16. + 22. + 12. + righe.len() as f32 * 24. + 12. + nota.a + 16. + 40. + 16.;
        let r = rett(l - MARGINE - largo, anc.y - 8. - alto + 4. * (1. - o), largo, alto);
        // Qui si decide cosa finisce nel mouse: anche col vetro del tutto trasparente la finestra resta abbastanza piena.
        let limpido = ui.t.opaco;
        ui.t.opaco = limpido.max(0.35);
        self.esce(ui, anc, r, 22., o);
        ui.t.opaco = limpido;
        let titolo = con("confermaTitolo", &nome);
        ui.nodo(id("conferma"), r, Ruolo::Finestra, &titolo, Extra::default());
        let p = ui.t.impagina(&titolo, Stile::Titolo, Some(largo - 32.), 1);
        ui.t.disegna(&p, r.x + 16., r.y + 16., ui.tema.testo);
        let mut y = r.y + 50.;
        for (a, b) in &righe {
            ui.testo(r.x + 16., y, a, Stile::Testo, ui.tema.secondario, Allinea::Inizio);
            ui.testo(r.destra() - 16., y, b, Stile::Testo, ui.tema.testo, Allinea::Fine);
            y += 24.;
        }
        ui.t.disegna(&nota, r.x + 16., y + 12., ui.tema.secondario);
        ui.nodo(id("nota conferma"), rett(r.x + 16., y + 12., nota.l, nota.a), Ruolo::Testo, t("confermaNota"), Extra::default());
        let y = r.basso() - 56.;
        let lp = ui.larghezza_pulsante(t("scrivi"));
        let ln = ui.larghezza_pulsante(t("annulla"));
        let si = ui.pulsante(id("conferma si"), rett(r.destra() - 16. - lp, y, lp, 40.), t("scrivi"), Peso::Primario, false);
        let no = ui.pulsante(id("conferma no"), rett(r.destra() - 24. - lp - ln, y, ln, 40.), t("annulla"), Peso::Piano, false);
        ui.t.fine_velo();
        if vivo && (si || no) {
            self.chiudi_menu(ui);
            if si {
                let m = self.mouse().unwrap();
                let n = self.slot_da_scrivere(m).unwrap();
                let id = m.id.clone();
                self.chiedi(Comando::Scrivi(id, n));
            }
        }
        r
    }
}
