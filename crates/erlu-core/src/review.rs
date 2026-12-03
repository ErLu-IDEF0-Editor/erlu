//! Self-contained review packages render an immutable named version.
use crate::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const NAMESPACE: &str = "erlu.review";

pub fn new_identity() -> Value {
    json!({"document_id": Uuid::new_v4().to_string()})
}

pub fn document_id(doc: &Document) -> Result<&str> {
    doc.extensions
        .get(NAMESPACE)
        .and_then(|v| v["data"]["document_id"].as_str())
        .filter(|s| Uuid::parse_str(s).is_ok())
        .ok_or_else(|| {
            error(
                "invalid_review_identity",
                "Missing or invalid review document ID",
            )
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Diagram,
    Block,
    Arrow,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Comment {
    pub id: String,
    pub diagram_id: Id,
    pub object_kind: Target,
    pub object_id: Id,
    pub text: String,
}
impl Comment {
    pub fn location(&self, doc: &Document) -> Option<Id> {
        match self.object_kind {
            Target::Diagram => doc
                .diagrams
                .contains_key(&self.object_id)
                .then_some(self.object_id),
            Target::Block | Target::Arrow => doc
                .diagrams
                .values()
                .find(|d| match self.object_kind {
                    Target::Block => d.blocks.contains_key(&self.object_id),
                    _ => d.arrows.contains_key(&self.object_id),
                })
                .map(|d| d.id),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Thread {
    pub comment: Comment,
    pub version_id: Id,
    pub snapshot_sha256: String,
    pub reply: String,
    pub resolved: bool,
}
type Threads = std::collections::BTreeMap<String, Thread>;
pub fn threads(doc: &Document) -> Result<Threads> {
    match doc
        .extensions
        .get(NAMESPACE)
        .and_then(|ext| ext["data"].get("threads"))
    {
        None => Ok(Threads::new()),
        Some(v) => {
            serde_json::from_value(v.clone()).map_err(|e| error("invalid_review", e.to_string()))
        }
    }
}
fn store(doc: &Document, threads: Threads) -> Result<Command> {
    document_id(doc)?;
    let mut data = doc.extensions[NAMESPACE]["data"].clone();
    data["threads"] = json!(threads);
    Ok(Command::ExtensionSet {
        namespace: NAMESPACE.into(),
        version: 1,
        data,
    })
}

fn digest(snapshot: &Document) -> Result<String> {
    let bytes = serde_json::to_vec(snapshot).map_err(|e| error("invalid_review", e.to_string()))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

#[derive(serde::Deserialize)]
struct Feedback {
    format: String,
    schema: u32,
    document_id: String,
    version_id: Id,
    snapshot_sha256: String,
    comments: Vec<Comment>,
}

/// Prepare one transaction only after every received comment has been checked.
pub fn import(doc: &Document, json: &str) -> Result<(usize, Option<Command>)> {
    let file: Feedback =
        serde_json::from_str(json).map_err(|e| error("invalid_review", e.to_string()))?;
    if file.format != "erlu-review-comments"
        || file.schema != 1
        || file.document_id != document_id(doc)?
    {
        return Err(error(
            "invalid_review",
            "Comment file has an unsupported format or belongs to another document",
        ));
    }
    let snapshot = &doc.version(file.version_id)?.snapshot;
    if digest(snapshot)? != file.snapshot_sha256 {
        return Err(error(
            "invalid_review",
            "Snapshot fingerprint does not match the reviewed version",
        ));
    }
    let mut records = threads(doc)?;
    let before = records.len();
    for mut comment in file.comments {
        comment.id = Uuid::parse_str(&comment.id)
            .map_err(|_| error("invalid_review", "Invalid comment ID"))?
            .to_string();
        if comment.text.trim().is_empty()
            || comment.text.chars().count() > 8000
            || comment.location(snapshot) != Some(comment.diagram_id)
        {
            return Err(error(
                "invalid_review",
                "Invalid comment ID, text or snapshot target",
            ));
        }
        if let Some(old) = records.get(&comment.id) {
            if old.comment != comment
                || old.version_id != file.version_id
                || old.snapshot_sha256 != file.snapshot_sha256
            {
                return Err(error(
                    "invalid_review",
                    "Conflicting comment with the same ID",
                ));
            }
        } else {
            records.insert(
                comment.id.clone(),
                Thread {
                    comment,
                    version_id: file.version_id,
                    snapshot_sha256: file.snapshot_sha256.clone(),
                    reply: String::new(),
                    resolved: false,
                },
            );
        }
    }
    let count = records.len() - before;
    Ok((
        count,
        if count > 0 {
            Some(store(doc, records)?)
        } else {
            None
        },
    ))
}
pub fn respond(doc: &Document, id: &str, reply: &str, resolved: bool) -> Result<Command> {
    let mut records = threads(doc)?;
    let thread = records
        .get_mut(id)
        .ok_or_else(|| error("not_found", "Comment not found"))?;
    thread.reply = reply.to_owned();
    thread.resolved = resolved;
    store(doc, records)
}

fn sheet(doc: &Document, id: Id, language: &str) -> Value {
    let size = render::scene_size(doc, id);
    let paths: std::collections::BTreeMap<_, _> = doc.diagrams[&id]
        .arrows
        .iter()
        .map(|(&aid, a)| (aid, render::route(doc, id, a)))
        .collect();
    json!({"id":id,"name":format!("{} · {}",doc.node(id),doc.title(id)),"size":size,"svg":render::svg_localized(doc,id,false,None,language),"paths":paths})
}

pub fn package(doc: &Document, version_id: Id, language: &str) -> Result<String> {
    let version = doc.version(version_id)?;
    let snapshot = version.snapshot.as_ref();
    let sheets: Vec<_> = snapshot
        .diagrams
        .keys()
        .map(|&id| sheet(snapshot, id, language))
        .collect();
    let mut origins = std::collections::BTreeMap::new();
    let mut history = Vec::new();
    let mut fingerprints = std::collections::BTreeMap::new();
    for thread in threads(snapshot)?.into_values() {
        let source = doc.version(thread.version_id)?;
        let fingerprint = match fingerprints.entry(thread.version_id) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(digest(&source.snapshot)?)
            }
        };
        if *fingerprint != thread.snapshot_sha256 {
            return Err(error(
                "invalid_review",
                "Original snapshot fingerprint changed",
            ));
        }
        let note = &thread.comment;
        if note.location(&source.snapshot) != Some(note.diagram_id) {
            return Err(error(
                "invalid_review",
                "Comment target missing from original version",
            ));
        }
        let key = format!("{}-{}", thread.version_id, note.diagram_id);
        if !origins.contains_key(&key) {
            let diff = versions::compare(&source.snapshot, snapshot, note.diagram_id)?;
            origins.insert(
                key.clone(),
                json!({"name":source.name,"sheet":sheet(&source.snapshot,note.diagram_id,language),
                "diagram":source.snapshot.diagrams[&note.diagram_id],"diff":diff}),
            );
        }
        history
            .push(json!({"thread":thread,"origin":key,"current_diagram":note.location(snapshot)}));
    }
    let data = json!({"format":"erlu-review","schema":1,"document_id":document_id(doc)?,"version_id":version_id,
        "snapshot_sha256":digest(snapshot)?,"version_name":version.name,
        "language":language,"snapshot":snapshot,"sheets":sheets,"history":history,"origins":origins});
    // Keep all model text inside the inert JSON element, including HTML end tags.
    Ok(include_str!("review.html")
        .replace("<!--PACKAGE-->", &data.to_string().replace('<', "\\u003c")))
}
