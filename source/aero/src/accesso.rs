//! I nodi disegnati diventano l'albero letto da Assistente vocale e dagli altri lettori.

use crate::ui::{Azione, Evento, Id, Nodo, Ruolo, Stato};
use accesskit::{Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use std::sync::mpsc::Sender;

const RADICE: NodeId = NodeId(1);

fn nodo(n: &Nodo, scala: f64) -> Node {
    let mut a = Node::new(match n.ruolo {
        Ruolo::Pulsante | Ruolo::Zona => Role::Button,
        Ruolo::Scheda => Role::Tab,
        Ruolo::Cursore => Role::Slider,
        Ruolo::Radio => Role::RadioButton,
        Ruolo::Interruttore => Role::Switch,
        Ruolo::Voce => Role::MenuItem,
        Ruolo::Campo => Role::TextInput,
        Ruolo::Testo => Role::Label,
        Ruolo::Titolo => Role::Heading,
        Ruolo::Stato => Role::Status,
        Ruolo::Immagine => Role::Image,
        Ruolo::Finestra => Role::Dialog,
    });
    let r = n.r;
    a.set_bounds(Rect { x0: f64::from(r.x) * scala, y0: f64::from(r.y) * scala, x1: f64::from(r.destra()) * scala, y1: f64::from(r.basso()) * scala });
    if matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato) { a.set_value(n.nome.clone()) } else { a.set_label(n.nome.clone()) }
    if n.ruolo == Ruolo::Stato {
        a.set_live(accesskit::Live::Polite);
    }
    if let Some(v) = &n.valore {
        a.set_value(v.clone());
    }
    if let Some((v, min, max)) = n.numero {
        a.set_numeric_value(v);
        a.set_min_numeric_value(min);
        a.set_max_numeric_value(max);
    }
    if let Some(s) = n.scelto {
        match n.ruolo {
            Ruolo::Radio | Ruolo::Interruttore => a.set_toggled(if s { Toggled::True } else { Toggled::False }),
            _ => a.set_selected(s),
        }
    }
    if let Some(e) = n.aperto {
        a.set_expanded(e);
    }
    if n.spento {
        a.set_disabled();
    } else if !matches!(n.ruolo, Ruolo::Testo | Ruolo::Titolo | Ruolo::Stato | Ruolo::Immagine | Ruolo::Finestra) {
        a.add_action(Action::Focus);
        match n.ruolo {
            Ruolo::Cursore => {
                a.add_action(Action::SetValue);
                a.add_action(Action::Increment);
                a.add_action(Action::Decrement);
            }
            Ruolo::Campo => a.add_action(Action::SetValue),
            _ => a.add_action(Action::Click),
        }
        // Chi apre un menu per i lettori di schermo si espande, non si preme: senza queste due non si aprirebbe mai.
        if n.aperto.is_some() {
            a.add_action(Action::Expand);
            a.add_action(Action::Collapse);
        }
    }
    a
}

pub fn albero(s: &Stato, scala: f32) -> TreeUpdate {
    let minimo = if s.modale { 2 } else { 0 };
    let mut nodi = Vec::new();
    let mut figli = Vec::new();
    for n in s.nodi.iter().filter(|n| n.strato >= minimo && n.ruolo != Ruolo::Zona && !n.nome.is_empty()) {
        let k = NodeId(n.id | 2);
        if figli.contains(&k) {
            continue;
        }
        figli.push(k);
        nodi.push((k, nodo(n, scala.into())));
    }
    let mut r = Node::new(Role::Window);
    r.set_label("Aero");
    let fuoco = s.fuoco.map(|f| NodeId(f | 2)).filter(|f| figli.contains(f)).unwrap_or(RADICE);
    r.set_children(figli);
    nodi.push((RADICE, r));
    TreeUpdate { nodes: nodi, tree: Some(TreeInfo::new(RADICE)), tree_id: TreeId::ROOT, focus: fuoco }
}

pub struct Primo(pub Option<TreeUpdate>);
impl ActivationHandler for Primo {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.take()
    }
}

/// Le richieste arrivano da un altro thread: si mettono in coda e si sveglia la finestra.
pub struct Mani(pub Sender<(Id, Azione)>, pub Box<dyn Fn() + Send>);
impl ActionHandler for Mani {
    fn do_action(&mut self, r: ActionRequest) {
        let a = match (r.action, r.data) {
            (Action::Click | Action::Expand | Action::Collapse, _) => Azione::Clic,
            (Action::Focus, _) => Azione::Fuoco,
            (Action::Increment, _) => Azione::Piu,
            (Action::Decrement, _) => Azione::Meno,
            (Action::SetValue, Some(ActionData::NumericValue(v))) => Azione::Imposta(v),
            (Action::SetValue, Some(ActionData::Value(v))) => Azione::Testo(v.into()),
            _ => return,
        };
        let _ = self.0.send((r.target_node.0, a));
        (self.1)();
    }
}
/// Dal nodo dell'albero all'elemento disegnato.
pub fn evento(s: &Stato, k: u64, a: Azione) -> Option<Evento> {
    s.nodi.iter().find(|n| n.id | 2 == k).map(|n| Evento::Azione(n.id, a))
}

#[cfg(test)]
mod prove {
    use super::*;
    use accesskit::NodeId;
    /// Un menu si apre anche da un lettore di schermo: il comando dice che si può espandere, e la richiesta arriva come un clic.
    #[test]
    fn un_menu_si_apre_dal_lettore_di_schermo() {
        let n = Nodo { id: 40, r: crate::gfx::rett(0., 0., 10., 10.), ruolo: Ruolo::Pulsante, nome: "Cerca".into(), valore: None, numero: None, scelto: None, aperto: Some(false), spento: false, strato: 0, tagliato: false };
        let a = nodo(&n, 1.);
        assert!(a.supports_action(Action::Expand) && a.supports_action(Action::Collapse));
        assert!(!nodo(&Nodo { aperto: None, ..n.clone() }, 1.).supports_action(Action::Expand));
        assert!(!nodo(&Nodo { spento: true, ..n }, 1.).supports_action(Action::Expand));
        let (da, a) = std::sync::mpsc::channel();
        let mut m = Mani(da, Box::new(|| {}));
        for azione in [Action::Click, Action::Expand, Action::Collapse] {
            m.do_action(ActionRequest { action: azione, target_tree: TreeId::ROOT, target_node: NodeId(42), data: None });
            assert_eq!(a.try_recv(), Ok((42, Azione::Clic)));
        }
    }
}
