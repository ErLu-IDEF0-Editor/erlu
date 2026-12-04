//! Convert a pure DFD project to the standalone erlu-dfd v1 format.
use super::{Segment, Sheet, inspect_objects, read_header};
use crate::{Id, Point, Result, error};
use encoding_rs::Encoding;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct DfdImport {
    pub document: Value,
    pub changes: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum End {
    Node { id: Id },
    Boundary { parent_flow: Id },
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Process,
    External,
    Store,
}

fn node(kind: Kind, title: String, position: Point) -> Value {
    json!({"kind":kind,"title":title,"position":position,"child":null,"data":null})
}

fn position([x, y]: [i32; 2]) -> Point {
    Point::new((f64::from(x) - 550.) / 4., (f64::from(y) - 305.) / 4.)
}

#[derive(Default)]
struct Diagram {
    id: Id,
    parent: Option<Id>,
    nodes: BTreeMap<Id, Value>,
    flows: BTreeMap<Id, Value>,
    objects: BTreeMap<usize, (Id, Kind)>,
    interfaces: BTreeMap<(Id, bool, usize), Option<Id>>,
}

fn has_border(s: &Segment, source: bool) -> bool {
    s.boundary & if source { 0x20 } else { 0x40 } != 0
}

fn is_free(s: &Segment, source: bool) -> bool {
    !has_border(s, source)
        && if source {
            s.from_activity
        } else {
            s.to_activity
        }
        .is_none()
}

fn names(path: &[usize], sheet: &Sheet) -> impl Iterator<Item = usize> {
    path.iter()
        .filter_map(|&i| sheet.segments[i].dictionary_name)
}

fn route_end(
    diagram: &mut Diagram,
    parent: Option<&Diagram>,
    s: &Segment,
    source: bool,
    next_id: &mut Id,
    externals: &mut BTreeMap<(bool, [i32; 2]), Id>,
) -> Option<(End, Kind)> {
    let activity = if source {
        s.from_activity
    } else {
        s.to_activity
    };
    if let Some(activity) = activity {
        let &(id, kind) = diagram.objects.get(&activity)?;
        return Some((End::Node { id }, kind));
    }
    let coord = if source { s.start } else { s.end };
    let end = if let Some(owner) = diagram.parent {
        let parent = parent?;
        let parent_flow = parent
            .interfaces
            .get(&(owner, source, s.dictionary_name?))
            .copied()
            .flatten()?;
        End::Boundary { parent_flow }
    } else {
        let id = *externals.entry((source, coord)).or_insert_with(|| {
            let id = allocate(next_id);
            let title = if source {
                "Источник не указан"
            } else {
                "Получатель не указан"
            };
            diagram
                .nodes
                .insert(id, node(Kind::External, title.into(), position(coord)));
            id
        });
        End::Node { id }
    };
    Some((end, Kind::External))
}

fn allocate(next_id: &mut Id) -> Id {
    let id = *next_id;
    *next_id += 1;
    id
}

/// Encode the verified BP1 0x46 DFD subset as an erlu-dfd v1 document.
/// The caller supplies the legacy code page for names that are not UTF-8.
pub fn import_dfd(bytes: &[u8], code_page: &str) -> Result<DfdImport> {
    let encoding = Encoding::for_label(code_page.as_bytes())
        .filter(|encoding| encoding.is_ascii_compatible())
        .ok_or_else(|| {
            error(
                "invalid_bp1_code_page",
                "Specify an ASCII-compatible code page",
            )
        })?;
    let decode = |name: &[u8]| {
        let decoded = std::str::from_utf8(name)
            .map(std::borrow::Cow::Borrowed)
            .unwrap_or_else(|_| encoding.decode_without_bom_handling(name).0);
        decoded.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let objects = inspect_objects(bytes)?;
    if objects.sheets.iter().any(|s| s.methodology != 1) {
        return Err(error(
            "unsupported_bp1_notation",
            "DFD conversion requires a pure DFD model",
        ));
    }
    let title = decode(read_header(bytes)?.model_name);
    let mut changes = vec![format!(
        "Positions are scaled to millimetres. Branches are represented as separate directed flows. Legacy text uses {}. Presentation and data definitions are omitted.",
        encoding.name()
    )];
    let mut next_id = 1;
    let mut sheets: Vec<_> = objects.sheets.iter().collect();
    sheets.sort_by_key(|sheet| sheet.path.matches('.').count());
    let mut diagrams = BTreeMap::<&str, Diagram>::new();
    for sheet in sheets {
        let parent_path = sheet.path.rsplit_once('.').map(|(path, _)| path);
        let id = allocate(&mut next_id);
        let mut diagram = Diagram {
            id,
            ..Diagram::default()
        };
        if let Some(path) = parent_path {
            let parent = diagrams
                .get_mut(path)
                .ok_or_else(|| error("invalid_bp1_dfd", "Missing parent diagram"))?;
            let &(owner, _) = parent
                .objects
                .get(&sheet.parent_activity.unwrap())
                .ok_or_else(|| error("invalid_bp1_dfd", "Missing parent process"))?;
            parent.nodes.get_mut(&owner).unwrap()["child"] = json!(id);
            diagram.parent = Some(owner);
        }
        for (i, block) in sheet.boxes.iter().enumerate() {
            let kind = match (
                i < sheet.process_count,
                objects.activity_types[block.activity],
            ) {
                (true, 2) => Kind::Process,
                (false, 4) if parent_path.is_some() => Kind::Store,
                (false, 5) if parent_path.is_none() => Kind::External,
                _ => {
                    changes.push(format!(
                        "{}: unsupported activity {} omitted.",
                        sheet.path, block.activity
                    ));
                    continue;
                }
            };
            let object = allocate(&mut next_id);
            let label = decode(objects.activities[block.activity]);
            let center = Point::new(
                (f64::from(block.left) + f64::from(block.right) - 1100.) / 8.,
                (f64::from(block.top) + f64::from(block.bottom) - 610.) / 8.,
            );
            diagram.nodes.insert(object, node(kind, label, center));
            diagram.objects.insert(block.activity, (object, kind));
        }
        if parent_path.is_none()
            && diagram
                .objects
                .values()
                .filter(|(_, kind)| *kind == Kind::Process)
                .count()
                != 1
        {
            return Err(error(
                "invalid_bp1_dfd",
                "The DFD context must contain exactly one process",
            ));
        }
        let parent = parent_path.and_then(|path| diagrams.get(path));
        convert_flows(
            &mut diagram,
            parent,
            sheet,
            &objects.arrow_names,
            &decode,
            &mut next_id,
            &mut changes,
        )?;
        diagrams.insert(&sheet.path, diagram);
    }
    let diagrams: BTreeMap<_, _> = diagrams
        .into_values()
        .map(|d| {
            (
                d.id,
                json!({"parent":d.parent,"nodes":d.nodes,"flows":d.flows}),
            )
        })
        .collect();
    Ok(DfdImport {
        document: json!({
            "format":"erlu-dfd", "format_version":{"major":1,"minor":0},
            "title":title, "style":"gane_sarson", "root":1, "id_sequence":next_id,
            "diagrams":diagrams, "dictionary":{}
        }),
        changes,
    })
}

fn convert_flows(
    diagram: &mut Diagram,
    parent: Option<&Diagram>,
    sheet: &Sheet,
    labels: &[&[u8]],
    decode: impl Fn(&[u8]) -> String,
    next_id: &mut Id,
    changes: &mut Vec<String>,
) -> Result<()> {
    let mut departures = BTreeMap::<[i32; 2], Vec<usize>>::new();
    let mut arrivals = BTreeSet::new();
    for (i, s) in sheet.segments.iter().enumerate() {
        if is_free(s, true) {
            departures.entry(s.start).or_default().push(i);
        }
        if is_free(s, false) {
            arrivals.insert(s.end);
        }
    }
    let mut externals = BTreeMap::new();
    let mut seen_segments = BTreeSet::new();
    let mut seen_flows = BTreeSet::new();
    let mut budget = sheet.segments.len().saturating_mul(64).min(250_000);
    for (first, start) in sheet.segments.iter().enumerate() {
        if is_free(start, true) && arrivals.contains(&start.start) {
            continue;
        }
        let mut pending = vec![vec![first]];
        while let Some(path) = pending.pop() {
            if budget == 0 {
                return Err(error(
                    "unsupported_bp1_structure",
                    "The DFD route graph exceeds the traversal limit",
                ));
            }
            budget -= 1;
            let last = *path.last().unwrap();
            seen_segments.insert(last);
            let end = &sheet.segments[last];
            if is_free(end, false)
                && let Some(children) = departures.get(&end.end)
            {
                if children.len() > budget.saturating_sub(pending.len()) {
                    return Err(error(
                        "unsupported_bp1_structure",
                        "The DFD route graph exceeds the traversal limit",
                    ));
                }
                for &i in children {
                    if !path.contains(&i) {
                        let mut branch = path.clone();
                        branch.push(i);
                        pending.push(branch);
                    } else {
                        changes.push(format!(
                            "{}: cyclic segment {} omitted.",
                            sheet.path, sheet.segments[i].arrow
                        ));
                    }
                }
                continue;
            }
            let from = route_end(diagram, parent, start, true, next_id, &mut externals);
            let to = route_end(diagram, parent, end, false, next_id, &mut externals);
            let (Some((from, from_kind)), Some((to, to_kind))) = (from, to) else {
                changes.push(format!(
                    "{}: flow {} → {} omitted (endpoint or parent interface unresolved).",
                    sheet.path, start.arrow, end.arrow
                ));
                continue;
            };
            if from == to || (from_kind != Kind::Process && to_kind != Kind::Process) {
                changes.push(format!(
                    "{}: flow {} → {} omitted (invalid DFD endpoints).",
                    sheet.path, start.arrow, end.arrow
                ));
                continue;
            }
            let label_id = if has_border(end, false) {
                end.dictionary_name
            } else {
                start.dictionary_name
            }
            .or_else(|| names(&path, sheet).last());
            if !seen_flows.insert((from, to, label_id)) {
                changes.push(format!(
                    "{}: repeated flow {} → {} merged with an equivalent flow.",
                    sheet.path, start.arrow, end.arrow
                ));
                continue;
            }
            let label = label_id
                .and_then(|id| labels.get(id))
                .map(|name| decode(name))
                .unwrap_or_default();
            let bends: Vec<_> = path
                .iter()
                .take(path.len() - 1)
                .map(|&i| position(sheet.segments[i].end))
                .collect();
            let id = allocate(next_id);
            diagram.flows.insert(
                id,
                json!({"from":from,"to":to,"label":label,"data":null,"bends":bends}),
            );
            if let Some(name) = label_id {
                for (end, incoming) in [(from, false), (to, true)] {
                    if let End::Node { id: process } = end {
                        diagram
                            .interfaces
                            .entry((process, incoming, name))
                            .and_modify(|entry| *entry = None)
                            .or_insert(Some(id));
                    }
                }
            }
        }
    }
    if !externals.is_empty() {
        // Explicit placeholders are larger than the BP1 boundary markers.
        // Give each one a separate row and keep its flow label on that row.
        for source in [true, false] {
            let mut column: Vec<_> = externals
                .iter()
                .filter(|((incoming, _), _)| *incoming == source)
                .map(|((_, [x, y]), &id)| (*y, *x, id))
                .collect();
            column.sort_unstable();
            let center = (column.len() as f64 - 1.) / 2.;
            let direction = if source { -1. } else { 1. };
            let endpoint = if source { "from" } else { "to" };
            let mut rows = BTreeMap::new();
            for (i, &(_, _, id)) in column.iter().enumerate() {
                let y = (i as f64 - center) * 21.;
                diagram.nodes.get_mut(&id).unwrap()["position"] =
                    json!(Point::new(direction * 103., y));
                rows.insert(id, y);
            }
            for flow in diagram.flows.values_mut() {
                if let Some(y) = flow[endpoint]["id"].as_u64().and_then(|id| rows.get(&id))
                    && flow["bends"].as_array().is_some_and(Vec::is_empty)
                {
                    flow["bends"] = json!([Point::new(direction * 39., *y)]);
                }
            }
        }
        changes.push(format!(
            "{}: {} unnamed boundary endpoints represented as external entities.",
            sheet.path,
            externals.len()
        ));
    }
    if seen_segments.len() != sheet.segments.len() {
        changes.push(format!(
            "{}: {} unreachable segments omitted.",
            sheet.path,
            sheet.segments.len() - seen_segments.len()
        ));
    }
    Ok(())
}
