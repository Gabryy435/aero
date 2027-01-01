//! Disegno con Direct2D e DirectWrite. Le coordinate sono in DIP; il contenuto si disegna
//! soltanto quando qualcosa cambia. Il vetro sfoca ciò che è già stato disegnato sotto.

use crate::disegno::{self, Icona, Parte, Tratto};
use crate::mouse::Tinta;
use crate::tema::{Colore, Segno, Stile, Tema};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, GENERIC_READ, GENERIC_WRITE, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rett {
    pub x: f32,
    pub y: f32,
    pub l: f32,
    pub a: f32,
}

pub const fn rett(x: f32, y: f32, l: f32, a: f32) -> Rett {
    Rett { x, y, l, a }
}

impl Rett {
    /// Il più piccolo che li contiene tutti e due.
    pub fn con(self, q: Rett) -> Rett {
        let (x, y) = (self.x.min(q.x), self.y.min(q.y));
        rett(x, y, self.destra().max(q.destra()) - x, self.basso().max(q.basso()) - y)
    }
    pub fn incrocia(self, q: Rett) -> bool {
        self.x < q.destra() && q.x < self.destra() && self.y < q.basso() && q.y < self.basso()
    }
    pub fn destra(self) -> f32 {
        self.x + self.l
    }
    pub fn basso(self) -> f32 {
        self.y + self.a
    }
    pub fn cx(self) -> f32 {
        self.x + self.l / 2.
    }
    pub fn cy(self) -> f32 {
        self.y + self.a / 2.
    }
    pub fn contiene(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.destra() && y >= self.y && y < self.basso()
    }
    pub fn sposta(self, x: f32, y: f32) -> Self {
        rett(self.x + x, self.y + y, self.l, self.a)
    }
    pub fn stringi(self, d: f32) -> Self {
        rett(self.x + d, self.y + d, self.l - 2. * d, self.a - 2. * d)
    }
    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.destra(), bottom: self.basso() }
    }
}

fn colore(c: Colore) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0[0], g: c.0[1], b: c.0[2], a: c.0[3] }
}
fn punto(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

/// I tracciati si convertono una volta sola.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Chiave {
    Icona(Icona),
    Parte(Parte),
    Guscio,
    Zigrino,
    Sagoma(u8),
    Pezzo(u8, u8),
    Invio,
    InvioFaccia,
    Glifo(char),
}

/// Dove sta la rotella nella foto del G502: il suo centro, e quanto è grande rispetto a quella disegnata.
const FOTO_G502: (f32, f32, f32) = (5.15, 40.2, 0.85);

/// Quanto del disegno dello sfondo si vede attraverso il vetro.
const SEGNO_NEL_VETRO: f32 = 0.28;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Allinea {
    Inizio,
    Centro,
    Fine,
}

#[derive(PartialEq, Eq, Hash, Clone)]
struct ChiaveTesto(String, Stile, Option<u32>, u32);

pub struct Testo {
    layout: IDWriteTextLayout,
    pub l: f32,
    pub a: f32,
    pub righe: u32,
    pub tagliato: bool,
}

/// Ciò che è già stato disegnato e non cambia: si riusa identico invece di rifarlo a ogni immagine.
/// Serve soprattutto al vetro, fatto di ombra, lente, velo e riflesso.
struct Fissata {
    b: ID2D1Bitmap1,
    dove: (i32, i32),
    /// Per cosa vale ancora: la versione dello sfondo sotto, o il passo del movimento.
    vale: u32,
    usata: u32,
}
/// Dopo tante immagini senza usarla, una parte messa da parte libera la sua memoria.
const RESTA: u32 = 40;

/// La ricetta di un pannello di vetro.
#[derive(Clone, Copy)]
struct Vetro {
    ombra: f32,
    lente: f32,
    corpo: f32,
    velina: f32,
    riflesso: f32,
}

fn chiave(numeri: &[f32], t: Option<&Tema>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for n in numeri {
        n.to_bits().hash(&mut h);
    }
    if let Some(t) = t {
        (t.edizione, t.scuro, t.segno).hash(&mut h);
        for c in [t.sfondo, t.superficie, t.testo, t.bordo, t.accento, t.ombra, t.aure[0].c, t.aure[1].c, t.aure[2].c] {
            c.0.map(f32::to_bits).hash(&mut h);
        }
    }
    h.finish()
}

pub struct Tela {
    fissate: HashMap<u64, Fissata>,
    viste: HashMap<u64, u32>,
    giro: u32,
    versione: u32,
    /// Solo nelle prove: rifà tutto ogni volta, per confrontare le immagini.
    pub senza_scorte: bool,
    colori: std::cell::RefCell<HashMap<u64, ID2D1GradientStopCollection>>,
    factory: ID2D1Factory1,
    d3d: ID3D11Device,
    /// Quando l'ultima immagine era finita, prima di aspettare lo schermo.
    pub pronta: Option<std::time::Instant>,
    /// Quanti ritorni dello schermo aspetta ogni immagine: zero solo nelle misure.
    pub attesa: u32,
    cronometro: Cronometro,
    pub d: ID2D1DeviceContext,
    dw: IDWriteFactory6,
    formati: HashMap<Stile, IDWriteTextFormat3>,
    testi: HashMap<ChiaveTesto, Rc<Testo>>,
    geometrie: HashMap<Chiave, ID2D1PathGeometry1>,
    pennello: ID2D1SolidColorBrush,
    tratto: ID2D1StrokeStyle1,
    tratto_icona: ID2D1StrokeStyle1,
    sfocatura: ID2D1Effect,
    /// Satura e scurisce, o ravviva, ciò che si vede attraverso il vetro.
    grado: ID2D1Effect,
    /// Prende un colore solo per volta: serve all'orlo colorato della lente.
    canale: ID2D1Effect,
    ombra: ID2D1Effect,
    sposta: ID2D1Effect,
    lente: ID2D1Effect,
    /// Prolunga i bordi di ciò che sta sotto: la lente guarda anche un poco oltre la finestra.
    orlo: ID2D1Effect,
    /// Il tono del vetro: 0 come il tema, 1 chiaro, 2 scuro.
    pub tono: u8,
    mappe: HashMap<(u32, u32, u32), ID2D1Bitmap1>,
    /// Lo sfondo dell'edizione e la sua versione sfocata: si ridisegnano solo se cambia qualcosa.
    fondo: Option<ID2D1Bitmap1>,
    fondo_vetro: Option<ID2D1Bitmap1>,
    disegno: Option<DisegnoMosso>,
    /// Tutto ciò che sta sopra lo sfondo, da solo su un foglio trasparente: vero se vale ancora.
    foglio: Option<(ID2D1Bitmap1, bool)>,
    /// Questa immagine si disegna sul foglio invece che sullo sfondo.
    staccata: bool,
    /// Si rifà solo questa zona: il resto della finestra è ancora quello dell'immagine prima.
    zona: Option<Rett>,
    chiave_fondo: Option<(Tema, u32)>,
    /// Pannelli e testi disegnati, per i controlli automatici.
    pub lastre: Vec<(Rett, Rett)>,
    /// Le aree ritagliate aperte, una dentro l'altra.
    taglio: std::cell::RefCell<Vec<Rett>>,
    tonde: std::cell::RefCell<HashMap<(u32, u32, u32), ID2D1Geometry>>,
    /// La schermata di prima, mentre svanisce nella nuova.
    vecchia: Option<ID2D1Bitmap1>,
    /// Sopra questa altezza la schermata di prima non sfuma: lì c'è qualcosa che cresce sul posto e si vedrebbe doppio.
    pub sotto: f32,
    forma_petalo: std::cell::RefCell<Option<ID2D1PathGeometry1>>,
    /// Un disturbo più piccolo di un gradino di colore: scioglie le bande nelle sfumature.
    grana: Option<ID2D1BitmapBrush1>,
    pub scritti: std::cell::RefCell<Vec<(Rett, Colore)>>,
    /// Solo nelle prove: lascia vuoto il posto dei testi per misurare ciò che hanno sotto.
    pub senza_testo: bool,
    /// Disegna senza mostrare: serve a preparare una pagina non ancora aperta.
    pub nascosta: bool,
    /// Da dove si apre il tema nuovo, mentre prende il posto di quello di prima.
    pub macchia: Option<(f32, f32)>,
    /// Lo sfondo è nero pieno, come negli schermi che spengono i punti.
    nero: bool,
    /// Le parti che chi usa Aero non vuole di vetro: un bit per ognuna, vedi `VETRI`.
    pub senza: u8,
    /// Da quale file viene la foto dello sfondo, e le sue due versioni: per la finestra scura e per quella chiara.
    immagine: (Option<PathBuf>, [Option<ID2D1Bitmap1>; 2]),
    /// La finestra è chiara: un vetro scuro lì deve spegnere molta più luce.
    chiara: bool,
    /// Quanto la finestra è a riposo, da 0 a 1: il vetro delle barre riflette meno.
    pub riposo: f32,
    /// Le foto già lette, con la mappa di dove la luce passa se è una tastiera.
    foto: HashMap<(std::path::PathBuf, u32), Option<Foto>>,
    pub sfoca: f32,
    pub opaco: f32,
    /// Istante dello sfondo in movimento, in secondi.
    pub deriva: f32,
    /// Prove: lo sfondo si ridisegna da capo a ogni immagine.
    #[cfg(test)]
    pub disegno_dritto: bool,
    scena: Option<ID2D1Bitmap1>,
    finale: Option<ID2D1Bitmap1>,
    /// Gli otto bit che arrivano allo schermo: solo qui si arrotonda, una volta sola.
    schermo: Option<ID2D1Bitmap1>,
    catena: Option<IDXGISwapChain1>,
    pixel: (u32, u32),
    pub scala: f32,
    pub vetro: bool,
    pub software: bool,
    /// Il primo passaggio serve solo a leggere l'evento: non disegna.
    pub muta: bool,
    sopra: bool,
}

/// Le parti di Aero che possono essere di vetro oppure piene, coi nomi con cui si salvano.
pub const VETRI: [&str; 5] = ["vBarra", "vPannelli", "vMenu", "vPulsanti", "vCursori"];
const TONO_CHIARO: u8 = 1;
const TONO_SCURO: u8 = 2;
pub const V_BARRA: u8 = 1;
pub const V_PANNELLI: u8 = 2;
pub const V_MENU: u8 = 4;
pub const V_PULSANTI: u8 = 8;
const V_CURSORI: u8 = 16;

const FORMATO: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
const PIXEL: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: FORMATO, alphaMode: D2D1_ALPHA_MODE_IGNORE };

fn dispositivo(tipo: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut d = None;
    unsafe {
        D3D11CreateDevice(
            None,
            tipo,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0]),
            D3D11_SDK_VERSION,
            Some(&mut d),
            None,
            None,
        )?;
    }
    Ok(d.unwrap())
}

impl Tela {
    pub fn nuova(forza_software: bool) -> Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            // Un errore della scheda grafica non chiude Aero: si disegna con il processore.
            let (d3d, software) = match (forza_software, dispositivo(D3D_DRIVER_TYPE_HARDWARE)) {
                (false, Ok(d)) => (d, false),
                _ => (dispositivo(D3D_DRIVER_TYPE_WARP)?, true),
            };
            let dxgi: IDXGIDevice = d3d.cast()?;
            let d = factory.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dw: IDWriteFactory6 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let pennello = d.CreateSolidColorBrush(&colore(Colore::hex(0)), None)?;
            let stile = |trasforma| D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_FLAT,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 4.,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.,
                transformType: trasforma,
            };
            let tratto = factory.CreateStrokeStyle(&stile(D2D1_STROKE_TRANSFORM_TYPE_FIXED), None)?;
            let tratto_icona = factory.CreateStrokeStyle(&stile(D2D1_STROKE_TRANSFORM_TYPE_NORMAL), None)?;
            let sfocatura = d.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            sfocatura.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &24f32.to_le_bytes())?;
            sfocatura.SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_BORDER_MODE_HARD.0 as u32).to_le_bytes())?;
            let grado = d.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            let canale = d.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            canale.SetValue(D2D1_COLORMATRIX_PROP_ALPHA_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_COLORMATRIX_ALPHA_MODE_STRAIGHT.0 as u32).to_le_bytes())?;
            let sposta = d.CreateEffect(&CLSID_D2D12DAffineTransform)?;
            sposta.SetValue(D2D1_2DAFFINETRANSFORM_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_BORDER_MODE_HARD.0 as u32).to_le_bytes())?;
            let lente = d.CreateEffect(&CLSID_D2D1DisplacementMap)?;
            lente.SetValue(D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_CHANNEL_SELECTOR_R.0 as u32).to_le_bytes())?;
            lente.SetValue(D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_CHANNEL_SELECTOR_G.0 as u32).to_le_bytes())?;
            let orlo = d.CreateEffect(&CLSID_D2D1Border)?;
            for lato in [D2D1_BORDER_PROP_EDGE_MODE_X, D2D1_BORDER_PROP_EDGE_MODE_Y] {
                orlo.SetValue(lato.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_BORDER_EDGE_MODE_CLAMP.0 as u32).to_le_bytes())?;
            }
            let ombra = d.CreateEffect(&CLSID_D2D1Shadow)?;
            ombra.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &12f32.to_le_bytes())?;
            Ok(Self {
                fissate: HashMap::new(), viste: HashMap::new(), giro: 0, versione: 0, senza_scorte: false, colori: Default::default(), factory, d3d, pronta: None, attesa: 1, cronometro: Default::default(), d, dw, formati: HashMap::new(), testi: HashMap::new(), geometrie: HashMap::new(),
                pennello, tratto, tratto_icona, sfocatura, grado, canale, ombra, sposta, lente, orlo, tono: 0, mappe: HashMap::new(), fondo: None, fondo_vetro: None, disegno: None, foglio: None, staccata: false, zona: None, chiave_fondo: None, lastre: vec![], taglio: Default::default(), tonde: Default::default(), vecchia: None, sotto: 0., forma_petalo: Default::default(), grana: None, scritti: Default::default(), senza_testo: false, nascosta: false, foto: HashMap::new(), macchia: None, nero: false, senza: 0, immagine: Default::default(), chiara: false, riposo: 0., sfoca: 14., opaco: 0.4, deriva: 0., #[cfg(test)] disegno_dritto: false, scena: None, finale: None, schermo: None, catena: None,
                pixel: (0, 0), scala: 1., vetro: true, software, muta: false, sopra: false,
            })
        }
    }

    /// Sedici bit per colore: le sfumature scure restano lisce fino all'ultimo passaggio.
    fn ampia(&self, opzioni: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
        D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R16G16B16A16_FLOAT, alphaMode: D2D1_ALPHA_MODE_IGNORE }, ..self.proprieta(opzioni) }
    }
    fn proprieta(&self, opzioni: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
        D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: PIXEL,
            dpiX: 96. * self.scala,
            dpiY: 96. * self.scala,
            bitmapOptions: opzioni,
            colorContext: Default::default(),
        }
    }

    /// Collega la finestra. Senza finestra si disegna su un'immagine, per le prove.
    pub fn finestra(&mut self, hwnd: HWND, l: u32, a: u32, scala: f32) -> Result<()> {
        unsafe {
            let dxgi: IDXGIDevice1 = self.d3d.cast()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let fabbrica: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: l.max(1),
                Height: a.max(1),
                Format: FORMATO,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_NONE,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            self.catena = Some(fabbrica.CreateSwapChainForHwnd(&self.d3d, hwnd, &desc, None, None)?);
            fabbrica.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;
        }
        self.dimensiona(l, a, scala)
    }

    /// Solo le misure, senza occupare memoria grafica: per impaginare senza dipingere.
    pub fn dimensiona_finta(&mut self, l: u32, a: u32, scala: f32) {
        if self.scala != scala {
            self.testi.clear();
        }
        (self.scala, self.pixel) = (scala, (l.max(1), a.max(1)));
    }

    pub fn dimensiona(&mut self, l: u32, a: u32, scala: f32) -> Result<()> {
        let (l, a) = (l.max(1), a.max(1));
        if self.pixel == (l, a) && self.scala == scala && self.finale.is_some() {
            return Ok(());
        }
        if self.scala != scala {
            self.testi.clear();
        }
        self.scala = scala;
        unsafe {
            self.d.SetTarget(None::<&ID2D1Image>);
            (self.schermo, self.disegno, self.foglio) = (None, None, None);
            (self.scena, self.finale, self.fondo, self.fondo_vetro, self.chiave_fondo, self.vecchia, self.grana) = (None, None, None, None, None, None, None);
            let misura = D2D_SIZE_U { width: l, height: a };
            self.fondo = Some(self.d.CreateBitmap(misura, None, 0, &self.ampia(D2D1_BITMAP_OPTIONS_TARGET))?);
            self.fondo_vetro = Some(self.d.CreateBitmap(misura, None, 0, &self.ampia(D2D1_BITMAP_OPTIONS_TARGET))?);
            self.scena = Some(self.d.CreateBitmap(misura, None, 0, &self.ampia(D2D1_BITMAP_OPTIONS_TARGET))?);
            self.finale = Some(self.d.CreateBitmap(misura, None, 0, &self.ampia(D2D1_BITMAP_OPTIONS_TARGET))?);
            self.schermo = Some(if let Some(c) = &self.catena {
                if self.pixel != (l, a) && self.pixel != (0, 0) {
                    c.ResizeBuffers(0, l, a, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                }
                let s: IDXGISurface = c.GetBuffer(0)?;
                self.d.CreateBitmapFromDxgiSurface(&s, Some(&self.proprieta(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)))?
            } else {
                self.d.CreateBitmap(misura, None, 0, &self.proprieta(D2D1_BITMAP_OPTIONS_TARGET))?
            });
        }
        self.pixel = (l, a);
        // Le lenti valgono per una misura sola: ridimensionando non devono accumularsi.
        self.mappe.clear();
        self.fissate.clear();
        self.viste.clear();
        self.tonde.borrow_mut().clear();
        Ok(())
    }

    /// Riporta la tela allo stato iniziale, tenendo le risorse già create.
    pub fn come_nuova(&mut self) {
        (self.muta, self.vetro, self.senza_testo, self.nascosta, self.sfoca, self.opaco, self.deriva) = (false, true, false, false, 0., 0.2, 0.);
        self.vecchia = None;
        self.taglio.borrow_mut().clear();
    }

    pub fn misure(&self) -> (f32, f32) {
        (self.pixel.0 as f32 / self.scala, self.pixel.1 as f32 / self.scala)
    }

    pub fn inizia(&mut self, tema: &Tema) {
        self.chiara = !tema.scuro;
        // Uno sfondo che cambia si vede dappertutto.
        if self.zona.is_some() && self.chiave_fondo.is_none() {
            self.zona = None;
        }
        self.sopra = false;
        // Chi sta fuori dalla zona non viene disegnato, ma le sue scorte servono ancora.
        if !self.muta && self.zona.is_none() {
            self.giro = self.giro.wrapping_add(1);
            let g = self.giro;
            self.fissate.retain(|_, f| g.wrapping_sub(f.usata) < RESTA);
            self.viste.retain(|_, v| g.wrapping_sub(*v) < RESTA);
        }
        if self.testi.len() > 1500 {
            self.testi.clear();
        }
        self.lastre.clear();
        self.nero = tema.sfondo == Colore::hex(0);
        if self.muta {
            return;
        }
        self.cronometro.parti(&self.d3d);
        self.scritti.borrow_mut().clear();
        unsafe {
            self.d.BeginDraw();
            self.d.SetDpi(96. * self.scala, 96. * self.scala);
            self.d.SetTransform(&Matrix3x2::identity());
        }
        self.prepara_fondo(tema);
        if let Some((_, vale)) = &mut self.foglio {
            *vale = false;
        }
        if self.staccata && let Some((f, _)) = &self.foglio {
            unsafe {
                self.d.SetTarget(f);
                self.d.Clear(None);
            }
            return;
        }
        unsafe {
            self.d.SetTarget(self.scena.as_ref().unwrap());
            self.entra_in_zona();
            self.d.DrawImage(self.fondo.as_ref().unwrap(), None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
        }
    }
    /// Prima di disegnare solo una parte. Vero se si può: niente dissolvenze in corso, e uno sfondo già pronto.
    pub fn limita(&mut self, z: Option<Rett>) -> bool {
        self.zona = z.filter(|_| self.vecchia.is_none() && self.macchia.is_none() && self.chiave_fondo.is_some() && !self.staccata).map(|z| self.sui_pixel(z));
        self.zona.is_some()
    }
    unsafe fn entra_in_zona(&self) {
        if let Some(z) = self.zona {
            unsafe { self.d.PushAxisAlignedClip(&z.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) };
        }
    }
    unsafe fn esci_dalla_zona(&self) {
        if self.zona.is_some() {
            unsafe { self.d.PopAxisAlignedClip() };
        }
    }
    /// Niente di ciò che sta in `r` si vede in questa immagine: non vale la pena dirlo alla scheda grafica.
    fn fuori(&self, r: Rett) -> bool {
        self.zona.is_some_and(|z| !z.incrocia(r.stringi(-3.)))
    }

    /// Da qui in poi si disegna sopra il contenuto: capsula, menu e pannello.
    pub fn sopra(&mut self) {
        if self.sopra {
            return;
        }
        self.sopra = true;
        if self.muta || self.staccata {
            return;
        }
        unsafe {
            self.d.SetTransform(&Matrix3x2::identity());
            self.esci_dalla_zona();
            self.d.SetTarget(self.finale.as_ref().unwrap());
            self.entra_in_zona();
            self.d.DrawImage(self.scena.as_ref().unwrap(), None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
        }
    }

    /// Quando si muove un pezzo solo della finestra si ridisegna quello: il resto è già giusto dall'ultima volta. Fra
    /// `apri_parti` e `chiudi_parti` ogni `parte` riparte dallo sfondo, dentro il suo riquadro e senza toccare fuori.
    pub fn apri_parti(&mut self) {
        self.cronometro.parti(&self.d3d);
        (self.sopra, self.muta) = (false, false);
        if let Some((_, vale)) = &mut self.foglio {
            *vale = false;
        }
        unsafe {
            self.d.BeginDraw();
            self.d.SetDpi(96. * self.scala, 96. * self.scala);
            self.d.SetTransform(&Matrix3x2::identity());
            self.d.SetTarget(self.scena.as_ref().unwrap());
        }
    }
    /// Un riquadro posato sui pixel interi, così il ritaglio non lascia un orlo.
    fn sui_pixel(&self, r: Rett) -> Rett {
        let s = self.scala;
        let (x, y) = ((r.x * s).floor() / s, (r.y * s).floor() / s);
        rett(x, y, (r.destra() * s).ceil() / s - x, (r.basso() * s).ceil() / s - y)
    }
    pub fn parte(&mut self, r: Rett, cosa: impl FnOnce(&mut Self)) {
        let r = self.sui_pixel(r);
        let lastre = self.lastre.len();
        unsafe {
            self.d.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            self.d.DrawImage(self.fondo.as_ref().unwrap(), None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
        }
        cosa(self);
        unsafe { self.d.PopAxisAlignedClip() };
        self.lastre.truncate(lastre);
    }
    /// Porta le parti rifatte sull'immagine finita e la mostra. Falso se la scheda grafica è stata persa.
    pub fn chiudi_parti(&mut self, parti: &[Rett]) -> bool {
        unsafe { self.d.SetTarget(self.finale.as_ref().unwrap()) };
        self.sopra = true;
        for r in parti {
            let r = self.sui_pixel(*r);
            unsafe {
                self.d.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
                self.d.DrawImage(self.scena.as_ref().unwrap(), None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
            }
            if !self.nero {
                self.stendi_grana();
            }
            unsafe { self.d.PopAxisAlignedClip() };
        }
        self.mostra()
    }

    fn stendi_grana(&mut self) {
        if self.grana.is_none() {
            const N: usize = 256;
            let mut s = 0x9e37_79b9_7f4a_7c15u64;
            let mut caso = || {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                (s >> 40) as f32 / (1u64 << 24) as f32
            };
            // Due numeri sommati: il disturbo è uniforme a ogni livello di luce e i gradini spariscono.
            let dati: Vec<[u16; 4]> = (0..N * N).map(|_| {
                let v = mezzo((caso() + caso()) / 255.);
                [v, v, v, 0]
            }).collect();
            let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R16G16B16A16_FLOAT, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..self.proprieta(D2D1_BITMAP_OPTIONS_NONE) };
            let e = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_WRAP, extendModeY: D2D1_EXTEND_MODE_WRAP, interpolationMode: D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR };
            self.grana = unsafe {
                self.d.CreateBitmap(D2D_SIZE_U { width: N as u32, height: N as u32 }, Some(dati.as_ptr().cast()), (N * 8) as u32, &p).and_then(|b| self.d.CreateBitmapBrush(&b, Some(&e), None)).ok()
            };
        }
        if let Some(g) = &self.grana {
            let (l, a) = self.misure();
            unsafe { self.d.FillRectangle(&rett(0., 0., l, a).d2d(), g) };
        }
    }

    /// Restituisce false quando la scheda grafica è stata persa e va ricreato tutto.
    pub fn finisci(&mut self) -> bool {
        self.sopra();
        if self.muta {
            return true;
        }
        unsafe {
            self.d.SetTransform(&Matrix3x2::identity());
        }
        if self.staccata {
            if let Some((_, vale)) = &mut self.foglio {
                *vale = true;
            }
            self.unisci_foglio();
        }
        // Sul nero vero niente grana: accenderebbe punti che devono restare spenti.
        if !self.nero {
            self.stendi_grana();
        }
        unsafe { self.esci_dalla_zona() };
        self.zona = None;
        self.mostra()
    }
    /// Lo sfondo, e sopra il foglio con la pagina.
    fn unisci_foglio(&self) {
        let (Some((f, _)), Some(fondo)) = (&self.foglio, &self.fondo) else { return };
        unsafe {
            self.d.SetTransform(&Matrix3x2::identity());
            self.d.SetTarget(self.finale.as_ref().unwrap());
            self.d.DrawImage(fondo, None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
            ID2D1DeviceContext::DrawBitmap(&self.d, f, None, 1., D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
        }
    }
    /// Quando si muove solo lo sfondo la pagina non si rifà: sta già sul suo foglio. Vero se è bastato.
    /// Col vetro acceso non si può, perché lì la pagina è fatta dello sfondo che ha sotto.
    pub fn solo_sfondo(&mut self, tema: &Tema) -> Option<bool> {
        if !self.foglio.as_ref().is_some_and(|f| f.1) {
            return None;
        }
        self.muta = false;
        unsafe {
            self.d.BeginDraw();
            self.d.SetDpi(96. * self.scala, 96. * self.scala);
            self.d.SetTransform(&Matrix3x2::identity());
        }
        self.prepara_fondo_per(tema, false);
        self.unisci_foglio();
        if !self.nero {
            self.stendi_grana();
        }
        Some(self.mostra())
    }
    /// La prossima immagine lascia il suo foglio per `solo_sfondo`. Falso se con questo aspetto non si può.
    pub fn stacca(&mut self, si: bool) -> bool {
        self.staccata = false;
        if !si || self.vetro || self.vecchia.is_some() {
            return false;
        }
        if self.foglio.is_none() {
            let Some(misura) = self.fondo.as_ref().map(|f| unsafe { f.GetPixelSize() }) else { return false };
            let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R16G16B16A16_FLOAT, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..self.proprieta(D2D1_BITMAP_OPTIONS_TARGET) };
            self.foglio = unsafe { self.d.CreateBitmap(misura, None, 0, &p) }.ok().map(|b| (b, false));
        }
        self.staccata = self.foglio.is_some();
        self.staccata
    }
    fn mostra(&mut self) -> bool {
        unsafe {
            self.d.SetTarget(self.schermo.as_ref().unwrap());
            self.d.DrawImage(self.finale.as_ref().unwrap(), None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
            if let Err(e) = self.d.EndDraw(None, None) {
                return e.code() != D2DERR_RECREATE_TARGET && !self.persa();
            }
            self.cronometro.ferma(&self.d3d);
            // Fin qui è lavoro; da qui in poi si aspetta lo schermo.
            self.pronta = Some(std::time::Instant::now());
            if let Some(c) = self.catena.as_ref().filter(|_| !self.nascosta) {
                let e = c.Present(self.attesa, DXGI_PRESENT(0));
                return e.is_ok();
            }
        }
        true
    }

    /// Fotografa ciò che si vede adesso, anche a metà di un'altra dissolvenza: si riparte da lì.
    pub fn dissolvi(&mut self) {
        let Some(s) = self.scena.clone() else { return };
        self.vecchia = (|| unsafe {
            let b = self.d.CreateBitmap(D2D_SIZE_U { width: self.pixel.0, height: self.pixel.1 }, None, 0, &self.ampia(D2D1_BITMAP_OPTIONS_NONE))?;
            b.CopyFromBitmap(None, &s, None)?;
            Ok::<_, windows::core::Error>(b)
        })()
        .ok();
    }
    /// Un bagliore che nasce dove si preme e resta dentro il comando.
    pub fn tocco(&mut self, r: Rett, raggio: f32, p: (f32, f32), forza: f32) {
        if self.muta || forza <= 0.01 {
            return;
        }
        self.dentro(r, raggio);
        self.luce(rett(p.0 - 80., p.1 - 80., 160., 160.), (0.5, 0.5), (0.5, 0.5), Colore::hex(0xffffff).alfa(0.2 * forza.min(1.)));
        self.fine_velo();
    }

    /// Via subito l'immagine di prima.
    pub fn basta_dissolvenze(&mut self) {
        (self.vecchia, self.macchia, self.sotto) = (None, None, 0.);
    }
    pub fn sfumando(&self) -> bool {
        self.vecchia.is_some()
    }
    /// La schermata di prima sopra la nuova, con ciò che resta della sua opacità.
    pub fn sfuma(&mut self, resta: f32) {
        if self.muta {
            return;
        }
        if resta <= 0. {
            self.macchia = None;
        }
        // Un tema nuovo si apre dal punto toccato, come inchiostro: fuori dal cerchio c'è ancora quello di prima.
        if let (Some((x, y)), Some(v), true) = (self.macchia, self.vecchia.clone(), resta > 0.) {
            let (l, a) = self.misure();
            let raggio = x.max(l - x).hypot(y.max(a - y)) * (1. - resta);
            let fatto: Result<()> = (|| unsafe {
                let tutto: ID2D1Geometry = self.factory.CreateRectangleGeometry(&rett(0., 0., l, a).d2d())?.cast()?;
                let cerchio: ID2D1Geometry = self.factory.CreateEllipseGeometry(&D2D1_ELLIPSE { point: punto(x, y), radiusX: raggio, radiusY: raggio })?.cast()?;
                let fuori = self.unisci(&tutto, &cerchio, D2D1_COMBINE_MODE_EXCLUDE)?;
                self.strato_di(&fuori, rett(0., 0., l, a), 1.);
                ID2D1DeviceContext::DrawBitmap(&self.d, &v, None, 1., D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
                self.d.PopLayer();
                Ok(())
            })();
            if fatto.is_ok() {
                return;
            }
        }
        if resta <= 0. {
            self.vecchia = None;
        } else if let Some(v) = &self.vecchia {
            let (l, a) = self.misure();
            unsafe {
                self.d.PushAxisAlignedClip(&rett(0., self.sotto, l, a).d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
                ID2D1DeviceContext::DrawBitmap(&self.d, v, None, resta, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
                self.d.PopAxisAlignedClip();
            }
        }
    }

    /// Rettangolo con angoli a curvatura continua, come quelli di iOS: il lato non finisce di
    /// colpo in un arco. Forme piccole e pillole restano archi normali.
    fn tonda(&self, r: Rett, raggio: f32) -> Option<ID2D1Geometry> {
        // Con meno spazio l'angolo si raccorcia a poco a poco fino all'arco delle capsule: mai un salto.
        let spazio = r.l.min(r.a) / (2. * raggio.max(0.1));
        if raggio < 6. || spazio <= 1.001 {
            return None;
        }
        let k = ((r.l * 8.).round() as u32, (r.a * 8.).round() as u32, (raggio * 8.).round() as u32);
        let gia = self.tonde.borrow().get(&k).cloned();
        let base = match gia {
            Some(g) => g,
            None => {
                let g = unsafe {
                    let g = self.factory.CreatePathGeometry().ok()?;
                    let s = g.Open().ok()?;
                    let (l, a, q) = (r.l, r.a, raggio);
                    let k = curva_angolo((spazio - 1.) / 0.528665);
                    let (c, f) = (&k[..7], [k[7], k[8], k[9]]);
                    // Ogni angolo: vertice, verso da cui si arriva, verso in cui si riparte.
                    let angoli = [((l, 0.), (-1., 0.), (0., 1.)), ((l, a), (0., -1.), (-1., 0.)), ((0., a), (1., 0.), (0., -1.)), ((0., 0.), (0., 1.), (1., 0.))];
                    for (i, (v, da, verso)) in angoli.into_iter().enumerate() {
                        let p = |(u, w): (f32, f32)| punto(v.0 + (da.0 * u + verso.0 * w) * q, v.1 + (da.1 * u + verso.1 * w) * q);
                        if i == 0 {
                            s.BeginFigure(p(c[0]), D2D1_FIGURE_BEGIN_FILLED);
                        } else {
                            s.AddLine(p(c[0]));
                        }
                        s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(c[1]), point2: p(c[2]), point3: p(c[3]) });
                        s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(c[4]), point2: p(c[5]), point3: p(c[6]) });
                        s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(f[0]), point2: p(f[1]), point3: p(f[2]) });
                    }
                    s.EndFigure(D2D1_FIGURE_END_CLOSED);
                    s.Close().ok()?;
                    g.cast::<ID2D1Geometry>().ok()?
                };
                let mut v = self.tonde.borrow_mut();
                if v.len() > 400 {
                    v.clear();
                }
                v.insert(k, g.clone());
                g
            }
        };
        unsafe { self.factory.CreateTransformedGeometry(&base, &Matrix3x2::translation(r.x, r.y)) }.ok()?.cast().ok()
    }
    fn pieno(&self, r: Rett, raggio: f32, p: &ID2D1Brush) {
        unsafe {
            match self.tonda(r, raggio) {
                Some(g) => self.d.FillGeometry(&g, p, None),
                None => self.d.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: raggio, radiusY: raggio }, p),
            }
        }
    }
    fn filo(&self, r: Rett, raggio: f32, p: &ID2D1Brush, spessore: f32) {
        unsafe {
            match self.tonda(r, raggio) {
                Some(g) => self.d.DrawGeometry(&g, p, spessore, None),
                None => self.d.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: raggio, radiusY: raggio }, p, spessore, None),
            }
        }
    }
    fn maschera(&self, r: Rett, raggio: f32) -> Result<ID2D1Geometry> {
        match self.tonda(r, raggio) {
            Some(g) => Ok(g),
            None => unsafe { self.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: raggio, radiusY: raggio })?.cast() },
        }
    }

    fn persa(&self) -> bool {
        unsafe { self.d3d.GetDeviceRemovedReason().is_err() }
    }

    fn tinta(&self, c: Colore) -> &ID2D1SolidColorBrush {
        unsafe { self.pennello.SetColor(&colore(c)) };
        &self.pennello
    }

    pub fn riempi(&self, r: Rett, raggio: f32, c: Colore) {
        if self.muta || c.0[3] <= 0. || self.fuori(r) {
            return;
        }
        let p = self.tinta(c);
        unsafe {
            if raggio <= 0. {
                self.d.FillRectangle(&r.d2d(), p);
            } else {
                self.pieno(r, raggio, p);
            }
        }
    }

    /// Una sfumatura dritta da un punto all'altro.
    pub fn sfumato(&self, r: Rett, raggio: f32, da: (f32, f32), a: (f32, f32), punti: &[(f32, Colore)]) {
        if self.muta {
            return;
        }
        let _: Result<()> = (|| unsafe {
            let v = self.sfumatura(punti)?;
            let p = self.d.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: punto(da.0, da.1), endPoint: punto(a.0, a.1) }, None, &v)?;
            self.pieno(r, raggio, &p.cast()?);
            Ok(())
        })();
    }

    /// Il bordo sta tutto dentro il rettangolo, come in un controllo vero.
    pub fn bordo(&self, r: Rett, raggio: f32, spessore: f32, c: Colore) {
        if self.muta || c.0[3] <= 0. || self.fuori(r) {
            return;
        }
        let spessore = if spessore <= 1. { crate::tema::sottile(spessore, self.scala) } else { spessore };
        let i = r.stringi(spessore / 2.);
        let q = (raggio - spessore / 2.).max(0.);
        self.filo(i, q, self.tinta(c), spessore);
    }

    pub fn linea(&self, a: (f32, f32), b: (f32, f32), spessore: f32, c: Colore) {
        if !self.muta && c.0[3] > 0. {
            unsafe { self.d.DrawLine(punto(a.0, a.1), punto(b.0, b.1), self.tinta(c), spessore, None) };
        }
    }

    pub fn cerchio(&self, x: f32, y: f32, r: f32, c: Colore) {
        if !self.muta && c.0[3] > 0. {
            unsafe { self.d.FillEllipse(&D2D1_ELLIPSE { point: punto(x, y), radiusX: r, radiusY: r }, self.tinta(c)) };
        }
    }

    pub fn ritaglia(&self, r: Rett) {
        self.taglio.borrow_mut().push(r);
        if !self.muta {
            unsafe { self.d.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        }
    }
    pub fn fine_ritaglio(&self) {
        self.taglio.borrow_mut().pop();
        if !self.muta {
            unsafe { self.d.PopAxisAlignedClip() };
        }
    }

    /// Come `ritaglia`, ma dove la pagina continua il contenuto svanisce invece di essere tagliato di netto.
    /// `su` e `giu` vanno da 0 a 1. Da chiudere con `fine_ritaglio_sfumato`.
    pub fn ritaglia_sfumato(&self, r: Rett, su: f32, giu: f32) {
        self.taglio.borrow_mut().push(r);
        if self.muta {
            return;
        }
        let pennello: Result<ID2D1Brush> = (|| unsafe {
            let h = (22. / r.a).min(0.4);
            let b = |a: f32| Colore::hex(0xffffff).alfa(a);
            let v = self.sfumatura(&[(0., b(1. - su)), (h * 0.5, b(1. - su * 0.5)), (h, b(1.)), (1. - h, b(1.)), (1. - h * 0.5, b(1. - giu * 0.5)), (1., b(1. - giu))])?;
            self.d.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: punto(0., r.y), endPoint: punto(0., r.basso()) }, None, &v)?.cast()
        })();
        let strato = D2D1_LAYER_PARAMETERS1 {
            contentBounds: r.d2d(),
            geometricMask: Default::default(),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.,
            opacityBrush: std::mem::ManuallyDrop::new(pennello.ok()),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe { self.d.PushLayer(&strato, None::<&ID2D1Layer>) };
        drop(std::mem::ManuallyDrop::into_inner(strato.opacityBrush));
    }
    pub fn fine_ritaglio_sfumato(&self) {
        self.taglio.borrow_mut().pop();
        if !self.muta {
            unsafe { self.d.PopLayer() };
        }
    }

    fn petalo(&self) -> Result<ID2D1PathGeometry1> {
        if let Some(p) = self.forma_petalo.borrow().clone() {
            return Ok(p);
        }
        let p = self.costruisci(&disegno::petalo())?;
        *self.forma_petalo.borrow_mut() = Some(p.clone());
        Ok(p)
    }

    fn geometria(&mut self, k: Chiave) -> ID2D1PathGeometry1 {
        if let Some(g) = self.geometrie.get(&k) {
            return g.clone();
        }
        let d = match k {
            Chiave::Icona(i) => disegno::icona(i),
            Chiave::Parte(p) => disegno::parte(p),
            Chiave::Guscio => disegno::guscio(),
            Chiave::Zigrino => disegno::zigrino(),
            Chiave::Sagoma(i) => disegno::sagoma()[i as usize].clone(),
            Chiave::Pezzo(m, i) => disegno::pezzo(m, i),
            Chiave::Invio => disegno::invio(),
            Chiave::InvioFaccia => disegno::invio_faccia(),
            Chiave::Glifo(c) => disegno::glifo(c),
        };
        let g = self.costruisci(&d).expect("geometria");
        self.geometrie.insert(k, g.clone());
        g
    }

    fn costruisci(&self, d: &[Tratto]) -> Result<ID2D1PathGeometry1> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            let mut aperta = false;
            for t in d {
                match *t {
                    Tratto::Muovi(x, y) => {
                        if aperta {
                            s.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        s.BeginFigure(punto(x, y), D2D1_FIGURE_BEGIN_FILLED);
                        aperta = true;
                    }
                    Tratto::Linea(x, y) => s.AddLine(punto(x, y)),
                    Tratto::Cubica(p) => s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: punto(p[0], p[1]), point2: punto(p[2], p[3]), point3: punto(p[4], p[5]) }),
                    Tratto::Chiudi => {
                        s.EndFigure(D2D1_FIGURE_END_CLOSED);
                        aperta = false;
                    }
                }
            }
            if aperta {
                s.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            s.Close()?;
            Ok(g)
        }
    }

    fn figura(&mut self, k: Chiave, x: f32, y: f32, scala: f32, pieno: Option<Colore>, tratto: Option<(Colore, f32)>, fisso: bool) {
        if self.muta {
            return;
        }
        let g = self.geometria(k);
        unsafe {
            self.d.SetTransform(&Matrix3x2 { M11: scala, M12: 0., M21: 0., M22: scala, M31: x, M32: y });
            if let Some(c) = pieno {
                self.d.FillGeometry(&g, self.tinta(c), None);
            }
            if let Some((c, s)) = tratto {
                self.d.DrawGeometry(&g, self.tinta(c), s, if fisso { &self.tratto } else { &self.tratto_icona });
            }
            self.d.SetTransform(&Matrix3x2::identity());
        }
    }

    pub fn icona(&mut self, i: Icona, x: f32, y: f32, c: Colore) {
        if self.fuori(rett(x - 2., y - 2., 28., 28.)) {
            return;
        }
        let spessore = if i == Icona::Punti { 2.2 } else { 1.5 };
        self.figura(Chiave::Icona(i), x, y, 1., None, Some((c, spessore)), false);
    }

    /// Un'icona già disegnata in questa immagine, per chi può solo leggere la tela: la goccia ridisegna ciò che copre.
    pub fn icona_ancora(&self, i: Icona, x: f32, y: f32, c: Colore) {
        let Some(g) = self.geometrie.get(&Chiave::Icona(i)).filter(|_| !self.muta) else { return };
        unsafe {
            self.d.SetTransform(&Matrix3x2 { M11: 1., M12: 0., M21: 0., M22: 1., M31: x, M32: y });
            self.d.DrawGeometry(g, self.tinta(c), if i == Icona::Punti { 2.2 } else { 1.5 }, &self.tratto_icona);
            self.d.SetTransform(&Matrix3x2::identity());
        }
    }

    /// Il mouse, con l'origine in alto al centro. `luci` accende ogni parte da 0 a 1.
    /// Il guscio del disegno stilizzato: corpo, tasti, contorno, rotella. Un mouse nero in una finestra scura e uno bianco in
    /// una chiara hanno già i colori dello stile; negli altri casi si vede il colore vero.
    fn guscio_piatto(t: &Tema, tinta: Tinta) -> [Colore; 4] {
        let c = Colore::hex;
        match tinta {
            Tinta::Ignota => [t.superficie, t.attiva, t.bordo, t.bordo],
            Tinta::Nero if t.scuro => [t.superficie, t.attiva, t.bordo, t.bordo],
            Tinta::Bianco if !t.scuro => [t.superficie, t.attiva, t.bordo, t.bordo],
            Tinta::Nero => [c(0x2b2f34), c(0x3b4046), c(0x14171a), c(0x8b949c)],
            Tinta::Bianco => [c(0xf1f3f5), c(0xdde2e7), c(0x7f8891), c(0x8a9299)],
            altra => {
                let b = altra.colore();
                [b, b.verso(c(0xffffff), 0.16), b.verso(c(0), 0.45), b.verso(c(0), 0.5)]
            }
        }
    }
    /// Di che colore sono le scanalature sopra la rotella piatta.
    fn riga_rotella(t: &Tema, tinta: Tinta, corpo: Colore) -> Colore {
        if tinta == Tinta::Ignota { t.sfondo } else { corpo.verso(Colore::hex(if corpo.luminanza() > 0.4 { 0xffffff } else { 0 }), 0.4) }
    }
    /// Le righe della rotella. `giro` conta gli scatti: in su salgono, perché il dito le spinge lontano da sé.
    /// Il modello dice dove sta la rotella: 0 G305, 1 G502, altrimenti il SUPERLIGHT.
    fn righe_rotella(&self, modello: Option<u8>, x: f32, y: f32, s: f32, giro: f32, c: Colore) {
        let (cx, prima, su, giu) = match modello { Some(0) => (0., 16.5, 14.5, 33.6), Some(_) => (0.55, 24., 22.6, 40.5), None => (0., 19.02, 16.2, 33.9) };
        let (x, avanti) = (x + cx * s, giro.rem_euclid(1.));
        for i in 0..8 {
            let v = prima + 2.5 * (i as f32 - avanti);
            // Ai bordi girano dietro: si spengono invece di essere tagliate.
            let forza = ((v - su) / 2.).min((giu - v) / 2.).clamp(0., 1.);
            if forza < 0.01 {
                continue;
            }
            self.linea((x - 2. * s, y + v * s), (x + 2. * s, y + v * s), 1.25, c.alfa(forza));
        }
    }
    /// G305 e G502 stilizzati: gli stessi colori e lo stesso tratto dell'altro.
    #[allow(clippy::too_many_arguments)]
    pub fn mouse_altro(&mut self, modello: u8, x: f32, y: f32, s: f32, t: &Tema, luci: [f32; 5], opacita: f32, tinta: Tinta, giro: f32) {
        let o = |c: Colore| c.alfa(opacita);
        let [corpo, tasti, bordo, ruota] = Self::guscio_piatto(t, tinta);
        self.figura(Chiave::Pezzo(modello, 0), x, y, s, Some(o(corpo)), Some((o(bordo), 1.25)), true);
        // Il G502 ha più pezzi: prima ciò che sta sotto, poi i tasti.
        let parti: &[(u8, Option<usize>)] = if modello == 1 {
            self.figura(Chiave::Pezzo(1, 14), x, y, s, None, Some((o(bordo.verso(corpo, 0.35)), 1.)), true);
            &[(9, None), (13, None), (3, None), (10, None), (11, None), (12, None), (1, Some(0)), (2, Some(1)), (4, Some(2)), (5, None), (6, None), (7, Some(3)), (8, Some(4))]
        } else {
            &[(9, None), (3, None), (1, Some(0)), (2, Some(1)), (4, Some(2)), (5, None), (6, None), (7, Some(3)), (8, Some(4))]
        };
        for &(i, luce) in parti {
            let f = luce.map_or(0., |l: usize| luci[l]);
            let suo = match i {
                4 => ruota,
                3 => corpo.verso(bordo, 0.3),
                10 => corpo.verso(Colore::hex(0), 0.35),
                13 => corpo.verso(bordo, 0.4),
                9 if modello == 1 => corpo.verso(bordo, 0.14),
                _ => tasti,
            };
            let pieno = if i == 9 && modello == 0 { None } else { Some(o(suo.verso(t.accento, f))) };
            self.figura(Chiave::Pezzo(modello, i), x, y, s, pieno, Some((o(bordo.verso(t.accento, f)), 1.25)), true);
        }
        if modello == 1 {
            self.figura(Chiave::Pezzo(1, 15), x, y, s, None, Some((o(tasti.verso(t.testo, 0.85)), 1.6)), true);
        }
        self.righe_rotella(Some(modello), x, y, s, giro, o(Self::riga_rotella(t, tinta, corpo)));
    }
    #[allow(clippy::too_many_arguments)]
    pub fn mouse(&mut self, x: f32, y: f32, s: f32, t: &Tema, luci: [f32; 5], opacita: f32, tinta: Tinta, giro: f32) {
        let o = |c: Colore| c.alfa(opacita);
        let [corpo, tasti, bordo, ruota] = Self::guscio_piatto(t, tinta);
        self.figura(Chiave::Guscio, x, y, s, Some(o(corpo)), Some((o(bordo), 1.25)), true);
        // Un guscio dal colore suo ha le fessure scure: sotto non deve vedersi la pagina.
        if corpo != t.superficie {
            for p in [Parte::Sinistro, Parte::Destro, Parte::Rotella] {
                self.figura(Chiave::Parte(p), x, y + 1.1 * s, s, Some(o(bordo)), Some((o(bordo), if p == Parte::Rotella { 5. } else { 2.4 })), false);
            }
        }
        for (i, p) in disegno::PARTI.into_iter().enumerate() {
            let base = if p == Parte::Rotella { ruota } else { tasti };
            let riempi = base.verso(t.accento, luci[i]);
            self.figura(Chiave::Parte(p), x, y, s, Some(o(riempi)), Some((o(bordo.verso(t.accento, luci[i])), 1.25)), true);
        }
        let riga = Self::riga_rotella(t, tinta, corpo);
        if giro.rem_euclid(1.) < 0.01 {
            self.figura(Chiave::Zigrino, x, y, s, None, Some((o(riga), 1.25)), true);
        } else {
            self.righe_rotella(None, x, y, s, giro, o(riga));
        }
        self.cerchio(x, y + 65. * s, 0.55 * s, o(bordo));
    }

    /// L'Invio ISO, che occupa due righe con un gradino a sinistra.
    /// Fatto come gli altri tasti: un piede e una faccia rialzata, che scende quando si preme. `giu` da 0 a 1.
    pub fn invio(&mut self, x: f32, y: f32, u: f32, giu: f32, piede: Colore, faccia: Colore, filo: Option<Colore>) {
        self.figura(Chiave::Invio, x, y, u, Some(piede), None, true);
        self.figura(Chiave::InvioFaccia, x, y + 0.06 * giu * u, u, Some(faccia), filo.map(|c| (c, 1.)), true);
    }

    pub fn sagoma(&mut self, x: f32, y: f32, s: f32, t: &Tema, opacita: f32) {
        let o = |c: Colore| c.alfa(opacita);
        self.figura(Chiave::Sagoma(0), x, y, s, Some(o(t.superficie)), Some((o(t.bordo), 1.25)), true);
        self.figura(Chiave::Sagoma(1), x, y, s, None, Some((o(t.bordo), 1.25)), true);
        self.figura(Chiave::Sagoma(2), x, y, s, Some(o(t.attiva)), Some((o(t.bordo), 1.25)), true);
    }

    /// Lo sfondo: luce d'ambiente e disegno, uguali col vetro acceso o spento, e la sua copia
    /// sfocata per i pannelli.
    /// Il disegno dello sfondo mentre si muove, già pronto da appoggiare. Rifarlo da capo costava al processore più di tutta
    /// la pagina, due volte per immagine, per spostarlo di un decimo di punto. Si calcola poche volte al secondo e in mezzo
    /// si passa da uno al successivo: fra due forme così vicine la media è la forma di mezzo.
    fn disegno_mosso(&mut self, t: &Tema) -> Option<ID2D1Bitmap1> {
        #[cfg(test)]
        if self.disegno_dritto {
            self.chiave_fondo = None;
            return None;
        }
        if self.deriva <= 0. {
            return None;
        }
        let ogni = t.segno.ogni();
        let passo = (self.deriva / ogni).floor();
        let (l, a) = self.misure();
        let tutta = rett(0., 0., l, a);
        if self.disegno.is_none() {
            let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R16G16B16A16_FLOAT, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..self.proprieta(D2D1_BITMAP_OPTIONS_TARGET) };
            let misura = unsafe { self.fondo.as_ref()?.GetPixelSize() };
            let nuova = || unsafe { self.d.CreateBitmap(misura, None, 0, &p) }.ok();
            self.disegno = Some(DisegnoMosso { tema: *t, passi: [f32::NAN; 2], forme: [nuova()?, nuova()?], ora: nuova()? });
        }
        let mut m = self.disegno.take()?;
        if m.tema != *t {
            (m.tema, m.passi) = (*t, [f32::NAN; 2]);
        }
        if m.passi[1] == passo {
            m.passi.swap(0, 1);
            m.forme.swap(0, 1);
        }
        let vera = self.deriva;
        for i in 0..2 {
            let suo = passo + i as f32;
            if m.passi[i] != suo {
                self.deriva = (suo * ogni).max(f32::MIN_POSITIVE);
                unsafe {
                    self.d.SetTarget(&m.forme[i]);
                    self.d.Clear(None);
                }
                self.segno(tutta, t, 1.);
                m.passi[i] = suo;
            }
        }
        self.deriva = vera;
        let q = (vera / ogni - passo).clamp(0., 1.);
        unsafe {
            self.d.SetTarget(&m.ora);
            self.d.Clear(None);
            // Sommate, non sovrapposte: a metà strada il disegno pesa quanto agli estremi.
            self.d.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
            for (b, o) in m.forme.iter().zip([1. - q, q]) {
                ID2D1DeviceContext::DrawBitmap(&self.d, b, None, o, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            }
            self.d.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        }
        let ora = m.ora.clone();
        self.disegno = Some(m);
        Some(ora)
    }

    fn prepara_fondo(&mut self, t: &Tema) {
        self.prepara_fondo_per(t, true);
    }
    /// `vetro`: serve anche quello calmo e sfocato che sta dietro ai vetri.
    fn prepara_fondo_per(&mut self, t: &Tema, vetro: bool) {
        let k = (*t, self.deriva.to_bits() ^ ((self.sfoca * 64.) as u32));
        #[cfg(test)]
        let k = (k.0, k.1 ^ u32::from(self.disegno_dritto) << 31);
        if self.chiave_fondo == Some(k) {
            return;
        }
        let (l, a) = self.misure();
        let disegnato = !matches!(t.segno, Segno::Niente | Segno::Immagine);
        let mosso = if disegnato { self.disegno_mosso(t) } else { None };
        let stendi = |io: &Self, quanto: f32| match &mosso {
            Some(b) => unsafe { ID2D1DeviceContext::DrawBitmap(&io.d, b, None, quanto, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) },
            None => io.segno(rett(0., 0., l, a), t, 1.),
        };
        unsafe {
            self.d.SetTarget(self.fondo.as_ref().unwrap());
            self.d.Clear(Some(&colore(t.sfondo)));
        }
        let tutta = rett(0., 0., l, a);
        self.ambiente(tutta, t);
        if vetro {
            if disegnato {
                // Dietro al vetro il disegno arriva più calmo: sopra ci sono parole da leggere.
                self.velo(tutta, SEGNO_NEL_VETRO);
                stendi(self, 1.);
                self.fine_velo();
            }
            unsafe {
                self.d.SetTarget(self.fondo_vetro.as_ref().unwrap());
                // I pannelli confondono appena il disegno: sotto i testi resta calmo, ai bordi si piega.
                self.raggio(self.sfoca.max(2.));
                self.sfocatura.SetInput(0, self.fondo.as_ref().unwrap(), true);
                if let Ok(i) = self.sfocatura.GetOutput() {
                    self.d.DrawImage(&i, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
                }
            }
        }
        if disegnato {
            unsafe {
                self.d.SetTarget(self.fondo.as_ref().unwrap());
                self.d.Clear(Some(&colore(t.sfondo)));
            }
            self.ambiente(tutta, t);
            self.velo_ai_capi(tutta);
            stendi(self, 1.);
            self.fine_velo();
        }
        // Senza la parte per i vetri non è completo: la prossima immagine intera lo rifà.
        self.chiave_fondo = vetro.then_some(k);
        self.versione = self.versione.wrapping_add(1);
    }


    /// Solo lo sfondo, a tutta tela: per confrontarlo con le sue miniature.
    #[cfg(test)]
    pub fn sfondo_di_prova(&mut self, t: &Tema, scala: f32) {
        let (l, a) = self.misure();
        unsafe {
            self.d.SetTarget(self.schermo.as_ref().unwrap());
            self.d.BeginDraw();
            self.d.Clear(Some(&colore(t.sfondo)));
        }
        self.ambiente(rett(0., 0., l, a), t);
        self.segno(rett(0., 0., l, a), t, scala);
        unsafe { self.d.EndDraw(None, None).unwrap() };
    }

    fn raggio(&self, r: f32) {
        unsafe {
            let _ = self.sfocatura.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &r.max(0.01).to_le_bytes());
        }
    }

    /// La foto dello stile personale. Si legge una volta sola per foto e per modo, chiaro o scuro; se non si apre
    /// resta la luce dei colori.
    pub fn usa_immagine(&mut self, file: Option<&Path>) {
        let chi = file.map(Path::to_path_buf);
        if self.immagine.0 == chi {
            return;
        }
        let letta = chi.as_deref().and_then(|f| leggi_foto(f, ALTA_IMMAGINE).ok());
        let due = letta.map(|(l, a, px)| [true, false].map(|scuro| {
            let v = accorda(&px, scuro);
            unsafe {
                let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R16G16B16A16_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96., ..Default::default() };
                self.d.CreateBitmap(D2D_SIZE_U { width: l, height: a }, Some(v.as_ptr().cast()), l * 8, &p).ok()
            }
        }));
        self.immagine = (chi, due.unwrap_or_default());
        // Sfondo e anteprime si rifanno con la foto nuova.
        self.chiave_fondo = None;
        self.fissate.clear();
    }
    pub fn ha_immagine(&self) -> bool {
        self.immagine.1[0].is_some()
    }

    /// In cima e in fondo alla finestra, dove i nomi e la firma stanno senza riquadro, il disegno si ritira piano.
    fn velo_ai_capi(&self, r: Rett) {
        let b = |v: f32| Colore::hex(0).alfa(v);
        let [q, w] = [58., 128.].map(|v: f32| (v / r.a).min(0.45));
        let pennello = self.sfumatura(&[(0., b(0.3)), (q, b(0.34)), (w, b(1.)), (1. - w, b(1.)), (1. - q, b(0.3)), (1., b(0.26))]).and_then(|v| unsafe {
            self.d.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: punto(0., r.y), endPoint: punto(0., r.basso()) }, None, &v)
        });
        let strato = D2D1_LAYER_PARAMETERS1 {
            contentBounds: r.d2d(),
            geometricMask: Default::default(),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.,
            opacityBrush: std::mem::ManuallyDrop::new(pennello.ok().and_then(|p| p.cast().ok())),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe { self.d.PushLayer(&strato, None::<&ID2D1Layer>) };
        drop(std::mem::ManuallyDrop::into_inner(strato.opacityBrush));
    }
    /// Le macchie di luce di uno stile, o la sua foto, dentro un'area: la finestra intera o un'anteprima.
    pub fn ambiente(&self, r: Rett, t: &Tema) {
        if self.muta {
            return;
        }
        let s = self.deriva;
        if t.segno == Segno::Immagine
            && let Some(b) = &self.immagine.1[usize::from(!t.scuro)]
        {
            // Copre tutto senza deformarsi. Un filo più grande del posto, così muovendosi non scopre mai il bordo.
            let m = unsafe { b.GetPixelSize() };
            let (bl, ba) = (m.width as f32, m.height as f32);
            let z = (r.l / bl).max(r.a / ba) * 1.05;
            let (l, a) = (r.l / z, r.a / z);
            let (dx, dy) = ((s * 0.07).sin() * 0.8, (s * 0.053).sin() * 0.8);
            let (x, y) = ((bl - l) / 2. + dx * (r.l * 0.025 / z), (ba - a) / 2. + dy * (r.a * 0.025 / z));
            unsafe { self.d.DrawBitmap(b, Some(&r.d2d()), 1., D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&rett(x, y, l, a).d2d()), None) };
            return;
        }
        for (i, u) in t.aure.iter().enumerate() {
            // La deriva è lenta e piccola: si nota solo dopo un po'.
            let f = i as f32 * 2.1;
            let (dx, dy) = if s > 0. { (0.05 * (s * 0.11 + f).sin(), 0.06 * (s * 0.083 + f * 1.7).cos()) } else { (0., 0.) };
            self.luce(r, (u.x + dx, u.y + dy), (u.rx, u.ry), u.c);
        }
    }

    /// Il disegno di uno stile, sopra la sua luce.
    fn segno(&self, r: Rett, t: &Tema, scala: f32) {
        if self.muta {
            return;
        }
        let s = self.deriva;
        let c = if t.scuro { Colore::hex(0xffffff) } else { t.accento };
        let (l, a) = (r.l, r.a);
        // Miniatura e finestra sono lo stesso disegno: ciò che pesa davvero, larghezza dei fili e grandezza delle
        // forme, si misura sull'altezza. Un filo di un punto in ottanta è un nastro; in ottocento non si vede.
        let k = a / 80.;
        let grande = k > 3.;
        let curva = |punti: &mut dyn Iterator<Item = (f32, f32)>, chiusa: bool| -> Option<ID2D1Geometry> {
            let v: Vec<Tratto> = punti.enumerate().map(|(i, p)| if i == 0 { Tratto::Muovi(p.0, p.1) } else { Tratto::Linea(p.0, p.1) }).chain(chiusa.then_some(Tratto::Chiudi)).collect();
            self.costruisci(&v).ok()?.cast().ok()
        };
        match t.segno {
            Segno::Puntini => {
                let p = 26. * scala;
                let (nx, ny) = ((l / p) as i32, (a / p) as i32);
                for y in 0..=ny {
                    for x in 0..=nx {
                        self.cerchio(r.x + (x as f32 + 0.5) * p, r.y + (y as f32 + 0.5) * p, 1.25 * scala.max(0.62), c.alfa(if t.scuro { 0.2 } else { 0.36 }));
                    }
                }
            }
            Segno::Onde => {
                // Terrazze di ghiaccio: ogni onda stende un velo su tutto ciò che ha sotto, e ha il filo acceso.
                let passi = if grande { 72 } else { 40 };
                for i in 0..9 {
                    let y0 = a * (0.08 + i as f32 * 0.115);
                    let punto = |u: f32| (r.x + u * l, r.y + y0 + a * 0.05 * ((u * 5.2 + i as f32 * 0.7 + s * 0.05).sin() + 0.5 * (u * 11. - i as f32).sin()));
                    let orlo: Vec<(f32, f32)> = (0..=passi).map(|n| punto(n as f32 / passi as f32)).collect();
                    if let Some(g) = curva(&mut orlo.iter().copied().chain([(r.destra(), r.basso()), (r.x, r.basso())]), true) {
                        unsafe { self.d.FillGeometry(&g, self.tinta(c.alfa(if t.scuro { 0.013 } else { 0.02 })), None) };
                    }
                    if let Some(g) = curva(&mut orlo.into_iter(), false) {
                        unsafe { self.d.DrawGeometry(&g, self.tinta(c.alfa(if t.scuro { 0.13 } else { 0.22 })), (0.55 * k.sqrt()).max(0.6), &self.tratto_icona) };
                    }
                }
            }
            Segno::Cristalli => {
                const P: [(f32, f32); 14] = [
                    (0., 0.18), (0.09, 0.02), (0.2, 0.13), (0.13, 0.36), (0., 0.44), (0.3, 0.), (1., 0.58), (0.88, 0.66), (0.79, 0.86), (0.93, 0.9), (1., 1.), (0.7, 1.), (0.97, 0.76), (0.62, 0.92),
                ];
                const F: [[usize; 3]; 11] = [[0, 1, 2], [0, 2, 3], [0, 3, 4], [1, 5, 2], [2, 5, 3], [6, 7, 12], [7, 8, 9], [7, 9, 12], [12, 9, 10], [8, 11, 9], [8, 13, 11]];
                for (i, f) in F.iter().enumerate() {
                    let q = f.map(|i| (r.x + P[i].0 * l, r.y + P[i].1 * a));
                    self.triangolo(q, c.alfa((0.018 + 0.018 * (i % 3) as f32) * if grande { 1.5 } else { 1. } * if t.scuro { 1. } else { 2. }));
                    for j in 0..3 {
                        self.linea(q[j], q[(j + 1) % 3], (0.5 * k.powf(0.62)).max(0.6), c.alfa(if t.scuro { 0.17 } else { 0.32 }));
                    }
                }
            }
            Segno::Seta => {
                // Nastri che si torcono: fili accostati, ognuno appena spostato dal precedente. Dove il nastro gira si
                // sovrappongono e si scurisce da sé; in grande i fili raddoppiano, così la stoffa resta liscia.
                let m = if grande { 2 } else { 1 };
                let (fili, largo) = (22 * m, (0.55 * k / m as f32).max(0.55));
                let passi = if grande { 84 } else { 56 };
                for (n, (y0, fase, alto)) in [(0.2f32, 0.4f32, 0.16f32), (0.74, 3.3, 0.2)].into_iter().enumerate() {
                    for i in 0..fili {
                        let q = i as f32 / (fili - 1) as f32;
                        let forza = 1. - (q * 2. - 1.).abs() * 0.7;
                        let filo = curva(&mut (0..=passi).map(|p| {
                            let u = p as f32 / passi as f32;
                            let giro = (u * 4.4 + fase + s * 0.06).sin();
                            let y = a * (y0 + alto * 0.5 * (u * 5.6 + fase * 1.7 + n as f32 + s * 0.04).sin() + alto * (q - 0.5) * giro);
                            (r.x + (u * 1.04 - 0.02) * l, r.y + y)
                        }), false);
                        if let Some(g) = filo {
                            unsafe { self.d.DrawGeometry(&g, self.tinta(c.alfa(forza * if t.scuro { 0.1 } else { 0.17 })), largo, &self.tratto_icona) };
                        }
                    }
                }
            }
            Segno::Pieghe => {
                // Righe parallele che cambiano pendenza a ogni piega, come carta piegata.
                const X: [f32; 6] = [-0.02, 0.17, 0.38, 0.6, 0.81, 1.02];
                const V: [f32; 5] = [0.42, -0.3, 0.36, -0.42, 0.28];
                let passo = (20. * scala).max(3.6);
                let moto = if s > 0. { (s * 0.12).sin() * 0.06 } else { 0. };
                for i in -((l * 0.3 / passo) as i32)..=((a + l * 0.3) / passo) as i32 {
                    let mut y = i as f32 * passo;
                    for j in 0..5 {
                        let dx = (X[j + 1] - X[j]) * l;
                        let fine = y + dx * (V[j] + moto * if j % 2 == 0 { 1. } else { -1. });
                        let luce = if j % 2 == 0 { 1. } else { 0.45 };
                        self.linea((r.x + X[j] * l, r.y + y), (r.x + X[j + 1] * l, r.y + fine), (0.45 * k.sqrt()).max(0.55), c.alfa(luce * if t.scuro { 0.13 } else { 0.22 }));
                        y = fine;
                    }
                }
            }
            Segno::Niente | Segno::Immagine => {}
            Segno::Petali => {
                // Petali di ciliegio che cadono di traverso, ognuno con la sua inclinazione.
                let caso = |i: u32| {
                    let h = i.wrapping_mul(0x9e37_79b1) ^ (i.wrapping_mul(0x85eb_ca6b) >> 13);
                    (h.wrapping_mul(0xc2b2_ae35) >> 8) as f32 / (1 << 24) as f32
                };
                for i in 0..46u32 {
                    let (u, v, w) = (caso(i * 5 + 1), caso(i * 5 + 2), caso(i * 5 + 3));
                    let cade = (v + s * (0.006 + 0.008 * w)).fract();
                    let x = r.x + l * (u + 0.02 * (s * 0.3 + w * 9.).sin());
                    let y = r.y - 0.05 * a + a * 1.1 * cade;
                    let g = (2.1 + 3.8 * w * w) * k.powf(0.62);
                    let giro = w * std::f32::consts::TAU + s * (0.1 + 0.15 * u);
                    let (sn, cs) = giro.sin_cos();
                    unsafe {
                        self.d.SetTransform(&Matrix3x2 { M11: cs * g / 10., M12: sn * g / 10., M21: -sn * g / 14., M22: cs * g / 14., M31: x, M32: y });
                    }
                    let q = if t.scuro { t.accento } else { c };
                    if let Ok(p) = self.petalo() {
                        unsafe { self.d.FillGeometry(&p, self.tinta(q.alfa((0.16 + 0.24 * u) * if t.scuro { 1. } else { 0.85 })), None) };
                    }
                    unsafe { self.d.SetTransform(&Matrix3x2::identity()) };
                }
            }
            Segno::Stelle => {
                let caso = |i: u32| {
                    let h = i.wrapping_mul(0x9e37_79b1) ^ (i.wrapping_mul(0x85eb_ca6b) >> 13);
                    (h.wrapping_mul(0xc2b2_ae35) >> 8) as f32 / (1 << 24) as f32
                };
                let n = 84u32;
                let p: Vec<(f32, f32)> = (0..n).map(|i| (r.x + caso(i * 3 + 1) * l, r.y + caso(i * 3 + 2) * a)).collect();
                let vicino = 0.105 * (l * l + a * a).sqrt();
                for i in 0..p.len() {
                    // Poche linee, solo fra stelle vicine: costellazioni, non una ragnatela.
                    if let Some(j) = (i + 1..p.len()).filter(|&j| (p[i].0 - p[j].0).hypot(p[i].1 - p[j].1) < vicino).min_by(|&x, &y| (p[i].0 - p[x].0).hypot(p[i].1 - p[x].1).total_cmp(&(p[i].0 - p[y].0).hypot(p[i].1 - p[y].1))) {
                        self.linea(p[i], p[j], (0.4 * k.sqrt()).max(0.5), c.alfa(if t.scuro { 0.14 } else { 0.24 }));
                    }
                    let q = caso(i as u32 * 3 + 3);
                    let brilla = if s > 0. { 0.75 + 0.25 * (s * (0.4 + q) + q * 6.).sin() } else { 1. };
                    self.cerchio(p[i].0, p[i].1, (0.4 + 0.65 * q * q) * k.powf(0.6), c.alfa((0.28 + 0.5 * q) * brilla * if t.scuro { 1. } else { 0.75 }));
                }
            }
        }
    }

    /// Sfumature calcolate a sedici bit: la tabella normale ne ha otto e si vedono le fasce.
    fn sfumatura(&self, punti: &[(f32, Colore)]) -> Result<ID2D1GradientStopCollection> {
        let k = chiave(&punti.iter().flat_map(|(p, c)| [*p, c.0[0], c.0[1], c.0[2], c.0[3]]).collect::<Vec<_>>(), None);
        if let Some(g) = self.colori.borrow().get(&k) {
            return Ok(g.clone());
        }
        let g: Vec<D2D1_GRADIENT_STOP> = punti.iter().map(|p| D2D1_GRADIENT_STOP { position: p.0, color: colore(p.1) }).collect();
        unsafe { ID2D1DeviceContext::CreateGradientStopCollection(&self.d, &g, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_16BPC_FLOAT, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)?.cast::<ID2D1GradientStopCollection>() }.inspect(|g| {
            let mut v = self.colori.borrow_mut();
            if v.len() > 300 {
                v.clear();
            }
            v.insert(k, g.clone());
        })
    }

    /// Vero dalla seconda immagine in cui la stessa cosa si ripete: ciò che cambia di continuo
    /// (una finestra che si ridimensiona, un pannello che scorre) non vale la pena metterlo da parte.
    fn si_ripete(&mut self, k: u64) -> bool {
        !self.senza_scorte && self.viste.insert(k, self.giro).is_some_and(|v| v != self.giro)
    }
    /// Quanto `r` è spostato rispetto ai pixel interi: due posti con lo stesso resto hanno gli stessi bordi.
    fn resto(&self, r: Rett) -> [f32; 2] {
        [r.x, r.y].map(|v| ((v * self.scala).fract() * 64.).round())
    }
    fn stampa(&mut self, k: u64, x: i32, y: i32, vale: Option<u32>) -> bool {
        let (giro, s) = (self.giro, self.scala);
        let Some(f) = self.fissate.get_mut(&k).filter(|f| vale.is_none_or(|v| f.vale == v)) else { return false };
        f.usata = giro;
        let m = unsafe { f.b.GetPixelSize() };
        let q = rett((x + f.dove.0) as f32 / s, (y + f.dove.1) as f32 / s, m.width as f32 / s, m.height as f32 / s);
        unsafe { ID2D1DeviceContext::DrawBitmap(&self.d, &f.b, Some(&q.d2d()), 1., D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) };
        true
    }
    /// Disegna `cosa` una volta sola su un'immagine a parte, con gli stessi sedici bit della scena.
    /// A `cosa` si dice di quanto è spostata l'origine.
    fn fissa(&mut self, k: u64, area: Rett, ancora: Rett, vale: u32, cosa: impl FnOnce(&mut Self, (f32, f32))) -> Result<()> {
        let s = self.scala;
        // Fili e bordi sfumati escono di una frazione di pixel: senza margine verrebbero tagliati.
        let area = area.stringi(-2.);
        let (x0, y0) = ((area.x * s).floor(), (area.y * s).floor());
        let misura = D2D_SIZE_U { width: ((area.destra() * s).ceil() - x0).max(1.) as u32, height: ((area.basso() * s).ceil() - y0).max(1.) as u32 };
        let vecchia = self.fissate.remove(&k).map(|f| f.b).filter(|b| unsafe { b.GetPixelSize() } == misura);
        let b = match vecchia {
            Some(b) => b,
            None => {
                let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R16G16B16A16_FLOAT, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..self.proprieta(D2D1_BITMAP_OPTIONS_TARGET) };
                unsafe { self.d.CreateBitmap(misura, None, 0, &p)? }
            }
        };
        unsafe {
            let prima = self.d.GetTarget()?;
            self.d.SetTarget(&b);
            self.d.Clear(None);
            // Lì le misure sono altre: la zona della finestra non c'entra.
            let zona = self.zona.take();
            cosa(self, (x0 / s, y0 / s));
            self.zona = zona;
            self.d.SetTarget(&prima);
        }
        let dove = (x0 as i32 - (ancora.x * s).floor() as i32, y0 as i32 - (ancora.y * s).floor() as i32);
        self.fissate.insert(k, Fissata { b, dove, vale, usata: self.giro });
        Ok(())
    }
    /// La stessa cosa per chi disegna da fuori: vero se era già pronto, altrimenti `cosa` riceve
    /// di quanto spostarsi. `k` deve contenere tutto ciò da cui il disegno dipende.
    pub fn scorta(&mut self, k: &[f32], t: &Tema, area: Rett, cosa: impl Fn(&mut Self, (f32, f32))) {
        if self.fuori(area) {
            return;
        }
        if self.muta {
            return;
        }
        let e = self.resto(area);
        let k = chiave(&[k, &[area.l, area.a, e[0], e[1], self.scala]].concat(), Some(t));
        self.appoggia(k, area, area, |s, q| cosa(s, (area.x - q.x, area.y - q.y)));
    }

    /// Un pezzo che dipende solo dalla sua forma: si disegna una volta e poi si appoggia.
    fn appoggia(&mut self, k: u64, area: Rett, r: Rett, cosa: impl Fn(&mut Self, Rett)) {
        let (x, y) = ((r.x * self.scala).floor() as i32, (r.y * self.scala).floor() as i32);
        if self.stampa(k, x, y, None) {
            return;
        }
        if self.si_ripete(k) && self.fissa(k, area, r, 0, |s, o| cosa(s, r.sposta(-o.0, -o.1))).is_ok() && self.stampa(k, x, y, None) {
            return;
        }
        cosa(self, r);
    }

    /// Un pannello di vetro intero. Se lo sfondo è fermo si riusa finito; se si muove si rifà solo
    /// la parte che lo sfondo cambia davvero, cioè ciò che si vede attraverso la lente.
    fn materia(&mut self, r: Rett, raggio: f32, t: &Tema, v: Vetro) {
        let Some(f) = self.fondo_vetro.clone().and_then(|f| f.cast::<ID2D1Image>().ok()) else { return };
        let e = self.resto(r);
        let k = chiave(&[r.l, r.a, e[0], e[1], raggio, v.ombra, v.lente, v.corpo, v.velina, v.riflesso, f32::from(self.tono), self.opaco, self.sfoca], Some(t));
        let (x, y) = ((r.x * self.scala).floor() as i32, (r.y * self.scala).floor() as i32);
        let kt = chiave(&[(k >> 40) as f32, ((k >> 20) & 0xfffff) as f32, (k & 0xfffff) as f32, x as f32, y as f32], None);
        let ver = self.versione;
        if self.stampa(kt, x, y, Some(ver)) {
            return;
        }
        let area = if v.ombra > 0. { rett(r.x - 42., r.y - 42., r.l + 84., r.a + 84.) } else { r };
        let velo = move |s: &mut Self, r: Rett| {
            s.riempi(r, raggio, s.tinta_vetro(t).alfa(s.corpo_vetro(t, if v.ombra > 0. { V_PANNELLI } else { V_PULSANTI }, v.corpo)));
            s.riempi(r, raggio, s.brina(t));
            if v.velina > 0. {
                s.riempi(r, raggio, t.testo.alfa(v.velina));
            }
            s.riflesso(r, raggio, t, v.riflesso);
        };
        if self.si_ripete(kt ^ u64::from(ver).wrapping_mul(0x9e37_79b9_7f4a_7c15)) {
            let fatto = self.fissa(kt, area, r, ver, |s, o| {
                let q = r.sposta(-o.0, -o.1);
                if v.ombra > 0. {
                    s.ombra(q, raggio, t, v.ombra);
                }
                s.rifrangi_da(&f, q, raggio, v.lente, o, s.gradi(t.scuro, V_PANNELLI), LENTE);
                velo(s, q);
            });
            if fatto.is_ok() && self.stampa(kt, x, y, Some(ver)) {
                return;
            }
        }
        if v.ombra > 0. {
            self.appoggia(k ^ 1, area, r, |s, q| s.ombra(q, raggio, t, v.ombra));
        }
        self.rifrangi(&f, r, raggio, v.lente, self.gradi(t.scuro, V_PANNELLI), LENTE);
        self.appoggia(k ^ 2, r, r, velo);
    }

    fn luce(&self, r: Rett, centro: (f32, f32), raggi: (f32, f32), c: Colore) {
        let _: Result<()> = (|| unsafe {
            // Una campana liscia, senza spigoli né al centro né al bordo.
            let punti: [(f32, Colore); 17] = std::array::from_fn(|i| {
                let x = i as f32 / 16.;
                let q = 1. - x * x;
                (x, c.alfa(q * q * (0.55 + 0.45 * q)))
            });
            let v = self.sfumatura(&punti)?;
            let p = self.d.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: punto(r.x + centro.0 * r.l, r.y + centro.1 * r.a), gradientOriginOffset: punto(0., 0.), radiusX: raggi.0 * 1.12 * r.l, radiusY: raggi.1 * 1.12 * r.a },
                None,
                &v,
            )?;
            self.d.FillRectangle(&r.d2d(), &p);
            Ok(())
        })();
    }
    /// L'ombra che il mouse posa sul piano: lo stacca dallo sfondo e gli dà un peso.
    pub fn ombra_mouse(&mut self, x: f32, y: f32, s: f32, t: &Tema, noto: bool, forza: f32) {
        let t = *t;
        let r = rett(x - 60. * s, y - 24. * s, 120. * s, 180. * s);
        self.scorta(&[581., s, f32::from(noto), forza], &t, r, |g, o| {
            let k = if noto { Chiave::Guscio } else { Chiave::Sagoma(0) };
            g.geometria(k);
            let c = Colore::hex(0).alfa(forza * if t.scuro { 0.75 } else { 0.32 });
            g.bagliore(3. * s, 1., |g| g.piena(k, x - o.0, y + 2.5 * s - o.1, s, c));
        });
    }
    /// Una sagoma già pronta, piena, per chi può solo leggere la tela.
    fn piena(&self, k: Chiave, x: f32, y: f32, s: f32, c: Colore) {
        let Some(g) = self.geometrie.get(&k) else { return };
        unsafe {
            self.d.SetTransform(&Matrix3x2 { M11: s, M12: 0., M21: 0., M22: s, M31: x, M32: y });
            self.d.FillGeometry(g, self.tinta(c), None);
            self.d.SetTransform(&Matrix3x2::identity());
        }
    }
    pub fn anello_sottile(&self, x: f32, y: f32, r: f32, s: f32, c: Colore) {
        if self.muta {
            return;
        }
        unsafe { self.d.DrawEllipse(&D2D1_ELLIPSE { point: punto(x, y), radiusX: r, radiusY: r }, self.tinta(c), s, None) };
    }
    pub fn triangolo(&self, p: [(f32, f32); 3], c: Colore) {
        if self.muta {
            return;
        }
        if let Ok(g) = self.costruisci(&[Tratto::Muovi(p[0].0, p[0].1), Tratto::Linea(p[1].0, p[1].1), Tratto::Linea(p[2].0, p[2].1), Tratto::Chiudi]) {
            unsafe { self.d.FillGeometry(&g, self.tinta(c), None) };
        }
    }

    /// Lo sfondo di un'edizione dentro un riquadro arrotondato.
    pub fn quadro(&mut self, r: Rett, raggio: f32, t: &Tema) {
        if self.fuori(r) {
            return;
        }
        if self.muta {
            return;
        }
        let e = self.resto(r);
        let k = chiave(&[r.l, r.a, e[0], e[1], raggio, -1.], Some(t));
        let (x, y) = ((r.x * self.scala).floor() as i32, (r.y * self.scala).floor() as i32);
        // In piccolo avanzano di mezzo punto al secondo: si aggiornano a turno, mai tutte nella stessa immagine.
        let ogni = if t.segno.svelto() { 1. / 15. } else { 0.1 };
        let passo = (self.deriva / ogni + (k % 16) as f32 / 16.) as u32;
        if self.stampa(k, x, y, Some(passo)) {
            return;
        }
        if self.si_ripete(k) && self.fissa(k, r, r, passo, |s, o| s.quadro_vivo(r.sposta(-o.0, -o.1), raggio, t)).is_ok() && self.stampa(k, x, y, Some(passo)) {
            return;
        }
        self.quadro_vivo(r, raggio, t);
    }
    fn quadro_vivo(&self, r: Rett, raggio: f32, t: &Tema) {
        let _: Result<()> = (|| unsafe {
            let g = self.maschera(r, raggio)?;
            let strato = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r.d2d(),
                geometricMask: std::mem::ManuallyDrop::new(Some(g)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.,
                opacityBrush: Default::default(),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.d.PushLayer(&strato, None::<&ID2D1Layer>);
            self.riempi(r, 0., t.sfondo);
            self.ambiente(r, t);
            self.segno(r, t, 0.42);
            self.d.PopLayer();
            drop(std::mem::ManuallyDrop::into_inner(strato.geometricMask));
            Ok(())
        })();
    }

    /// La materia dei pannelli: sfondo sfocato e un velo di superficie.
    fn calma(&self, r: Rett, raggio: f32, t: &Tema, opacita: f32) {
        let Some(f) = &self.fondo_vetro else { return };
        let e = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR };
        let p = D2D1_BRUSH_PROPERTIES { opacity: opacita, transform: Matrix3x2::identity() };
        if let Ok(p) = unsafe { self.d.CreateBitmapBrush(f, Some(&e), Some(&p)) }.and_then(|p| p.cast()) {
            self.pieno(r, raggio, &p);
        }
        self.riempi(r, raggio, self.tinta_vetro(t).alfa(self.corpo_vetro(t, V_PANNELLI, self.corpo(t)) * opacita));
    }

    /// Quanto è pieno il vetro dei pannelli: segue il cursore Opacità.
    fn corpo(&self, t: &Tema) -> f32 {
        // Sul chiaro resta un velo che non si vede ma tiene leggibili i testi grigi; sullo scuro niente.
        self.quanto_pieno(if t.scuro { 0.52 } else { 0.62 }, 0.92, if t.scuro { 0. } else { 0.06 })
    }
    /// Il cursore Opacità: a zero il vetro è `minimo` (per pannelli e barra: trasparente del tutto, come una dock
    /// di vetro limpido), al valore di fabbrica è quello di sempre, in fondo è quasi pieno.
    fn quanto_pieno(&self, base: f32, massimo: f32, minimo: f32) -> f32 {
        const FABBRICA: f32 = 0.2;
        let solito = base + (massimo - base) * FABBRICA;
        if self.opaco < FABBRICA { minimo + (solito - minimo) * self.opaco / FABBRICA } else { solito + (1. - solito) * (self.opaco - FABBRICA) / (1. - FABBRICA) }
    }
    /// Il colore del corpo del vetro. Come il tema è la sua superficie; scuro è quasi nero, con un'ombra della tinta
    /// del tema; chiaro è bianco, come il vetro di Apple.
    fn tinta_vetro(&self, t: &Tema) -> Colore {
        // Più è pieno più il suo colore si fa vedere: un vetro scuro e pieno su una finestra scura sembrerebbe sempre uguale.
        let pieno = ((self.opaco - 0.2) / 0.8).clamp(0., 1.);
        let c = match self.tono {
            // Non nero: lo stesso colore della finestra, molto più fondo.
            TONO_SCURO if t.scuro => t.attiva.verso(Colore::hex(0), 0.62),
            TONO_CHIARO if t.scuro => t.superficie.verso(Colore::hex(0xffffff), 0.26),
            TONO_CHIARO => Colore::hex(0xffffff),
            _ => t.superficie,
        };
        if t.scuro { c.verso(t.attiva.verso(t.bordo, 0.25), 0.6 * pieno) } else { c }
    }
    /// Quanto è pieno il corpo. `solito` è la misura senza tono. Il vetro scuro è scuro anche con l'opacità a zero:
    /// a farlo leggere è la tinta, non ciò che ha dietro. Quello chiaro resta un velo.
    fn corpo_vetro(&self, t: &Tema, parte: u8, solito: f32) -> f32 {
        let (da, a) = match (self.tono, t.scuro, parte) {
            (TONO_SCURO, true, V_MENU) if self.chiara => (0.76, 0.95),
            (TONO_SCURO, true, _) if self.chiara => (0.62, 0.92),
            (TONO_SCURO, true, V_MENU) => (0.8, 0.96),
            (TONO_SCURO, true, _) => (0.7, 0.94),
            (TONO_CHIARO, true, V_MENU) => (0.6, 0.88),
            (TONO_CHIARO, true, V_PANNELLI) => (0.17, 0.7),
            (TONO_CHIARO, true, _) => (0.16, 0.7),
            (TONO_CHIARO, false, V_MENU) => (0.62, 0.94),
            (TONO_CHIARO, false, _) => (0.4, 0.9),
            _ => return solito,
        };
        // Da fabbrica è la misura di sempre. Sotto si svuota fino a quanto basta per leggere, sopra si riempie del tutto.
        const FABBRICA: f32 = 0.2;
        let di_fabbrica = da + (a - da) * FABBRICA;
        let vuoto = match (parte, t.scuro) {
            (V_MENU, _) => da * 0.8,
            (_, true) if self.chiara => da,
            (_, true) => 0.12,
            _ => 0.14,
        };
        if self.opaco < FABBRICA { vuoto + (di_fabbrica - vuoto) * self.opaco / FABBRICA } else { di_fabbrica + (1. - di_fabbrica) * (self.opaco - FABBRICA) / (1. - FABBRICA) }
    }
    /// Il vetro smerigliato è anche più lattiginoso: la luce che passa si sparpaglia. Con la sfocatura a zero niente.
    fn brina(&self, t: &Tema) -> Colore {
        let b = (self.sfoca / 40.).clamp(0., 1.).powf(0.8);
        // Sul bianco il bianco non si vede: lì il vetro smerigliato è un grigio appena accennato.
        if t.scuro { Colore::hex(0xffffff).alfa(0.12 * b) } else { t.testo.alfa(0.055 * b) }
    }
    /// Ciò che si vede attraverso: saturazione, luce e contrasto. Senza tono si vede com'è.
    /// Le proporzioni vengono dallo studio dell'HyperGlass di Rusty Files (MIT) e del Liquid Glass di Apple.
    fn gradi(&self, scuro: bool, parte: u8) -> Option<(f32, f32, f32)> {
        match (self.tono, scuro) {
            (TONO_SCURO, true) if self.chiara => Some((1.9, 0.3, 1.)),
            (TONO_SCURO, true) => Some((1.2, 0.95, 1.)),
            // Sotto un menu può esserci un pulsante bianco: lì la luce si trattiene, o i testi sparirebbero.
            (TONO_CHIARO, true) if parte == V_MENU => Some((1.45, 0.6, 1.)),
            (TONO_CHIARO, true) if parte == V_PANNELLI => Some((1.45, 0.86, 1.)),
            (TONO_CHIARO, true) => Some((1.45, 1.08, 0.98)),
            (TONO_CHIARO, false) => Some((1.4, 1.04, 0.98)),
            _ => None,
        }
    }
    /// L'immagine dietro il vetro, coi suoi gradi. Prima la saturazione, poi luce e contrasto in un passo solo.
    fn attraverso(&self, sotto: &ID2D1Image, (sat, luce, con): (f32, f32, f32)) -> Option<ID2D1Image> {
        const PESI: [f32; 3] = [0.2126, 0.7152, 0.0722];
        let (forza, base) = (luce * con, 0.5 * (1. - con));
        // Righe = canali in entrata, colonne = canali in uscita; l'ultima riga si somma.
        let mut m = [0f32; 20];
        for i in 0..3 {
            for j in 0..3 {
                m[i * 4 + j] = forza * (PESI[i] * (1. - sat) + if i == j { sat } else { 0. });
            }
            m[16 + i] = base;
        }
        m[15] = 1.;
        let b: Vec<u8> = m.iter().flat_map(|v| v.to_le_bytes()).collect();
        unsafe {
            self.grado.SetValue(D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, &b).ok()?;
            self.grado.SetInput(0, sotto, true);
            self.grado.GetOutput().ok()
        }
    }
    /// Sopra una foto, in una finestra chiara, i testi grigi e colorati diventano un poco più scuri.
    pub fn testi_su_foto(&self, t: &Tema) -> Tema {
        if t.segno == Segno::Immagine && !t.scuro && self.ha_immagine() { Tema { secondario: t.secondario.verso(t.testo, 0.4), accento: t.accento.verso(t.testo, 0.38), ..*t } } else { *t }
    }
    /// Su un vetro chiaro in una finestra scura i testi grigi prendono luce, come la "vibrancy" di Apple.
    /// Vale solo per ciò che sta su una `parte` che è davvero di vetro: il resto non cambia col tono.
    pub fn testi_vivi(&self, t: &Tema, parte: u8) -> Tema {
        if self.di_vetro(parte) && self.tono == TONO_CHIARO && t.scuro { Tema { secondario: t.secondario.verso(t.testo, 0.75), accento: t.accento.verso(Colore::hex(0xffffff), 0.4), ..*t } } else { *t }
    }
    pub fn finestra_chiara(&self) -> bool {
        self.chiara
    }
    /// Il vetro scuro è scuro davvero anche in una finestra chiara: allora ciò che ci sta sopra usa il tema scuro.
    pub fn vuole_scuro(&self, t: &Tema, parte: u8) -> bool {
        self.tono == TONO_SCURO && !t.scuro && self.di_vetro(parte)
    }
    /// Un comando appoggiato sullo sfondo e non su un pannello: solo lì diventa di vetro.
    pub fn sullo_sfondo(&self, r: Rett) -> bool {
        !self.lastre.iter().any(|(p, _)| p.contiene(r.cx(), r.cy()))
    }

    /// Una lastra più piccola appoggiata su un pannello: gruppi, vassoi, riquadri.
    pub fn lastrina(&mut self, r: Rett, raggio: f32, t: &Tema) {
        if self.fuori(r.stringi(-40.)) {
            return;
        }
        if self.muta {
            return;
        }
        // Vetro sopra vetro confonde chi sta davanti e chi dietro: dentro un pannello basta un velo col suo filo.
        self.riempi(r, raggio, t.testo.alfa(if t.scuro { 0.055 } else { 0.05 }));
        self.bordo(r, raggio, 1., t.testo.alfa(if self.di_vetro(V_PANNELLI) { 0.1 } else { 0.04 }));
    }

    pub fn di_vetro(&self, parte: u8) -> bool {
        self.vetro && self.senza & parte == 0
    }
    /// Il corpo di un comando: pulsanti, campi e selettori. `a` è quanto è chiaro il velo che lo segna;
    /// col vetro il velo si appoggia su una goccia che piega lo sfondo, con lo stesso peso alla vista.
    pub fn capsula(&mut self, r: Rett, t: &Tema, a: f32, vetro: bool) {
        if self.fuori(r.stringi(-40.)) {
            return;
        }
        if self.muta || r.l < 8. {
            return;
        }
        // Su un pannello, che è già vetro, un comando è un velo; di vetro è solo quando sta sullo sfondo.
        if vetro && self.sullo_sfondo(r) && self.di_vetro(V_PULSANTI) {
            // Il vetro scuro è lo stesso della barra in basso: nessun velo chiaro sopra, si schiarisce solo sotto il mouse.
            if self.tono == TONO_SCURO && t.scuro {
                self.materia(r, r.a / 2., t, Vetro { ombra: 0., lente: 1., corpo: self.corpo(t), velina: 0., riflesso: 1. });
                self.riempi(r, r.a / 2., t.testo.alfa((a - 0.1).max(0.)));
                return;
            }
            self.materia(r, r.a / 2., t, Vetro { ombra: 0., lente: 0.8, corpo: self.corpo(t) * 0.8, velina: 0.045, riflesso: 0.6 });
            self.riempi(r, r.a / 2., t.testo.alfa(a * 0.7));
        } else {
            self.riempi(r, r.a / 2., t.testo.alfa(a));
        }
    }

    /// Luce morbida: ciò che `forma` disegna, sfocato.
    pub fn bagliore(&mut self, raggio: f32, opacita: f32, forma: impl Fn(&Self)) {
        if self.muta || opacita <= 0.004 {
            return;
        }
        let _: Result<()> = (|| unsafe {
            let lista = self.d.CreateCommandList()?;
            let bersaglio = self.d.GetTarget()?;
            self.d.SetTarget(&lista);
            forma(self);
            self.d.SetTarget(&bersaglio);
            lista.Close()?;
            self.raggio(raggio);
            // Qui la luce deve uscire dalla forma; per lo sfondo invece il bordo resta netto.
            self.bordo_sfocato(true);
            self.sfocatura.SetInput(0, &lista, true);
            let i = self.sfocatura.GetOutput()?;
            if opacita >= 0.996 {
                self.d.DrawImage(&i, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            } else {
                self.velo(rett(-4000., -4000., 12000., 12000.), opacita);
                self.d.DrawImage(&i, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                self.fine_velo();
            }
            Ok(())
        })();
        self.bordo_sfocato(false);
    }
    fn bordo_sfocato(&self, morbido: bool) {
        let v = if morbido { D2D1_BORDER_MODE_SOFT } else { D2D1_BORDER_MODE_HARD };
        unsafe {
            let _ = self.sfocatura.SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(v.0 as u32).to_le_bytes());
        }
    }

    /// Ritaglio con angoli tondi, da chiudere con `fine_velo`.
    pub fn dentro(&self, r: Rett, raggio: f32) {
        self.dentro_con(r, raggio, 1.);
    }
    /// Lo stesso, lasciando vedere ciò che contiene solo in parte.
    pub fn dentro_con(&self, r: Rett, raggio: f32, opacita: f32) {
        if self.muta {
            return;
        }
        let g = self.maschera(r, raggio).ok();
        let strato = D2D1_LAYER_PARAMETERS1 {
            contentBounds: r.d2d(),
            geometricMask: std::mem::ManuallyDrop::new(g),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacita.clamp(0., 1.),
            opacityBrush: Default::default(),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe { self.d.PushLayer(&strato, None::<&ID2D1Layer>) };
        drop(std::mem::ManuallyDrop::into_inner(strato.geometricMask));
    }

    /// Il contorno di ciò che è scelto: un filo pieno, senza aloni. La luce è della tastiera.
    pub fn anello_vetro(&mut self, r: Rett, raggio: f32, t: &Tema) {
        self.bordo(r, raggio, 2.5, t.accento);
        if self.vetro && !self.muta {
            self.riflesso(r.stringi(-0.5), raggio + 0.5, t, 0.8);
        }
    }

    /// Un'icona che si disegna da sola: `p` va da 0 (niente) a 1 (intera).
    pub fn tracciata(&mut self, i: Icona, x: f32, y: f32, s: f32, c: Colore, spessore: f32, p: f32) {
        if self.muta || p <= 0. {
            return;
        }
        let g = self.geometria(Chiave::Icona(i));
        let _: Result<()> = (|| unsafe {
            self.d.SetTransform(&Matrix3x2 { M11: s, M12: 0., M21: 0., M22: s, M31: x, M32: y });
            let stile = if p >= 1. {
                self.tratto_icona.clone()
            } else {
                let lungo = g.ComputeLength(None, 0.1)?;
                let q = D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1., dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: 0., transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL };
                self.factory.CreateStrokeStyle(&q, Some(&[(lungo * p / spessore).max(0.01), lungo * 4. / spessore]))?
            };
            self.d.DrawGeometry(&g, self.tinta(c), spessore, &stile);
            Ok(())
        })();
        unsafe { self.d.SetTransform(&Matrix3x2::identity()) };
    }
    /// Un'icona piena, ingrandita attorno al suo centro.
    pub fn icona_piena(&mut self, i: Icona, cx: f32, cy: f32, s: f32, c: Colore, bordo: Option<(Colore, f32)>) {
        self.figura(Chiave::Icona(i), cx - 10. * s, cy - 10. * s, s, Some(c), bordo, false);
    }
    /// Una scritta della tastiera, coi caratteri squadrati veri. Alta `s` per 7 unità.
    pub fn glifo(&mut self, n: char, x: f32, y: f32, s: f32, c: Colore, spessore: f32) {
        self.figura(Chiave::Glifo(n), x, y, s, None, Some((c, spessore)), true);
    }

    /// Un pannello che contiene comandi: calmo, con lo sfondo sfocato sotto. Il vetro vero, che
    /// piega ciò che ha dietro, resta a barra e menu.
    pub fn lastra(&mut self, r: Rett, raggio: f32, t: &Tema) {
        // Il pannello intero e la parte che si vede, se la pagina scorre.
        let v = self.taglio.borrow().iter().fold(r, |r, t| {
            let (x, y) = (r.x.max(t.x), r.y.max(t.y));
            rett(x, y, (r.destra().min(t.destra()) - x).max(0.), (r.basso().min(t.basso()) - y).max(0.))
        });
        self.lastre.push((r, v));
        if self.muta || self.fuori(r.stringi(-60.)) {
            return;
        }
        if self.di_vetro(V_PANNELLI) {
            self.materia(r, raggio, t, Vetro { ombra: 0.4, lente: 1., corpo: self.corpo(t), velina: 0., riflesso: 0.9 });
        } else {
            self.riempi(r, raggio, t.superficie.alfa(0.94));
            self.bordo(r, raggio, 1., t.bordo.alfa(0.22));
        }
    }


    /// Superficie sospesa sopra il contenuto: menu, pannello laterale, avvisi.
    pub fn vetro(&mut self, r: Rett, raggio: f32, t: &Tema, opacita: f32) {
        // Sotto c'è del testo: qui la sfocatura non scende mai a zero.
        self.vetro_di(r, raggio, t, opacita, 16., (0.72, 0.4), V_MENU);
    }
    /// La barra di navigazione: sotto ha solo lo sfondo, quindi può essere molto più limpida.
    pub fn vetro_barra(&mut self, r: Rett, raggio: f32, t: &Tema) {
        if self.fuori(r.stringi(-60.)) {
            return;
        }
        self.vetro_di(r, raggio, t, 1., 1.5, (0.52, 0.), V_BARRA);
    }
    #[allow(clippy::too_many_arguments)]
    fn vetro_di(&mut self, r: Rett, raggio: f32, t: &Tema, opacita: f32, sfoca: f32, (corpo, minimo): (f32, f32), parte: u8) {
        // Sopra un testo il vetro non diventa mai del tutto trasparente; la barra, che ha sotto solo lo sfondo, sì.
        let corpo = self.corpo_vetro(t, parte, self.quanto_pieno(corpo, corpo + (1. - corpo) * 0.8, minimo));
        self.sopra();
        if self.muta || opacita <= 0. {
            return;
        }
        // Ciò che finisce sotto non è più un testo da leggere.
        self.scritti.borrow_mut().retain(|(q, _)| !r.contiene(q.cx(), q.cy()));
        let e = self.resto(r);
        let k = chiave(&[r.l, r.a, e[0], e[1], raggio, opacita, corpo, self.opaco, self.sfoca, f32::from(self.tono), self.riposo], Some(t));
        self.appoggia(k ^ 1, rett(r.x - 42., r.y - 42., r.l + 84., r.a + 84.), r, |s, q| s.ombra(q, raggio, t, opacita));
        if self.di_vetro(parte) {
            // La barra è limpida: ciò che le passa sotto si legge ancora, piegato ai bordi. Sopra un testo invece si sfoca.
            let nitida = parte == V_BARRA && self.sfoca < 0.3;
            let (gradi, lente) = (self.gradi(t.scuro, parte), if parte == V_BARRA { LENTE_BARRA } else { LENTE });
            unsafe {
                let scena = self.scena.clone().unwrap();
                let vista = if nitida { scena.cast::<ID2D1Image>() } else {
                    self.raggio(self.sfoca.max(sfoca));
                    self.sfocatura.SetInput(0, &scena, true);
                    self.sfocatura.GetOutput()
                };
                if let Ok(i) = vista {
                    self.rifrangi(&i, r, raggio, opacita, gradi, lente);
                }
            }
            self.appoggia(k ^ 2, r, r, |s, q| {
                s.riempi(q, raggio, s.tinta_vetro(t).alfa(corpo * opacita));
                // Un menu sta sopra a dei testi: lì il velo è un po' più leggero.
                let b = s.brina(t);
                s.riempi(q, raggio, b.alfa(opacita * if parte == V_MENU { 0.72 } else { 1. }));
                s.riflesso(q, raggio, t, opacita * (1. - 0.45 * s.riposo));
            });
        } else {
            self.riempi(r, raggio, t.superficie.verso(t.attiva, 0.35).alfa(opacita));
            self.bordo(r, raggio, 1., t.bordo.alfa(0.3 * opacita));
        }
    }


    /// Quanto è di vetro la pillola premuta `p`: col vetro dei controlli spento resta sempre piena, e chi ci scrive
    /// sopra deve saperlo.
    pub fn vetro_goccia(&self, p: f32) -> f32 {
        if self.di_vetro(V_CURSORI) { p.clamp(0., 1.) } else { 0. }
    }

    /// La pillola dei controlli. A riposo è piena; sotto il dito diventa una goccia di vetro che
    /// piega ciò che ha sotto. `p` va da 0 a 1, `sotto` ridisegna quello che la goccia copre.
    pub fn goccia(&mut self, r: Rett, p: f32, pieno: Colore, t: &Tema, velo: f32, sotto: impl Fn(&Self)) {
        self.goccia_con(r, p, pieno, t, velo, LENTE_GOCCIA, sotto);
    }
    /// La stessa goccia sopra una linea sottile, come quella di un cursore. Una lente forte la spalmerebbe da un bordo
    /// all'altro: qui piega appena, e la linea resta una linea.
    pub fn goccia_su_linea(&mut self, r: Rett, p: f32, pieno: Colore, t: &Tema, velo: f32, sotto: impl Fn(&Self)) {
        self.goccia_con(r, p, pieno, t, velo, LENTE_LINEA, sotto);
    }
    #[allow(clippy::too_many_arguments)]
    fn goccia_con(&mut self, r: Rett, p: f32, pieno: Colore, t: &Tema, velo: f32, lente: Lente, sotto: impl Fn(&Self)) {
        if self.muta {
            return;
        }
        let q = r.a / 2.;
        let p = self.vetro_goccia(p);
        // Una pillola trasparente non fa ombra: si vedrebbe attraverso.
        let peso = pieno.0[3].max(p) * velo * if pieno.0[3] < 0.9 && p < 0.05 { 0. } else { 1. };
        for i in 0..5 {
            let e = i as f32 * (1. + 0.9 * p);
            self.riempi(r.sposta(0., 1.2 + 1.6 * p).stringi(0.5 - e), q + e, Colore::hex(0).alfa((0.055 - 0.008 * i as f32) * peso));
        }
        if p > 0.01 {
            // Copre ciò che ha sotto e lo ridisegna dentro la lente, scritte comprese: per questo si piegano.
            self.calma(r, q, t, p * velo);
            self.riempi(r, q, Colore::hex(0xffffff).alfa(if t.scuro { 0.2 } else { 0.4 } * p * velo));
            let forma: Result<ID2D1CommandList> = (|| unsafe {
                let forma = self.d.CreateCommandList()?;
                let bersaglio = self.d.GetTarget()?;
                self.d.SetTarget(&forma);
                // La lente prolunga i bordi di ciò che riceve: se ricevesse solo una linea sottile la stirerebbe fino in cima.
                // Un velo che non si vede le dice quanto è grande davvero il posto.
                self.d.FillRectangle(&r.stringi(-24.).d2d(), self.tinta(Colore::hex(0x808080).alfa(0.002)));
                sotto(self);
                self.d.SetTarget(&bersaglio);
                forma.Close()?;
                Ok(forma)
            })();
            if let Ok(f) = forma.and_then(|f| f.cast::<ID2D1Image>()) {
                self.rifrangi(&f, r, q, p * velo, None, lente);
            }
            self.luce_goccia(r, q, t, p * velo);
        }
        self.riempi(r, q, pieno.alfa((1. - p) * velo));
    }

    /// La luce che si raccoglie in fondo alla goccia, e il suo filo: tenue in alto, quasi bianco in basso.
    fn luce_goccia(&self, r: Rett, raggio: f32, t: &Tema, opacita: f32) {
        let _: Result<()> = (|| unsafe {
            let b = Colore::hex(0xffffff);
            let sale: [(f32, Colore); 9] = std::array::from_fn(|i| { let x = 1. - i as f32 / 8.; (i as f32 / 8., b.alfa(0.42 * x * x * opacita)) });
            let v = self.sfumatura(&sale)?;
            let p = self.d.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: punto(0., r.basso()), endPoint: punto(0., r.basso() - r.a * 0.46) }, None, &v)?;
            self.pieno(r, raggio, &p.cast()?);
            let v = self.sfumatura(&[(0., 0.5), (0.25, 0.3), (0.55, 0.22), (0.82, 0.55), (1., 0.95)].map(|(x, q)| (x, b.alfa(q * opacita))))?;
            let p = self.d.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: punto(0., r.y), endPoint: punto(0., r.basso()) }, None, &v)?;
            self.filo(r.stringi(0.6), raggio - 0.6, &p.cast()?, 1.2);
            if !t.scuro {
                self.filo(r, raggio, self.tinta(t.bordo.alfa(0.45 * opacita)), 0.7);
            }
            Ok(())
        })();
    }

    fn ombra(&self, r: Rett, raggio: f32, t: &Tema, forza: f32) {
        if t.ombra.0[3] <= 0. {
            return;
        }
        let _: Result<()> = (|| unsafe {
            let forma = self.d.CreateCommandList()?;
            let bersaglio = self.d.GetTarget()?;
            self.d.SetTarget(&forma);
            let q = (raggio - 6.).max(4.);
            self.pieno(r.stringi(6.), q, self.tinta(Colore::hex(0)));
            self.d.SetTarget(&bersaglio);
            forma.Close()?;
            let mut byte = [0u8; 16];
            for (b, v) in byte.chunks_mut(4).zip(t.ombra.alfa(forza).0) {
                b.copy_from_slice(&v.to_le_bytes());
            }
            self.ombra.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, D2D1_PROPERTY_TYPE_VECTOR4, &byte)?;
            self.ombra.SetInput(0, &forma, true);
            self.d.DrawImage(&self.ombra.GetOutput()?, Some(&punto(0., 8.)), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            Ok(())
        })();
    }

    /// La lente: ciò che sta sotto si sposta verso l'interno, sempre di più avvicinandosi al bordo.
    fn rifrangi(&mut self, sotto: &ID2D1Image, r: Rett, raggio: f32, opacita: f32, gradi: Option<(f32, f32, f32)>, lente: Lente) {
        self.rifrangi_da(sotto, r, raggio, opacita, (0., 0.), gradi, lente);
    }
    /// Come sopra, ma disegnando su un'immagine che comincia nel punto `o` della finestra.
    #[allow(clippy::too_many_arguments)]
    fn rifrangi_da(&mut self, sotto: &ID2D1Image, r: Rett, raggio: f32, opacita: f32, o: (f32, f32), gradi: Option<(f32, f32, f32)>, lente: Lente) {
        let mappa = self.mappa(r, raggio, lente.bordo);
        let _: Result<()> = (|| unsafe {
            let g = self.maschera(r, raggio)?;
            let strato = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r.d2d(),
                geometricMask: std::mem::ManuallyDrop::new(Some(g)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: opacita,
                opacityBrush: Default::default(),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            // Dove la lente non sposta, un punto deve cadere su un punto: altrimenti le scritte dentro si sfocano.
            let v = |x: f32| (x * self.scala).floor() / self.scala;
            let q = rett(v(r.x), v(r.y), r.l, r.a);
            let mut m = [0u8; 24];
            for (b, v) in m.chunks_mut(4).zip([1f32, 0., 0., 1., -q.x - o.0, -q.y - o.1]) {
                b.copy_from_slice(&v.to_le_bytes());
            }
            self.sposta.SetValue(D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_3X2, &m)?;
            // Vicino al bordo della finestra la lente guarderebbe nel vuoto: lì vede il bordo che continua.
            let visto = gradi.and_then(|g| self.attraverso(sotto, g));
            self.orlo.SetInput(0, visto.as_ref().unwrap_or(sotto), true);
            self.sposta.SetInput(0, &self.orlo.GetOutput()?, true);
            let spostato = self.sposta.GetOutput()?;
            let area = rett(0., 0., r.l + 1., r.a + 1.).d2d();
            self.d.PushLayer(&strato, None::<&ID2D1Layer>);
            // Lo spostamento non supera mai la mezza misura: in un comando basso la lente è più dolce.
            let forza = (2. * lente.sposta).min(r.l.min(r.a) * 0.85) * self.scala;
            let piega = |quanto: f32| -> Result<ID2D1Image> {
                let m = mappa.as_ref().map_err(Clone::clone)?;
                self.lente.SetInput(0, &spostato, true);
                self.lente.SetInput(1, m, true);
                self.lente.SetValue(D2D1_DISPLACEMENTMAP_PROP_SCALE.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &(forza * quanto).to_le_bytes())?;
                self.lente.GetOutput()
            };
            let disegna = |i: &ID2D1Image, modo| self.d.DrawImage(i, Some(&punto(q.x, q.y)), Some(&area), D2D1_INTERPOLATION_MODE_LINEAR, modo);
            if lente.colori > 0. {
                // Rosso, verde e blu si piegano ognuno un filo di più: è l'orlo colorato dei vetri spessi.
                for (canale, quanto) in [(0usize, 1. + lente.colori), (1, 1.), (2, 1. - lente.colori)] {
                    let Ok(i) = piega(quanto) else {
                        if canale == 0 { disegna(&spostato, D2D1_COMPOSITE_MODE_SOURCE_OVER); }
                        break;
                    };
                    let mut m = [0f32; 20];
                    m[canale * 4 + canale] = 1.;
                    // La trasparenza la porta il primo, gli altri si sommano.
                    m[15] = if canale == 0 { 1. } else { 0. };
                    let b: Vec<u8> = m.iter().flat_map(|v| v.to_le_bytes()).collect();
                    self.canale.SetValue(D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, &b)?;
                    self.canale.SetInput(0, &i, true);
                    disegna(&self.canale.GetOutput()?, if canale == 0 { D2D1_COMPOSITE_MODE_SOURCE_OVER } else { D2D1_COMPOSITE_MODE_PLUS });
                }
            } else {
                // Se la lente non riesce resta il vetro semplice.
                disegna(piega(1.).as_ref().unwrap_or(&spostato), D2D1_COMPOSITE_MODE_SOURCE_OVER);
            }
            self.d.PopLayer();
            drop(std::mem::ManuallyDrop::into_inner(strato.geometricMask));
            Ok(())
        })();
    }

    fn mappa(&mut self, r: Rett, raggio: f32, bordo: f32) -> Result<ID2D1Bitmap1> {
        let (l, a) = (((r.l * self.scala).ceil() as u32).max(1) + 1, ((r.a * self.scala).ceil() as u32).max(1) + 1);
        let k = (l, a, (raggio * 10.) as u32 * 100 + bordo as u32);
        if let Some(m) = self.mappe.get(&k) {
            return Ok(m.clone());
        }
        let dati = lente(l as usize, a as usize, raggio * self.scala, self.scala, bordo);
        let m = unsafe { self.d.CreateBitmap(D2D_SIZE_U { width: l, height: a }, Some(dati.as_ptr().cast()), l * 8, &self.ampia(D2D1_BITMAP_OPTIONS_NONE))? };
        if self.mappe.len() > 40 {
            self.mappe.clear();
        }
        self.mappe.insert(k, m.clone());
        Ok(m)
    }

    fn riflesso(&self, r: Rett, raggio: f32, t: &Tema, opacita: f32) {
        let _: Result<()> = (|| unsafe {
            let b = Colore::hex(0xffffff);
            // La luce entra dall'alto, attraversa lo spessore e si raccoglie in basso, dove il filo è più acceso.
            let forte = match (self.tono, t.scuro) { (TONO_CHIARO, true) => 1.3, (_, true) => 1., _ => 1.9 } * opacita;
            let cala = |quanto: f32| -> [(f32, Colore); 9] { std::array::from_fn(|i| { let x = 1. - i as f32 / 8.; (i as f32 / 8., b.alfa((quanto * forte * x * x).min(1.))) }) };
            for (quanto, da, a) in [(0.11, r.y, r.y + r.a.min(12.)), (0.13, r.basso(), r.basso() - (r.a * 0.42).min(28.))] {
                let v = self.sfumatura(&cala(quanto))?;
                let p = self.d.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: punto(0., da), endPoint: punto(0., a) }, None, &v)?;
                self.pieno(r, raggio, &p.cast()?);
            }
            let filo = [(0., 0.4), (0.22, 0.24), (0.5, 0.15), (0.78, 0.26), (1., 0.56)].map(|(x, q)| (x, b.alfa((q * forte).min(0.95))));
            let v = self.sfumatura(&filo)?;
            let p = self.d.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: punto(0., r.y), endPoint: punto(0., r.basso()) }, None, &v)?;
            self.filo(r.stringi(0.5), raggio - 0.5, &p.cast()?, 1.);
            if !t.scuro {
                // Sul chiaro un riflesso bianco da solo non si legge: serve anche un filo scuro.
                self.filo(r, raggio, self.tinta(t.bordo.alfa(0.3 * opacita)), 0.6);
            }
            Ok(())
        })();
    }

    fn formato(&mut self, s: Stile) -> IDWriteTextFormat3 {
        if let Some(f) = self.formati.get(&s) {
            return f.clone();
        }
        let (corpo, riga, peso) = s.misure();
        let f = unsafe {
            let assi = [
                DWRITE_FONT_AXIS_VALUE { axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT, value: peso },
                DWRITE_FONT_AXIS_VALUE { axisTag: DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE, value: corpo.clamp(8., 36.) },
            ];
            let f = self
                .dw
                .CreateTextFormat(w!("Segoe UI Variable"), None::<&IDWriteFontCollection>, &assi, corpo, w!("it-IT"))
                .expect("carattere");
            // La riga di base cade dove la mette un browser con la stessa interlinea.
            let (su, giu) = (1.079 * corpo, 0.251 * corpo);
            let base = (riga - su - giu) / 2. + su;
            f.cast::<IDWriteTextFormat>().unwrap().SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, riga, base).ok();
            f
        };
        self.formati.insert(s, f.clone());
        f
    }

    /// Impagina un testo. Con `largo` va a capo; `righe_max` lo taglia con i puntini.
    pub fn impagina(&mut self, testo: &str, s: Stile, largo: Option<f32>, righe_max: u32) -> Rc<Testo> {
        let k = ChiaveTesto(testo.to_owned(), s, largo.map(f32::to_bits), righe_max);
        if let Some(t) = self.testi.get(&k) {
            return t.clone();
        }
        let f = self.formato(s);
        // Su più righe le ultime due parole restano insieme: l'ultima non va mai a capo da sola.
        let unite = match testo.rsplit_once(' ') {
            Some((prima, ultima)) if largo.is_some() && righe_max != 1 && ultima.chars().count() <= 14 && prima.split(' ').count() >= 3 => format!("{prima}\u{a0}{ultima}"),
            _ => testo.to_owned(),
        };
        let u: Vec<u16> = unite.encode_utf16().collect();
        let t = unsafe {
            let massima = if righe_max > 0 { s.riga() * righe_max as f32 } else { 1e5 };
            let layout: IDWriteTextLayout = self.dw.CreateTextLayout(&u, &f, largo.unwrap_or(1e5).max(1.), massima).expect("testo");
            let tutto = DWRITE_TEXT_RANGE { startPosition: 0, length: u.len() as u32 };
            if let Ok(tipi) = self.dw.CreateTypography() {
                let _ = tipi.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 });
                let _ = layout.SetTypography(&tipi, tutto);
            }
            if matches!(s, Stile::Insegna | Stile::Eroe | Stile::Grande | Stile::Marchio | Stile::Dispositivo)
                && let Ok(l1) = layout.cast::<IDWriteTextLayout1>()
            {
                let _ = l1.SetCharacterSpacing(0., if s == Stile::Dispositivo { -0.016 } else { -0.026 } * s.misure().0, 0., tutto);
            }
            if largo.is_none() || righe_max == 1 {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            }
            if largo.is_some() && righe_max > 0 {
                let segno = self.dw.CreateEllipsisTrimmingSign(&f).ok();
                let _ = layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, segno.as_ref());
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut m);
            let mut righe = [DWRITE_LINE_METRICS::default(); 32];
            let mut n = 0;
            let _ = layout.GetLineMetrics(Some(&mut righe), &mut n);
            let tagliato = righe[..(n as usize).min(32)].iter().any(|r| r.isTrimmed.as_bool()) || (righe_max > 0 && n > righe_max);
            Rc::new(Testo {
                l: m.widthIncludingTrailingWhitespace,
                a: if righe_max > 0 { m.height.min(massima) } else { m.height },
                righe: n,
                tagliato,
                layout,
            })
        };
        self.testi.insert(k, t.clone());
        t
    }

    pub fn a_destra(&self, t: &Testo) {
        unsafe {
            let _ = t.layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
        }
    }
    pub fn centra(&self, t: &Testo) {
        unsafe {
            let _ = t.layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        }
    }

    pub fn disegna(&self, t: &Testo, x: f32, y: f32, c: Colore) {
        if !self.muta && c.0[3] > 0. {
            if cfg!(test) {
                self.scritti.borrow_mut().push((rett(x, y, t.l, t.a), c));
            }
            if self.senza_testo || self.zona.is_some() && self.fuori(rett(x - 6., y - 6., self.misure().0.max(t.l) , t.a + 12.)) {
                return;
            }
            unsafe { self.d.DrawTextLayout(punto(x, y), &t.layout, self.tinta(c), D2D1_DRAW_TEXT_OPTIONS_NONE) };
        }
    }

    /// Una riga di testo. Restituisce la larghezza.
    pub fn testo(&mut self, testo: &str, x: f32, y: f32, s: Stile, c: Colore, a: Allinea) -> f32 {
        let t = self.impagina(testo, s, None, 0);
        let dx = match a {
            Allinea::Inizio => 0.,
            Allinea::Centro => t.l / 2.,
            Allinea::Fine => t.l,
        };
        self.disegna(&t, x - dx, y, c);
        t.l
    }

    pub fn largo(&mut self, testo: &str, s: Stile) -> f32 {
        self.impagina(testo, s, None, 0).l
    }

    /// Posizione orizzontale del cursore dopo `n` unità UTF-16.
    pub fn posizione(&mut self, testo: &str, s: Stile, n: u32) -> f32 {
        let t = self.impagina(testo, s, None, 0);
        let (mut x, mut y, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        unsafe {
            let _ = t.layout.HitTestTextPosition(n, false, &mut x, &mut y, &mut m);
        }
        x
    }

    /// Unità UTF-16 più vicina a una posizione orizzontale.
    pub fn indice(&mut self, testo: &str, s: Stile, x: f32) -> u32 {
        let t = self.impagina(testo, s, None, 0);
        let (mut coda, mut dentro, mut m) = (Default::default(), Default::default(), DWRITE_HIT_TEST_METRICS::default());
        unsafe {
            let _ = t.layout.HitTestPoint(x, 4., &mut coda, &mut dentro, &mut m);
        }
        m.textPosition + if coda.as_bool() { m.length } else { 0 }
    }

    /// Pixel dell'ultima immagine disegnata senza finestra, in BGRA.
    /// Quanti millisecondi di lavoro ha chiesto alla scheda video una delle ultime immagini.
    pub fn scheda_video(&self) -> f32 {
        self.cronometro.ms
    }
    /// Aspetta che la scheda video abbia davvero finito: senza, si misurerebbe solo quanto ci mette a ricevere gli ordini.
    #[cfg(test)]
    pub fn aspetta(&self) {
        unsafe {
            let c = self.d3d.GetImmediateContext().unwrap();
            let mut q = None;
            self.d3d.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut q)).unwrap();
            let q = q.unwrap();
            c.End(&q);
            c.Flush();
            let mut fatto = windows::core::BOOL(0);
            while !fatto.as_bool() {
                let _ = c.GetData(&q, Some((&raw mut fatto).cast()), 4, 0);
                std::thread::yield_now();
            }
        }
    }
    pub fn pixel(&self) -> Result<(u32, u32, Vec<u8>)> {
        unsafe {
            let (l, a) = self.pixel;
            let copia = self.d.CreateBitmap(
                D2D_SIZE_U { width: l, height: a },
                None,
                0,
                &self.proprieta(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW),
            )?;
            copia.CopyFromBitmap(None, self.schermo.as_ref().unwrap(), None)?;
            let m = copia.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((l * a * 4) as usize);
            for y in 0..a {
                out.extend_from_slice(std::slice::from_raw_parts(m.bits.add((y * m.pitch) as usize), (l * 4) as usize));
            }
            copia.Unmap()?;
            Ok((l, a, out))
        }
    }

    pub fn salva_png(&self, file: &Path) -> Result<()> {
        let (l, a, px) = self.pixel()?;
        salva_png(file, l, a, &px)
    }
}

pub fn salva_png(file: &Path, l: u32, a: u32, bgra: &[u8]) -> Result<()> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let nome: Vec<u16> = file.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
        let flusso = wic.CreateStream()?;
        flusso.InitializeFromFilename(PCWSTR(nome.as_ptr()), GENERIC_WRITE.0)?;
        let c = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        c.Initialize(&flusso, WICBitmapEncoderNoCache)?;
        let mut q = None;
        c.CreateNewFrame(&mut q, std::ptr::null_mut())?;
        let q = q.unwrap();
        q.Initialize(None)?;
        q.SetSize(l, a)?;
        let mut f = GUID_WICPixelFormat24bppBGR;
        q.SetPixelFormat(&mut f)?;
        let bgr: Vec<u8> = bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        q.WritePixels(a, l * 3, &bgr)?;
        q.Commit()?;
        c.Commit()
    }
}

impl Tela {
    /// Da qui a `fine_velo` tutto si disegna con questa opacità.
    /// Un nome scritto da chi usa Aero può essere lungo: qui si accorcia finché ci sta.
    pub fn entro(&mut self, s: &str, stile: Stile, l: f32) -> String {
        let mut c: Vec<char> = s.chars().collect();
        while c.len() > 1 && self.largo(&if c.len() < s.chars().count() { c.iter().chain(&['…']).collect() } else { c.iter().collect::<String>() }, stile) > l {
            c.pop();
        }
        if c.len() < s.chars().count() { c.iter().collect::<String>().trim_end().to_string() + "…" } else { c.into_iter().collect() }
    }

    pub fn velo(&self, r: Rett, opacita: f32) {
        if self.muta {
            return;
        }
        let p = D2D1_LAYER_PARAMETERS1 {
            contentBounds: r.d2d(),
            geometricMask: Default::default(),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacita,
            opacityBrush: Default::default(),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe { self.d.PushLayer(&p, None::<&ID2D1Layer>) };
    }
    pub fn fine_velo(&self) {
        if !self.muta {
            unsafe { self.d.PopLayer() };
        }
    }
}

/// Il disegno dello sfondo in due istanti vicini, e com'è adesso fra i due.
struct DisegnoMosso {
    tema: Tema,
    passi: [f32; 2],
    forme: [ID2D1Bitmap1; 2],
    ora: ID2D1Bitmap1,
}
/// Quanto lavora la scheda video per un'immagine. Le domande si fanno adesso e si leggono una o due immagini dopo, quando la
/// risposta c'è già: non si aspetta mai.
#[derive(Default)]
struct Cronometro {
    giri: Vec<[ID3D11Query; 3]>,
    ora: usize,
    aperto: bool,
    /// Quali giri aspettano ancora la risposta.
    attesi: [bool; 3],
    ms: f32,
}
impl Cronometro {
    fn parti(&mut self, d3d: &ID3D11Device) {
        unsafe {
            let Ok(c) = d3d.GetImmediateContext() else { return };
            if self.giri.is_empty() {
                let fai = |q| { let mut r = None; d3d.CreateQuery(&D3D11_QUERY_DESC { Query: q, MiscFlags: 0 }, Some(&mut r)).ok().and(r) };
                for _ in 0..3 {
                    let (Some(a), Some(b), Some(z)) = (fai(D3D11_QUERY_TIMESTAMP_DISJOINT), fai(D3D11_QUERY_TIMESTAMP), fai(D3D11_QUERY_TIMESTAMP)) else { return };
                    self.giri.push([a, b, z]);
                }
            }
            if self.giri.len() < 3 || self.aperto {
                return;
            }
            self.ora = (self.ora + 1) % 3;
            if self.attesi[self.ora] {
                let [tutto, da, a] = &self.giri[self.ora];
                let (mut f, mut t) = (D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default(), [0u64; 2]);
                let senza_aspettare = D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32;
                let _ = c.GetData(tutto, Some((&raw mut f).cast()), size_of_val(&f) as u32, senza_aspettare);
                let _ = c.GetData(da, Some((&raw mut t[0]).cast()), 8, senza_aspettare);
                let _ = c.GetData(a, Some((&raw mut t[1]).cast()), 8, senza_aspettare);
                if f.Frequency > 0 && !f.Disjoint.as_bool() && t[0] > 0 && t[1] > t[0] {
                    self.ms = ((t[1] - t[0]) as f64 * 1000. / f.Frequency as f64) as f32;
                }
            }
            let [tutto, da, _] = &self.giri[self.ora];
            c.Begin(tutto);
            c.End(da);
            self.aperto = true;
        }
    }
    fn ferma(&mut self, d3d: &ID3D11Device) {
        if !std::mem::take(&mut self.aperto) {
            return;
        }
        unsafe {
            let Ok(c) = d3d.GetImmediateContext() else { return };
            let [tutto, _, a] = &self.giri[self.ora];
            c.End(a);
            c.End(tutto);
            self.attesi[self.ora] = true;
        }
    }
}
impl Tinta {
    /// Il colore pieno di un guscio colorato.
    fn colore(self) -> Colore {
        Colore::hex(match self {
            Self::Magenta => 0xe0458b,
            Self::Blu => 0x3a6fd8,
            Self::Lilla => 0xc2a5e6,
            Self::Menta => 0xa3d9c8,
            Self::Bianco => 0xf4f6f8,
            _ => 0x323437,
        })
    }
    /// Lo stesso punto di plastica nera, in questo colore: quanta luce prende resta uguale, cambia la tinta.
    fn plastica(self, nero: u32) -> Colore {
        let n = Colore::hex(nero);
        if matches!(self, Self::Nero | Self::Ignota) {
            return n;
        }
        let luce = (((nero >> 8 & 0xff) as f32 - 13.) / 58.).clamp(0., 1.);
        let pieno = self.colore();
        let (fondo, cima) = if self == Self::Bianco { (Colore::hex(0x8f969d), Colore::hex(0xffffff)) } else { (pieno.verso(Colore::hex(0), 0.5), pieno.verso(Colore::hex(0xffffff), 0.16)) };
        fondo.verso(cima, luce.powf(0.55))
    }
}
/// Una lente: quanto è larga la fascia curva lungo il bordo, quanto sposta al massimo ciò che si vede, e
/// quanto separa i colori, come fa un vetro vero.
#[derive(Clone, Copy)]
struct Lente {
    bordo: f32,
    sposta: f32,
    colori: f32,
}
/// Il vetro di barra, comandi e menu, e quello della goccia sotto il dito. Proporzioni misurate su Mystify.
const LENTE: Lente = Lente { bordo: 28., sposta: 27., colori: 0. };
const LENTE_BARRA: Lente = Lente { colori: 0.07, ..LENTE };
const LENTE_GOCCIA: Lente = Lente { bordo: 14., sposta: 10., colori: 0.05 };
/// Il vetro delle gocce che si staccano dai comandi.
const LENTE_LIQUIDO: Lente = Lente { bordo: 15., sposta: 14., colori: 0. };
const LENTE_LINEA: Lente = Lente { bordo: 12., sposta: 6., colori: 0.05 };

/// La mappa della lente. Al bordo ogni punto guarda più in dentro, come in un vetro spesso e bombato: a ridosso del
/// filo l'immagine si specchia, poi si allunga, e verso il centro torna com'è. Non guarda mai fuori dal vetro, quindi
/// ciò che gli sta soltanto vicino non ci compare.
fn lente(l: usize, a: usize, raggio: f32, scala: f32, bordo: f32) -> Vec<[u16; 4]> {
    let fermo = mezzo(0.5);
    let mut v = vec![[fermo, fermo, fermo, mezzo(1.)]; l * a];
    let (cx, cy) = (l as f32 / 2., a as f32 / 2.);
    let smusso = (bordo * scala).min(cx.min(cy) * 0.95);
    let raggio = raggio.min(cx).min(cy);
    for y in 0..a {
        for x in 0..l {
            let (px, py) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let (qx, qy) = (px.abs() - (cx - raggio), py.abs() - (cy - raggio));
            let fuori = (qx.max(0.).powi(2) + qy.max(0.).powi(2)).sqrt();
            let d = raggio - fuori - qx.max(qy).min(0.);
            if d >= smusso {
                continue;
            }
            // Direzione verso il bordo più vicino.
            let (nx, ny) = if fuori > 0. { (qx.max(0.) / fuori * px.signum(), qy.max(0.) / fuori * py.signum()) } else if qx > qy { (px.signum(), 0.) } else { (0., py.signum()) };
            let t = 1. - (d / smusso).clamp(0., 1.);
            let forza = t * t * 0.5;
            v[y * l + x][0] = mezzo(0.5 - nx * forza);
            v[y * l + x][1] = mezzo(0.5 - ny * forza);
        }
    }
    v
}

/// Da 32 a 16 bit in virgola mobile, per i numeri piccoli e positivi che servono qui.
fn mezzo(v: f32) -> u16 {
    if v < 6.2e-5 {
        return (v.max(0.) * 16_777_216.).round() as u16;
    }
    let b = v.to_bits();
    let e = ((b >> 23) & 255) as i32 - 112;
    ((e as u32) << 10 | (b >> 13) & 0x3ff) as u16 + ((b >> 12) & 1) as u16
}


#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn la_lente_guarda_dentro_e_non_fa_strappi() {
        let (l, a) = (200usize, 120usize);
        let v = lente(l, a, 20., 1., LENTE.bordo);
        let n = |h: u16| if h == 0 { 0. } else { f32::from_bits(((u32::from(h >> 10) + 112) << 23) | (u32::from(h & 0x3ff) << 13)) };
        assert!((n(v[60 * l + 100][0]) - 0.5).abs() < 1e-3 && (n(mezzo(0.3)) - 0.3).abs() < 1e-3);
        let guarda = |x: usize| x as f32 + 2. * LENTE.sposta * (n(v[60 * l + x][0]) - 0.5);
        for x in 1..l {
            // Mai fuori dal vetro, e mai un salto: al massimo torna indietro alla velocità con cui si avanza.
            assert!((0. ..l as f32).contains(&guarda(x)) && (guarda(x) - guarda(x - 1)).abs() < 1.1, "{x}: {}", guarda(x));
        }
        // Al bordo si specchia, a metà fascia si allunga, dal centro in poi è com'è.
        assert!(guarda(0) > 20. && guarda(1) < guarda(0) && (guarda(40) - 40.).abs() < 0.1);
    }

}

/// Una foto pronta da disegnare. `luce` dice dove, in una tastiera, la luce dei tasti si vede.
#[derive(Clone)]
struct Foto {
    b: ID2D1Bitmap1,
    luce: Option<[ID2D1Bitmap1; 2]>,
    misure: (f32, f32),
}

/// Legge un'immagine e, se è più alta di `massimo`, la rimpicciolisce subito: colori già moltiplicati.
fn leggi_foto(file: &Path, massimo: u32) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let nome: Vec<u16> = file.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
        let d = wic.CreateDecoderFromFilename(PCWSTR(nome.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let q = d.GetFrame(0)?;
        let c = wic.CreateFormatConverter()?;
        // Le foto dei telefoni sono salvate di lato, con scritto da che parte stanno.
        let mut verso = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default();
        let giro = q.GetMetadataQueryReader().and_then(|m| m.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut verso)).ok().and_then(|()| u16::try_from(&verso).ok());
        let giro = match giro {
            Some(2) => WICBitmapTransformFlipHorizontal,
            Some(3) => WICBitmapTransformRotate180,
            Some(4) => WICBitmapTransformFlipVertical,
            Some(5) => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0),
            Some(6) => WICBitmapTransformRotate90,
            Some(7) => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0),
            Some(8) => WICBitmapTransformRotate270,
            _ => WICBitmapTransformRotate0,
        };
        let dritta = wic.CreateBitmapFlipRotator()?;
        dritta.Initialize(&q, giro)?;
        c.Initialize(&dritta, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let (mut l, mut a) = (0, 0);
        c.GetSize(&mut l, &mut a)?;
        if l == 0 || a == 0 || l > 12_000 || a > 12_000 {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        let (nl, na) = if a > massimo { ((l as f32 * massimo as f32 / a as f32).round().max(1.) as u32, massimo) } else { (l, a) };
        let piccola = wic.CreateBitmapScaler()?;
        piccola.Initialize(&c, nl, na, WICBitmapInterpolationModeFant)?;
        let mut px = vec![0; (nl * na * 4) as usize];
        piccola.CopyPixels(std::ptr::null(), nl * 4, &mut px)?;
        Ok((nl, na, px))
    }
}

/// Quanto è alta al massimo la copia di una foto da sfondo: basta per uno schermo intero, e pesa poco.
pub const ALTA_IMMAGINE: u32 = 1440;

/// Una foto qualunque sotto i testi di Aero. Le luci si comprimono quanto serve perché ogni scritta resti
/// leggibile, anche su una foto bianca; i colori restano vivi. Sedici bit, così nel buio non si vedono gradini.
fn accorda(px: &[u8], scuro: bool) -> Vec<[u16; 4]> {
    // Una curva per ogni livello di luce, calcolata una volta sola.
    let curva: [f32; 256] = std::array::from_fn(|i| {
        let y = i as f32 / 255.;
        if scuro { 0.245 * (1. - (-2.2 * y).exp()) / (1. - (-2.2f32).exp()) } else { 0.86 + 0.14 * y }
    });
    let (forza, tetto) = if scuro { (0.5, 0.36) } else { (0.3, 1.) };
    px.as_chunks::<4>().0.iter().map(|p| {
        // Dove la foto è trasparente si vede il fondo: nero nella finestra scura, bianco in quella chiara.
        let vuoto = if scuro { 0. } else { 1. - f32::from(p[3]) / 255. };
        let c = [p[2], p[1], p[0]].map(|v| f32::from(v) / 255. + vuoto);
        let y = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).min(1.);
        let nuova = curva[(y * 255.) as usize];
        let v = c.map(|v| ((nuova + (v - y) * forza).clamp(0., tetto) * 65535.) as u16);
        [v[0], v[1], v[2], 65535]
    }).collect()
}

/// Copia una foto fra i dati di Aero, dritta e della misura giusta. Restituisce il nome della copia; quelle di
/// prima, che Aero aveva fatto da sé, si tolgono.
pub fn copia_immagine(da: &Path, dentro: &Path) -> std::result::Result<String, String> {
    let (l, a, px) = leggi_foto(da, ALTA_IMMAGINE).map_err(|_| "immagineNo".to_string())?;
    std::fs::create_dir_all(dentro).map_err(|_| "salvataggio".to_string())?;
    let quando = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let nome = format!("sfondo-{quando}.png");
    salva_png(&dentro.join(&nome), l, a, &px).map_err(|_| "salvataggio".to_string())?;
    for f in std::fs::read_dir(dentro).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        if n != nome && n.starts_with("sfondo-") && n.ends_with(".png") {
            let _ = std::fs::remove_file(f.path());
        }
    }
    Ok(nome)
}

/// Toglie il vuoto trasparente attorno: così ogni foto di mouse è alta quanto il mouse.
fn senza_margini((l, a, px): (u32, u32, Vec<u8>)) -> (u32, u32, Vec<u8>) {
    let (mut x0, mut y0, mut x1, mut y1) = (l, a, 0, 0);
    for (i, p) in px.as_chunks::<4>().0.iter().enumerate() {
        if p[3] > 24 {
            let (x, y) = (i as u32 % l, i as u32 / l);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        }
    }
    if x1 <= x0 || y1 <= y0 || (x1 - x0, y1 - y0) == (l, a) {
        return (l, a, px);
    }
    let riga = |y: u32| ((y * l + x0) * 4) as usize..((y * l + x1) * 4) as usize;
    (x1 - x0, y1 - y0, (y0..y1).flat_map(|y| px[riga(y)].iter().copied()).collect())
}

/// Toglie alla foto della Falchion il viola delle luci di chi l'ha scattata: a tastiera spenta è grigia.
fn senza_luci(px: &mut [u8]) {
    for p in px.as_chunks_mut::<4>().0 {
        let g = (0.114 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.299 * f32::from(p[2])).round() as u8;
        (p[0], p[1], p[2]) = (g, g, g);
    }
}

/// Il posto di un tasto nella foto e la sua faccia, dentro la cella `x, y, w, h`: misurati sulla foto, in tasti.
pub const GONNA: [f32; 4] = [0.035, 0.028, 0.018, 0.03];
const FACCIA: [f32; 4] = [0.172, 0.077, 0.162, 0.152];

/// Dove passa la luce nella foto della Falchion. La prima mappa è la luce vera: piena e tutta uguale attorno al tasto
/// e nelle scritte, niente sulla plastica. La seconda dice dove si posa l'alone: ovunque, ma poco sopra i tasti.
fn mappa_luce(l: u32, a: u32, px: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (ox, oy, u) = crate::foto::FALCHION;
    let k = l as f32 / 2592.;
    let (ox, oy, u) = (ox * k, oy * k, u * k);
    // Per ogni punto: quanto è dentro il posto di un tasto e dentro la sua faccia, in punti; sotto zero è fuori.
    let mut posto = vec![-9f32; (l * a) as usize];
    let mut faccia = vec![-9f32; (l * a) as usize];
    let tondo = |r: [f32; 4], q: f32, x: f32, y: f32| {
        let (dx, dy) = ((x - (r[0] + r[2]) / 2.).abs() - (r[2] - r[0]) / 2. + q, (y - (r[1] + r[3]) / 2.).abs() - (r[3] - r[1]) / 2. + q);
        q - dx.max(0.).hypot(dy.max(0.)) - dx.max(dy).min(0.)
    };
    let tasti = crate::luci::tasti();
    for i in 0..=tasti.len() {
        let pezzi: Vec<[f32; 4]> = match tasti.get(i) {
            Some(t) => vec![[t.x, t.y, t.l, 1.]],
            // L'Invio ha il gradino a sinistra.
            None => vec![[13.5, 1., 1.24, 1.], [13.75, 1., 0.99, 2.]],
        };
        for [x, y, w, h] in pezzi {
            let c = [ox + x * u, oy + y * u, ox + (x + w) * u, oy + (y + h) * u];
            let meno = |m: [f32; 4]| [c[0] + m[0] * u, c[1] + m[1] * u, c[2] - m[2] * u, c[3] - m[3] * u];
            let (g, f) = (meno(GONNA), meno(FACCIA));
            for py in (c[1].max(0.) as u32)..(c[3].ceil().min(a as f32) as u32) {
                for qx in (c[0].max(0.) as u32)..(c[2].ceil().min(l as f32) as u32) {
                    let (fx, fy, n) = (qx as f32 + 0.5, py as f32 + 0.5, (py * l + qx) as usize);
                    posto[n] = posto[n].max(tondo(g, 0.1 * u, fx, fy));
                    faccia[n] = faccia[n].max(tondo(f, 0.09 * u, fx, fy));
                }
            }
        }
    }
    let liscio = |da: f32, a: f32, v: f32| { let t = ((v - da) / (a - da)).clamp(0., 1.); t * t * (3. - 2. * t) };
    px.as_chunks::<4>().0.iter().enumerate().map(|(i, p)| {
        let dentro = (posto[i] + 0.5).clamp(0., 1.);
        let f = (faccia[i] + 0.5).clamp(0., 1.);
        let scritta = liscio(0.335, 0.43, f32::from(p[0].max(p[1]).max(p[2])) / 255.);
        // I simboli stampati sul fianco non si accendono: restano grigi in mezzo alla luce.
        let luce = dentro * (1. - f) * (1. - 0.7 * scritta) + f * scritta;
        // La faccia prende un filo di luce sul bordo, che finisce subito.
        let alone = 1. - f * (0.55 + 0.37 * liscio(0., 0.2 * u, faccia[i]));
        ((luce.clamp(0., 1.) * 255.).round() as u8, (alone * 255.).round() as u8)
    }).unzip()
}

impl Tela {
    fn prendi_foto(&mut self, file: &Path, massimo: u32) -> Option<Foto> {
        let k = (file.to_path_buf(), massimo);
        if let Some(f) = self.foto.get(&k) {
            return f.clone();
        }
        let tastiera = file.file_name().is_some_and(|n| n.to_string_lossy().contains("FALCHION"));
        let letta = leggi_foto(file, massimo).ok().map(|f| if tastiera { f } else { senza_margini(f) });
        let f = letta.and_then(|(l, a, mut px)| unsafe {
            if tastiera {
                senza_luci(&mut px);
            }
            let m = D2D_SIZE_U { width: l, height: a };
            let forma = |format, alpha| D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format, alphaMode: alpha }, dpiX: 96., dpiY: 96., ..Default::default() };
            let b = self.d.CreateBitmap(m, Some(px.as_ptr().cast()), l * 4, &forma(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)).ok()?;
            let mappa = |v: &[u8]| self.d.CreateBitmap(m, Some(v.as_ptr().cast()), l, &forma(DXGI_FORMAT_A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)).ok();
            let luce = tastiera.then(|| mappa_luce(l, a, &px)).and_then(|(luce, alone)| Some([mappa(&luce)?, mappa(&alone)?]));
            Some(Foto { b, luce, misure: (l as f32, a as f32) })
        });
        self.foto.insert(k, f.clone());
        f
    }
    /// Quanto è grande una foto; nulla se non si riesce a leggerla.
    pub fn misure_foto(&mut self, file: &Path, massimo: u32) -> Option<(f32, f32)> {
        self.prendi_foto(file, massimo).map(|f| f.misure)
    }
    pub fn foto(&mut self, file: &Path, massimo: u32, r: Rett, opacita: f32) {
        if self.muta {
            return;
        }
        if let Some(f) = self.prendi_foto(file, massimo) {
            unsafe { self.d.DrawBitmap(&f.b, Some(&r.d2d()), opacita, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) };
        }
    }
    /// La luce dei tasti dentro la foto: ciò che `forma` colora si vede solo dove passa davvero. Con `alone` si vede
    /// invece dove la luce si posa dopo essere uscita.
    pub fn luce_foto(&mut self, file: &Path, massimo: u32, r: Rett, alone: bool, forma: impl Fn(&mut Self)) {
        if self.muta {
            return;
        }
        let Some(Foto { luce: Some(m), misure, .. }) = self.prendi_foto(file, massimo) else { return };
        let m = &m[usize::from(alone)];
        let _: Result<()> = (|| unsafe {
            let e = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            let p = D2D1_BRUSH_PROPERTIES { opacity: 1., transform: Matrix3x2 { M11: r.l / misure.0, M12: 0., M21: 0., M22: r.a / misure.1, M31: r.x, M32: r.y } };
            let pennello: ID2D1Brush = self.d.CreateBitmapBrush(m, Some(&e), Some(&p))?.cast()?;
            let strato = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r.d2d(),
                geometricMask: Default::default(),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.,
                opacityBrush: std::mem::ManuallyDrop::new(Some(pennello)),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.d.PushLayer(&strato, None::<&ID2D1Layer>);
            forma(self);
            self.d.PopLayer();
            drop(std::mem::ManuallyDrop::into_inner(strato.opacityBrush));
            Ok(())
        })();
    }

    /// Una forma del mouse riempita con una sfumatura dritta, in millimetri.
    #[allow(clippy::too_many_arguments)]
    fn figura_sfumata(&mut self, k: Chiave, x: f32, y: f32, s: f32, da: (f32, f32), a: (f32, f32), punti: &[(f32, Colore)]) {
        let g = self.geometria(k);
        let _: Result<()> = (|| unsafe {
            let v = self.sfumatura(punti)?;
            let p = self.d.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: punto(da.0, da.1), endPoint: punto(a.0, a.1) }, None, &v)?;
            self.d.SetTransform(&Matrix3x2 { M11: s, M12: 0., M21: 0., M22: s, M31: x, M32: y });
            self.d.FillGeometry(&g, &p, None);
            self.d.SetTransform(&Matrix3x2::identity());
            Ok(())
        })();
    }
    /// Una macchia di luce o d'ombra dentro una forma del mouse, in millimetri.
    #[allow(clippy::too_many_arguments)]
    fn figura_luce(&mut self, k: Chiave, x: f32, y: f32, s: f32, centro: (f32, f32), raggi: (f32, f32), c: Colore) {
        let g = self.geometria(k);
        let _: Result<()> = (|| unsafe {
            let punti: [(f32, Colore); 9] = std::array::from_fn(|i| { let q = 1. - (i as f32 / 8.).powi(2); (i as f32 / 8., c.alfa(q * q)) });
            let v = self.sfumatura(&punti)?;
            let p = self.d.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: punto(centro.0, centro.1), gradientOriginOffset: punto(0., 0.), radiusX: raggi.0, radiusY: raggi.1 }, None, &v)?;
            self.d.SetTransform(&Matrix3x2 { M11: s, M12: 0., M21: 0., M22: s, M31: x, M32: y });
            self.d.FillGeometry(&g, &p, None);
            self.d.SetTransform(&Matrix3x2::identity());
            Ok(())
        })();
    }

    /// I pulsanti premuti, sopra una foto.
    pub fn luci_mouse(&mut self, x: f32, y: f32, s: f32, t: &Tema, luci: [f32; 5], o: f32) {
        for (i, p) in disegno::PARTI.into_iter().enumerate() {
            if luci[i] > 0.004 {
                self.figura(Chiave::Parte(p), x, y, s, Some(t.accento.alfa(luci[i] * o)), None, true);
            }
        }
    }

    /// Il PRO X SUPERLIGHT 2 come si vede dall'alto: plastica nera opaca, luce da in alto a sinistra.
    /// Le forme sono quelle vere in millimetri; nessuna foto, nessun marchio.
    #[allow(clippy::too_many_arguments)]
    pub fn mouse_vero(&mut self, x: f32, y: f32, s: f32, t: &Tema, luci: [f32; 5], opacita: f32, tinta: Tinta, giro: f32) {
        if self.muta {
            return;
        }
        let area = rett(x - 48. * s, y - 12. * s, 96. * s, 154. * s);
        let tema = *t;
        let corpo = |g: &mut Self, x: f32, y: f32| {
            // La plastica ha il colore del mouse; rotella, vano e spia restano scuri in tutti.
            let c = |v: u32| tinta.plastica(v);
            // Le fessure fra i pezzi sono buie in ogni stile: sotto non si vede la pagina.
            for p in [Parte::Sinistro, Parte::Destro, Parte::Rotella] {
                g.figura(Chiave::Parte(p), x, y + 1.1 * s, s, Some(Colore::hex(0x0b0c0d)), Some((Colore::hex(0x0b0c0d), if p == Parte::Rotella { 5. } else { 2.4 })), false);
            }
            // Il corpo: il fianco gira e si scurisce, sul dorso la plastica prende luce.
            g.figura_sfumata(Chiave::Guscio, x, y, s, (-31.5, 0.), (31.5, 0.), &[(0., c(0x111214)), (0.035, c(0x3a3c40)), (0.1, c(0x2b2d30)), (0.3, c(0x323437)), (0.5, c(0x2d2f32)), (0.75, c(0x232527)), (0.93, c(0x1a1b1d)), (0.975, c(0x2a2c2f)), (1., c(0x0d0e0f))]);
            g.figura_sfumata(Chiave::Guscio, x, y, s, (0., 50.), (0., 125.), &[(0., c(0).alfa(0.)), (0.62, c(0).alfa(0.06)), (0.9, c(0).alfa(0.34)), (1., c(0).alfa(0.62))]);
            g.figura_luce(Chiave::Guscio, x, y, s, (-7., 76.), (27., 36.), c(0xffffff).alfa(0.1));
            g.figura_luce(Chiave::Guscio, x, y, s, (-10., 70.), (12., 22.), c(0xffffff).alfa(0.05));
            // Il filo di luce lungo il bordo, più chiaro a sinistra.
            g.figura(Chiave::Guscio, x, y, s, None, Some((c(0xffffff).alfa(0.13), 0.35)), false);
            // I due tasti, un poco sollevati: ombra sotto, piano, spigolo.
            for (p, verso) in [(Parte::Sinistro, -1f32), (Parte::Destro, 1.)] {
                let k = Chiave::Parte(p);
                g.figura(k, x + 0.25 * s, y + 0.55 * s, s, Some(c(0).alfa(0.55)), Some((c(0).alfa(0.6), 0.9)), false);
                let (fuori, dentro) = if verso < 0. { ([0x1c1d20, 0x44474b, 0x3a3c40], [0x33363a, 0x26282b]) } else { ([0x131416, 0x2b2d30, 0x27292c], [0x2b2d30, 0x222426]) };
                g.figura_sfumata(k, x, y, s, (verso * 28.2, 0.), (0., 0.), &[(0., c(fuori[0])), (0.07, c(fuori[1])), (0.2, c(fuori[2])), (0.62, c(dentro[0])), (0.93, c(dentro[1])), (1., c(0x141517))]);
                g.figura_sfumata(k, x, y, s, (0., 0.), (0., 56.), &[(0., c(0).alfa(0.5)), (0.1, c(0xffffff).alfa(0.045)), (0.38, c(0xffffff).alfa(0.015)), (0.8, c(0).alfa(0.05)), (1., c(0).alfa(0.2))]);
                g.figura_luce(k, x, y, s, (verso * 14., 26.), (9., 24.), c(0xffffff).alfa(if verso < 0. { 0.085 } else { 0.05 }));
                g.figura(k, x, y, s, None, Some((c(0xffffff).alfa(0.1), 0.22)), false);
            }
            // I due pulsanti laterali.
            for p in [Parte::Anteriore, Parte::Posteriore] {
                let k = Chiave::Parte(p);
                g.figura(k, x + 0.3 * s, y + 0.3 * s, s, Some(c(0).alfa(0.7)), Some((c(0).alfa(0.5), 0.7)), false);
                g.figura_sfumata(k, x, y, s, (-31.8, 0.), (-27.8, 0.), &[(0., c(0x1b1c1e)), (0.3, c(0x55585d)), (0.6, c(0x3b3d41)), (1., c(0x1c1d1f))]);
                g.figura(k, x, y, s, None, Some((c(0xffffff).alfa(0.14), 0.18)), false);
            }
            // La spia dello stato, spenta.
            let c = Colore::hex;
            g.cerchio(x, y + 65. * s, 0.62 * s, c(0x08090a));
            g.anello_sottile(x, y + 65. * s, 0.62 * s, (0.12 * s).max(0.4), c(0xffffff).alfa(0.16));
        };
        // La rotella gira: si disegna ogni volta, sopra al corpo che resta fermo.
        let rotella = |g: &mut Self| {
            let c = Colore::hex;
            // Il vano della rotella e la rotella: gomma scura che gira verso il fondo.
            g.riempi(rett(x - 5. * s, y + 13.4 * s, 10. * s, 23.2 * s), 5. * s, c(0x050506));
            g.bordo(rett(x - 5. * s, y + 13.4 * s, 10. * s, 23.2 * s), 5. * s, 0.25 * s, c(0xffffff).alfa(0.1));
            let ruota = Chiave::Parte(Parte::Rotella);
            g.figura_sfumata(ruota, x, y, s, (0., 15.2), (0., 34.8), &[(0., c(0x0a0a0b)), (0.2, c(0x2b2c2f)), (0.42, c(0x5a5d62)), (0.5, c(0x63666b)), (0.62, c(0x44464a)), (0.84, c(0x1d1e20)), (1., c(0x070708))]);
            for i in 0..16 {
                // Le scanalature si stringono verso i bordi, come su un cilindro. In su salgono: il dito le spinge lontano.
                let a = (i as f32 - 7. - giro.rem_euclid(1.)) / 7.6 * std::f32::consts::FRAC_PI_2;
                let v = 25. + 9.7 * a.sin();
                let f = a.cos().max(0.);
                g.linea((x - 3.1 * s, y + v * s), (x + 3.1 * s, y + v * s), (0.5 * f * s).max(0.4), c(0).alfa(0.35 + 0.35 * f));
                g.linea((x - 3.1 * s, y + (v + 0.42 * f) * s), (x + 3.1 * s, y + (v + 0.42 * f) * s), (0.18 * s).max(0.3), c(0xffffff).alfa(0.16 * f));
            }
            g.figura_sfumata(ruota, x, y, s, (-3.5, 0.), (3.5, 0.), &[(0., c(0).alfa(0.75)), (0.25, c(0).alfa(0.)), (0.75, c(0).alfa(0.)), (1., c(0).alfa(0.8))]);
        };
        let velo = opacita < 0.996;
        if velo {
            self.velo(area, opacita);
        }
        // L'ombra per terra sta in una scorta sua: sfocata insieme al corpo, riusata non verrebbe identica.
        let ombra = |g: &mut Self, x: f32, y: f32| g.bagliore(4.2 * s, if tema.scuro { 0.75 } else { 0.42 }, |g| g.riempi(rett(x - 26. * s, y + 14. * s, 52. * s, 112. * s), 26. * s, Colore::hex(0)));
        if s < 0.9 {
            // In miniatura i particolari sono più piccoli di un punto: si disegna ogni volta, costa niente.
            ombra(self, x, y);
            corpo(self, x, y);
        } else {
            self.scorta(&[610., s, tinta as u8 as f32], t, area, |g, o| ombra(g, x - o.0, y - o.1));
            self.scorta(&[609., s, tinta as u8 as f32], t, area, |g, o| corpo(g, x - o.0, y - o.1));
        }
        rotella(self);
        self.luci_mouse(x, y, s, t, luci, 0.62);
        if velo {
            self.fine_velo();
        }
    }
    /// G305 e G502 realistici: stessa luce e stessa plastica del SUPERLIGHT, forme loro.
    #[allow(clippy::too_many_arguments)]
    pub fn mouse_altro_vero(&mut self, modello: u8, x: f32, y: f32, s: f32, t: &Tema, luci: [f32; 5], opacita: f32, tinta: Tinta, giro: f32) {
        if self.muta {
            return;
        }
        let area = rett(x - 62. * s, y - 12. * s, 124. * s, 154. * s);
        let (tema, p) = (*t, |i: u8| Chiave::Pezzo(modello, i));
        let largo = if modello == 1 { 36. } else { 34.5 };
        let corpo = |g: &mut Self, x: f32, y: f32| {
            let c = |v: u32| tinta.plastica(v);
            let n = Colore::hex;
            g.figura_sfumata(p(0), x, y, s, (-largo, 0.), (largo * 0.84, 0.), &[(0., c(0x111214)), (0.04, c(0x3a3c40)), (0.12, c(0x2a2c2f)), (0.34, c(0x323437)), (0.55, c(0x2b2d30)), (0.8, c(0x212325)), (0.95, c(0x17181a)), (0.98, c(0x2a2c2f)), (1., c(0x0d0e0f))]);
            g.figura_sfumata(p(0), x, y, s, (0., 50.), (0., 125.), &[(0., n(0).alfa(0.)), (0.6, n(0).alfa(0.06)), (0.9, n(0).alfa(0.32)), (1., n(0).alfa(0.6))]);
            g.figura_luce(p(0), x, y, s, (-7., 84.), (25., 30.), n(0xffffff).alfa(0.1));
            g.figura(p(0), x, y, s, None, Some((n(0xffffff).alfa(0.13), 0.35)), false);
            if modello == 1 {
                // L'ala per il pollice è più bassa, in ombra, e il dorso ha la sua piega lucida.
                g.figura_sfumata(p(9), x, y, s, (-41., 0.), (-26., 0.), &[(0., c(0x2e3033)), (0.45, c(0x1c1d1f)), (1., c(0x0c0d0e))]);
                g.figura(p(9), x, y, s, None, Some((n(0xffffff).alfa(0.1), 0.25)), false);
                g.figura(p(14), x, y, s, None, Some((n(0).alfa(0.6), 1.2)), false);
                g.figura(p(14), x + 0.6 * s, y + 0.5 * s, s, None, Some((n(0xffffff).alfa(0.12), 0.3)), false);
                g.figura_sfumata(p(13), x, y, s, (-30., 50.), (-22., 54.), &[(0., c(0x17181a)), (0.4, c(0x55585d)), (1., c(0x2b2d30))]);
                g.figura(p(13), x, y, s, None, Some((n(0xffffff).alfa(0.16), 0.2)), false);
                g.figura(p(15), x, y, s, None, Some((n(0xffffff).alfa(0.55), 0.7)), false);
            }
            for (i, verso) in [(1u8, -1f32), (2, 1.)] {
                let k = p(i);
                g.figura(k, x + 0.25 * s, y + 0.6 * s, s, Some(n(0).alfa(0.55)), Some((n(0).alfa(0.65), 0.9)), false);
                let (fuori, dentro) = if verso < 0. { ([0x1c1d20, 0x44474b, 0x3a3c40], [0x33363a, 0x26282b]) } else { ([0x131416, 0x2b2d30, 0x27292c], [0x2b2d30, 0x222426]) };
                g.figura_sfumata(k, x, y, s, (verso * 30., 0.), (verso * 5., 0.), &[(0., c(fuori[0])), (0.07, c(fuori[1])), (0.2, c(fuori[2])), (0.62, c(dentro[0])), (0.93, c(dentro[1])), (1., c(0x141517))]);
                g.figura_sfumata(k, x, y, s, (0., 0.), (0., 62.), &[(0., n(0).alfa(0.45)), (0.12, n(0xffffff).alfa(0.045)), (0.4, n(0xffffff).alfa(0.015)), (0.8, n(0).alfa(0.05)), (1., n(0).alfa(0.2))]);
                g.figura_luce(k, x, y, s, (verso * 15., 28.), (9., 24.), n(0xffffff).alfa(if verso < 0. { 0.085 } else { 0.05 }));
                g.figura(k, x, y, s, None, Some((n(0xffffff).alfa(0.1), 0.22)), false);
            }
            // Il canale è lucido: un riflesso netto da un lato solo.
            g.figura_sfumata(p(3), x, y, s, (-5.5, 0.), (5., 0.), &[(0., n(0x2c2e31)), (0.16, n(0x0a0b0c)), (0.7, n(0x060707)), (0.9, n(0x1f2123)), (1., n(0x0a0b0c))]);
            g.figura(p(3), x, y, s, None, Some((n(0xffffff).alfa(0.08), 0.2)), false);
            if modello == 1 {
                g.figura(p(10), x, y, s, Some(n(0x050506)), Some((n(0xffffff).alfa(0.1), 0.2)), false);
            }
            for &i in if modello == 1 { &[5u8, 6, 7, 8, 11, 12][..] } else { &[5, 6, 7, 8] } {
                if modello == 0 && i == 6 {
                    g.figura(p(6), x, y, s, Some(n(0x08090a)), Some((n(0xffffff).alfa(0.18), 0.12)), false);
                    continue;
                }
                let lato = i >= 7;
                g.figura(p(i), x + 0.25 * s, y + 0.35 * s, s, Some(n(0).alfa(0.7)), Some((n(0).alfa(0.5), 0.6)), false);
                let (da, a) = if lato { ((-36., 0.), (-24., 0.)) } else { ((0., 38.), (0., 62.)) };
                let t = |v: u32| if lato { c(v) } else { n(v) };
                g.figura_sfumata(p(i), x, y, s, da, a, &[(0., t(0x1b1c1e)), (0.3, t(0x4a4d52)), (0.6, t(0x35373b)), (1., t(0x1c1d1f))]);
                g.figura(p(i), x, y, s, None, Some((n(0xffffff).alfa(0.15), 0.2)), false);
            }
        };
        let velo = opacita < 0.996;
        if velo {
            self.velo(area, opacita);
        }
        let ombra = |g: &mut Self, x: f32, y: f32| g.bagliore(4.2 * s, if tema.scuro { 0.75 } else { 0.42 }, |g| g.riempi(rett(x - 28. * s, y + 14. * s, 56. * s, 112. * s), 28. * s, Colore::hex(0)));
        if s < 0.9 {
            ombra(self, x, y);
            corpo(self, x, y);
        } else {
            self.scorta(&[612., s, f32::from(modello)], t, area, |g, o| ombra(g, x - o.0, y - o.1));
            self.scorta(&[611., s, f32::from(modello), tinta as u8 as f32], t, area, |g, o| corpo(g, x - o.0, y - o.1));
        }
        // Ferma nella copia la plastica, la rotella si disegna ogni volta: gira.
        self.ruota_vera(modello, x, y, s, giro, false);
        for (i, l) in [(1u8, 0usize), (2, 1), (4, 2), (7, 3), (8, 4)] {
            if luci[l] > 0.004 {
                self.figura(p(i), x, y, s, Some(t.accento.alfa(luci[l] * 0.62)), None, true);
            }
        }
        if velo {
            self.fine_velo();
        }
    }
    /// La rotella di G305 e G502, a che punto del giro è: di gomma scura, o di metallo come nella foto del G502.
    fn ruota_vera(&mut self, modello: u8, x: f32, y: f32, s: f32, giro: f32, metallo: bool) {
        let (n, k) = (Colore::hex, Chiave::Pezzo(modello, 4));
        let tinte = if metallo { [0x3a3936, 0x8f8d86, 0xa9a7a0, 0x94928b, 0x73716a, 0x45433e, 0x1b1a18] } else { [0x0a0a0b, 0x2b2c2f, 0x5a5d62, 0x63666b, 0x44464a, 0x1d1e20, 0x070708] };
        let fermate: Vec<(f32, Colore)> = [0., 0.2, 0.42, 0.5, 0.62, 0.84, 1.].into_iter().zip(tinte.map(n)).collect();
        let (su, giu, cx, meta) = if modello == 1 { (21.6, 41.4, 0.55, 2.9) } else { (13.5, 34.5, 0., 3.5) };
        self.figura_sfumata(k, x, y, s, (0., su), (0., giu), &fermate);
        let (mezzo, raggio) = ((su + giu) / 2., (giu - su) / 2.);
        let righe = if modello == 1 { 7 } else { 15 };
        for i in 0..=righe {
            let a = ((i as f32 + 0.5 - giro.rem_euclid(1.)) / righe as f32 * 2. - 1.) * std::f32::consts::FRAC_PI_2 * 0.94;
            let (v, f) = (mezzo + raggio * 0.97 * a.sin(), a.cos());
            if f < 0.08 || a > 1.5 {
                continue;
            }
            self.linea((x + (cx - meta) * s, y + v * s), (x + (cx + meta) * s, y + v * s), (if modello == 1 { 1.1 } else { 0.5 } * f * s).max(0.4), n(0).alfa(0.35 + 0.35 * f));
        }
        self.figura_sfumata(k, x, y, s, (cx - meta - 0.5, 0.), (cx + meta + 0.5, 0.), &if metallo { [(0., n(0).alfa(0.3)), (0.12, n(0).alfa(0.)), (0.88, n(0).alfa(0.)), (1., n(0).alfa(0.35))] } else { [(0., n(0).alfa(0.75)), (0.25, n(0).alfa(0.)), (0.75, n(0).alfa(0.)), (1., n(0).alfa(0.8))] });
    }

    /// Sopra una foto la rotella non può girare da sé: mentre si scorre ce n'è una disegnata, che poi svanisce.
    pub fn rotella_in_foto(&mut self, modello: Option<u8>, x: f32, y: f32, s: f32, giro: f32, forza: f32) {
        if self.muta || forza <= 0.01 {
            return;
        }
        if modello == Some(1) {
            // Nella foto del G502 c'è anche il cavo: il mouse è più piccolo e più in basso.
            let k = s * FOTO_G502.2;
            self.velo(rett(x, y + 28. * s, 11. * s, 26. * s), forza);
            self.ruota_vera(1, x + FOTO_G502.0 * s - 0.55 * k, y + FOTO_G502.1 * s - 31.5 * k, k, giro, true);
            self.fine_velo();
        } else {
            self.righe_rotella(modello, x, y, s, giro, Colore::hex(0xffffff).alfa(0.5 * forza));
        }
    }
}

/// Come `clamp`, ma se i due limiti si scavalcano per un soffio (un cerchio perfetto) prende il mezzo invece di fermarsi.
pub fn fra(v: f32, a: f32, b: f32) -> f32 {
    if a > b { (a + b) / 2. } else { v.clamp(a, b) }
}

impl Tela {
    fn unisci(&self, a: &ID2D1Geometry, b: &ID2D1Geometry, modo: D2D1_COMBINE_MODE) -> Result<ID2D1Geometry> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            a.CombineWithGeometry(b, modo, None, 0.05, &s)?;
            s.Close()?;
            g.cast()
        }
    }
    fn strato_di(&self, g: &ID2D1Geometry, limiti: Rett, opacita: f32) {
        let strato = D2D1_LAYER_PARAMETERS1 {
            contentBounds: limiti.d2d(),
            geometricMask: std::mem::ManuallyDrop::new(Some(g.clone())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacita.clamp(0., 1.),
            opacityBrush: Default::default(),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe { self.d.PushLayer(&strato, None::<&ID2D1Layer>) };
        drop(std::mem::ManuallyDrop::into_inner(strato.geometricMask));
    }

    /// Due gocce che si staccano, o una sola che corre: vedi `liquido`. È la stessa materia dei comandi, con la stessa
    /// luce sul bordo, che gira attorno a tutte e due finché sono unite. `velina`: il velo che il comando ha sopra. `pieno`: senza vetro, il colore di cui sono fatte.
    pub fn liquido(&mut self, liquido: &crate::liquido::Liquido, t: &Tema, opacita: f32, velina: f32, pieno: Option<Colore>) {
        self.sopra();
        if self.muta || opacita <= 0.004 || liquido.figlia.l < 1. || liquido.figlia.a < 1. {
            return;
        }
        let s = self.scala;
        let c = liquido.campo(s);
        let forte = match (self.tono, t.scuro) { (TONO_CHIARO, true) => 1.3, (_, true) => 1., _ => 1.9 };
        let (corpo, quanto) = match pieno { Some(c) => (c, 1.), None => (self.tinta_vetro(t), self.corpo_vetro(t, V_PULSANTI, self.corpo(t))) };
        const FILO: [(f32, f32); 5] = [(0., 0.4), (0.22, 0.24), (0.5, 0.15), (0.78, 0.26), (1., 0.56)];
        let bassa = (liquido.figlia.a * 0.42).min(18.);
        let smusso = LENTE_LIQUIDO.bordo.min(liquido.figlia.l.min(liquido.figlia.a) * 0.47);
        let punto_di = |q: f32, (nx, ny): (f32, f32), (sx, sy): (f32, f32), dentro: f32| {
            let z = 1. - (dentro / smusso).clamp(0., 1.);
            let f = z * z * 0.5;
            let m = |n: f32, s: f32| mezzo((0.5 - n * f + s / (2. * LENTE_LIQUIDO.sposta)).clamp(0., 1.));
            let sposta = [m(nx, sx), m(ny, sy), mezzo(0.5), mezzo(1.)];
            if q <= 0. {
                return (sposta, [0; 4], [0; 4]);
            }
            // Un punto di filo lungo il bordo: acceso in basso, dove la luce si raccoglie, meno in alto, tenue ai lati.
            let filo = (dentro * s + 0.5).clamp(0., 1.) * ((1. - dentro) * s + 0.5).clamp(0., 1.);
            let su = (ny + 1.) / 2.;
            let k = FILO.windows(2).find(|w| su <= w[1].0).unwrap_or(&FILO[3..5]);
            let acceso = k[0].1 + (k[1].1 - k[0].1) * ((su - k[0].0) / (k[1].0 - k[0].0)).clamp(0., 1.);
            let mut v = [corpo.0[0] * quanto, corpo.0[1] * quanto, corpo.0[2] * quanto, quanto];
            let mut sopra = |c: Colore, a: f32| {
                for (k, v) in v.iter_mut().enumerate() {
                    *v = *v * (1. - a) + if k == 3 { a } else { c.0[k] * a };
                }
            };
            if pieno.is_some() {
                sopra(t.bordo, 0.3 * filo);
            } else {
                sopra(t.testo, velina);
                let sfuma = if ny < 0. { 0.11 * (1. - dentro / 12.).max(0.).powi(2) } else { 0.13 * (1. - dentro / bassa).max(0.).powi(2) } * ny.abs();
                sopra(Colore::hex(0xffffff), (sfuma * forte).min(1.));
                sopra(Colore::hex(0xffffff), (acceso * forte).min(0.95) * filo);
                if !t.scuro {
                    sopra(t.bordo, 0.3 * (1. - (dentro - 0.2).abs() * 2.).clamp(0., 1.));
                }
            }
            (sposta, [mezzo(q); 4], v.map(|x| mezzo(x * q)))
        };
        // L'interno è un colore solo: si calcola una volta e si stende. Il conto vero si fa sul bordo.
        let fondo = punto_di(1., (0., 0.), (0., 0.), 1e3);
        // Fuori dal liquido la maschera è zero: la mappa lì non si guarda.
        let n = c.l * c.a;
        let (mut mappa, mut copre, mut luce) = (vec![fondo.0; n], vec![[0u16; 4]; n], vec![[0u16; 4]; n]);
        let righe = mappa.chunks_mut(c.l).zip(copre.chunks_mut(c.l)).zip(luce.chunks_mut(c.l)).zip(c.pieno.iter().zip(&c.vivo)).enumerate();
        crate::liquido::a_fette(righe, c.bordo(), |(y, (((mappa, copre), luce), (&(da, fino), &(v0, v1))))| {
            copre[da..fino].fill(fondo.1);
            luce[da..fino].fill(fondo.2);
            for x in (v0..da.max(v0).min(v1)).chain(fino.max(v0)..v1.max(fino.max(v0))) {
                let i = y * c.l + x;
                (mappa[x], copre[x], luce[x]) = punto_di(c.copre[i], c.verso[i], c.scansa[i], c.dentro[i]);
            }
        });
        let _: Result<()> = (|| unsafe {
            let misura = D2D_SIZE_U { width: c.l as u32, height: c.a as u32 };
            let foglio = |v: &[[u16; 4]]| self.d.CreateBitmap(misura, Some(v.as_ptr().cast()), (c.l * 8) as u32, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R16G16B16A16_FLOAT, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..self.proprieta(D2D1_BITMAP_OPTIONS_NONE) });
            let area = rett(c.x, c.y, c.l as f32 / s, c.a as f32 / s);
            self.velo(area, opacita);
            if pieno.is_none() {
                // Attraverso il liquido si vede la pagina, piegata ai bordi come nel vetro dei comandi.
                let sotto: ID2D1Image = self.scena.as_ref().unwrap().cast()?;
                let visto = self.gradi(t.scuro, V_PULSANTI).and_then(|g| self.attraverso(&sotto, g));
                self.orlo.SetInput(0, visto.as_ref().unwrap_or(&sotto), true);
                let mut m = [0u8; 24];
                for (b, v) in m.chunks_mut(4).zip([1f32, 0., 0., 1., -c.x, -c.y]) {
                    b.copy_from_slice(&v.to_le_bytes());
                }
                self.sposta.SetValue(D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_3X2, &m)?;
                self.sposta.SetInput(0, &self.orlo.GetOutput()?, true);
                self.lente.SetInput(0, &self.sposta.GetOutput()?, true);
                self.lente.SetInput(1, &foglio(&mappa)?, true);
                self.lente.SetValue(D2D1_DISPLACEMENTMAP_PROP_SCALE.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &(2. * LENTE_LIQUIDO.sposta * s).to_le_bytes())?;
                // Ciò che si vede attraverso resta dentro il liquido: la maschera è la stessa forma, pixel per pixel.
                let ritaglio = self.d.CreateEffect(&CLSID_D2D1AlphaMask)?;
                ritaglio.SetInput(0, &self.lente.GetOutput()?, true);
                ritaglio.SetInput(1, &foglio(&copre)?, true);
                self.d.DrawImage(&ritaglio.GetOutput()?, Some(&punto(c.x, c.y)), Some(&rett(0., 0., area.l, area.a).d2d()), D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
            }
            ID2D1DeviceContext::DrawBitmap(&self.d, &foglio(&luce)?, Some(&area.d2d()), 1., D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            self.fine_velo();
            Ok(())
        })();
    }
}

/// Un angolo in tre curve, in raggi dal vertice: il primo numero lungo il lato di arrivo, il secondo lungo quello
/// di partenza. `t` va da 0, un arco di cerchio, a 1, la curvatura continua di iOS che comincia un raggio e mezzo
/// prima. In mezzo le due si mescolano, così un riquadro che si stringe non cambia angolo di colpo.
fn curva_angolo(t: f32) -> [(f32, f32); 10] {
    const PIENO: [(f32, f32); 10] = [(1.528665, 0.), (1.088493, 0.), (0.868407, 0.), (0.631494, 0.074911), (0.372824, 0.16906), (0.16906, 0.372824), (0.074911, 0.631494), (0., 0.868407), (0., 1.088493), (0., 1.528665)];
    // Lo stesso arco di un quarto di cerchio, diviso negli stessi tre pezzi.
    let punto = |g: f32| (1. - g.sin(), 1. - g.cos());
    let verso = |g: f32| (-g.cos(), g.sin());
    let (g1, g2) = (0.377_f32, std::f32::consts::FRAC_PI_2 - 0.377);
    let mut cerchio = [(0., 0.); 10];
    for (i, (a, b)) in [(0., g1), (g1, g2), (g2, std::f32::consts::FRAC_PI_2)].into_iter().enumerate() {
        let h = 4. / 3. * ((b - a) / 4.).tan();
        let (p, q, u, v) = (punto(a), punto(b), verso(a), verso(b));
        cerchio[i * 3] = p;
        cerchio[i * 3 + 1] = (p.0 + u.0 * h, p.1 + u.1 * h);
        cerchio[i * 3 + 2] = (q.0 - v.0 * h, q.1 - v.1 * h);
        cerchio[i * 3 + 3] = q;
    }
    let t = t.clamp(0., 1.);
    std::array::from_fn(|i| (cerchio[i].0 + (PIENO[i].0 - cerchio[i].0) * t, cerchio[i].1 + (PIENO[i].1 - cerchio[i].1) * t))
}

#[cfg(test)]
mod prove_angoli {
    use super::*;
    #[test]
    fn l_angolo_passa_dal_cerchio_alla_curva_continua_senza_salti() {
        let c = curva_angolo(0.);
        for i in 0..3 {
            for j in 0..=10 {
                let (t, u) = (j as f32 / 10., 1. - j as f32 / 10.);
                let q = |f: fn((f32, f32)) -> f32| u * u * u * f(c[i * 3]) + 3. * u * u * t * f(c[i * 3 + 1]) + 3. * u * t * t * f(c[i * 3 + 2]) + t * t * t * f(c[i * 3 + 3]);
                let d = (1. - q(|p| p.0)).hypot(1. - q(|p| p.1));
                assert!((d - 1.).abs() < 0.002, "non è un cerchio: {d}");
            }
        }
        assert_eq!(curva_angolo(1.)[0], (1.528665, 0.));
        // Simmetrico, e un passo piccolo sposta poco.
        for t in [0., 0.3, 0.7, 1.] {
            let (a, b) = (curva_angolo(t), curva_angolo((t + 0.01).min(1.)));
            for i in 0..10 {
                assert!((a[i].0 - a[9 - i].1).abs() < 0.002);
                assert!((a[i].0 - b[i].0).abs() < 0.01);
            }
        }
    }
}
