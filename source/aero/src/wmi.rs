//! Chiamare un metodo WMI per nome. I parametri si leggono dalla classe: schede diverse ne chiedono di diversi.

use std::collections::BTreeMap;
use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VT_EMPTY, VT_NULL};
use windows::Win32::System::Wmi::*;
use windows::core::{BSTR, HSTRING, PCWSTR};

#[derive(Clone, Debug, PartialEq)]
pub enum Valore {
    Numero(u32),
    Testo(String),
}
pub type Valori = BTreeMap<String, Valore>;

pub struct Classe {
    servizi: IWbemServices,
    nome: String,
    classe: IWbemClassObject,
    /// L'oggetto su cui chiamare. I metodi che non ne hanno bisogno usano il nome della classe.
    percorso: BSTR,
}

fn errore(e: windows::core::Error) -> String {
    format!("{:#010x} {}", e.code().0, e.message())
}

impl Classe {
    pub fn apri(spazio: &str, nome: &str) -> Result<Self, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let cerca: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).map_err(errore)?;
            let vuoto = BSTR::new();
            let servizi = cerca.ConnectServer(&BSTR::from(spazio), &vuoto, &vuoto, &vuoto, 0, &vuoto, None).map_err(errore)?;
            CoSetProxyBlanket(&servizi, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).map_err(errore)?;
            let mut classe = None;
            servizi.GetObject(&BSTR::from(nome), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut classe), None).map_err(errore)?;
            let classe = classe.ok_or("classe")?;
            let mut percorso = BSTR::from(nome);
            if let Ok(tutti) = servizi.CreateInstanceEnum(&BSTR::from(nome), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None) {
                let (mut uno, mut n) = ([None], 0u32);
                let _ = tutti.Next(5000, &mut uno, &mut n);
                if let Some(Valore::Testo(p)) = uno[0].as_ref().and_then(|o| prendi(o, "__RELPATH")) {
                    percorso = BSTR::from(p);
                }
            }
            Ok(Self { servizi, nome: nome.into(), classe, percorso })
        }
    }
    /// I nomi dei parametri che il metodo vuole, come li dichiara questa scheda.
    pub fn parametri(&self, metodo: &str) -> Result<Vec<String>, String> {
        unsafe {
            let Some(dentro) = self.entrata(metodo)? else { return Ok(vec![]) };
            dentro.BeginEnumeration(WBEM_FLAG_NONSYSTEM_ONLY.0).map_err(errore)?;
            let mut v = vec![];
            loop {
                let mut nome = BSTR::new();
                if dentro.Next(0, &mut nome, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()).is_err() || nome.is_empty() {
                    break;
                }
                v.push(nome.to_string());
            }
            let _ = dentro.EndEnumeration();
            Ok(v)
        }
    }
    unsafe fn entrata(&self, metodo: &str) -> Result<Option<IWbemClassObject>, String> {
        let (mut dentro, mut fuori) = (None, None);
        unsafe { self.classe.GetMethod(&HSTRING::from(metodo), 0, &mut dentro, &mut fuori) }.map_err(errore)?;
        Ok(dentro)
    }
    pub fn chiama(&self, metodo: &str, parti: &[(&str, Valore)]) -> Result<Valori, String> {
        unsafe {
            let dentro = match self.entrata(metodo)? {
                Some(c) => {
                    let o = c.SpawnInstance(0).map_err(errore)?;
                    for (n, v) in parti {
                        // Un intero di un byte o di quattro: WMI lo porta da sé alla misura del parametro.
                        let v = match v {
                            Valore::Numero(n) => VARIANT::from(*n as i32),
                            Valore::Testo(t) => VARIANT::from(t.as_str()),
                        };
                        o.Put(&HSTRING::from(*n), 0, &v, 0).map_err(errore)?;
                    }
                    Some(o)
                }
                None => None,
            };
            let mut fuori = None;
            self.servizi.ExecMethod(&self.percorso, &BSTR::from(metodo), WBEM_GENERIC_FLAG_TYPE(0), None, dentro.as_ref(), Some(&mut fuori), None).map_err(errore)?;
            let fuori = fuori.ok_or_else(|| format!("{}: nessuna risposta", self.nome))?;
            let mut v = Valori::new();
            fuori.BeginEnumeration(WBEM_FLAG_NONSYSTEM_ONLY.0).map_err(errore)?;
            loop {
                let (mut nome, mut x) = (BSTR::new(), VARIANT::default());
                if fuori.Next(0, &mut nome, &mut x, std::ptr::null_mut(), std::ptr::null_mut()).is_err() || nome.is_empty() {
                    break;
                }
                if let Some(x) = valore(&x) {
                    v.insert(nome.to_string(), x);
                }
            }
            let _ = fuori.EndEnumeration();
            Ok(v)
        }
    }
}

fn valore(v: &VARIANT) -> Option<Valore> {
    match v.vt() {
        VT_EMPTY | VT_NULL => None,
        VT_BSTR => BSTR::try_from(v).ok().map(|b| Valore::Testo(b.to_string())),
        // Un intero senza segno arriva come intero col segno: i bit sono gli stessi.
        _ => i32::try_from(v).ok().map(|n| Valore::Numero(n as u32)).or_else(|| u32::try_from(v).ok().map(Valore::Numero)),
    }
}
unsafe fn prendi(o: &IWbemClassObject, nome: &str) -> Option<Valore> {
    let mut v = VARIANT::default();
    unsafe { o.Get(&HSTRING::from(nome), 0, &mut v, None, None) }.ok()?;
    valore(&v)
}

#[cfg(test)]
mod prove {
    use super::*;
    /// Un metodo di Windows che legge soltanto: numeri e testi vanno e tornano, e i parametri si scoprono.
    #[test]
    fn un_metodo_di_windows_risponde() {
        let c = Classe::apri(r"root\cimv2", "StdRegProv").unwrap();
        let mut p = c.parametri("GetStringValue").unwrap();
        p.sort();
        assert_eq!(p, ["hDefKey", "sSubKeyName", "sValueName"]);
        let chiave = |nome: &str| [("hDefKey", Valore::Numero(0x8000_0002)), ("sSubKeyName", Valore::Testo(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion".into())), ("sValueName", Valore::Testo(nome.into()))];
        let r = c.chiama("GetStringValue", &chiave("SystemRoot")).unwrap();
        assert_eq!(r["ReturnValue"], Valore::Numero(0));
        assert!(matches!(&r["sValue"], Valore::Testo(t) if t.to_lowercase().contains("windows")), "{r:?}");
        assert_ne!(c.chiama("GetStringValue", &chiave("Aero che non c'è")).unwrap()["ReturnValue"], Valore::Numero(0));
        assert!(c.parametri("NonEsiste").is_err() && Classe::apri(r"root\cimv2", "Aero_NonEsiste").is_err());
    }
}
