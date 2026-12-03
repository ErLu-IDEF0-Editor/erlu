//! Parent-side ICOM numbering and connectivity of model arrows.
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

/// All ordinary attachments to this block, ordered along each side by their
/// actual position. Coincident attachments have stable IDs as a print tie-break.
pub fn attachments(sheet: &Diagram, block: Id) -> Vec<(Port, f64, Id)> {
    let mut list = Vec::new();
    for a in sheet.arrows.values().filter(|a| a.call_ref.is_none()) {
        for ep in [&a.from, &a.to] {
            if let Anchor::Block { id, port, t } = ep.anchor
                && id == block
            {
                list.push((port, t, a.id));
            }
        }
    }
    list.sort_by(|a, b| {
        (a.0 as u8)
            .cmp(&(b.0 as u8))
            .then_with(|| a.1.total_cmp(&b.1))
            .then(a.2.cmp(&b.2))
    });
    list
}

pub fn codes(doc: &Document, sheet: &Diagram) -> BTreeMap<(Id, u8), String> {
    let mut result = BTreeMap::new();
    let Some(block) = sheet.parent_block else {
        return result;
    };
    let Some(parent) = doc.diagram_of(block) else {
        return result;
    };
    let mut counts = [0; 4];
    for (port, _, id) in attachments(&doc.diagrams[&parent], block) {
        counts[port as usize] += 1;
        let prefix = match port {
            Port::Input => "I",
            Port::Control => "C",
            Port::Output => "O",
            Port::Mechanism => "M",
        };
        result.insert(
            (id, port as u8),
            format!("{prefix}{}", counts[port as usize]),
        );
    }
    result
}

/// Candidate remote ends of an upward tunnel. The skipped level is real:
/// immediate parent connections already have the ordinary interface encoding.
pub fn tunnel_targets(doc: &Document, sheet: Id, a: &Arrow) -> Vec<(Id, Id)> {
    let incoming = matches!(a.from.anchor, Anchor::Boundary { .. }) && a.from.tunneled;
    let outgoing = matches!(a.to.anchor, Anchor::Boundary { .. }) && a.to.tunneled;
    if incoming == outgoing || a.interface.is_some() || a.call_ref.is_some() {
        return Vec::new();
    }
    let mut result = Vec::new();
    let mut at = sheet;
    let mut visited = BTreeSet::new();
    while visited.insert(at) {
        let Some(block) = doc.diagrams.get(&at).and_then(|d| d.parent_block) else {
            break;
        };
        let Some(parent) = doc.diagram_of(block) else {
            break;
        };
        if at != sheet {
            for p in doc.diagrams[&parent]
                .arrows
                .values()
                .filter(|p| p.call_ref.is_none())
            {
                let ep = if incoming { &p.to } else { &p.from };
                if ep.tunneled && matches!(ep.anchor,Anchor::Block{id,..} if id==block) {
                    result.push((parent, p.id));
                }
            }
        }
        at = parent;
    }
    result
}

/// Undirected traversal for navigation in either direction. Junction IDs are
/// intermediate graph vertices; boxes and names never join independent flows.
pub fn trace(doc: &Document, seed: Id) -> BTreeMap<Id, BTreeSet<Id>> {
    let mut edges = BTreeMap::<Id, Vec<Id>>::new();
    let mut sheets = BTreeMap::new();
    let mut link = |x, y| {
        edges.entry(x).or_default().push(y);
        edges.entry(y).or_default().push(x);
    };
    for d in doc.diagrams.values().filter(|d| d.supplement.is_none()) {
        let parent = d
            .parent_block
            .and_then(|b| doc.diagram_of(b))
            .and_then(|id| doc.diagrams.get(&id));
        for a in d.arrows.values().filter(|a| a.call_ref.is_none()) {
            sheets.insert(a.id, d.id);
            for ep in [&a.from, &a.to] {
                if let Anchor::Junction { id } = ep.anchor {
                    link(a.id, id)
                }
            }
            if let Some(i) = &a.interface
                && let Some(p) = parent.and_then(|sheet| sheet.arrows.get(&i.parent_arrow))
                && p.call_ref.is_none()
            {
                let (boundary, attachment) = if i.port == Port::Output {
                    (&a.to, &p.from)
                } else {
                    (&a.from, &p.to)
                };
                if matches!(boundary.anchor, Anchor::Boundary { .. })
                    && matches!(attachment.anchor, Anchor::Block {id,port,..} if Some(id)==d.parent_block && port==i.port)
                {
                    link(a.id, i.parent_arrow);
                }
            }
            if let Some(id) = a.tunnel_parent
                && tunnel_targets(doc, d.id, a)
                    .iter()
                    .any(|&(_, target)| target == id)
            {
                link(a.id, id)
            }
        }
    }
    let mut result = BTreeMap::<Id, BTreeSet<Id>>::new();
    let mut seen = BTreeSet::new();
    let mut pending = vec![seed];
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Some(sheet) = sheets.get(&id) {
            result.entry(*sheet).or_default().insert(id);
        }
        if let Some(next) = edges.get(&id) {
            pending.extend(next);
        }
    }
    result
}
