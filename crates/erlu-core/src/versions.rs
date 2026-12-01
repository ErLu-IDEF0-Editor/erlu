//! Named model snapshots and object comparison by stable document ID.
use crate::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub const FEATURE: &str = "idef0.versions";
pub const MAX_NAME: usize = 120;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Version {
    pub name: String,
    pub snapshot: Arc<Document>,
}

impl Document {
    pub fn version(&self, id: Id) -> Result<&Version> {
        self.versions
            .get(&id)
            .ok_or_else(|| error("not_found", "Saved version not found"))
    }
}

pub(crate) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && !name.contains(['\n', '\r']) && name.chars().count() <= MAX_NAME
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    Modified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectKind {
    Block,
    Arrow,
    Junction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub id: Id,
    pub object: ObjectKind,
    pub kind: ChangeKind,
}

#[derive(Debug, Serialize)]
pub struct DiagramDiff {
    pub diagram: Id,
    pub diagram_change: Option<ChangeKind>,
    pub objects: Vec<Change>,
}

pub fn diagram_ids(before: &Document, after: &Document) -> BTreeSet<Id> {
    before
        .diagrams
        .keys()
        .chain(after.diagrams.keys())
        .copied()
        .collect()
}

pub fn compare(before: &Document, after: &Document, diagram: Id) -> Result<DiagramDiff> {
    let left = before.diagrams.get(&diagram);
    let right = after.diagrams.get(&diagram);
    let diagram_change = match (left, right) {
        (None, None) => return Err(error("not_found", "Diagram is absent in both versions")),
        (None, Some(_)) => Some(ChangeKind::Added),
        (Some(_), None) => Some(ChangeKind::Removed),
        (Some(a), Some(b)) => (a.state != b.state
            || a.supplement != b.supplement
            || a.extra != b.extra
            || before.meta != after.meta
            || before.title(diagram) != after.title(diagram)
            || before.node(diagram) != after.node(diagram))
        .then_some(ChangeKind::Modified),
    };
    let source = |d: &Diagram| {
        d.supplement
            .as_ref()
            .filter(|s| s.kind == SupplementKind::NodeTree)
            .map(|s| s.source)
    };
    let mut objects = Vec::new();
    if left.and_then(source).is_some() || right.and_then(source).is_some() {
        let tree_nodes = |doc: &Document, side: Option<&Diagram>| {
            side.and_then(source)
                .map_or_else(BTreeMap::new, |tree_source| {
                    render::node_tree_layout(doc, tree_source)
                        .1
                        .into_iter()
                        .map(|n| {
                            (
                                n.block.id,
                                (
                                    n.min,
                                    n.diagram,
                                    n.block.title.clone(),
                                    n.block.number.clone(),
                                ),
                            )
                        })
                        .collect()
                })
        };
        compare_items(
            Some(&tree_nodes(before, left)),
            Some(&tree_nodes(after, right)),
            ObjectKind::Block,
            |_, a, b| a != b,
            &mut objects,
        );
    } else {
        compare_items(
            left.map(|d| &d.blocks),
            right.map(|d| &d.blocks),
            ObjectKind::Block,
            |_, a, b| a != b,
            &mut objects,
        );
        compare_items(
            left.map(|d| &d.arrows),
            right.map(|d| &d.arrows),
            ObjectKind::Arrow,
            |_, a, b| {
                a != b || render::route(before, diagram, a) != render::route(after, diagram, b)
            },
            &mut objects,
        );
        compare_items(
            left.map(|d| &d.junctions),
            right.map(|d| &d.junctions),
            ObjectKind::Junction,
            |_, a, b| a != b,
            &mut objects,
        );
    }
    Ok(DiagramDiff {
        diagram,
        diagram_change,
        objects,
    })
}

fn compare_items<T>(
    before: Option<&BTreeMap<Id, T>>,
    after: Option<&BTreeMap<Id, T>>,
    object: ObjectKind,
    modified: impl Fn(Id, &T, &T) -> bool,
    out: &mut Vec<Change>,
) {
    let ids: BTreeSet<_> = before
        .into_iter()
        .chain(after)
        .flat_map(BTreeMap::keys)
        .copied()
        .collect();
    for id in ids {
        let kind = match (
            before.and_then(|m| m.get(&id)),
            after.and_then(|m| m.get(&id)),
        ) {
            (None, Some(_)) => ChangeKind::Added,
            (Some(_), None) => ChangeKind::Removed,
            (Some(a), Some(b)) if modified(id, a, b) => ChangeKind::Modified,
            _ => continue,
        };
        out.push(Change { id, object, kind });
    }
}
