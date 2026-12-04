use super::{BoxRecord, Segment, Sheet, inspect_objects, read_header};
use crate::engine::{Engine, clamp_block_position};
use crate::localization::Message;
use crate::model::*;
use crate::ramus::{Change, Import, prune_dangling_branches};
use crate::{Result, routing};
use std::collections::{BTreeMap, BTreeSet};

type Coord = [i32; 2];
type PortKey = (usize, u8);

fn allocate(doc: &mut Document) -> Id {
    let id = doc.id_sequence;
    doc.id_sequence += 1;
    id
}

fn display(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn side(port: Port) -> u8 {
    match port {
        Port::Input => 3,
        Port::Control => 4,
        Port::Output => 5,
        Port::Mechanism => 6,
    }
}

fn block_side(b: &BoxRecord, s: &Segment, source: bool) -> Option<(Port, f64)> {
    let [x, y] = if source { s.start } else { s.end };
    let (axis, low, high) = if s.horizontal {
        (y, b.top, b.bottom)
    } else {
        (x, b.left, b.right)
    };
    let port = match (source, s.horizontal) {
        (true, true) if x == b.right => Port::Output,
        (false, true) if x == b.left => Port::Input,
        (false, false) if y == b.top => Port::Control,
        (false, false) if y == b.bottom => Port::Mechanism,
        _ => return None,
    };
    Some((
        port,
        (f64::from(axis) - f64::from(low)) / (f64::from(high) - f64::from(low)),
    ))
}

fn boundary(s: &Segment, source: bool) -> Option<Port> {
    match (source, s.boundary & 0x60, s.horizontal) {
        (true, 0x20, true) => Some(Port::Input),
        (true, 0x20, false) if s.end[1] > s.start[1] => Some(Port::Control),
        (true, 0x20, false) if s.end[1] < s.start[1] => Some(Port::Mechanism),
        (false, 0x40, true) => Some(Port::Output),
        _ => None,
    }
}

fn free_end(s: &Segment, source: bool) -> bool {
    let activity = if source {
        s.from_activity
    } else {
        s.to_activity
    };
    activity.is_none() && s.boundary & if source { 0x20 } else { 0x40 } == 0
}

fn changes_at(changes: &mut Vec<Change>, diagram: Id, message: Message) {
    changes.push(Change::localized(Some(diagram), message));
}

struct ParentPort {
    position: f64,
    arrow: Option<Id>,
    name: Option<usize>,
}
type Connections = BTreeMap<PortKey, Vec<ParentPort>>;

fn convert_arrows(
    doc: &mut Document,
    id: Id,
    sheet: &Sheet,
    blocks: &BTreeMap<usize, Id>,
    names: &[&[u8]],
    position: impl Fn(Coord) -> Point,
    parents: &Connections,
    changes: &mut Vec<Change>,
) -> Connections {
    let mut arriving = BTreeMap::<Coord, Vec<usize>>::new();
    let mut leaving = BTreeMap::<Coord, Vec<usize>>::new();
    for (i, s) in sheet.segments.iter().enumerate() {
        if free_end(s, true) {
            leaving.entry(s.start).or_default().push(i);
        }
        if free_end(s, false) {
            arriving.entry(s.end).or_default().push(i);
        }
    }
    let continuation = |p| {
        let arriving = arriving.get(&p)?;
        let leaving = leaving.get(&p)?;
        (arriving.len() == 1 && leaving.len() == 1).then_some(leaving[0])
    };
    let source_blocks: BTreeMap<_, _> = sheet.boxes.iter().map(|b| (b.activity, b)).collect();
    let mut junctions = BTreeMap::new();
    let mut inherited = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut connections = Connections::new();
    for (index, start) in sheet.segments.iter().enumerate() {
        if free_end(start, true) && continuation(start.start).is_some() {
            continue;
        }
        let mut tail = index;
        let mut slots = vec![start.arrow];
        visited.insert(tail);
        let next = |i| {
            let seg = &sheet.segments[i];
            free_end(seg, false)
                .then(|| continuation(seg.end))
                .flatten()
        };
        while let Some(i) = next(tail) {
            if !visited.insert(i) {
                break;
            }
            tail = i;
            slots.push(sheet.segments[i].arrow);
        }
        let end = &sheet.segments[tail];
        let attached = |s: &Segment, source| {
            let n = if source {
                s.from_activity
            } else {
                s.to_activity
            }?;
            let (port, t) = block_side(source_blocks[&n], s, source)?;
            Some((n, port, t))
        };
        let mut interface = None;
        let mut endpoint = |s: &Segment, source| -> Option<Endpoint> {
            let coord = if source { s.start } else { s.end };
            let anchor = if let Some((n, port, t)) = attached(s, source) {
                Anchor::Block {
                    id: *blocks.get(&n)?,
                    port,
                    t,
                }
            } else if let Some(port) = boundary(s, source) {
                let span = if s.horizontal {
                    (coord[1], 20., 615.)
                } else {
                    (coord[0], 20., 1015.)
                };
                let t = ((f64::from(span.0) - span.1) / (span.2 - span.1)).clamp(0., 1.);
                if let Some(owner) = sheet.parent_activity {
                    if s.icom_number != 0 {
                        if side(port) != s.icom_side {
                            return None;
                        }
                        let parent = parents
                            .get(&(owner, s.icom_side))?
                            .get(usize::from(s.icom_number - 1))?;
                        if let (Some(parent_name), Some(child_name)) =
                            (parent.name, s.dictionary_name)
                            && parent_name != child_name
                        {
                            return None;
                        }
                        interface = Some(Interface {
                            parent_arrow: parent.arrow?,
                            port,
                            t,
                            stub: false,
                        });
                    } else if s.boundary & 0x02 == 0 {
                        return None;
                    }
                }
                Anchor::Boundary { port, t }
            } else if free_end(s, source)
                && arriving.contains_key(&coord)
                && leaving.contains_key(&coord)
            {
                let junction = *junctions.entry(coord).or_insert_with(|| {
                    let junction = allocate(doc);
                    doc.diagrams.get_mut(&id).unwrap().junctions.insert(
                        junction,
                        Junction {
                            id: junction,
                            pos: position(coord),
                            extra: Extra::new(),
                        },
                    );
                    junction
                });
                Anchor::Junction { id: junction }
            } else {
                return None;
            };
            Some(Endpoint {
                anchor,
                tunneled: (s.boundary & 0x02 != 0 && boundary(s, source).is_some())
                    || (s.boundary & 0x08 != 0 && attached(s, source).is_some()),
            })
        };
        let endpoints = endpoint(start, true).zip(endpoint(end, false));
        let arrow_id = endpoints.and_then(|(from, to)| {
            if matches!(
                (&from.anchor, &to.anchor),
                (Anchor::Boundary { .. }, Anchor::Boundary { .. })
            ) || interface
                .as_ref()
                .is_some_and(|i| !inherited.insert(i.parent_arrow))
            {
                return None;
            }
            let arrow = allocate(doc);
            let mut extra = Extra::new();
            extra.insert("bp1_slots".into(), serde_json::json!(slots));
            let label = names
                .get(start.dictionary_name.unwrap_or(usize::MAX))
                .map_or_else(String::new, |name| display(name));
            doc.diagrams.get_mut(&id).unwrap().arrows.insert(
                arrow,
                Arrow {
                    id: arrow,
                    from,
                    to,
                    label,
                    interface,
                    label_offset: Point::default(),
                    label_hidden: false,
                    label_source: None,
                    bends: Vec::new(),
                    color: None,
                    call_ref: None,
                    tunnel_parent: None,
                    extra,
                },
            );
            Some(arrow)
        });
        if arrow_id.is_none() {
            changes_at(
                changes,
                id,
                Message::new(
                    "BP1 %1: arrow segments %2 omitted (unsupported endpoint or unresolved ICOM).",
                    [sheet.path.clone(), format!("{slots:?}")],
                ),
            );
        }
        for (segment, source) in [(start, true), (end, false)] {
            let Some((n, port, t)) = attached(segment, source) else {
                continue;
            };
            connections
                .entry((n, side(port)))
                .or_default()
                .push(ParentPort {
                    position: t,
                    arrow: arrow_id,
                    name: segment.dictionary_name,
                });
        }
    }
    if visited.len() < sheet.segments.len() {
        changes_at(
            changes,
            id,
            Message::new(
                "BP1 %1: cyclic segments omitted (%2).",
                [
                    sheet.path.clone(),
                    (sheet.segments.len() - visited.len()).to_string(),
                ],
            ),
        );
    }
    let removed = prune_dangling_branches(doc.diagrams.get_mut(&id).unwrap(), |arrow| {
        changes_at(
            changes,
            id,
            Message::new(
                "BP1 %1: segments %2 omitted (dangling branch).",
                [sheet.path.clone(), arrow.extra["bp1_slots"].to_string()],
            ),
        );
    });
    for ports in connections.values_mut() {
        for port in ports.iter_mut() {
            if port.arrow.is_some_and(|arrow| removed.contains(&arrow)) {
                port.arrow = None;
            }
        }
        ports.sort_by(|a, b| a.position.total_cmp(&b.position));
        // An equal position supplies no geometric order.
        for i in 1..ports.len() {
            if ports[i - 1].position == ports[i].position {
                ports[i - 1].arrow = None;
                ports[i].arrow = None;
            }
        }
    }
    connections
}

/// Convert the verified IDEF0 BP1 layout to a regular ErLu document.
pub fn import_idef0(bytes: &[u8]) -> Result<Import> {
    let model = inspect_objects(bytes)?;
    if model
        .sheets
        .first()
        .is_some_and(|sheet| sheet.methodology == 1)
    {
        return Err(crate::Error::localized(
            "unsupported_bp1_notation",
            "The BP1 context is DFD. Convert a pure DFD project with erlu import-dfd and open the result in ErLu DFD.",
        ));
    }
    let mut doc = Document::default();
    doc.diagrams.clear();
    doc.meta.title = display(read_header(bytes)?.model_name);
    let bounds = doc.content();
    let mut changes = vec![Change::localized(
        None,
        "BP1 geometry and routing are fitted to the ErLu sheet. Presentation, call and unsupported tunnel attributes may be omitted. Names use UTF-8 with replacement for undecodable bytes.",
    )];
    let mut correspondence = Vec::new();
    let mut sheets: Vec<_> = model.sheets.iter().collect();
    sheets.sort_by_key(|s| s.path.matches('.').count());
    let mut references = BTreeMap::<&str, (Id, BTreeMap<usize, Id>, Connections)>::new();
    for sheet in sheets {
        let parent = sheet
            .path
            .rsplit_once('.')
            .and_then(|(path, _)| references.get(path));
        let parent_block = parent
            .and_then(|(_, blocks, _)| blocks.get(&sheet.parent_activity?))
            .copied();
        if !sheet.idef0_layout
            || sheet.boxes.is_empty()
            || (sheet.path != "0" && parent_block.is_none())
        {
            if sheet.path == "0" {
                return Err(crate::Error::localized(
                    "unsupported_bp1_notation",
                    "BP1 context has no verified IDEF0 layout",
                ));
            }
            changes.push(Change::localized(
                parent.map(|p| p.0),
                Message::new(
                    "BP1 %1: sheet omitted (unsupported notation, missing owner or empty diagram).",
                    [sheet.path.clone()],
                ),
            ));
            continue;
        }
        let id = if parent_block.is_none() {
            doc.root
        } else {
            allocate(&mut doc)
        };
        let mut d = Diagram::empty(id, parent_block);
        d.extra
            .insert("bp1_path".into(), serde_json::json!(sheet.path));
        let position = |[x, y]: Coord| {
            Point::new(
                bounds.0.x
                    + (bounds.1.x - bounds.0.x) * (f64::from(x).clamp(20., 1015.) - 20.) / 995.,
                bounds.0.y
                    + (bounds.1.y - bounds.0.y) * (f64::from(y).clamp(20., 615.) - 20.) / 595.,
            )
        };
        let mut blocks = BTreeMap::new();
        for (i, b) in sheet.boxes.iter().enumerate() {
            if i >= if parent_block.is_none() { 1 } else { 9 } {
                changes_at(
                    &mut changes,
                    id,
                    Message::new(
                        "BP1 %1: function %2 omitted (block limit).",
                        [sheet.path.clone(), b.activity.to_string()],
                    ),
                );
                continue;
            }
            let number = if sheet.path == "0" {
                "A0".into()
            } else {
                format!(
                    "A{}{}",
                    sheet.path.split('.').skip(2).collect::<String>(),
                    i + 1
                )
            };
            let new_id = allocate(&mut doc);
            let size = position([b.right, b.bottom]) - position([b.left, b.top]);
            let size = Point::new(size.x.max(MIN_BLOCK_SIZE.x), size.y.max(MIN_BLOCK_SIZE.y));
            let pos = clamp_block_position(bounds, position([b.left, b.top]), size);
            let title = display(model.activities[b.activity]);
            let mut extra = Extra::new();
            extra.insert("bp1_activity".into(), serde_json::json!(b.activity));
            d.blocks.insert(
                new_id,
                Block {
                    id: new_id,
                    title,
                    number,
                    pos,
                    size,
                    price: None,
                    color: None,
                    child: None,
                    extra,
                },
            );
            blocks.insert(b.activity, new_id);
            correspondence.push(format!("{} / {} → {new_id}", sheet.path, b.activity));
        }
        if let (Some((parent, _, _)), Some(block)) = (parent, parent_block) {
            doc.diagrams
                .get_mut(parent)
                .unwrap()
                .blocks
                .get_mut(&block)
                .unwrap()
                .child = Some(id);
        }
        doc.diagrams.insert(id, d);
        let empty = Connections::new();
        let connections = convert_arrows(
            &mut doc,
            id,
            sheet,
            &blocks,
            &model.arrow_names,
            position,
            parent.map_or(&empty, |p| &p.2),
            &mut changes,
        );
        references.insert(&sheet.path, (id, blocks, connections));
    }
    let mut engine = Engine::new(doc)?;
    engine.refresh_interfaces()?;
    for (&id, d) in &engine.document.diagrams {
        for arrow in d.arrows.values() {
            if arrow.interface.as_ref().is_some_and(|i| i.stub) {
                changes_at(
                    &mut changes,
                    id,
                    Message::new(
                        "ErLu interface %1 has no connected BP1 counterpart.",
                        [arrow.id.to_string()],
                    ),
                );
            }
        }
    }
    let routes: Vec<_> = engine
        .document
        .diagrams
        .values()
        .flat_map(|d| d.arrows.keys().map(|&id| (d.id, id)))
        .collect();
    for (sheet, arrow) in routes {
        routing::normalize_arrow(&mut engine.document, sheet, arrow);
    }
    Ok(Import {
        document: engine.document,
        changes,
        correspondence,
    })
}
