//! Lo stato dell'interfaccia e la cornice comune: quattro angoli, capsula, menu, pannello.
//! Non parla con Windows né con i dispositivi: chiede effetti, che esegue la finestra.

use crate::bozze::{Bozza, Livelli};
use crate::componenti::Peso;
use crate::disegno::Icona;
use crate::gfx::{Allinea, Rett, rett};
use crate::lingue::{con, errore, t};
use crate::luci::{self, Lavoro};
use crate::macros::{Archivio, Macro};
use crate::memoria::Slot;
use crate::motore::{Assenza, Comando, Fase, MouseQ, Quadro, Scrittura, Sessione};
use crate::mouse::Collegamento;
use crate::preferenze::Preferenze;
use crate::tema::{MARGINE, Stile, TONDO_GRUPPO, TONDO_VOCE};
use crate::ui::*;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sezione {
    Home,
    Info,
    Impostazioni,
    Pulsanti,
    Sensibilita,
    Macro,
    Tastiera,
    Profili,
    /// La scheda madre: le sue ventole.
    Scheda,
}
impl Sezione {
    pub fn del_mouse(self) -> bool {
        matches!(self, Sezione::Pulsanti | Sezione::Sensibilita | Sezione::Macro | Sezione::Profili)
    }
}
/// La barra in basso, sempre uguale.
pub const BARRA: [(Sezione, &str, Icona); 3] = [(Sezione::Info, "informazioni", Icona::Info), (Sezione::Home, "home", Icona::Casa), (Sezione::Impostazioni, "impostazioni", Icona::Imposta)];
/// Le pagine di un mouse, scelte in alto.
pub const SCHEDE: [(Sezione, &str); 4] = [(Sezione::Pulsanti, "pulsanti"), (Sezione::Sensibilita, "sensibilita"), (Sezione::Macro, "macro"), (Sezione::Profili, "profili")];

/// Tutte le pagine, nell'ordine in cui conviene prepararle.
pub const PAGINE: [(Sezione, &str); 7] = [(Sezione::Pulsanti, "pulsanti"), (Sezione::Sensibilita, "sensibilita"), (Sezione::Macro, "macro"), (Sezione::Profili, "profili"), (Sezione::Impostazioni, "impostazioni"), (Sezione::Home, "home"), (Sezione::Info, "informazioni")];

/// Altezza occupata in basso dalla barra, col suo respiro.
pub const FONDO: f32 = 96.;
/// Dove comincia il contenuto sotto l'intestazione.
const CIMA: f32 = 72.;

/// Da dove vengono i valori mostrati in DPI e Polling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fonte {
    App,
    Slot(u8),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    Livello(usize),
    Pulsante { quale: &'static str, pagina: Option<&'static str>, cerca: String },
    Conferma,
    MacroAltro,
    MacroAggiungi,
    Evento(usize),
    Comandi(String),
    /// Importa ed esporta, per i valori salvati.
    ValoriAltro,
    /// La tavolozza per scegliere un colore della tastiera.
    Colore,
    /// Da che parte va l'arcobaleno: nove scelte, troppe per una fila di pulsanti.
    Direzione,
    Spessore,
    /// Le icone fra cui scegliere per lo stile personale.
    Icone,
    /// I sei profili dentro la tastiera.
    ProfiloTastiera,
    /// Le azioni di un gruppo di pulsanti, e il programma che lo accende.
    Gruppo(usize),
    GruppoProgramma(usize),
}

/// Un pezzo di pagina che si muove da solo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Viva {
    /// La tastiera grande, nel suo riquadro.
    Pagina(Rett),
    /// Le miniature degli effetti, e se si possono scegliere.
    Effetti(Rett, bool),
    /// La tastiera nella Home: la scheda e il riquadro del disegno.
    Casa(Rett, Rett),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pannello {
    Profili,
    Illuminazione,
    /// Dove sta ogni cosa in Aero, da spostare e nascondere.
    Layout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cosa {
    Macro,
    Profili,
}

/// La cartella, fra i dati di Aero, dove sta la copia della foto dello stile personale.
pub const SFONDO_MIO: &str = "sfondo";

#[derive(Clone, Debug, PartialEq)]
pub enum Effetto {
    Mouse(Comando),
    Luci(Lavoro),
    AnnullaAura,
    /// Tasti da mostrare sulla tastiera vera; nessuno vuol dire basta.
    Indica(Vec<usize>),
    MouseWindows,
    /// Scegliere una foto per lo sfondo dello stile personale.
    Immagine,
    Riduci,
    Massimizza,
    Chiudi,
    Preferenze(Box<Preferenze>),
    Attiva(bool),
    Prova(Macro),
    Importa(Cosa),
    Esporta(Cosa),
    /// Apre in Esplora file la cartella dove Aero tiene i suoi dati.
    ApriCartella,
    /// Cerca una versione nuova, la scarica o la installa riavviando Aero.
    Aggiorna(crate::aggiorna::Lavoro),
    /// Chiude G HUB o Armoury Crate; `true` chiede a Windows i permessi di amministratore.
    Termina(crate::sistema::Programma, bool),
    /// Tenerlo chiuso anche dopo il riavvio, oppure rimettere tutto com'era.
    Blocca(crate::sistema::Programma, bool),
    /// Una delle combinazioni di Windows.
    Energia(usize),
    Ventole(crate::ventole::Lavoro),
    /// Dare o togliere ad Aero il permesso di amministratore.
    Permessi(bool),
    /// Un testo negli appunti.
    Copia(String),
    /// La pagina di assistenza della scheda madre, nel browser.
    SitoAsus,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StatoMemoria {
    Vuoto,
    SoloAero,
    Salvato,
    Inviato,
    DaScrivere(usize, bool),
    InScrittura,
    Fallita(String),
    Ignota,
}

pub struct App {
    pub pref: Preferenze,
    pub q: Quadro,
    pub luci: luci::Stato,
    pub archivio: Archivio,
    pub attive: bool,
    /// Perché le assegnazioni non sono partite, come codice da tradurre. Nulla quando va tutto bene.
    pub guasto_macro: Option<String>,
    /// Ctrl Alt Esc è di un altro programma: non può fermare le macro, e non lo si deve promettere.
    pub arresto_preso: bool,
    /// L'istante dell'ultima immagine, per chi deve dare un avviso senza averla davanti.
    pub adesso: f64,
    /// Gli scatti della rotella visti finora, in su positivi, e a che punto è il disegno: dove sta e quanto corre.
    pub scatti_rotella: f32,
    pub giro_rotella: (f32, f32),
    /// Il tempo del BHOP da rimettere quando lo si riaccende.
    pub bhop_scelto: u16,
    /// Quando si è cambiato stile l'ultima volta.
    ultimo_stile: f64,
    /// Quanto è largo il riquadro del disegno nella Home, uguale per tutte le schede.
    pub largo_quadro: f32,
    /// Fino a quando la seconda scelta del tasto sinistro vale come conferma.
    pub sinistro_fino: f64,
    pub effetti: Vec<Effetto>,
    pub sezione: Sezione,
    pub tastiera: bool,
    pub scelto: Option<String>,
    pub fonte: Option<Fonte>,
    pub menu: Option<(Menu, Rett)>,
    pub uscita: Option<(Menu, Rett)>,
    pub pannello: Option<Pannello>,
    pub pannello_ultimo: Pannello,
    pub scorri: f32,
    pub massimo_pannello: f32,
    pub messaggio: Option<(String, bool, f64)>,
    pub massimizzata: bool,
    /// Il vetro non è disponibile adesso: lo impongono contrasto elevato, batteria o scheda grafica.
    pub vetro_no: bool,
    pub premuti: [bool; 5],
    pub sopra_parte: Option<&'static str>,
    pub mano: Option<(Id, f32)>,
    /// Sfocatura e opacità mentre si trascinano, prima di salvarle.
    pub pref_viva: (u8, u8),
    /// Il gruppo di pulsanti a cui si sta cambiando nome, e ciò che si è scritto fin qui.
    pub rinomina: Option<(String, String)>,
    /// I programmi con una finestra, letti quando si apre il loro menu.
    pub programmi: Vec<crate::macros::Programma>,
    /// Dove sta la barra in basso e dove finisce il nome dello stile: i testi accanto non devono toccarli.
    capsula: Rett,
    firma_fine: f32,
    /// Dove comincia il contenuto adesso: più in basso quando c'è un avviso fisso.
    cima: f32,
    /// Dove sta il mouse nella Home e a che punto è il volo verso la sua pagina.
    /// Quando la tastiera si è vista la prima volta: da lì la sua luce si accende, dal centro verso i lati.
    pub accesa: Option<f64>,
    /// I tasti di cui si sta parlando: chiesti da questa immagine, quelli già mostrati, e quanto lo sono.
    pub da_indicare: Vec<usize>,
    pub indicati: Vec<usize>,
    pub detti: Vec<usize>,
    /// L'ultima luce letta dalla tastiera che la pagina ha fatto sua: quando ne arriva un'altra, con un profilo o da Fn, la segue.
    pub adottata: serde_json::Value,
    pub indica: f32,
    /// La modalità della finestra. Sopra un vetro scuro `ui.tema` può essere scuro anche in una finestra chiara.
    pub scuro: bool,
    /// Quanto spazio prende la tastiera in Illuminazione e in Aura Sync, da 0 a 1 mentre si passa dall'una all'altra.
    pub pesi_t: [f32; 2],
    pub casa_mouse: (f32, f32, f32),
    pub casa_tastiera: (f32, f32, f32),
    pub volo: f32,
    pub volo_t: f32,
    /// Lo spazio libero nell'intestazione, fra ciò che sta a sinistra e la ricerca.
    spazio_testata: (f32, f32),
    spiega: Option<(String, Rett, f32)>,
    /// Contorni che scivolano sopra la pagina: rettangolo, raggio e area in cui si vedono.
    pub anelli: Vec<(Rett, f32, Rett)>,
    /// La voce aperta nelle Impostazioni.
    pub pagina_imp: usize,
    /// Ctrl è premuto: la barra in basso mostra i numeri delle scorciatoie.
    pub ctrl: bool,
    pub tolto: Option<(crate::comandi::Tolto, f64)>,
    vista: Option<(bool, usize, bool, Sezione, String, String, bool, crate::tema::Segno)>,
    pub scrive: Option<(Id, String)>,
    pub macro_scelta: Option<String>,
    pub bozza_macro: Option<Macro>,
    pub registra: Option<crate::macro_vista::Registra>,
    pub cambia_tasto: Option<usize>,
    pub conto: Option<f64>,
    pub scorri_macro: f32,
    /// I tempi registrati di una macro, per poterli rimettere dopo aver scelto una velocità.
    pub pause_prima: Option<(String, Vec<crate::macros::Passo>)>,
    pub scorri_elenco: f32,
    pub scorri_pagina: f32,
    /// Fin dove può scorrere la pagina, e a che punto era rimasta ognuna: tornando la si ritrova lì.
    pub massimo_pagina: f32,
    pub lette: std::collections::HashMap<(Sezione, usize), f32>,
    pub nome_profilo: String,
    pub quadro_luci: crate::tastiera_vista::Cornice,
    /// Illuminazione, Tasti o Aura Sync.
    pub scheda_t: usize,
    pub slot_colore: usize,
    /// Alla prossima presa di Aura cerca ogni dispositivo, non solo le tastiere.
    pub aura_tutti: bool,
    /// Una chiusura chiesta da poco: quale programma e quando. Serve a capire se si è riaperto da solo.
    pub chiusura: Option<(crate::sistema::Programma, f64)>,
    /// Per G HUB e Armoury Crate: la prossima volta servono i permessi di amministratore.
    pub da_admin: [bool; 2],
    /// Armoury Crate è aperto? Lo si guarda ogni tanto, e quando.
    pub armoury: (bool, f64),
    /// G HUB e Armoury Crate: se ci sono e se sono tenuti chiusi, e quando lo si è guardato.
    pub blocchi: ([crate::blocca::Stato; 2], f64),
    /// La scheda madre, se è di ASUS.
    pub scheda: Option<crate::scheda_madre::Scheda>,
    /// Le combinazioni di Windows che ci sono, quella accesa, e quando lo si è guardato.
    pub energia: (Vec<usize>, Option<usize>, f64),
    pub ventole: crate::ventole::Quadro,
    /// Quale ventola si sta guardando, la curva sotto la mano e dove la si è presa.
    pub ventola_qui: u8,
    pub curva_mano: Option<(u8, crate::ventole::Curva, crate::ventole::Curva)>,
    pub presa_punto: (f32, f32),
    /// Quale si sta bloccando o sbloccando: Windows sta chiedendo il permesso.
    pub bloccando: Option<crate::sistema::Programma>,
    /// Il permesso di amministratore, e quando lo si è guardato.
    pub permessi: (crate::permessi::Stato, f64),
    /// Windows sta chiedendo se darlo o toglierlo.
    pub dando: bool,
    /// Il primo avvio: finché non si preme Comincia si vede il benvenuto.
    pub benvenuto: bool,
    /// Le novità della versione, aperte da sole dopo un aggiornamento o cercate.
    pub novita: bool,
    /// Chi ha premuto "Aggiorna" prima che fosse tutto scaricato non deve ripremere.
    pub aggiorna_subito: bool,
    pub scorri_novita: f32,
    /// Se G HUB e Armoury Crate hanno lasciato qualcosa da trasferire; nulla finché non si è guardato.
    pub sorgenti: Option<(bool, bool)>,
    pub la_fuori: crate::migra::LaFuori,
    /// Dove sta la ricerca in alto: da lì nasce l'elenco dei comandi.
    pub pillola_cerca: Rett,
    /// La cartella dove Aero tiene impostazioni, macro e profili.
    pub dati: PathBuf,
    /// Quanto consuma Aero adesso; nulla finché non si è misurato.
    pub consumo: Option<crate::misure::Consumo>,
    /// Quanto pesano i dati sul PC, e quando lo si è guardato l'ultima volta.
    pub peso_dati: Option<(f64, u64)>,
    /// Quanto è alto il contenuto di ogni riquadro dei profili, dall'ultima immagine.
    pub alti_profili: [f32; 3],
    /// La macro presa in mano nella pagina dei pulsanti: quale, come si chiama, da dove, e se è già staccata.
    pub trascina: Option<(String, String, (f32, f32), bool)>,
    /// Dove si cercano le foto dei dispositivi, e se adesso bastano piccole.
    pub cartelle_foto: Vec<PathBuf>,
    pub foto_piccole: bool,
    /// A che punto sono le due nascite a goccia: la ricerca e il layout. Avanzano a ogni immagine, anche da chiuse.
    pub bolla_cerca: crate::menu::Bolla,
    pub bolla_pannello: crate::menu::Bolla,
    pub bolla_menu: crate::menu::Bolla,
    /// La macro presa dal vassoio, finché si vede: in mano, di ritorno o mentre entra in un pulsante.
    pub etichetta: Option<crate::in_mano::Etichetta>,
    /// Il comando da cui nasce il pannello aperto.
    pub pannello_da: Rett,
    /// Quanto è alta la pagina delle informazioni, dall'ultima immagine.
    pub alta_info: f32,
    /// Le foto di mouse e tastiera trovate su questo PC.
    pub foto: crate::foto::Trovate,
    /// Prove: non si guarda quali foto ci sono su questo PC.
    pub senza_foto: bool,
    /// Una voce del layout presa in mano.
    pub in_mano: Option<crate::layout::InMano>,
    /// A che punto è la ricerca di versioni nuove.
    pub aggiornamento: crate::aggiorna::Stato,
    /// Il colore nella tavolozza: tinta, intensità e luce. Serve a non perdere la tinta col nero e col bianco.
    pub tavolozza: (u32, [f32; 3]),
    /// Tasti fisici premuti adesso e quelli toccati da poco, per disegno ed effetti.
    pub tasti_giu: Vec<usize>,
    /// Il 6 e il 7 premuti insieme: da quando a quando ballano.
    pub sei_sette: (f64, f64),
    /// I tasti premuti da poco: quale, quando, e il numero d'ordine.
    pub tocchi: Vec<(usize, f64, u32)>,
    pub conta_tocchi: u32,
    /// La pagina ha qualcosa che si muove da sé.
    pub anima_pagina: bool,
    /// I pezzi della pagina che si muovono da soli, dall'ultima immagine intera, e con che tema sono disegnati.
    pub vive: Vec<Viva>,
    pub veste: Option<(crate::tema::Tema, Option<crate::tema::Tema>)>,
}

/// Quanto si sosta su un'icona prima che dica il suo nome, in millisecondi.
const ATTESA_NOME: f64 = 500.;

impl App {
    pub fn nuova(dati: PathBuf, pref: Preferenze) -> Self {
        // Le foto dei dispositivi si cercano accanto ad Aero e fra i suoi dati.
        let mut cartelle_foto: Vec<PathBuf> = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("foto"))).into_iter().collect();
        cartelle_foto.push(dati.join("foto"));
        Self {
            cartelle_foto, foto_piccole: false, bolla_cerca: Default::default(), bolla_pannello: Default::default(), bolla_menu: Default::default(), etichetta: None, pannello_da: rett(0., 0., 0., 0.), alta_info: 0.,
            archivio: Archivio::apri(dati.join("macros.json")),
            pref, q: Quadro::default(), luci: luci::Stato::default(), attive: false, guasto_macro: None, arresto_preso: false, adesso: 0., scatti_rotella: 0., giro_rotella: (0., 0.), bhop_scelto: 300, ultimo_stile: -1e9, largo_quadro: 0., sinistro_fino: 0., effetti: vec![], sezione: Sezione::Home, tastiera: false,
            scelto: None, fonte: None, menu: None, uscita: None, pannello: None, pannello_ultimo: Pannello::Profili, scorri: 0., massimo_pannello: 0., messaggio: None, massimizzata: false, vetro_no: false,
            premuti: [false; 5], sopra_parte: None, mano: None, pref_viva: (0, 20), rinomina: None, programmi: vec![], cima: CIMA, pagina_imp: 0, accesa: None, da_indicare: vec![], indicati: vec![], detti: vec![], adottata: serde_json::Value::Null, indica: 0., scuro: true, pesi_t: [1., 0.], casa_mouse: (0., 0., 1.), casa_tastiera: (0., 0., 1.), volo: 0., volo_t: 0., spazio_testata: (0., 0.), spiega: None, anelli: vec![], ctrl: false, tolto: None, vista: None, scrive: None, macro_scelta: None, bozza_macro: None, registra: None,
            cambia_tasto: None, conto: None, scorri_macro: 0., pause_prima: None, scorri_elenco: 0., scorri_pagina: 0., massimo_pagina: 0., lette: Default::default(), nome_profilo: String::new(), quadro_luci: Default::default(), scheda_t: 0, slot_colore: 0, aura_tutti: false, chiusura: None, da_admin: [false, true], armoury: (false, -1e9), blocchi: (Default::default(), -1e9), bloccando: None, permessi: (Default::default(), -1e9), dando: false, scheda: crate::scheda_madre::Scheda::di_questo_pc(), energia: (vec![], None, -1e9), ventole: Default::default(), ventola_qui: 0, curva_mano: None, presa_punto: (0., 0.), foto: Default::default(), senza_foto: false, in_mano: None, aggiornamento: Default::default(), capsula: rett(0., 0., 0., 0.), firma_fine: 0., benvenuto: false, novita: false, aggiorna_subito: false, scorri_novita: 0., sorgenti: None, la_fuori: Default::default(), pillola_cerca: rett(0., 0., 0., 0.), dati: dati.clone(), consumo: None, peso_dati: None, alti_profili: [260.; 3], trascina: None, tavolozza: (0, [0.; 3]), tasti_giu: vec![], sei_sette: (-1e9, -1e9), tocchi: vec![], conta_tocchi: 0, anima_pagina: false, vive: vec![], veste: None,
        }
    }

    fn pagina_ora(&self) -> (Sezione, usize) {
        (self.sezione, if self.sezione == Sezione::Impostazioni { self.pagina_imp } else { 0 })
    }
    /// Prima di cambiare pagina: ci si ricorda a che punto era.
    pub fn lascia_pagina(&mut self) {
        self.lette.insert(self.pagina_ora(), self.scorri_pagina);
    }
    pub fn ritrova_pagina(&mut self) {
        self.scorri_pagina = self.lette.get(&self.pagina_ora()).copied().unwrap_or(0.);
    }

    /// Le assegnazioni dovrebbero funzionare adesso?
    pub fn macro_volute(&self) -> bool {
        self.pref.assignments_on && self.registra.is_none() && self.mouse().is_some_and(|m| m.assente.is_none() && !m.a_bordo() && self.archivio.quante(&m.id) > 0)
    }
    /// Perché una macro assegnata non partirebbe: ciò che si legge al posto di "Pronta!".
    pub fn macro_ferme(&self) -> Option<&'static str> {
        let m = self.mouse()?;
        Some(match m.assente {
            _ if !self.pref.assignments_on => "macroSpente",
            Some(Assenza::Standby) => "macroAssente",
            Some(Assenza::Scollegato) => "macroScollegato",
            _ if m.a_bordo() => "macroMemoria",
            _ if self.guasto_macro.is_some() => "macroGuaste",
            _ => return None,
        })
    }
    /// La stessa cosa per esteso: se non sono partite si dice anche la causa.
    pub fn macro_ferme_testo(&self) -> Option<String> {
        let k = self.macro_ferme()?;
        Some(match self.guasto_macro.as_ref().filter(|_| k == "macroGuaste") { Some(e) => format!("{} {}", t(k), Self::frasi(errore(e)).0), None => t(k).into() })
    }
    /// Come si fermano le macro, detto solo se è vero.
    pub fn come_fermarle(&self) -> &'static str {
        t(if self.arresto_preso { "fermaPreso" } else { "fermaTutto" })
    }
    /// Il comando che rimette in moto le macro, quando ce n'è uno: il testo del pulsante.
    pub fn rimedio_macro(&self) -> Option<&'static str> {
        match self.macro_ferme()? {
            "macroSpente" => Some(t("accendi")),
            "macroMemoria" => Some(t("passaAdAero")),
            "macroGuaste" => Some(t("riprova")),
            _ => None,
        }
    }
    pub fn rimedia_macro(&mut self) {
        if self.macro_ferme() == Some("macroMemoria") {
            self.usa_memoria(None);
        }
        self.accendi_assegnazioni();
    }
    /// Dopo aver dato qualcosa da fare a un pulsante: si accende, e alla prima si dice che chiudendo Aero si ferma.
    pub fn appena_assegnata(&mut self, ora: f64) {
        let Some((a_bordo, quante)) = self.mouse().map(|m| (m.a_bordo(), self.archivio.quante(&m.id))) else { return };
        // Con la memoria integrata accesa non parte niente: lo dice lo stato accanto, col tasto per rimediare.
        if a_bordo {
            return;
        }
        self.accendi_assegnazioni();
        if quante == 1 && !self.pref.run_background {
            self.tolto = Some((crate::comandi::Tolto::RestaAttiva, ora + 12_000.));
        }
    }
    /// Chi assegna un pulsante vuole che funzioni: le assegnazioni si accendono, o ripartono coi dati nuovi.
    pub fn accendi_assegnazioni(&mut self) {
        if !self.pref.assignments_on {
            self.cambia_pref(|p| p.assignments_on = true);
        }
        self.effetti.push(Effetto::Attiva(true));
    }
    /// Una macro sul tasto sinistro parte a ogni clic, anche a quelli che servirebbero per rimediare: si chiede due volte.
    pub fn sinistro_sicuro(&mut self, ora: f64, quale: &str) -> bool {
        if quale != "left" || ora < self.sinistro_fino {
            self.sinistro_fino = 0.;
            return true;
        }
        self.sinistro_fino = ora + 6000.;
        self.messaggio = Some((t("sinistroNota").into(), true, ora + 6000.));
        false
    }
    /// La memoria integrata: `Some(n)` usa quel profilo dentro il mouse, nulla rimette Aero al comando.
    pub fn usa_memoria(&mut self, su: Option<u8>) {
        let Some(m) = self.mouse_mut() else { return };
        let id = m.id.clone();
        // A schermo cambia subito; se il mouse rifiuta, la prossima lettura rimette ciò che è vero.
        m.letto.modalita = if su.is_some() { 1 } else { 2 };
        m.attivo = su.unwrap_or(m.attivo);
        self.fonte = None;
        self.chiedi(su.map_or_else(|| Comando::UsaApp(id.clone()), |n| Comando::UsaProfilo(id.clone(), n)));
    }

    pub fn chiedi(&mut self, c: Comando) {
        self.effetti.push(Effetto::Mouse(c));
    }
    pub fn avvisa(&mut self, ora: f64, testo: &str, errore: bool) {
        self.messaggio = Some((testo.into(), errore, ora + if errore { 9000. } else { 4000. }));
    }

    pub fn mouse(&self) -> Option<&MouseQ> {
        let v = &self.q.mouse;
        v.iter().find(|m| Some(&m.id) == self.scelto.as_ref()).or_else(|| v.iter().find(|m| m.assente.is_none())).or(v.first())
    }
    pub fn mouse_mut(&mut self) -> Option<&mut MouseQ> {
        let id = self.mouse()?.id.clone();
        self.q.mouse.iter_mut().find(|m| m.id == id)
    }

    pub fn fonte_ora(&self, m: &MouseQ) -> Fonte {
        match self.fonte {
            Some(Fonte::Slot(n)) if m.slot(n).is_some() => Fonte::Slot(n),
            Some(Fonte::App) => Fonte::App,
            _ if m.a_bordo() && m.slot(m.attivo).is_some() => Fonte::Slot(m.attivo),
            _ => Fonte::App,
        }
    }
    pub fn fonte_in_uso(m: &MouseQ, f: Fonte) -> bool {
        match f {
            Fonte::App => !m.a_bordo(),
            Fonte::Slot(n) => m.a_bordo() && m.attivo == n,
        }
    }
    /// Un altro programma può aver cambiato i profili: si mostra ciò che c'è adesso nel mouse.
    pub fn rileggi_memoria(&mut self) {
        if self.sezione == Sezione::Sensibilita
            && let Some(id) = self.mouse().filter(|m| m.memoria_ok && m.assente.is_none()).map(|m| m.id.clone())
        {
            self.chiedi(Comando::LeggiMemoria(id));
        }
    }
    pub fn nome_slot(s: &Slot) -> String {
        if s.nome.is_empty() { con("profiloN", s.settore) } else { s.nome.clone() }
    }

    /// Le righe DPI della fonte scelta.
    pub fn livelli(&self, m: &MouseQ) -> Livelli {
        match self.fonte_ora(m) {
            Fonte::App => m.livelli,
            Fonte::Slot(n) => m.bozza(m.slot(n).unwrap()).livelli,
        }
    }
    pub fn sessione(m: &MouseQ) -> Sessione {
        m.sessione.unwrap_or(Sessione { dpi: m.letto.x, frequenza: m.letto.frequenza, lod: m.letto.lod.max(1) })
    }
    /// Un primo passo fatto davvero, non solo guardato.
    pub fn passo_fatto(&mut self, quale: &str) {
        if self.pref.first_steps && !self.pref.steps_done.iter().any(|x| x == quale) {
            self.cambia_pref(|p| p.steps_done.push(quale.into()));
        }
    }
    pub fn metti_bozza(&mut self, n: u8, b: Bozza) {
        self.passo_fatto("speed");
        let Some(m) = self.mouse_mut() else { return };
        let id = m.id.clone();
        m.bozze.insert(n, b);
        self.chiedi(Comando::Bozza(id, n, Some(b)));
    }
    pub fn metti_sessione(&mut self, s: Sessione) {
        self.passo_fatto("speed");
        let Some(m) = self.mouse_mut() else { return };
        m.sessione = Some(s);
        let id = m.id.clone();
        self.chiedi(Comando::Sessione(id, s));
    }
    /// In modalità app il livello in uso si applica subito; gli altri restano sul PC.
    pub fn metti_livelli(&mut self, l: Livelli, usa: bool) {
        let Some(m) = self.mouse() else { return };
        match self.fonte_ora(m) {
            Fonte::Slot(n) => {
                let b = Bozza { livelli: l, ..m.bozza(m.slot(n).unwrap()) };
                self.metti_bozza(n, b);
            }
            Fonte::App => {
                let (id, s, a_bordo, v) = (m.id.clone(), Self::sessione(m), m.a_bordo(), m.livelli);
                // Ritoccare un'altra riga non cambia il DPI che il mouse sta usando.
                let usa = usa || v.stage != l.stage || (v.dpi[l.in_uso()] != l.dpi[l.in_uso()] && u32::from(v.dpi[l.in_uso()]) == s.dpi);
                self.mouse_mut().unwrap().livelli = l;
                self.chiedi(Comando::Livelli(id, l));
                let dpi = u32::from(l.dpi[l.in_uso()]);
                if usa && !a_bordo && s.dpi != dpi {
                    self.metti_sessione(Sessione { dpi, ..s });
                }
            }
        }
    }

    pub fn stato_memoria(&self) -> StatoMemoria {
        let Some(m) = self.mouse() else { return StatoMemoria::Vuoto };
        if !self.sezione.del_mouse() {
            return StatoMemoria::Vuoto;
        }
        match &m.scrittura {
            Scrittura::InCorso(_) => return StatoMemoria::InScrittura,
            Scrittura::Fallita(_, e) => return StatoMemoria::Fallita(e.clone()),
            _ => {}
        }
        if let Some(n) = self.slot_da_scrivere(m) {
            return StatoMemoria::DaScrivere(m.da_scrivere(n), true);
        }
        match &m.fase {
            Fase::Applico => return StatoMemoria::InScrittura,
            Fase::Fallita(e) if e != "solaLettura" => return StatoMemoria::Fallita(e.clone()),
            Fase::InAttesa | Fase::AttesaGhub => {
                let s = Self::sessione(m);
                let n = usize::from(s.dpi != m.letto.x) + usize::from(s.frequenza != m.letto.frequenza) + usize::from(m.ha_lod && s.lod != m.letto.lod);
                if n > 0 {
                    return StatoMemoria::DaScrivere(n, false);
                }
            }
            _ => {}
        }
        if self.sezione != Sezione::Sensibilita {
            return StatoMemoria::SoloAero;
        }
        match self.fonte_ora(m) {
            Fonte::App => StatoMemoria::SoloAero,
            Fonte::Slot(n) if m.scrittura == Scrittura::Inviata(n) => StatoMemoria::Inviato,
            // I valori mostrati sono quelli riletti dal mouse, con il controllo di integrità.
            Fonte::Slot(_) if m.errore_memoria.is_none() => StatoMemoria::Salvato,
            Fonte::Slot(_) => StatoMemoria::Ignota,
        }
    }
    fn scarta_modifiche(&mut self, ui: &mut Ui) {
        let Some((mouse, n, b)) = self.mouse().and_then(|m| self.slot_da_scrivere(m).and_then(|n| m.slot(n).map(|s| (m.id.clone(), n, m.bozza(s))))) else { return };
        self.mouse_mut().unwrap().bozze.remove(&n);
        self.chiedi(Comando::Bozza(mouse.clone(), n, None));
        self.togli(ui, crate::comandi::Tolto::Bozza { mouse, n, b });
    }
    /// Il profilo che il pulsante in basso a destra scriverebbe.
    pub fn slot_da_scrivere(&self, m: &MouseQ) -> Option<u8> {
        if let Fonte::Slot(n) = self.fonte_ora(m)
            && m.da_scrivere(n) > 0
        {
            return Some(n);
        }
        m.slot.iter().flatten().map(|s| s.settore).find(|&n| m.da_scrivere(n) > 0)
    }

    pub fn apri_menu(&mut self, ui: &mut Ui, m: Menu, ancora: Rett, fuoco: Option<Id>) {
        ui.s.apri(fuoco);
        self.scorri = 0.;
        // Se lo stesso menu stava ancora svanendo, riparte da dove si trova.
        let da = if self.uscita.as_ref().is_some_and(|u| std::mem::discriminant(&u.0) == std::mem::discriminant(&m)) { ui.anima(id("menu esce"), 0., 150.) } else { 0. };
        ui.ferma(id("menu apre"), da);
        // Da un altro comando esce una goccia nuova; dallo stesso riparte da dove si trovava.
        if !matches!(m, Menu::Comandi(_)) && self.uscita.as_ref().is_none_or(|u| u.1 != ancora) {
            self.bolla_menu = Default::default();
            for i in 1..6 {
                ui.s.ferma_molla(id("menu bolla") ^ i, 0.);
            }
        }
        self.uscita = None;
        self.menu = Some((m, ancora));
    }
    pub fn chiudi_menu(&mut self, ui: &mut Ui) {
        if let Some(m) = self.menu.take() {
            ui.s.chiudi();
            let da = ui.anima(id("menu apre"), 1., 230.);
            ui.ferma(id("menu esce"), da);
            self.uscita = Some(m);
        }
    }
    pub fn apri_pannello(&mut self, ui: &mut Ui, p: Pannello) {
        self.apri_pannello_da(ui, p, rett(0., 0., 0., 0.));
    }
    /// Il pannello nasce dal comando che lo apre.
    pub fn apri_pannello_da(&mut self, ui: &mut Ui, p: Pannello, da: Rett) {
        self.pannello = Some(p);
        self.pannello_ultimo = p;
        self.pannello_da = da;
        if p == Pannello::Layout {
            ui.urta(id("rinculo layout"), 3.3);
        }
        self.scorri = 0.;
        ui.s.apri(Some(id("pannello chiudi")));
    }
    pub fn chiudi_pannello(&mut self, ui: &mut Ui) {
        if self.pannello.take().is_some() {
            ui.s.chiudi();
        }
    }

    /// La foto dello stile personale, se ce n'è una.
    pub fn immagine(&self) -> Option<PathBuf> {
        (!self.pref.custom_image.is_empty()).then(|| self.dati.join(SFONDO_MIO).join(&self.pref.custom_image))
    }

    /// Rifà soltanto ciò che si muove da solo, la tastiera e le sue miniature, quando nella finestra non succede altro.
    /// Falso se serve un'immagine intera. `tessere`: anche le miniature, che bastano una volta su due.
    pub fn leggero(&mut self, t: &mut crate::gfx::Tela, s: &mut Stato, tessere: bool) -> Option<bool> {
        let (tema, scuro) = self.veste?;
        let fermo = !s.in_moto && s.attivo.is_none() && self.menu.is_none() && self.uscita.is_none() && self.pannello.is_none() && !self.bolla_pannello.si_vede()
            && self.etichetta.is_none() && self.messaggio.is_none() && self.tolto.is_none() && self.conto.is_none() && !self.benvenuto && !self.novita && s.suggerito.is_none() && s.sosta.is_none()
            && self.da_indicare.is_empty() && self.indica == 0. && !self.vola(self.volo_t) && !self.vive.is_empty() && !t.sfumando();
        if !fermo {
            return None;
        }
        let nodi = s.nodi.len();
        self.anima_pagina = false;
        let vive = self.vive.clone();
        let mut parti = vec![];
        t.apri_parti();
        for v in &vive {
            // Gli angoli dei riquadri restano fuori: lì arriva l'ombra di quelli accanto, che non si rifanno.
            let r = match v { Viva::Pagina(q) | Viva::Effetti(q, _) => q.stringi(12.), Viva::Casa(_, q) => q.stringi(10.) };
            if matches!(v, Viva::Effetti(..)) && !tessere {
                continue;
            }
            parti.push(r);
            t.parte(r, |t| {
                let mut ui = Ui::quieta(t, s, tema, scuro);
                match v {
                    Viva::Pagina(q) => {
                        ui.t.lastra(*q, crate::tema::TONDO, &tema);
                        let (l, a) = ui.t.misure();
                        let (x, y, u) = self.sede_tastiera(l, a);
                        self.tastiera_viva(&mut ui, x, y, u, true);
                    }
                    Viva::Effetti(q, pronta) => {
                        let lu = self.luce_k();
                        self.pannello_effetti(&mut ui, *q, &lu, *pronta);
                    }
                    Viva::Casa(scheda, q) => {
                        ui.t.lastra(*scheda, crate::tema::TONDO, &tema);
                        ui.t.lastrina(*q, crate::tema::concentrico(crate::tema::TONDO, 12.), &tema);
                        self.tastiera_piccola(&mut ui, q.stringi(12.));
                    }
                }
            });
        }
        s.nodi.truncate(nodi);
        Some(t.chiudi_parti(&parti))
    }

    /// Quando cambia la schermata, la vecchia svanisce nella nuova.
    pub fn transizione(&mut self, t: &mut crate::gfx::Tela, s: &mut Stato, tema: crate::tema::Tema) {
        t.usa_immagine(self.immagine().as_deref());
        let ora = (self.scheda_t == 2, self.pagina_imp + 10 * self.scheda_t + 100 * usize::from(self.pref.real_images), self.q.cercato, self.sezione, self.pref.edition.clone(), self.pref.mode.clone() + &self.pref.custom_image, self.pref.transparency, self.pref.sfondo(&self.pref.edition));
        if self.vista.as_ref() == Some(&ora) {
            return;
        }
        if let Some(prima) = self.vista.replace(ora) {
            // Il disegno vola solo fra la Home e la sua pagina; altrove è già al suo posto.
            let mut decolla = false;
            for (chi, pagina) in [("volo", Sezione::Pulsanti), ("volo t", Sezione::Tastiera)] {
                if prima.3 == self.sezione {
                    continue;
                }
                if !matches!((prima.3, self.sezione), (Sezione::Home, p) | (p, Sezione::Home) if p == pagina) {
                    s.ferma_molla(id(chi), f32::from(self.sezione == pagina));
                    continue;
                }
                // Il disegno si stacca subito: già dalla prima immagine è in volo, non più al suo posto.
                let verso = self.sezione == pagina;
                let ora = s.molle.get(&id(chi)).map_or(f32::from(!verso), |m| m.x);
                if !self.vola(ora) {
                    s.ferma_molla(id(chi), if verso { 0.004 } else { 0.996 });
                }
                decolla = true;
            }
            // La pagina di prima si rifà senza ciò che sta volando: altrimenti ne resterebbe
            // un'ombra ferma al vecchio posto finché la dissolvenza non finisce.
            if decolla && self.menu.is_none() && self.pannello.is_none() {
                self.disegna_nascosta(t, s, tema, prima.3);
            }
            if prima.4 != self.pref.edition {
                s.ferma(id("firma"), 0.);
            }
            // Un altro stile si apre da dove si è toccato; una pagina nuova sfuma e basta.
            let stile = (&prima.4, &prima.5, prima.7) != (&self.pref.edition, &self.pref.mode, self.pref.sfondo(&self.pref.edition));
            // Chi prova gli stili uno dopo l'altro non deve vederne tre insieme: finché li cambia in fretta si mostra subito
            // l'ultimo, da solo.
            let in_fretta = stile && (t.sfumando() || s.ora - self.ultimo_stile < 700.);
            if stile {
                self.ultimo_stile = s.ora;
            }
            if in_fretta {
                t.basta_dissolvenze();
                s.ferma(id("vista"), 1.);
                return;
            }
            t.dissolvi();
            // Fra le schede della tastiera lei resta lì e semmai cresce: sfuma solo ciò che ha sotto.
            t.sotto = f32::from(prima.3 == Sezione::Tastiera && self.sezione == Sezione::Tastiera && prima.1 != self.pagina_imp + 10 * self.scheda_t + 100 * usize::from(self.pref.real_images) && prima.1 / 100 == usize::from(self.pref.real_images));
            t.macchia = (stile && prima.3 == self.sezione && !s.riduci && self.menu.is_none()).then_some(s.mouse);
            s.ferma(id("vista"), 0.);
        }
    }

    /// Prepara testi, lenti e forme di una pagina che non è aperta, senza lasciare tracce.
    pub fn scalda(&mut self, t: &mut crate::gfx::Tela, s: &mut Stato, tema: crate::tema::Tema, pagina: Sezione) {
        if self.menu.is_some() || self.pannello.is_some() || self.registra.is_some() || self.tastiera || self.sezione == pagina {
            return;
        }
        self.disegna_nascosta(t, s, tema, pagina);
    }

    /// Disegna una pagina senza mostrarla e senza che nulla dello stato se ne accorga.
    fn disegna_nascosta(&mut self, t: &mut crate::gfx::Tela, s: &mut Stato, tema: crate::tema::Tema, pagina: Sezione) {
        let qui = std::mem::replace(&mut self.sezione, pagina);
        let (scorri, capsula, macro_qui) = (self.scorri_pagina, (self.capsula, self.firma_fine), (self.bozza_macro.clone(), self.macro_scelta.clone()));
        let (nodi, anime, molle) = (std::mem::take(&mut s.nodi), s.anime.clone(), s.molle.clone());
        let (moto, ridisegna, puntatore) = (s.in_moto, s.ridisegna, s.puntatore);
        let (effetti, anelli, vista) = (self.effetti.len(), std::mem::take(&mut self.anelli), self.vista.clone());
        (t.nascosta, t.muta) = (true, false);
        t.inizia(&tema);
        let mut ui = Ui::nuova(t, s, tema, Evento::Nessuno);
        self.disegna(&mut ui);
        t.finisci();
        t.nascosta = false;
        (s.nodi, s.anime, s.in_moto, s.ridisegna, s.puntatore) = (nodi, anime, moto, ridisegna, puntatore);
        s.molle = molle;
        (self.sezione, self.scorri_pagina, (self.capsula, self.firma_fine)) = (qui, scorri, capsula);
        (self.bozza_macro, self.macro_scelta) = macro_qui;
        self.effetti.truncate(effetti);
        (self.anelli, self.vista) = (anelli, vista);
    }

    /// Lo spazio del contenuto, fra intestazione e barra. Su schermi molto grandi resta al centro.
    pub fn area(&self, l: f32, a: f32) -> Rett {
        let tutto = a - self.cima - FONDO;
        let (alta, larga) = (tutto.min(860.), (l - 2. * MARGINE).min(1320.));
        rett(((l - larga) / 2.).round(), (self.cima + (tutto - alta) / 2.).round(), larga, alta)
    }

    pub fn disegna(&mut self, ui: &mut Ui) {
        self.adesso = ui.s.ora;
        // La rotella del disegno gira con quella vera: avanti in su, indietro in giù.
        if let Evento::Rotella(d, false) = ui.evento {
            self.scatti_rotella += d.clamp(-12., 12.);
        }
        self.giro_rotella = if matches!(self.sezione, Sezione::Pulsanti | Sezione::Home | Sezione::Macro) { ui.molla(id("giro rotella"), self.scatti_rotella, 190., 27.) } else { (self.scatti_rotella, 0.) };
        self.scuro = ui.tema.scuro;
        self.da_indicare.clear();
        let (l, a) = ui.t.misure();
        // Il tono del vetro cambia solo ciò che è di vetro: le pagine se lo sono i riquadri, la barra e i menu ognuno
        // per conto suo. Ciò che sta sullo sfondo resta sempre com'è.
        let mio = ui.t.testi_su_foto(&ui.tema);
        ui.tema = mio;
        ui.scuro = ui.t.vuole_scuro(&mio, crate::gfx::V_PULSANTI).then(|| self.pref.edizione(mio.edizione, true));
        let pagina = ui.t.testi_vivi(&mio, crate::gfx::V_PANNELLI);
        self.scorciatoie(ui);
        self.segui_pulsanti(&ui.evento);
        // Nella pagina della tastiera si preme per provare i tasti: non devono muovere i comandi.
        if self.sezione == Sezione::Tastiera && self.menu.is_none() && !ui.s.fuoco_visibile && (ui.s.testo.id == 0 || ui.s.fuoco != Some(ui.s.testo.id)) && matches!(ui.evento, Evento::Tasto(k) if !k.ctrl && !matches!(k.vk, tasti::TAB | tasti::ESC)) {
            ui.consuma();
        }
        // Un dispositivo che sparisce riporta alla Home, dove si vede cosa è collegato.
        if (self.sezione.del_mouse() && self.q.mouse.is_empty()) || (self.sezione == Sezione::Tastiera && self.luci.tastiera.is_none()) || (self.sezione == Sezione::Scheda && self.scheda.is_none()) {
            self.lascia_macro();
            self.sezione = Sezione::Home;
        }
        self.tastiera = self.sezione == Sezione::Tastiera;
        let assente = self.mouse().is_some_and(|m| m.assente.is_some());
        let scrive = self.mouse().is_some_and(|m| matches!(m.scrittura, Scrittura::InCorso(_)));

        self.capsula = self.posto_barra(ui, l, a);
        let da = self.testata(ui, l);
        self.spazio_testata = (da, self.cerca_in_alto(ui, l, da));
        self.avviso_fisso(ui, l);
        ui.tema = pagina;
        self.volo = ui.molla(id("volo"), f32::from(self.sezione == Sezione::Pulsanti), 150., 23.).0;
        self.volo_t = ui.molla(id("volo t"), f32::from(self.sezione == Sezione::Tastiera), 150., 23.).0;
        self.anelli.clear();
        self.anima_pagina = false;
        self.vive.clear();
        self.veste = Some((pagina, ui.scuro));
        // Con un pannello o un menu aperto la rotellina è sua: la pagina sotto non la deve vedere.
        let sopra = self.pannello.is_some() || self.menu.is_some();
        let rotella = matches!(ui.evento, Evento::Rotella(..)).then(|| ui.evento.clone()).filter(|_| sopra);
        if rotella.is_some() {
            ui.consuma();
        }
        match self.sezione {
            Sezione::Home => self.vista_home(ui, l, a),
            Sezione::Info => self.vista_info(ui, l, a),
            Sezione::Impostazioni => self.vista_impostazioni(ui, l, a),
            Sezione::Scheda => self.vista_scheda(ui, l, a),
            Sezione::Tastiera => self.vista_tastiera(ui, l, a),
            // La libreria delle macro resta utilizzabile anche senza mouse.
            Sezione::Macro => self.vista_macro(ui, l, a),
            Sezione::Profili => self.vista_profili(ui, l, a),
            s => {
                ui.blocca = scrive || assente;
                if s == Sezione::Pulsanti {
                    // Un nome accende la sua linea e il tasto sul mouse.
                    ui.sparso = true;
                    self.scena_mouse(ui, l, a);
                    // In volo il mouse passa sopra tutto: allora le scritte si disegnano dopo di lui, più sotto.
                    if !self.vola(self.volo) {
                        self.scritte_pulsanti(ui, l, a);
                    }
                } else { self.vista_sensibilita(ui, l, a) }
                (ui.blocca, ui.sparso) = (false, false);
            }
        }
        ui.tema = mio;
        self.firma(ui, l, a);
        self.angolo_memoria(ui, l, a, assente);
        self.angolo_consumo(ui, l, a);
        let nuova = ui.anima(id("vista"), 1., if ui.t.macchia.is_some() { 560. } else { 260. });
        ui.t.sfuma(1. - nuova);

        ui.tema = pagina;
        ui.t.sopra();
        self.in_volo(ui, l, a);
        if self.sezione == Sezione::Pulsanti && self.vola(self.volo) {
            // Numeri e punti stanno sul mouse: disegnati dopo di lui compaiono piano mentre si posa, non di scatto all'arrivo.
            ui.blocca = scrive || assente;
            self.scritte_pulsanti(ui, l, a);
            ui.blocca = false;
        }
        for (r, q, dove) in std::mem::take(&mut self.anelli) {
            ui.t.ritaglia(dove);
            ui.t.anello_vetro(r, q, &ui.tema);
            ui.t.fine_ritaglio();
        }
        // Ciò che sta su un vetro scuro usa sempre il tema scuro, anche in una finestra chiara.
        let sul_vetro = |io: &Self, ui: &Ui, barra: bool| {
            let parte = if barra { crate::gfx::V_BARRA } else { crate::gfx::V_MENU };
            if ui.t.vuole_scuro(&mio, parte) { io.pref.edizione(mio.edizione, true) } else { ui.t.testi_vivi(&mio, parte) }
        };
        ui.strato = 1;
        ui.tema = sul_vetro(self, ui, true);
        self.barra(ui);
        ui.tema = mio;
        ui.strato = 3;
        self.angolo_finestra(ui, l);
        ui.tema = sul_vetro(self, ui, false);
        ui.strato = 2;
        if let Some(e) = rotella {
            ui.evento = e;
        }
        self.aggiorna_indicati(ui);
        self.macro_in_volo(ui);
        self.disegna_pannello(ui, l, a);
        self.disegna_menu(ui, l, a);
        ui.strato = 3;
        self.spiegazione(ui, l);
        Self::suggerimento(ui, l, a);
        self.avviso_breve(ui, l, a);
        self.avviso_tolto(ui, l, a);
        if self.benvenuto {
            self.vista_benvenuto(ui, l, a);
        }
        self.vista_novita(ui, l, a);
        ui.tema = mio;
        ui.strato = 0;
    }

    /// Le scritte della pagina dei pulsanti: arrivano quando il mouse sta per posarsi.
    fn scritte_pulsanti(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let o = ((self.volo - 0.55) / 0.4).clamp(0., 1.);
        ui.t.velo(rett(0., 0., l, a), o);
        self.vista_pulsanti(ui, l, a);
        ui.t.fine_velo();
    }

    fn segui_pulsanti(&mut self, e: &Evento) {
        let indice = |b: u8| match b {
            1 => 0,
            2 => 1,
            3 => 2,
            5 => 3,
            _ => 4,
        };
        match e {
            Evento::Giu(b, _) => self.premuti[indice(*b)] = true,
            Evento::Su(b) => self.premuti[indice(*b)] = false,
            _ => {}
        }
    }

    /// In alto: il nome di Aero nelle pagine generali; nelle pagine di un dispositivo la freccia
    /// per tornare, il suo nome e le sue pagine.
    fn testata(&mut self, ui: &mut Ui, l: f32) -> f32 {
        let tema = ui.tema;
        if !self.sezione.del_mouse() && !self.tastiera && self.sezione != Sezione::Scheda {
            let desta = self.desta(ui);
            let lm = ui.t.testo("aero", MARGINE, 19., Stile::Marchio, tema.testo.alfa(desta), Allinea::Inizio);
            let lp = ui.t.testo(".", MARGINE + lm, 19., Stile::Marchio, tema.accento.alfa(desta), Allinea::Inizio);
            ui.nodo(id("marchio"), rett(MARGINE, 19., lm + lp, 28.), Ruolo::Immagine, "Aero", Extra::default());
            let lt = lm + lp;
            if self.sezione == Sezione::Impostazioni {
                let ordine = self.pref.layout.visibili("imp");
                let voci: Vec<String> = ordine.iter().map(|&i| t(crate::impostazioni::PAGINE[i]).to_string()).collect();
                let largo = ui.larghezza_segmenti(&voci, 40.);
                let r = rett(((l - largo) / 2.).max(MARGINE + lt + 20.).round(), 14., largo, 40.);
                if let Some(i) = ui.segmenti(id("scheda imp"), r, &voci, ordine.iter().position(|&i| i == self.pagina_imp), "", false) {
                    self.lascia_pagina();
                    self.pagina_imp = ordine[i];
                    self.ritrova_pagina();
                }
                return r.destra();
            }
            return MARGINE + lt;
        }
        let q = rett(MARGINE, 16., 36., 36.);
        ui.corpo_comando(q, 0.08);
        ui.tema = ui.tema_comando(q);
        let torna = ui.icona_pulsante(id("torna home"), q, Icona::Indietro, t("tornaHome"), None);
        ui.tema = tema;
        if torna {
            self.vai(Sezione::Home);
            return 0.;
        }
        if self.sezione == Sezione::Scheda {
            // Una pagina sola: niente schede, soltanto il nome.
            let Some(s) = self.scheda.clone() else { return q.destra() };
            let x = q.destra() + 12.;
            let ln = ui.testo(x, 13., &s.nome, Stile::Titolo, tema.testo, Allinea::Inizio);
            return x + ln.max(ui.testo(x, 36., &format!("ASUS, {}", s.bios), Stile::Secondario, tema.secondario, Allinea::Inizio));
        }
        let (nome, sotto) = if self.tastiera {
            ("ROG FALCHION ACE", "USB-C")
        } else {
            let m = self.mouse().unwrap();
            (m.nome, t(if m.collegamento == Collegamento::Cavo { "cavo" } else { "ricevitore" }))
        };
        let x = q.destra() + 12.;
        // Le schede vengono prima del nome: in una finestra stretta, con parole lunghe, è il nome a farsi da parte.
        let ordine = self.pref.layout.visibili(if self.tastiera { "luci" } else { "schede" });
        let voci: Vec<String> = ordine.iter().map(|&i| t(if self.tastiera { crate::tastiera_vista::SCHEDE_T[i] } else { SCHEDE[i].1 }).into()).collect();
        let (pieno, stretto) = (ui.larghezza_segmenti(&voci, 40.), ui.larghezza_segmenti(&voci, 34.));
        // A destra c'è la lente, e prima ancora l'avviso se qualcosa impedisce di lavorare.
        // A destra: i tasti della finestra, la lente e, se la finestra è larga, il layout.
        let fino = l - 158. - if l >= 1000. { 44. } else { 0. } - 16. - self.avviso_ora().map_or(0., |a| 56. + if a.2 { ui.larghezza_pulsante(t("chiudiGhub")) + 6. } else { 0. });
        let (ln, ls) = (ui.t.largo(nome, Stile::Titolo), ui.t.largo(sotto, Stile::Secondario));
        let col_nome = stretto <= fino - (x + ln.max(ls) + 20.);
        let (ln, ls) = if col_nome {
            (ui.testo(x, 13., nome, Stile::Titolo, tema.testo, Allinea::Inizio), ui.testo(x, 36., sotto, Stile::Secondario, tema.secondario, Allinea::Inizio))
        } else {
            (-20., -20.)
        };
        let da = x + ln.max(ls) + 20.;
        let largo = pieno.min(fino - da).max(stretto.min(fino - da));
        let r = rett(((l - largo) / 2.).clamp(da, (fino - largo).max(da)).round(), 14., largo, 40.);
        let qui = ordine.iter().position(|&i| if self.tastiera { i == self.scheda_t } else { SCHEDE[i].0 == self.sezione });
        if let Some(i) = ui.segmenti(id(if self.tastiera { "scheda t" } else { "scheda" }), r, &voci, qui, "", false) {
            if self.tastiera { self.scheda_t = ordine[i] } else { self.vai(SCHEDE[ordine[i]].0) }
        }
        if self.tastiera { self.isola_profilo(ui, r.destra() + 10., fino) } else { r.destra() }
    }


    /// Quando si lavora in un'altra finestra Aero si fa da parte: il nome si spegne e il vetro riflette meno.
    fn desta(&self, ui: &mut Ui) -> f32 {
        1. - 0.5 * ui.anima(id("finestra a riposo"), f32::from(ui.s.riposo), 180.)
    }

    fn angolo_finestra(&mut self, ui: &mut Ui, l: f32) {
        let x = l - 14. - 96.;
        let grande = if self.massimizzata { (Icona::Ripristina, "ripristina") } else { (Icona::Ingrandisci, "ingrandisci") };
        for (i, (icona, nome, e)) in [(Icona::Riduci, "riduci", Effetto::Riduci), (grande.0, grande.1, Effetto::Massimizza), (Icona::Chiudi, "chiudi", Effetto::Chiudi)].into_iter().enumerate() {
            if ui.icona_pulsante(idn("finestra", i), rett(x + 32. * i as f32, 17., 32., 32.), icona, t(nome), None) {
                self.effetti.push(e);
            }
        }
    }

    /// Quanto è larga ogni voce della barra: sopra l'icona e sotto il nome la pillola ha nove punti d'aria, ai lati
    /// ne ha il doppio.
    fn voci_barra(ui: &mut Ui, voci: &[usize]) -> Vec<f32> {
        let mut v: Vec<f32> = voci.iter().map(|&i| ui.t.largo(t(BARRA[i].1), Stile::Secondario).max(20.) + 36.).collect();
        // Le due ai lati sono larghe uguali: così quella di mezzo sta davvero al centro della finestra.
        if let [a, _, b] = &mut v[..] {
            (*a, *b) = (a.max(*b), a.max(*b));
        }
        v
    }
    /// Dove sta la barra: al centro, oppure dalla parte scelta nel layout.
    fn posto_barra(&self, ui: &mut Ui, l: f32, a: f32) -> Rett {
        let voci = self.pref.layout.visibili("barra");
        let largo = Self::voci_barra(ui, &voci).iter().sum::<f32>().ceil() + 10.;
        let verso = ui.sposta(id("barra dove"), self.pref.layout.lato(), 320.);
        let (sinistra, centro, destra) = (MARGINE, (l - largo) / 2., l - MARGINE - largo);
        let x = if verso < 0. { centro + (centro - sinistra) * verso } else { centro + (destra - centro) * verso };
        rett(x.round(), a - 80., largo, 64.)
    }
    /// Fin dove arriva a destra ciò che sta in basso in quell'angolo.
    pub fn destra(&self, l: f32) -> f32 {
        if self.pref.layout.lato() > 0.5 { self.capsula.x - 24. } else { l - MARGINE }
    }
    /// Quanto spazio c'è in basso a destra, fra la barra o il nome dello stile e il bordo.
    pub fn spazio_destra(&self, l: f32) -> f32 {
        let da = if self.pref.layout.lato().abs() < 0.5 { self.capsula.destra() } else { self.firma_fine };
        self.destra(l) - da - 24.
    }

    /// La barra dell'Aero originale: tre voci, icona sopra e nome sotto, ora di vetro.
    fn barra(&mut self, ui: &mut Ui) {
        let prima = ui.zona.replace(crate::componenti::zona_pista(self.capsula));
        self.barra_qui(ui);
        ui.zona = prima;
    }
    fn barra_qui(&mut self, ui: &mut Ui) {
        let ordine = self.pref.layout.visibili("barra");
        let nomi: Vec<String> = ordine.iter().map(|&i| t(BARRA[i].1).to_string()).collect();
        let r = self.capsula;
        let mut larghi = Self::voci_barra(ui, &ordine);
        let aria = (r.l - 10. - larghi.iter().sum::<f32>()) / larghi.len() as f32;
        larghi.iter_mut().for_each(|l| *l += aria);
        let da: Vec<f32> = larghi.iter().scan(r.x + 5., |x, l| { let da = *x; *x += l; Some(da) }).collect();
        let tema = ui.tema;
        ui.t.riposo = (1. - self.desta(ui)) * 2.;
        ui.t.vetro_barra(r, 32., &tema);
        // Le pagine di un dispositivo stanno dentro la Home.
        let posto = |s: Sezione| ordine.iter().position(|&i| BARRA[i].0 == s);
        let qui = posto(self.sezione).or(posto(Sezione::Home)).unwrap_or(0);
        let dentro = r.stringi(5.);
        let (nuovo, pillola) = ui.pista(id("barra"), dentro, &nomi, &larghi, Some(qui), Ruolo::Scheda, false);
        let (q, p) = pillola.unwrap();
        let p = ui.t.vetro_goccia(p);
        // Come nei selettori: le voci fuori dalla pillola, la pillola, e sopra quella scelta. Sotto il dito la goccia
        // ridisegna icone e nomi dentro la sua lente.
        type Voce = (Option<Icona>, f32, f32, std::rc::Rc<crate::gfx::Testo>, crate::tema::Colore, crate::tema::Colore);
        let voci: Vec<Voce> = nomi.iter().enumerate().map(|(i, nome)| {
            let k = id("barra") ^ ((i as u64 + 7) << 8);
            let v = rett(da[i], dentro.y, larghi[i], dentro.a);
            let vicino = (1. - ((v.cx() - q.cx()).abs() / ((v.l + q.l) / 2.) * 1.6 - 0.2)).clamp(0., 1.);
            let caldo = ui.anima(k ^ 1, if ui.s.sopra == Some(k) { 1. } else { 0. }, 100.);
            // Col vetro più limpido del solito il colore dello stile da solo non si leggerebbe abbastanza.
            let limpido = if ui.t.di_vetro(crate::gfx::V_BARRA) { 1. - (ui.t.opaco / 0.2).min(1.) } else { 0. };
            let base = tema.secondario.verso(tema.testo, caldo.max(0.55 * limpido).max(if limpido > 0. { (ui.t.sfoca / 12.).min(1.) } else { 0. }));
            let scelta = tema.accento.verso(tema.testo, if (tema.scuro && !ui.t.finestra_chiara()) || !ui.t.di_vetro(crate::gfx::V_BARRA) { if tema.scuro { (0.45 * limpido).max(0.12) } else { 0. } } else { (0.4 * limpido.max(0.6)).max(0.7 * limpido) });
            let testo = ui.t.impagina(nome, Stile::Secondario, None, 0);
            (if self.ctrl { None } else { Some(BARRA[ordine[i]].2) }, v.cx(), v.y, testo, base.alfa(1. - vicino * (1. - p)), scelta.alfa(vicino))
        }).collect();
        for (i, (icona, cx, y, testo, base, _)) in voci.iter().enumerate() {
            match icona {
                Some(n) => ui.t.icona(*n, cx - 10., y + 7., *base),
                None => {
                    let q = rett(cx - 10., y + 7., 20., 20.);
                    ui.t.bordo(q, 6., 1., *base);
                    ui.t.testo(&(i + 1).to_string(), q.cx(), q.y + 2., Stile::Secondario, *base, Allinea::Centro);
                }
            }
            ui.t.disegna(testo, cx - testo.l / 2., y + 32., *base);
        }
        let velo = tema.superficie.alfa(if ui.t.vetro { 0.52 } else { 1. });
        ui.t.goccia(q, p, tema.scelto(), &tema, 1., |g| {
            g.riempi(r, 32., velo);
            for (icona, cx, y, testo, ..) in &voci {
                if let Some(n) = icona { g.icona_ancora(*n, cx - 10., y + 7., tema.testo) }
                g.disegna(testo, cx - testo.l / 2., y + 32., tema.testo);
            }
        });
        for (i, (icona, cx, y, testo, _, scelta)) in voci.iter().enumerate() {
            let c = scelta.alfa(1. - p);
            match icona {
                Some(n) => ui.t.icona(*n, cx - 10., y + 7., c),
                None if c.0[3] > 0.01 => {
                    let q = rett(cx - 10., y + 7., 20., 20.);
                    ui.t.bordo(q, 6., 1., c);
                    ui.t.testo(&(i + 1).to_string(), q.cx(), q.y + 2., Stile::Secondario, c, Allinea::Centro);
                }
                None => {}
            }
            ui.t.disegna(testo, cx - testo.l / 2., y + 32., c);
            ui.anello(id("barra") ^ ((i as u64 + 7) << 8), rett(da[i], dentro.y, larghi[i], dentro.a), 27.);
        }
        if let Some(i) = nuovo.or((self.sezione != BARRA[ordine[qui]].0 && self.barra_ripremuta(ui, qui)).then_some(qui)) {
            self.vai(BARRA[ordine[i]].0);
        }
    }
    /// Dentro un dispositivo la voce Home è già accesa: premerla riporta comunque alla Home.
    fn barra_ripremuta(&self, ui: &Ui, i: usize) -> bool {
        let k = id("barra") ^ ((i as u64 + 7) << 8);
        ui.s.appena == Some(k)
    }

    pub fn vola(&self, v: f32) -> bool {
        v > 0.0005 && v < 0.9995
    }

    /// Il disegno che si ingrandisce e va al suo posto, sopra le due pagine che si scambiano.
    fn in_volo(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let mezzo = |da: (f32, f32, f32), verso: (f32, f32, f32), v: f32| {
            let m = |x: f32, y: f32| x + (y - x) * v;
            (m(da.0, verso.0), m(da.1, verso.1), da.2 * (verso.2 / da.2).powf(v))
        };
        if self.vola(self.volo) && matches!(self.sezione, Sezione::Home | Sezione::Pulsanti) && let Some(m) = self.mouse() {
            let modello = m.modello;
            let (s, y0) = self.scala_mouse(a);
            let (x, y, s) = mezzo(self.casa_mouse, (l / 2., y0, s), self.volo);
            // L'ombra resta alla scheda: si scioglie appena il mouse si alza.
            self.ombra_mouse(ui, modello, x, y, s, 1. - self.volo * 2.);
            self.figura_mouse(ui, modello, x, y, s, [0.; 5], 1.);
        }
        if self.vola(self.volo_t) && matches!(self.sezione, Sezione::Home | Sezione::Tastiera) {
            let (x, y, u) = mezzo(self.casa_tastiera, self.sede_tastiera(l, a), self.volo_t);
            self.tastiera_viva(ui, x, y, u, self.volo_t > 0.4);
        }
    }

    /// In basso a destra, dove l'angolo è libero: quanto sta consumando Aero, come lo direbbe Gestione attività.
    /// Quando la pagina scorre passa anche sotto la barra, fino in fondo: allora ciò che sta negli angoli svanisce.
    fn angoli(&self, ui: &mut Ui) -> f32 {
        let scorre = matches!(self.sezione, Sezione::Impostazioni | Sezione::Info) && self.massimo_pagina > 0.;
        ui.anima(id("angoli in basso"), if scorre { 0. } else { 1. }, 180.)
    }

    fn angolo_consumo(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let vedo = self.angoli(ui);
        if vedo < 0.02 {
            return;
        }
        let Some(c) = self.consumo.filter(|_| self.pref.layout.si("consumo") && matches!(self.sezione, Sezione::Home | Sezione::Info | Sezione::Impostazioni)) else { return };
        let tema = ui.tema;
        let (spazio, d) = (self.spazio_destra(l), self.destra(l));
        let (cpu, ram) = (format!("CPU {}%", crate::lingue::decimale(c.cpu)), format!("RAM {} MB", c.ram));
        let gpu = c.gpu.map(|g| format!("GPU {g:.0}%"));
        // Se non c'è posto si rinuncia prima alla scheda video, poi al processore: mai a metà parola.
        let prove = [gpu.iter().fold(vec![cpu.clone(), ram.clone()], |mut v, g| { v.push(g.clone()); v }), vec![cpu, ram.clone()], vec![ram]];
        let Some(testo) = prove.iter().map(|v| v.join("  ·  ")).find(|x| ui.t.largo(x, Stile::Secondario) <= spazio) else { return };
        ui.t.velo(rett(0., a - 60., l, 60.), vedo);
        ui.testo(d, a - 46., &testo, Stile::Secondario, tema.testo, Allinea::Fine);
        ui.s.nodi.last_mut().unwrap().ruolo = Ruolo::Stato;
        if ui.t.largo(t("consumoTitolo"), Stile::Secondario) <= spazio {
            ui.t.testo(t("consumoTitolo"), d, a - 29., Stile::Secondario, tema.secondario, Allinea::Fine);
        }
        ui.t.fine_velo();
    }

    /// In basso a sinistra, in ogni pagina: il segno dello stile, che si disegna da solo quando cambia.
    fn firma(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let tema = ui.tema;
        let lato = self.pref.layout.lato();
        // Con la barra a sinistra il nome le sta accanto; altrimenti resta nel suo angolo.
        let x0 = if lato < -0.5 { self.capsula.destra() + 24. } else { MARGINE };
        self.firma_fine = x0 - 24.;
        let vedo = self.angoli(ui);
        if !self.pref.layout.si("firma") || vedo < 0.02 {
            return;
        }
        ui.t.velo(rett(0., a - 70., l, 70.), vedo);
        let p = ui.anima(id("firma"), 1., 1100.);
        let (s, _) = ui.molla(id("firma s"), if p < 0.5 { 0.86 } else { 1. }, 120., 11.);
        // A metà fra la cima della prima riga e la base della seconda.
        let (x, y) = (x0 + 12., a - 29.);
        ui.t.tracciata(if tema.edizione == "Custom" { crate::tema::icona_mia(&self.pref.custom_icon) } else { tema.icona() }, x - 11.5 * s, y - 11.5 * s, 1.15 * s, tema.accento, 1.45, p);
        let fine = if lato.abs() < 0.5 { self.capsula.x - 24. } else if lato > 0.5 { x0 + (self.capsula.x - x0) * 0.42 } else { x0 + (l - MARGINE - x0) * 0.42 };
        let spazio = fine - x0 - 32.;
        let nome = ui.t.entro(&self.pref.nome_intero(tema.edizione, self.scuro), Stile::Secondario, spazio);
        let ln = ui.testo(x0 + 32., a - 46., &nome, Stile::Secondario, tema.testo, Allinea::Inizio);
        self.firma_fine = x0 + 32. + ln.max(56.);
        ui.t.testo(&crate::aggiorna::questa(), x0 + 32., a - 29., Stile::Secondario, tema.secondario, Allinea::Inizio);
        ui.t.fine_velo();
    }

    /// Ciò che in questo momento impedisce di lavorare col mouse, per esteso e in due parole.
    fn avviso_ora(&self) -> Option<(String, &'static str, bool)> {
        let m = self.mouse().filter(|_| self.sezione.del_mouse() || self.sezione == Sezione::Home)?;
        Some(match (m.assente, &m.fase) {
            (Some(Assenza::Standby), _) => (t("standby").into(), "standbyCorto", false),
            (Some(Assenza::Scollegato), _) => (t("scollegato").into(), "scollegatoCorto", false),
            // Con G HUB aperto c'è anche il tasto per chiuderlo da qui.
            (_, Fase::AttesaGhub) => (t("ghubAttesa").into(), "ghubAttesaCorto", true),
            _ if self.q.ghub => (t("ghubAperto").into(), "ghubCorto", true),
            _ => return None,
        })
    }

    /// Ciò che impedisce di lavorare sta in alto, alla stessa altezza del nome e della ricerca.
    /// Se manca lo spazio resta il titolo, poi la sola icona; passandoci sopra si legge tutto.
    fn avviso_fisso(&mut self, ui: &mut Ui, l: f32) {
        let Some((testo, corto, ghub)) = self.avviso_ora() else {
            self.chiusura = self.chiusura.filter(|c| c.0 != crate::sistema::Programma::Ghub);
            return;
        };
        let (da, fino) = self.spazio_testata;
        let spazio = fino - da - 32.;
        // A destra, dentro l'avviso, il tasto che chiude G HUB senza andarlo a cercare vicino all'orologio.
        let tasto = if ghub { ui.larghezza_pulsante(t("chiudiGhub")) + 6. } else { 0. };
        let largo_tutto = ui.t.largo(&testo, Stile::Secondario) + 58. + tasto;
        let largo_corto = ui.t.largo(t(corto), Stile::Secondario) + 58. + tasto;
        let (largo, scritta) = if largo_tutto <= spazio { (largo_tutto, testo.as_str()) } else if largo_corto <= spazio { (largo_corto, t(corto)) } else { (40. + tasto, "") };
        let centro = if self.sezione == Sezione::Home { crate::gfx::fra(l / 2., da + 16. + largo / 2., fino - 16. - largo / 2.) } else { fino - 16. - largo / 2. };
        let r = rett((centro - largo / 2.).round(), 14., largo, 40.);
        let tema = ui.tema;
        // Un mouse che dorme è normale: niente rosso, basta muoverlo.
        let dorme = corto == "standbyCorto";
        let c = if dorme { tema.secondario } else { tema.errore };
        let k = id("avviso");
        // Il tasto è una cosa a parte: l'avviso da leggere finisce dove comincia lui.
        ui.nodo(k, rett(r.x, r.y, r.l - tasto, r.a), Ruolo::Stato, &testo, Extra::default());
        let caldo = ui.anima(k ^ 1, f32::from(r.contiene(ui.s.mouse.0, ui.s.mouse.1)), 140.);
        ui.t.riempi(r, TONDO_VOCE, c.alfa(if tema.scuro { 0.15 } else { 0.1 } + 0.06 * caldo));
        ui.t.bordo(r, TONDO_VOCE, 1., c.alfa(0.55));
        ui.t.icona(if dorme { Icona::Luna } else { Icona::Attenzione }, r.x + 10., r.cy() - 10., c);
        if !scritta.is_empty() {
            ui.t.testo(scritta, r.x + 40., r.cy() - 8., Stile::Secondario, tema.testo, Allinea::Inizio);
        }
        if ghub {
            use crate::sistema::Programma::Ghub;
            let ora = ui.s.ora;
            // Chiuso ma di nuovo qui dopo qualche secondo: lo riapre il suo servizio, e allora serve l'amministratore.
            if self.chiusura.is_some_and(|c| c.0 == Ghub && ora - c.1 > 4500.) {
                self.chiusura = None;
                self.da_admin[0] = true;
                self.avvisa(ora, t("serveAdmin"), true);
            }
            let in_corso = self.chiusura.is_some_and(|c| c.0 == Ghub);
            // Il tasto ha gli stessi angoli dell'avviso, un passo più dentro, ed è un bianco che tira al suo rosso.
            let (kb, rb) = (id("chiudi ghub"), rett(r.destra() - tasto + 2., r.y + 4., tasto - 6., 32.));
            let e = ui.tocca(kb, rb, Ruolo::Pulsante, t("chiudiGhub"), Extra { spento: in_corso, ..Default::default() });
            let spento = ui.s.nodi.last().unwrap().spento;
            let sopra = ui.anima(kb ^ 1, f32::from(e.sopra), 100.);
            let (giu, _) = ui.molla(kb ^ 3, f32::from(ui.s.attivo == Some(kb)), 520., 26.);
            let velo = if spento { 0.45 } else { 1. };
            let f = rb.stringi(1.6 * giu);
            let bianco = crate::tema::Colore::hex(0xffffff).verso(c, if tema.scuro { 0.16 } else { 0.07 } * (1. - 0.6 * sopra));
            ui.t.riempi(f, TONDO_VOCE - 4., bianco.alfa(velo));
            if !tema.scuro {
                ui.t.bordo(f, TONDO_VOCE - 4., 1., c.alfa(0.3 * velo));
            }
            ui.t.testo(t("chiudiGhub"), f.cx(), f.cy() - 10., Stile::Testo, crate::tema::Colore::hex(0x8a1530).alfa(velo), Allinea::Centro);
            ui.anello(kb, rb, TONDO_VOCE - 4.);
            if e.clic {
                self.chiusura = Some((Ghub, ora));
                self.effetti.push(Effetto::Termina(Ghub, self.da_admin[0]));
            }
        }
        if scritta != testo && caldo > 0. {
            self.spiega = Some((testo, r, caldo));
        }
    }
    /// La spiegazione intera, sotto l'avviso accorciato.
    fn spiegazione(&mut self, ui: &mut Ui, l: f32) {
        let Some((testo, r, o)) = self.spiega.take() else { return };
        let (largo, alto) = Self::misura_allarme(ui, &testo, 420.);
        let q = rett((r.cx() - largo / 2.).min(l - MARGINE - largo).round(), r.basso() + 8. - 4. * (1. - o), largo, alto);
        ui.t.velo(q.stringi(-40.), o);
        ui.t.vetro(q, TONDO_GRUPPO, &ui.tema.clone(), 1.);
        Self::allarme(ui, q, id("avviso intero"), &testo);
        ui.t.fine_velo();
    }

    /// Il nome di un comando fatto di sola icona: esce dopo un attimo di sosta, sotto (o sopra) di lui.
    fn suggerimento(ui: &mut Ui, l: f32, a: f32) {
        let ora = ui.s.ora;
        let chi = ui.s.suggerito.take();
        let pronto = chi.as_ref().is_some_and(|c| ora - c.2 >= ATTESA_NOME);
        // Si aspetta con una sveglia, non ridisegnando per mezzo secondo la stessa immagine.
        if let Some(c) = chi.as_ref().filter(|_| !pronto) {
            ui.s.sveglia = Some(c.2 + ATTESA_NOME);
        }
        let o = ui.anima(id("suggerimento"), f32::from(pronto), 130.);
        let Some((nome, r, _)) = chi.filter(|_| pronto) else { return };
        let p = ui.t.impagina(&nome, Stile::Secondario, None, 1);
        let (largo, alto) = (p.l + 24., 30.);
        let sotto = r.basso() + 8. + alto < a - 8.;
        let q = rett((r.cx() - largo / 2.).clamp(8., (l - largo - 8.).max(8.)).round(), if sotto { r.basso() + 8. - 3. * (1. - o) } else { r.y - 8. - alto + 3. * (1. - o) }, largo, alto);
        let tema = ui.tema;
        ui.t.velo(q.stringi(-12.), o);
        ui.t.riempi(q, alto / 2., tema.testo);
        ui.t.disegna(&p, q.x + 12., q.cy() - p.a / 2., tema.sfondo);
        ui.t.fine_velo();
    }

    /// Un messaggio che passa da solo: sospeso sopra la barra, non sposta nulla.
    fn avviso_breve(&mut self, ui: &mut Ui, l: f32, a: f32) {
        if self.messaggio.as_ref().is_some_and(|m| m.2 <= ui.s.ora) {
            self.messaggio = None;
        }
        let (testo, grave) = if let Some((t, e, _)) = &self.messaggio {
            (t.clone(), *e)
        } else if let Some(n) = self.conto {
            ui.s.muove_tutto();
            (con("parteFra", ((n - ui.s.ora) / 1000.).ceil().max(1.)), false)
        } else {
            return;
        };
        let tema = ui.tema;
        let su = a - 92. - if self.tolto.is_some() { 56. } else { 0. };
        if grave {
            let (largo, alto) = Self::misura_allarme(ui, &testo, (l - 160.).min(560.));
            let r = rett(((l - largo) / 2.).round(), su - alto, largo, alto);
            ui.t.vetro(r, TONDO_GRUPPO, &tema, 1.);
            Self::allarme(ui, r, id("messaggio"), &testo);
            return;
        }
        let p = ui.t.impagina(&testo, Stile::Testo, Some((l - 200.).min(520.)), 3);
        let r = rett(((l - p.l - 48.) / 2.).round(), su - p.a - 28., p.l + 48., p.a + 28.);
        ui.t.vetro(r, 24., &tema, 1.);
        ui.t.disegna(&p, r.x + 24., r.y + 14., tema.testo);
        ui.nodo(id("messaggio"), rett(r.x + 24., r.y + 14., p.l, p.a), Ruolo::Stato, &testo, Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
    }

    /// Titolo e spiegazione di un allarme: la prima frase dice cosa succede, il resto cosa fare.
    fn frasi(testo: &str) -> (&str, &str) {
        testo.find(". ").map_or((testo, ""), |i| (&testo[..=i], testo[i + 2..].trim()))
    }
    fn misura_allarme(ui: &mut Ui, testo: &str, massimo: f32) -> (f32, f32) {
        let (titolo, resto) = Self::frasi(testo);
        let dentro = massimo - 86.;
        let p = ui.t.impagina(titolo, Stile::Testo, Some(dentro), 2);
        let q = (!resto.is_empty()).then(|| ui.t.impagina(resto, Stile::Secondario, Some(dentro), 2));
        let (l, a) = q.map_or((p.l, p.a), |q| (p.l.max(q.l), p.a + 2. + q.a));
        ((l + 86.).min(massimo), (a + 24.).max(58.))
    }
    /// L'avviso dell'Aero originale: rettangolo semitrasparente col contorno, icona nel suo quadretto,
    /// tutto in un rosso che va verso il rosa.
    fn allarme(ui: &mut Ui, r: Rett, k: Id, testo: &str) {
        let tema = ui.tema;
        let c = tema.errore;
        ui.t.riempi(r, TONDO_GRUPPO, c.alfa(if tema.scuro { 0.13 } else { 0.1 }));
        ui.t.bordo(r, TONDO_GRUPPO, 1., c.alfa(0.5));
        let q = rett(r.x + 12., r.cy() - 17., 34., 34.);
        ui.t.riempi(q, 10., c.alfa(0.14));
        ui.t.bordo(q, 10., 1., c.alfa(0.32));
        ui.t.icona(Icona::Attenzione, q.x + 7., q.y + 7., c);
        let (titolo, resto) = Self::frasi(testo);
        let dentro = r.l - 86.;
        let p = ui.t.impagina(titolo, Stile::Testo, Some(dentro + 0.5), 2);
        let s = (!resto.is_empty()).then(|| ui.t.impagina(resto, Stile::Secondario, Some(dentro + 0.5), 2));
        let alto = p.a + s.as_ref().map_or(0., |s| 2. + s.a);
        let (x, y) = (r.x + 60., r.cy() - alto / 2.);
        ui.t.disegna(&p, x, y, tema.testo);
        let mut tagliato = p.tagliato;
        if let Some(s) = s {
            ui.t.disegna(&s, x, y + p.a + 2., tema.testo.verso(c, 0.35));
            tagliato |= s.tagliato;
        }
        ui.nodo(k, rett(x, y, dentro, alto), Ruolo::Stato, testo, Extra::default());
        ui.s.nodi.last_mut().unwrap().tagliato = tagliato;
    }

    fn angolo_memoria(&mut self, ui: &mut Ui, l: f32, a: f32, assente: bool) {
        let s = self.stato_memoria();
        let (d, tema) = (self.destra(l), ui.tema);
        let testo = match &s {
            // Finché tutto vive sul PC non c'è nulla da fare, quindi nulla da leggere.
            StatoMemoria::Vuoto | StatoMemoria::SoloAero | StatoMemoria::DaScrivere(_, false) => return,
            StatoMemoria::Salvato => t("salvato").to_string(),
            StatoMemoria::Inviato => t("inviato").into(),
            StatoMemoria::Ignota => t("memoriaIgnota").into(),
            StatoMemoria::InScrittura => t("inScrittura").into(),
            // Un errore si legge dove si può rimediare, col motivo e non solo col fatto. Altrove non c'entra.
            StatoMemoria::Fallita(_) if !matches!(self.sezione, Sezione::Sensibilita | Sezione::Profili) => return,
            StatoMemoria::Fallita(e) => errore(e).into(),
            StatoMemoria::DaScrivere(1, _) => t("unaModifica").into(),
            StatoMemoria::DaScrivere(n, _) => con("modifiche", n),
        };
        let con_azione = matches!(s, StatoMemoria::DaScrivere(_, true) | StatoMemoria::Fallita(_));
        let y = if con_azione { a - 83. } else { a - 39. };
        let stile = if con_azione { Stile::Secondario } else { Stile::Testo };
        // Con la conferma aperta le modifiche sono già elencate lì.
        let errato = matches!(s, StatoMemoria::Fallita(_));
        if errato {
            // Il motivo di un errore è una frase intera: sta a sinistra del tasto che lo ripara, su più righe.
            let lp = ui.larghezza_pulsante(t("riprova"));
            let spazio = (self.spazio_destra(l) - lp - 16.).min(320.);
            let p = ui.t.impagina(&testo, Stile::Secondario, Some(spazio), 6);
            ui.t.a_destra(&p);
            ui.t.disegna(&p, d - lp - 16. - spazio, a - 42. - p.a / 2., tema.errore);
            ui.nodo(id("stato memoria"), rett(d - lp - 16. - p.l, a - 42. - p.a / 2., p.l, p.a), Ruolo::Stato, &testo, Extra::default());
            ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
        } else if !matches!(self.menu, Some((Menu::Conferma, _))) {
            let c = tema.testo;
            let spazio = if con_azione { 280. } else { self.spazio_destra(l) };
            if ui.t.largo(&testo, stile) <= spazio {
                ui.testo(d, y, &testo, stile, c, Allinea::Fine);
                ui.s.nodi.last_mut().unwrap().ruolo = Ruolo::Stato;
            } else {
                // In una finestra stretta va a capo invece di finire sotto la barra.
                let p = ui.t.impagina(&testo, Stile::Secondario, Some(spazio), 2);
                ui.t.a_destra(&p);
                ui.t.disegna(&p, d - spazio, a - 44. - p.a / 2., c);
                ui.nodo(id("stato memoria"), rett(d - p.l, a - 44. - p.a / 2., p.l, p.a), Ruolo::Stato, &testo, Extra::default());
                ui.s.nodi.last_mut().unwrap().tagliato = p.tagliato;
            }
        }
        if !con_azione {
            return;
        }
        let blocca = std::mem::replace(&mut ui.blocca, false);
        let nome = t(if matches!(s, StatoMemoria::Fallita(_)) { "riprova" } else { "scrivi" });
        let lp = ui.larghezza_pulsante(nome);
        let r = rett(d - lp, a - 62., lp, 40.);
        let aperta = matches!(self.menu, Some((Menu::Conferma, _)));
        // Con la conferma aperta l'azione principale è dentro la conferma.
        let clic = ui.pulsante(id("scrivi"), r, nome, if aperta { Peso::Secondario } else { Peso::Primario }, assente);
        // Accanto, chi ci ripensa rimette tutto com'è nel mouse; e se era uno sbaglio c'è Annulla.
        let scarta = ui.larghezza_pulsante(t("scarta"));
        let via = matches!(s, StatoMemoria::DaScrivere(..)) && !aperta && lp + 8. + scarta <= self.spazio_destra(l)
            && ui.pulsante(id("scarta"), rett(r.x - 8. - scarta, r.y, scarta, 40.), t("scarta"), Peso::Secondario, false);
        ui.blocca = blocca;
        if via {
            self.scarta_modifiche(ui);
        } else if clic {
            let m = self.mouse().unwrap();
            if self.slot_da_scrivere(m).is_some() {
                self.apri_menu(ui, Menu::Conferma, r, Some(id("conferma si")));
            } else {
                let id = m.id.clone();
                self.chiedi(Comando::Riprova(id));
            }
        }
    }


    /// Il mouse grande vive solo in Pulsanti.
    fn scena_mouse(&mut self, ui: &mut Ui, l: f32, a: f32) {
        let (s, y0) = self.scala_mouse(a);
        if self.vola(self.volo) {
            return;
        }
        let luci = self.luci_mouse(ui);
        let modello = self.mouse().map_or("", |m| m.modello);
        self.figura_mouse(ui, modello, l / 2., y0, s, luci, 1.);
    }
    pub fn scala_mouse(&self, a: f32) -> (f32, f32) {
        let r = self.area(1000., a);
        let alto = (r.a - 8.).clamp(280., 760.);
        (alto / 125., r.y + (r.a - alto) / 2.)
    }
}
