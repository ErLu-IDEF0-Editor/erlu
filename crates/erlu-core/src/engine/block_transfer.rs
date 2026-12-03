//! Reparent a function one hierarchy edge at a time. Keep existing segments
//! wherever possible and bridge each crossed sheet with an ordinary interface.
use super::*;

fn invalid(message: impl Into<String>) -> Error {
    error("block_transfer", message)
}

fn path(doc: &Document, mut sheet: Id) -> Vec<Id> {
    let mut path = vec![sheet];
    while let Some(parent) = doc.diagrams[&sheet]
        .parent_block
        .and_then(|b| doc.diagram_of(b))
    {
        path.push(parent);
        sheet = parent;
    }
    path
}

fn block_end(ep: &Endpoint, block: Id) -> bool {
    matches!(ep.anchor,Anchor::Block{id,..} if id==block)
}
fn end(a: &mut Arrow, from: bool) -> &mut Endpoint {
    if from { &mut a.from } else { &mut a.to }
}

fn free_position(sheet: &Diagram, block: Id, port: Port) -> f64 {
    let mut used = vec![0., 1.];
    used.extend(
        icom::attachments(sheet, block)
            .into_iter()
            .filter(|(p, _, _)| *p == port)
            .map(|(_, t, _)| t),
    );
    used.sort_by(f64::total_cmp);
    let gap = used
        .windows(2)
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
        .unwrap();
    (gap[0] + gap[1]) / 2.
}

// Try the old position first, then the nearest clear position beside an existing box.
fn place(doc: &Document, dest: Id, moved: &Block) -> Option<Point> {
    let (lo, hi) = doc.content();
    let mut xs = vec![moved.pos.x, lo.x, hi.x - moved.size.x];
    let mut ys = vec![moved.pos.y, lo.y, hi.y - moved.size.y];
    let neighbours = &doc.diagrams[&dest].blocks;
    for b in neighbours.values() {
        xs.extend([b.pos.x - moved.size.x - 3., b.corner().x + 3.]);
        ys.extend([b.pos.y - moved.size.y - 3., b.corner().y + 3.]);
    }
    let points = xs
        .iter()
        .flat_map(|&x| ys.iter().map(move |&y| Point::new(x, y)))
        .filter(|p| {
            let corner = *p + moved.size;
            p.x >= lo.x
                && p.y >= lo.y
                && corner.x <= hi.x
                && corner.y <= hi.y
                && neighbours.values().all(|b| {
                    corner.x <= b.pos.x
                        || corner.y <= b.pos.y
                        || p.x >= b.corner().x
                        || p.y >= b.corner().y
                })
        });
    points.min_by(|a, b| a.distance(moved.pos).total_cmp(&b.distance(moved.pos)))
}

fn describe(doc: &Document) -> BTreeMap<Id, Value> {
    let mut rows = BTreeMap::new();
    for d in doc.diagrams.values().filter(|d| d.supplement.is_none()) {
        let codes = icom::codes(doc, d);
        for a in d.arrows.values() {
            let code = a
                .interface
                .as_ref()
                .and_then(|i| codes.get(&(i.parent_arrow, i.port as u8)));
            rows.insert(a.id,json!({
                "sheet":d.id, "node":doc.node(d.id), "label":a.label,
                "from":a.from, "to":a.to, "interface":a.interface, "icom":code,
                "tunnel_parent":a.tunnel_parent, "call":a.call_ref, "label_source":a.label_source
            }));
        }
    }
    rows
}

impl Engine {
    pub fn preview_transfer(&self, block: Id, destination: Id) -> Result<Value> {
        self.clone().transfer(block, destination)
    }
    pub(super) fn transfer(&mut self, block: Id, dest: Id) -> Result<Value> {
        let source = self.object_diagram(block)?;
        let b = self
            .document
            .block(block)
            .ok_or_else(|| invalid("Select a function"))?;
        let child = b.child;
        let number = b.number.clone();
        let target = self
            .document
            .diagrams
            .get(&dest)
            .ok_or_else(|| invalid("Unknown destination sheet"))?;
        if source == dest
            || source == self.document.root
            || dest == self.document.root
            || target.supplement.is_some()
            || self.document.diagrams[&source].supplement.is_some()
        {
            return Err(invalid("Select two distinct decomposition diagrams"));
        }
        if target.blocks.len() >= 9 {
            return Err(invalid("Destination already has nine functions"));
        }
        let position = place(&self.document, dest, b).ok_or_else(|| {
            invalid("No clear space on the destination sheet for this block at its current size")
        })?;
        let up = path(&self.document, source);
        let down = path(&self.document, dest);
        if child.is_some_and(|c| down.contains(&c)) {
            return Err(invalid(
                "A function cannot be moved into its own decomposition",
            ));
        }
        let common = *up
            .iter()
            .find(|id| down.contains(id))
            .ok_or_else(|| invalid("No common ancestor"))?;
        let original_numbers: BTreeMap<_, _> = self
            .document
            .diagrams
            .values()
            .flat_map(|d| d.blocks.values().map(|b| (b.id, b.number.clone())))
            .collect();
        let before = describe(&self.document);
        let old_issues = validation::validate(&self.document);
        let mut at = source;
        while at != common {
            let owner = self.document.diagrams[&at].parent_block.unwrap();
            let next = self.object_diagram(owner)?;
            self.transfer_step(block, at, next, owner, false)?;
            at = next;
        }
        let split = down.iter().position(|id| *id == common).unwrap();
        for next in down[..split].iter().rev().copied() {
            let owner = self.document.diagrams[&next].parent_block.unwrap();
            self.transfer_step(block, at, next, owner, true)?;
            at = next;
        }
        // Append after the existing functions; retain sibling order on both sheets.
        self.block_mut(block)?.pos = position;
        self.block_mut(block)?.number = "~".into();
        for sheet in [source, dest] {
            let prefix = self.document.node(sheet);
            let prefix = if prefix == "A0" { "A" } else { &prefix };
            let mut siblings: Vec<_> = self.document.diagrams[&sheet]
                .blocks
                .values()
                .map(|b| (b.number.clone(), b.id))
                .collect();
            siblings.sort();
            for (index, (old, id)) in siblings.into_iter().enumerate() {
                let next = format!("{prefix}{}", index + 1);
                if old != next {
                    self.block_mut(id)?.number = next;
                    self.renumber_children(id)?;
                }
            }
        }
        // Update cached call captions only for targets whose node number changed.
        let mut call_updates = Vec::new();
        for diagram in self.document.diagrams.values() {
            for a in diagram.arrows.values() {
                if let Some(id) = a.call_ref
                    && let Some(target) = diagram.blocks.get(&id)
                    && original_numbers.get(&id) != Some(&target.number)
                {
                    call_updates.push((a.id, format!("{} {}", target.number, target.title)));
                }
            }
        }
        for (id, label) in call_updates {
            self.arrow_mut(id)?.label = label;
        }
        validate_structure(&self.document)?;
        let after = describe(&self.document);
        let ids: BTreeSet<_> = before.keys().chain(after.keys()).copied().collect();
        let changes: Vec<_> = ids
            .into_iter()
            .filter(|id| before.get(id) != after.get(id))
            .map(|id| json!({"arrow":id,"before":before.get(&id),"after":after.get(&id)}))
            .collect();
        let warnings: Vec<_> = validation::validate(&self.document)
            .into_iter()
            .filter(|d| {
                !old_issues.iter().any(|o| {
                    o.code == d.code
                        && o.object == d.object
                        && o.diagram == d.diagram
                        && o.message == d.message
                })
            })
            .collect();
        Ok(
            json!({"block":block,"source":source,"destination":dest,"position":position,"old_number":number,"new_number":self.document.block(block).unwrap().number,"changes":changes,"diagnostics":warnings}),
        )
    }

    fn transfer_step(&mut self, block: Id, src: Id, dst: Id, owner: Id, down: bool) -> Result<()> {
        let arrows: Vec<_> = self.document.diagrams[&src]
            .arrows
            .values()
            .filter(|a| {
                a.call_ref == Some(block) || block_end(&a.from, block) || block_end(&a.to, block)
            })
            .cloned()
            .collect();
        for a in &arrows {
            if a.call_ref.is_some() {
                return Err(invalid(format!(
                    "Arrow #{} is a local call. Its caller and target must remain on the same sheet.",
                    a.id
                )));
            }
        }
        let b = self.diagram_mut(src)?.blocks.remove(&block).unwrap();
        let child = b.child;
        self.diagram_mut(dst)?.blocks.insert(block, b);
        for a in arrows {
            let from = block_end(&a.from, block);
            let attached = if from { &a.from } else { &a.to };
            let other = if from { &a.to } else { &a.from };
            let Anchor::Block { port, .. } = attached.anchor else {
                unreachable!()
            };
            let parent_id;
            if block_end(other, block)
                || (!down
                    && matches!(other.anchor, Anchor::Boundary { .. })
                    && a.interface.is_none())
            {
                self.diagram_mut(src)?.arrows.remove(&a.id);
                self.diagram_mut(dst)?.arrows.insert(a.id, a.clone());
                parent_id = a.id;
            } else if !down
                && a.interface.is_some()
                && matches!(other.anchor, Anchor::Boundary { .. })
            {
                let parent = a.interface.as_ref().unwrap().parent_arrow;
                if self.document.diagrams[&src].arrows.values().any(|v| {
                    v.id != a.id
                        && v.interface
                            .as_ref()
                            .is_some_and(|i| i.parent_arrow == parent)
                }) {
                    return Err(invalid(format!(
                        "Parent arrow #{parent} also supplies another child interface; separate its branches first"
                    )));
                }
                let p = self.arrow_mut(parent)?;
                if !block_end(end(p, from), owner) {
                    return Err(invalid(format!(
                        "Arrow #{} has an inconsistent parent interface",
                        a.id
                    )));
                }
                *end(p, from) = attached.clone();
                p.bends.clear();
                self.diagram_mut(src)?.arrows.remove(&a.id);
                parent_id = parent;
            } else if down && block_end(other, owner) {
                let connected: Vec<_> = self.document.diagrams[&dst]
                    .arrows
                    .values()
                    .filter(|v| v.interface.as_ref().is_some_and(|i| i.parent_arrow == a.id))
                    .map(|v| v.id)
                    .collect();
                let [id] = connected.as_slice() else {
                    return Err(invalid(format!(
                        "Arrow #{} requires a unique connected interface on the destination sheet",
                        a.id
                    )));
                };
                let inner = self.arrow_mut(*id)?;
                if inner.interface.as_ref().unwrap().stub
                    || !matches!(end(inner, from).anchor, Anchor::Boundary { .. })
                {
                    return Err(invalid(format!(
                        "Connect the destination interface #{} before moving this function",
                        id
                    )));
                }
                *end(inner, from) = attached.clone();
                inner.interface = None;
                inner.bends.clear();
                self.diagram_mut(src)?.arrows.remove(&a.id);
                parent_id = *id;
            } else {
                let bridge_port = if down {
                    port
                } else if from {
                    Port::Input
                } else {
                    Port::Output
                };
                let parent_sheet = if down { src } else { dst };
                let t = free_position(&self.document.diagrams[&parent_sheet], owner, bridge_port);
                let box_ep = Endpoint::new(Anchor::Block {
                    id: owner,
                    port: bridge_port,
                    t,
                });
                let edge = Endpoint::new(Anchor::Boundary {
                    port: bridge_port,
                    t,
                });
                let peer = if down { edge.clone() } else { box_ep.clone() };
                let (start, finish) = if from {
                    (attached.clone(), peer)
                } else {
                    (peer, attached.clone())
                };
                let new = self.create_arrow(dst, start, finish, a.label.clone())?;
                let old = self.arrow_mut(a.id)?;
                *end(old, from) = if down { box_ep } else { edge };
                old.bends.clear();
                let (inner, outer) = if down { (new, a.id) } else { (a.id, new) };
                self.arrow_mut(inner)?.interface = Some(Interface {
                    parent_arrow: outer,
                    port: bridge_port,
                    t,
                    stub: false,
                });
                parent_id = new;
            }
            if let Some(child) = child {
                for lower in self.diagram_mut(child)?.arrows.values_mut() {
                    if let Some(i) = &mut lower.interface
                        && i.parent_arrow == a.id
                        && i.port == port
                    {
                        i.parent_arrow = parent_id
                    }
                }
            }
            // Remap explicit tunnel references only in the transferred subtree.
            if let Some(child) = child
                && parent_id != a.id
            {
                let subtree: Vec<_> = self
                    .document
                    .diagrams
                    .keys()
                    .copied()
                    .filter(|&d| path(&self.document, d).contains(&child))
                    .collect();
                for d in subtree {
                    for lower in self.diagram_mut(d)?.arrows.values_mut() {
                        if lower.tunnel_parent == Some(a.id) {
                            lower.tunnel_parent = Some(parent_id)
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
