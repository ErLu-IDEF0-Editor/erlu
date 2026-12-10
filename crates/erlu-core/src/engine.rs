mod block_transfer;
use crate::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize, thiserror::Error)]
#[error("{code}: {message}")]
pub struct Error {
    pub code: String,
    pub message: String,
    #[serde(skip)]
    translation: Option<localization::Message>,
}
pub type Result<T> = std::result::Result<T, Error>;
pub fn error(code: &str, message: impl Into<String>) -> Error {
    Error {
        code: code.into(),
        message: message.into(),
        translation: None,
    }
}
impl Error {
    pub(crate) fn localized(code: &str, translation: impl Into<localization::Message>) -> Self {
        let translation = translation.into();
        Self {
            code: code.into(),
            message: translation.render("en"),
            translation: Some(translation),
        }
    }

    pub fn localized_message(&self, language: &str) -> String {
        self.translation.as_ref().map_or_else(
            || localization::translate(language, &self.message),
            |message| message.render(language),
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct View {
    pub diagram: Id,
    pub selection: BTreeSet<Id>,
    pub zoom: f64,
    pub center: Point,
    pub theme: Theme,
    pub language: String,
    pub resolved_dark: bool,
    #[serde(default)]
    pub grid: routing::Grid,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Response {
    pub revision: u64,
    pub dirty: bool,
    pub result: Value,
}
#[derive(Clone)]
pub struct Engine {
    pub document: Document,
    pub view: View,
    pub revision: u64,
    saved: Document,
    history: Vec<Document>,
    cursor: usize,
    high_water: Id,
}
impl Default for Engine {
    fn default() -> Self {
        Self::new(Document::default()).unwrap()
    }
}
impl Engine {
    pub fn new(document: Document) -> Result<Self> {
        validate_structure(&document)?;
        Ok(Self {
            view: View {
                diagram: document.root,
                selection: BTreeSet::new(),
                zoom: 1.,
                center: Point::default(),
                theme: Theme::System,
                language: "en".into(),
                resolved_dark: false,
                grid: routing::Grid::default(),
            },
            high_water: document.id_sequence,
            saved: document.clone(),
            history: vec![document.clone()],
            document,
            revision: 0,
            cursor: 0,
        })
    }
    pub fn from_file(text: &str) -> Result<Self> {
        Self::new(read_document(text)?)
    }

    pub fn next_id(&self) -> Id {
        self.high_water.max(self.document.id_sequence)
    }
    fn allocate_id(&mut self) -> Id {
        let id = self.next_id();
        self.document.id_sequence = id + 1;
        self.high_water = id + 1;
        id
    }
    pub fn serialize_document(&self) -> String {
        let mut doc = self.document.clone();
        doc.id_sequence = self.next_id();
        serde_json::to_string_pretty(&doc).unwrap()
    }
    pub fn recovery_json(&self) -> String {
        json!({"recovery_version":1,"document":serde_json::from_str::<Value>(&self.serialize_document()).unwrap(),"saved":self.saved,"dirty":self.dirty()}).to_string()
    }
    pub fn restore_recovery(&mut self, text: &str) -> Result<()> {
        if self.dirty() {
            return Err(error(
                "unsaved_changes",
                "Save or discard before restoring recovery",
            ));
        }
        let value: Value =
            serde_json::from_str(text).map_err(|e| error("invalid_document", e.to_string()))?;
        let doc = read_document(&value["document"].to_string())?;
        let saved = read_document(&value["saved"].to_string())?;
        let mut restored = Self::new(doc)?;
        restored.saved = saved;
        restored.revision = self.revision + 1;
        restored.view.language = self.view.language.clone();
        restored.view.theme = self.view.theme;
        restored.view.grid = self.view.grid;
        *self = restored;
        Ok(())
    }
    pub fn dirty(&self) -> bool {
        self.document != self.saved
    }
    pub fn mark_saved(&mut self, revision: u64) -> Result<()> {
        if self.revision != revision {
            return Err(error("revision_conflict", "Document changed during save"));
        }
        self.saved = self.document.clone();
        Ok(())
    }
    pub fn dispatch(&mut self, command: Command, expected: Option<u64>) -> Result<Response> {
        if expected.is_some_and(|r| r != self.revision) {
            return Err(error(
                "revision_conflict",
                format!("Expected {:?}, current {}", expected, self.revision),
            ));
        }
        let before = self.clone();
        let lifecycle = matches!(
            command,
            Command::DocumentNew { .. } | Command::DocumentOpen { .. }
        );
        let is_history = matches!(
            command,
            Command::Undo {}
                | Command::Redo {}
                | Command::DocumentNew { .. }
                | Command::DocumentOpen { .. }
        );
        let result = match self.apply(command).and_then(|r| {
            validate_structure(&self.document)?;
            Ok(r)
        }) {
            Ok(r) => r,
            Err(e) => {
                *self = before;
                return Err(e);
            }
        };
        if self.document != before.document || lifecycle {
            self.revision = before.revision + 1;
            if !is_history {
                self.history.truncate(self.cursor + 1);
                self.history.push(self.document.clone());
                self.cursor += 1;
            }
        }
        if !self.document.diagrams.contains_key(&self.view.diagram) {
            self.view.diagram = before
                .document
                .diagrams
                .get(&self.view.diagram)
                .and_then(|d| d.supplement.as_ref())
                .map(|s| s.source)
                .filter(|source| self.document.diagrams.contains_key(source))
                .unwrap_or(self.document.root);
            self.view.center = Point::default();
            self.view.zoom = 1.;
        }
        self.view
            .selection
            .retain(|id| self.document.diagram_of(*id) == Some(self.view.diagram));
        Ok(Response {
            revision: self.revision,
            dirty: self.dirty(),
            result,
        })
    }
    pub fn call(&mut self, name: &str, args: Value, expected: Option<u64>) -> Result<Response> {
        let cmd =
            decode_action(name, args).map_err(|e| error("invalid_arguments", e.to_string()))?;
        self.dispatch(cmd, expected)
    }
    fn diagram_mut(&mut self, id: Id) -> Result<&mut Diagram> {
        self.document
            .diagrams
            .get_mut(&id)
            .ok_or_else(|| error("not_found", "Diagram not found"))
    }
    fn object_diagram(&self, id: Id) -> Result<Id> {
        self.document
            .diagram_of(id)
            .ok_or_else(|| error("not_found", format!("Object {id} not found")))
    }
    fn block_mut(&mut self, id: Id) -> Result<&mut Block> {
        let d = self.object_diagram(id)?;
        self.diagram_mut(d)?
            .blocks
            .get_mut(&id)
            .ok_or_else(|| error("not_found", "Block not found"))
    }
    fn arrow_mut(&mut self, id: Id) -> Result<&mut Arrow> {
        let d = self.object_diagram(id)?;
        self.diagram_mut(d)?
            .arrows
            .get_mut(&id)
            .ok_or_else(|| error("not_found", "Arrow not found"))
    }
    fn apply(&mut self, command: Command) -> Result<Value> {
        match command {
            Command::DocumentNew { meta, discard } => {
                if self.dirty() && !discard {
                    return Err(error(
                        "unsaved_changes",
                        "Save or explicitly discard the current document",
                    ));
                }
                let doc = Document::with_meta(*meta);
                let rev = self.revision;
                let theme = self.view.theme;
                let grid = self.view.grid;
                let language = self.view.language.clone();
                let resolved_dark = self.view.resolved_dark;
                *self = Self::new(doc)?;
                self.revision = rev;
                self.view.theme = theme;
                self.view.grid = grid;
                self.view.language = language;
                self.view.resolved_dark = resolved_dark;
                Ok(json!({}))
            }
            Command::DocumentOpen {
                json: content,
                discard,
            } => {
                if self.dirty() && !discard {
                    return Err(error(
                        "unsaved_changes",
                        "Save or explicitly discard the current document",
                    ));
                }
                let doc = read_document(&content)?;
                let rev = self.revision;
                let theme = self.view.theme;
                let grid = self.view.grid;
                let language = self.view.language.clone();
                let resolved_dark = self.view.resolved_dark;
                *self = Self::new(doc)?;
                self.revision = rev;
                self.view.theme = theme;
                self.view.grid = grid;
                self.view.language = language;
                self.view.resolved_dark = resolved_dark;
                Ok(json!({}))
            }
            Command::VersionCreate { name } => {
                let name = name.trim();
                if !versions::valid_name(name) {
                    return Err(error(
                        "invalid_arguments",
                        "Enter a version name between 1 and 120 characters",
                    ));
                }
                self.document
                    .extensions
                    .entry(review::NAMESPACE.into())
                    .or_insert_with(|| json!({"version":1,"data":review::new_identity()}));
                let mut snapshot = self.document.clone();
                snapshot.versions.clear();
                snapshot.features.optional.remove(versions::FEATURE);
                snapshot.id_sequence = self.next_id();
                let id = self.allocate_id();
                self.document
                    .features
                    .optional
                    .insert(versions::FEATURE.into());
                self.document.versions.insert(
                    id,
                    versions::Version {
                        name: name.into(),
                        snapshot: std::sync::Arc::new(snapshot),
                    },
                );
                Ok(json!({"id":id}))
            }
            Command::VersionList {} => Ok(json!(
                self.document
                    .versions
                    .iter()
                    .map(|(&id, version)| json!({"id":id,"name":version.name}))
                    .collect::<Vec<_>>()
            )),
            Command::VersionRestore { id } => {
                let mut restored = (*self.document.version(id)?.snapshot).clone();
                if let Some(identity) = self.document.extensions.get(review::NAMESPACE) {
                    restored
                        .extensions
                        .insert(review::NAMESPACE.into(), identity.clone());
                }
                restored.id_sequence = self.next_id();
                restored.versions = std::mem::take(&mut self.document.versions);
                restored.features.optional.insert(versions::FEATURE.into());
                self.document = restored;
                Ok(json!({}))
            }
            Command::VersionCompare {
                before,
                after,
                diagram,
            } => {
                let left = &self.document.version(before)?.snapshot;
                let right = after
                    .map(|id| self.document.version(id))
                    .transpose()?
                    .map_or(&self.document, |v| v.snapshot.as_ref());
                let diagram = diagram.unwrap_or(self.view.diagram);
                Ok(json!(versions::compare(left, right, diagram)?))
            }
            Command::DocumentSerialize {} => Ok(json!({"json":self.serialize_document()})),
            Command::DocumentSaved { revision } => {
                self.mark_saved(revision)?;
                Ok(json!({}))
            }
            Command::DocumentMetadata { patch } => {
                if !patch.is_object() {
                    return Err(error(
                        "invalid_arguments",
                        "Metadata patch must be an object",
                    ));
                }
                let mut v = serde_json::to_value(&self.document.meta).unwrap();
                for (k, val) in patch.as_object().unwrap() {
                    v[k] = val.clone();
                }
                self.document.meta = serde_json::from_value(v)
                    .map_err(|e| error("invalid_arguments", e.to_string()))?;
                Ok(json!({}))
            }
            Command::DocumentState {} => Ok(
                json!({"document":self.document,"view":self.view,"can_undo":self.cursor>0,"can_redo":self.cursor+1<self.history.len()}),
            ),
            Command::NodeTree {} => Ok(self.tree(self.document.root)),
            Command::ObjectGet { id } => {
                let d = self.object_diagram(id)?;
                let diag = &self.document.diagrams[&d];
                Ok(
                    json!({"diagram":d,"object":diag.blocks.get(&id).map(|v|json!(v)).or_else(||diag.arrows.get(&id).map(|v|json!(v))).or_else(||diag.junctions.get(&id).map(|v|json!(v))).unwrap()}),
                )
            }
            Command::BlockTransferPreview { block, destination } => {
                self.preview_transfer(block, destination)
            }
            Command::BlockTransfer { block, destination } => self.transfer(block, destination),
            Command::BlockCreate {
                diagram,
                pos,
                title,
            } => {
                let d = diagram.unwrap_or(self.view.diagram);
                let id = self.allocate_id();
                let number = self.next_number(d)?;
                let pos = clamp_block(&self.document, pos);
                self.diagram_mut(d)?.blocks.insert(
                    id,
                    Block {
                        id,
                        title: if title.is_empty() {
                            "Function".into()
                        } else {
                            title
                        },
                        number,
                        pos,
                        size: DEFAULT_BLOCK_SIZE,
                        price: None,
                        color: None,
                        child: None,
                        extra: Extra::new(),
                    },
                );
                Ok(json!({"id":id}))
            }
            Command::BlockUpdate {
                id,
                title,
                price,
                clear_price,
            } => {
                let diagram = self.object_diagram(id)?;
                let b = self.block_mut(id)?;
                if let Some(t) = title {
                    b.title = t.replace('\r', "");
                }
                if clear_price {
                    b.price = None;
                } else if let Some(p) = price {
                    b.price = Some(p);
                }
                self.refresh_calls(Some(diagram));
                Ok(json!({}))
            }
            Command::BlockResize { id, size } => {
                if !size.finite() || size.x <= 0. || size.y <= 0. {
                    return Err(error(
                        "invalid_arguments",
                        "Block size must be finite and positive",
                    ));
                }
                let d = self.object_diagram(id)?;
                if !routing::resize_block(&mut self.document, d, id, size) {
                    return Err(error("not_found", "Block not found"));
                }
                Ok(json!({}))
            }
            Command::ObjectsMove { positions } => {
                let moved: BTreeSet<_> = positions.keys().copied().collect();
                let before = self.document.clone();
                for (id, pos) in positions {
                    let d = self.object_diagram(id)?;
                    let bounds = self.document.content();
                    let diag = self.diagram_mut(d)?;
                    if let Some(b) = diag.blocks.get_mut(&id) {
                        b.pos = clamp_block_position(bounds, pos, b.size);
                    } else if let Some(j) = diag.junctions.get_mut(&id) {
                        j.pos = pos;
                    } else {
                        return Err(error(
                            "invalid_arguments",
                            "Use arrow_update for arrow geometry",
                        ));
                    }
                }
                routing::normalize_moves(&before, &mut self.document, &moved);
                Ok(json!({}))
            }
            Command::ObjectsDelete { ids } => {
                let mut model_changed = ids.is_empty()
                    && self
                        .document
                        .diagrams
                        .get(&self.view.diagram)
                        .is_some_and(|d| d.supplement.is_none());
                for id in &ids {
                    let diagram = self.object_diagram(*id)?;
                    model_changed |= self.document.diagrams[&diagram].supplement.is_none();
                }
                let parents: BTreeSet<_> = ids
                    .iter()
                    .filter(|id| self.document.block(**id).is_some())
                    .filter_map(|id| self.document.diagram_of(*id))
                    .filter_map(|d| self.document.diagrams[&d].parent_block)
                    .collect();
                for id in ids {
                    if self.document.diagram_of(id).is_some() {
                        self.delete_object(id)?;
                    }
                }
                for parent in parents {
                    if self.document.block(parent).is_some() {
                        self.renumber_children(parent)?;
                    }
                }
                if model_changed {
                    self.refresh_calls(None);
                    self.refresh_interfaces()?;
                }
                Ok(json!({}))
            }
            Command::NumbersSwap { first, second } => {
                let diagram = self.object_diagram(first)?;
                if diagram != self.object_diagram(second)? {
                    return Err(error(
                        "invalid_arguments",
                        "Blocks must belong to the same diagram",
                    ));
                }
                let a = self
                    .document
                    .block(first)
                    .ok_or_else(|| error("not_found", "First block not found"))?
                    .number
                    .clone();
                let b = self
                    .document
                    .block(second)
                    .ok_or_else(|| error("not_found", "Second block not found"))?
                    .number
                    .clone();
                self.block_mut(first)?.number = b;
                self.block_mut(second)?.number = a;
                self.renumber_children(first)?;
                self.renumber_children(second)?;
                self.refresh_calls(Some(diagram));
                Ok(json!({}))
            }
            Command::ArrowCreate {
                diagram,
                from,
                to,
                label,
            } => {
                let d = diagram.unwrap_or(self.view.diagram);
                let id = self.create_arrow(d, from, to, label)?;
                if self.document.diagrams[&d].supplement.is_none() {
                    self.refresh_interfaces()?;
                }
                Ok(json!({"id":id}))
            }
            Command::TunnelLink { arrow, parent } => {
                let sheet = self.object_diagram(arrow)?;
                if let Some(id) = parent {
                    let a = self.document.diagrams[&sheet]
                        .arrows
                        .get(&arrow)
                        .ok_or_else(|| error("invalid_arguments", "Select an arrow"))?;
                    if !icom::tunnel_targets(&self.document, sheet, a)
                        .iter()
                        .any(|&(_, target)| target == id)
                    {
                        return Err(error(
                            "invalid_arguments",
                            "Choose a tunneled attachment on a matching ancestor block",
                        ));
                    }
                }
                self.arrow_mut(arrow)?.tunnel_parent = parent;
                Ok(json!({}))
            }
            Command::ArrowUpdate {
                id,
                from,
                to,
                label,
                label_offset,
                label_hidden,
                bends,
            } => {
                let d = self.object_diagram(id)?;
                let geometry_changed = from.is_some() || to.is_some() || bends.is_some();
                let inherited = self.arrow_mut(id)?.interface.is_some();
                if inherited && label.is_some() {
                    return Err(error(
                        "locked_label",
                        "Interface labels inherit their parent arrow",
                    ));
                }
                let a = self.arrow_mut(id)?;
                if let Some(v) = from {
                    a.from = v;
                }
                if let Some(v) = to {
                    a.to = v;
                }
                if let Some(v) = label {
                    a.label = v;
                    a.label_source = None;
                    a.label_hidden = false;
                }
                if let Some(v) = label_offset {
                    a.label_offset = v;
                }
                if let Some(v) = label_hidden {
                    a.label_hidden = v;
                }
                if let Some(v) = bends {
                    a.bends = v;
                }
                if geometry_changed {
                    self.normalize_arrow_geometry(d, id);
                }
                self.propagate_labels(id);
                if self.document.diagrams[&d].supplement.is_none() {
                    self.sync_tunnels(id)?;
                    self.refresh_interfaces()?;
                }
                Ok(json!({}))
            }
            Command::ArrowBranch { id, point, target } => {
                let d = self.object_diagram(id)?;
                let original = self.document.diagrams[&d]
                    .arrows
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| error("not_found", "Arrow not found"))?;
                if original.call_ref.is_some() {
                    return Err(error("invalid_arguments", "Cannot branch a call mechanism"));
                }
                let junction = self.allocate_id();
                self.diagram_mut(d)?.junctions.insert(
                    junction,
                    Junction {
                        id: junction,
                        pos: point,
                        extra: Extra::new(),
                    },
                );
                let mid = Endpoint::new(Anchor::Junction { id: junction });
                self.arrow_mut(id)?.to = mid.clone();
                let boundary_at_end = matches!(original.to.anchor, Anchor::Boundary { .. });
                let target_block = match original.to.anchor {
                    Anchor::Block { id, .. } => Some(id),
                    _ => None,
                };
                let forward =
                    self.create_arrow(d, mid.clone(), original.to, original.label.clone())?;
                // References follow the segment still carrying the original endpoint.
                if boundary_at_end {
                    let a = self.arrow_mut(id)?;
                    let interface = a.interface.take();
                    let tunnel = a.tunnel_parent.take();
                    let a = self.arrow_mut(forward)?;
                    a.interface = interface;
                    a.tunnel_parent = tunnel;
                }
                if let Some(block) = target_block {
                    for sheet in self.document.diagrams.values_mut() {
                        for lower in sheet.arrows.values_mut() {
                            if sheet.parent_block == Some(block)
                                && let Some(i) = &mut lower.interface
                                && i.parent_arrow == id
                                && i.port != Port::Output
                            {
                                i.parent_arrow = forward;
                            }
                            if lower.tunnel_parent == Some(id)
                                && matches!(lower.from.anchor, Anchor::Boundary { .. })
                            {
                                lower.tunnel_parent = Some(forward);
                            }
                        }
                    }
                }
                let source = original.label_source.unwrap_or(id);
                {
                    let a = self.arrow_mut(forward)?;
                    a.label_source = Some(source);
                    a.label_hidden = !a.label.is_empty();
                }
                let branch = if let Some(to) = target {
                    let n = self.create_arrow(d, mid, to, original.label)?;
                    let a = self.arrow_mut(n)?;
                    a.label_source = Some(source);
                    a.label_hidden = !a.label.is_empty();
                    Some(n)
                } else {
                    None
                };
                if self.document.diagrams[&d].supplement.is_none() {
                    self.refresh_interfaces()?;
                }
                Ok(json!({"junction":junction,"forward":forward,"branch":branch}))
            }
            Command::InterfaceConnect { id, endpoint } => {
                let a = self.arrow_mut(id)?;
                let iface = a
                    .interface
                    .as_mut()
                    .ok_or_else(|| error("invalid_arguments", "Not an interface arrow"))?;
                if !iface.stub {
                    return Err(error("invalid_arguments", "Interface is already connected"));
                }
                if iface.port == Port::Output {
                    a.from = endpoint;
                } else {
                    a.to = endpoint;
                }
                iface.stub = false;
                Ok(json!({}))
            }
            Command::InterfaceMove { id, t } => {
                let a = self.arrow_mut(id)?;
                let iface = a
                    .interface
                    .as_mut()
                    .ok_or_else(|| error("invalid_arguments", "Not an interface arrow"))?;
                iface.t = t;
                for ep in [&mut a.from, &mut a.to] {
                    if let Anchor::Boundary { t: old, .. } = &mut ep.anchor {
                        *old = t;
                    }
                }
                Ok(json!({}))
            }
            Command::CallMechanism {
                block,
                reference,
                t,
            } => {
                let d = self.object_diagram(block)?;
                if block == reference || self.object_diagram(reference)? != d {
                    return Err(error(
                        "invalid_arguments",
                        "Reference must be a different block in this diagram",
                    ));
                }
                let target = self
                    .document
                    .block(reference)
                    .ok_or_else(|| error("not_found", "Reference not found"))?;
                if target.number == "A0" {
                    return Err(error("invalid_arguments", "A0 cannot be a call reference"));
                }
                if self.document.diagrams[&d].arrows.values().any(|a| {
                    a.call_ref.is_some() && matches!(a.to.anchor,Anchor::Block{id,..}if id==block)
                }) {
                    return Err(error("already_exists", "Call mechanism already exists"));
                }
                let label = format!("{} {}", target.number, target.title);
                let id = self.allocate_id();
                let a = Arrow {
                    id,
                    from: Endpoint::new(Anchor::Boundary {
                        port: Port::Mechanism,
                        t,
                    }),
                    to: Endpoint::new(Anchor::Block {
                        id: block,
                        port: Port::Mechanism,
                        t: 0.5,
                    }),
                    label,
                    label_offset: Point::default(),
                    label_hidden: false,
                    label_source: None,
                    bends: vec![],
                    color: None,
                    interface: None,
                    call_ref: Some(reference),
                    tunnel_parent: None,
                    extra: Extra::new(),
                };
                self.diagram_mut(d)?.arrows.insert(id, a);
                Ok(json!({"id":id}))
            }
            Command::ColorsSet { ids, color } => {
                if color.as_ref().is_some_and(|c| !valid_color(c)) {
                    return Err(error("invalid_arguments", "Expected #rrggbb"));
                }
                for id in ids {
                    let d = self.object_diagram(id)?;
                    let diag = self.diagram_mut(d)?;
                    if let Some(b) = diag.blocks.get_mut(&id) {
                        b.color = color.clone();
                    } else if let Some(a) = diag.arrows.get_mut(&id) {
                        a.color = color.clone();
                    } else {
                        return Err(error(
                            "invalid_arguments",
                            "Only blocks and arrows can have colors",
                        ));
                    }
                }
                Ok(json!({}))
            }
            Command::DiagramState { diagram, state } => {
                self.diagram_mut(diagram.unwrap_or(self.view.diagram))?
                    .state = state;
                Ok(json!({}))
            }
            Command::SupplementCreate {
                source,
                kind,
                title,
            } => {
                let original = self
                    .document
                    .diagrams
                    .get(&source)
                    .filter(|d| d.supplement.is_none())
                    .ok_or_else(|| error("invalid_arguments", "Select a source IDEF0 diagram"))?
                    .clone();
                let id = self.allocate_id();
                let mut diagram = match kind {
                    SupplementKind::NodeTree => Diagram::empty(id, None),
                    SupplementKind::Feo => self.copy_for_exposition(original, id),
                };
                diagram.supplement = Some(Supplement {
                    kind,
                    source,
                    title: title.trim().to_owned(),
                    notes: String::new(),
                });
                self.document
                    .features
                    .required
                    .insert(SUPPLEMENT_FEATURE.into());
                self.document.diagrams.insert(id, diagram);
                Ok(json!({"diagram":id}))
            }
            Command::SupplementUpdate {
                diagram,
                title,
                notes,
            } => {
                let supplement = self
                    .diagram_mut(diagram)?
                    .supplement
                    .as_mut()
                    .ok_or_else(|| error("invalid_arguments", "Select a supplementary diagram"))?;
                if let Some(title) = title {
                    supplement.title = title.trim().to_owned();
                }
                if let Some(notes) = notes {
                    supplement.notes = notes.replace('\r', "");
                }
                Ok(json!({}))
            }
            Command::SupplementDelete { diagram } => {
                if self.diagram_mut(diagram)?.supplement.is_none() {
                    return Err(error("invalid_arguments", "Select a supplementary diagram"));
                }
                self.delete_diagram(diagram);
                Ok(json!({}))
            }
            Command::Decompose { block } => {
                let diagram = self.object_diagram(block)?;
                if self.document.diagrams[&diagram].supplement.is_some() {
                    return Err(error(
                        "invalid_arguments",
                        "Decompose functions in the source diagram",
                    ));
                }
                let existing = self
                    .document
                    .block(block)
                    .ok_or_else(|| error("not_found", "Block not found"))?
                    .child;
                let id = if let Some(id) = existing {
                    id
                } else {
                    let id = self.allocate_id();
                    self.document
                        .diagrams
                        .insert(id, Diagram::empty(id, Some(block)));
                    self.block_mut(block)?.child = Some(id);
                    id
                };
                self.refresh_interfaces()?;
                self.navigate(id);
                Ok(json!({"diagram":id}))
            }
            Command::Navigate { diagram } => {
                if !self.document.diagrams.contains_key(&diagram) {
                    return Err(error("not_found", "Diagram not found"));
                }
                self.navigate(diagram);
                Ok(json!({}))
            }
            Command::NavigateUp {} => {
                let d = &self.document.diagrams[&self.view.diagram];
                if let Some(supplement) = &d.supplement {
                    self.navigate(supplement.source);
                } else if let Some(b) = d.parent_block {
                    self.navigate(self.object_diagram(b)?);
                }
                Ok(json!({}))
            }
            Command::SelectionSet { ids } => {
                for id in &ids {
                    if self.object_diagram(*id)? != self.view.diagram {
                        return Err(error(
                            "invalid_arguments",
                            "Selection must be in the active diagram",
                        ));
                    }
                }
                self.view.selection = ids.into_iter().collect();
                Ok(json!({}))
            }
            Command::ViewSet {
                zoom,
                center,
                theme,
            } => {
                if let Some(z) = zoom {
                    if !z.is_finite() || !(0.05..=40.).contains(&z) {
                        return Err(error("invalid_arguments", "Zoom must be in [0.05, 40]"));
                    }
                    self.view.zoom = z;
                }
                if let Some(p) = center {
                    if !p.finite() {
                        return Err(error("invalid_arguments", "Invalid view center"));
                    }
                    self.view.center = p;
                }
                if let Some(t) = theme {
                    self.view.theme = t;
                }
                Ok(json!({}))
            }
            Command::GridSet { enabled, spacing } => {
                if spacing.is_some_and(|v| !v.is_finite() || !(1.0..=50.0).contains(&v)) {
                    return Err(error(
                        "invalid_arguments",
                        "Grid spacing must be in [1, 50] mm",
                    ));
                }
                self.view.grid.enabled = enabled;
                if let Some(spacing) = spacing {
                    self.view.grid.spacing = spacing;
                }
                Ok(json!({}))
            }
            Command::LanguageSet { language } => {
                if !crate::localization::supported(&language) {
                    return Err(error(
                        "invalid_arguments",
                        format!(
                            "Supported languages: {}",
                            crate::localization::LANGUAGES
                                .iter()
                                .map(|(code, _)| *code)
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    ));
                }
                #[cfg(target_arch = "wasm32")]
                if !crate::localization::catalog_available(&language) {
                    return Err(error("language_unavailable", "Download the language pack first"));
                }
                self.view.language = language;
                Ok(json!({}))
            }
            Command::ViewFit {} => {
                self.view.center = Point::default();
                self.view.zoom = 1.;
                Ok(json!({}))
            }
            Command::Undo {} => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                    self.document = self.history[self.cursor].clone();
                }
                Ok(json!({}))
            }
            Command::Redo {} => {
                if self.cursor + 1 < self.history.len() {
                    self.cursor += 1;
                    self.document = self.history[self.cursor].clone();
                }
                Ok(json!({}))
            }
            Command::Validate {} => Ok(json!(crate::validation::validate(&self.document))),
            Command::CalculatePrices {} => {
                let mut count = 0;
                self.recalculate(self.document.root, &mut count)?;
                Ok(json!({"updated_blocks":count}))
            }
            Command::ExportMarkdown {} => {
                Ok(json!({"text":crate::render::markdown(&self.document)}))
            }
            Command::ExportSvg { diagram, light } => {
                let d = diagram.unwrap_or(self.view.diagram);
                if !self.document.diagrams.contains_key(&d) {
                    return Err(error("not_found", "Diagram not found"));
                }
                Ok(
                    json!({"text":crate::render::svg_localized(&self.document,d,!light&&(self.view.theme==Theme::Dark||self.view.theme==Theme::System&&self.view.resolved_dark),None,&self.view.language)}),
                )
            }
            Command::ExportPdf {
                all,
                number_pages,
                light,
            } => {
                let ids = if all {
                    let mut ids = Vec::new();
                    for source in self.order() {
                        ids.push(source);
                        ids.extend(
                            self.document
                                .diagrams
                                .values()
                                .filter(|d| {
                                    d.supplement.as_ref().is_some_and(|s| s.source == source)
                                })
                                .map(|d| d.id),
                        );
                    }
                    ids
                } else {
                    vec![self.view.diagram]
                };
                let bytes = crate::render::pdf_localized(
                    &self.document,
                    &ids,
                    number_pages,
                    !light
                        && (self.view.theme == Theme::Dark
                            || self.view.theme == Theme::System && self.view.resolved_dark),
                    &self.view.language,
                )?;
                Ok(json!({"bytes":bytes,"mime":"application/pdf"}))
            }
            Command::ExtensionSet {
                namespace,
                version,
                data,
            } => {
                if namespace.is_empty() || version == 0 {
                    return Err(error(
                        "invalid_arguments",
                        "Extension namespace and positive version required",
                    ));
                }
                self.document
                    .extensions
                    .insert(namespace, json!({"version":version,"data":data}));
                Ok(json!({}))
            }
            Command::Transaction { commands } => {
                if commands.len() > 1000 {
                    return Err(error(
                        "invalid_arguments",
                        "At most 1000 commands per transaction",
                    ));
                }
                let mut results = vec![];
                for c in commands {
                    if !c.edits_document() || matches!(c, Command::Transaction { .. }) {
                        return Err(error(
                            "invalid_arguments",
                            "Transactions accept non-nested document edits only",
                        ));
                    }
                    results.push(self.apply(c)?);
                }
                Ok(json!(results))
            }
        }
    }
    pub fn order(&self) -> Vec<Id> {
        fn visit(doc: &Document, id: Id, out: &mut Vec<Id>) {
            out.push(id);
            for b in doc.diagrams[&id].blocks.values() {
                if let Some(c) = b.child {
                    visit(doc, c, out);
                }
            }
        }
        let mut out = vec![];
        visit(&self.document, self.document.root, &mut out);
        out
    }
    fn navigate(&mut self, diagram: Id) {
        if self.document.diagrams[&diagram].supplement.is_some()
            || self
                .document
                .diagrams
                .get(&self.view.diagram)
                .is_some_and(|d| d.supplement.is_some())
        {
            self.view.center = Point::default();
            self.view.zoom = 1.;
        }
        self.view.diagram = diagram;
        self.view.selection.clear();
    }
    fn copy_for_exposition(&mut self, mut diagram: Diagram, id: Id) -> Diagram {
        diagram.id = id;
        diagram.parent_block = None;
        diagram
            .arrows
            .retain(|_, a| !a.interface.as_ref().is_some_and(|i| i.stub));
        let ids: BTreeMap<_, _> = diagram
            .blocks
            .keys()
            .chain(diagram.junctions.keys())
            .chain(diagram.arrows.keys())
            .map(|&old| (old, self.allocate_id()))
            .collect();
        diagram.blocks = diagram
            .blocks
            .into_values()
            .map(|mut b| {
                b.id = ids[&b.id];
                b.child = None;
                (b.id, b)
            })
            .collect();
        diagram.junctions = diagram
            .junctions
            .into_values()
            .map(|mut j| {
                j.id = ids[&j.id];
                (j.id, j)
            })
            .collect();
        diagram.arrows = diagram
            .arrows
            .into_values()
            .map(|mut a| {
                a.id = ids[&a.id];
                a.interface = None;
                a.tunnel_parent = None;
                a.call_ref = a.call_ref.map(|old| ids[&old]);
                if let Some(old) = a.label_source {
                    a.label_source = ids.get(&old).copied();
                    if a.label_source.is_none() {
                        a.label_hidden = false;
                    }
                }
                for endpoint in [&mut a.from, &mut a.to] {
                    match &mut endpoint.anchor {
                        Anchor::Block { id, .. } | Anchor::Junction { id } => *id = ids[id],
                        Anchor::Boundary { .. } => {}
                    }
                }
                (a.id, a)
            })
            .collect();
        diagram
    }
    fn tree(&self, id: Id) -> Value {
        let d = &self.document.diagrams[&id];
        json!({"diagram":id,"node":self.document.node(id),"title":self.document.title(id),"blocks":d.blocks.values().map(|b|json!({"id":b.id,"number":b.number,"title":b.title,"child":b.child.map(|c|self.tree(c))})).collect::<Vec<_>>()})
    }
    fn next_number(&self, d: Id) -> Result<String> {
        let diag = self
            .document
            .diagrams
            .get(&d)
            .ok_or_else(|| error("not_found", "Diagram not found"))?;
        if d == self.document.root {
            return Ok(format!("A{}", "0".repeat(diag.blocks.len() + 1)));
        }
        let prefix = self
            .document
            .model_node(diag.supplement.as_ref().map_or(d, |s| s.source));
        if diag.supplement.is_some() && prefix == "A-0" {
            let used: BTreeSet<_> = diag.blocks.values().map(|b| b.number.as_str()).collect();
            return Ok((0..)
                .map(|n| format!("A{n}"))
                .find(|n| !used.contains(n.as_str()))
                .unwrap());
        }
        let prefix = if prefix == "A0" {
            "A".to_string()
        } else {
            prefix
        };
        let used: BTreeSet<_> = diag
            .blocks
            .values()
            .filter_map(|b| b.number.strip_prefix(&prefix)?.parse::<u32>().ok())
            .collect();
        let n = (1..).find(|n| !used.contains(n)).unwrap();
        Ok(format!("{prefix}{n}"))
    }
    fn create_arrow(&mut self, d: Id, from: Endpoint, to: Endpoint, label: String) -> Result<Id> {
        let id = self.allocate_id();
        self.diagram_mut(d)?.arrows.insert(
            id,
            Arrow {
                id,
                from,
                to,
                label,
                label_offset: Point::default(),
                label_hidden: false,
                label_source: None,
                bends: vec![],
                color: None,
                interface: None,
                call_ref: None,
                tunnel_parent: None,
                extra: Extra::new(),
            },
        );
        self.normalize_arrow_geometry(d, id);
        Ok(id)
    }
    fn normalize_arrow_geometry(&mut self, d: Id, id: Id) {
        routing::normalize_arrow(&mut self.document, d, id);
    }
    fn renumber_children(&mut self, id: Id) -> Result<()> {
        let b = self.document.block(id).unwrap().clone();
        if let Some(c) = b.child {
            let mut children = self.document.diagrams[&c]
                .blocks
                .values()
                .collect::<Vec<_>>();
            children.sort_by(|a, b| a.number.cmp(&b.number));
            let ids = children.into_iter().map(|b| b.id).collect::<Vec<_>>();
            for (i, child) in ids.into_iter().enumerate() {
                self.block_mut(child)?.number = if b.number == "A0" {
                    format!("A{}", i + 1)
                } else {
                    format!("{}{}", b.number, i + 1)
                };
                self.renumber_children(child)?;
            }
        }
        Ok(())
    }
    fn refresh_calls(&mut self, changed: Option<Id>) {
        let supplement = changed.filter(|id| self.document.diagrams[id].supplement.is_some());
        let in_scope = |d: &Diagram| supplement.map_or(d.supplement.is_none(), |id| d.id == id);
        let labels: BTreeMap<Id, String> = self
            .document
            .diagrams
            .values()
            .filter(|d| in_scope(d))
            .flat_map(|d| {
                d.blocks
                    .values()
                    .map(|b| (b.id, format!("{} {}", b.number, b.title)))
            })
            .collect();
        for d in self.document.diagrams.values_mut() {
            if !in_scope(d) {
                continue;
            }
            for a in d.arrows.values_mut() {
                if let Some(id) = a.call_ref
                    && let Some(l) = labels.get(&id)
                {
                    a.label = l.clone();
                }
            }
        }
    }
    fn propagate_labels(&mut self, id: Id) {
        let mut pending = vec![id];
        let mut visited = BTreeSet::new();
        while let Some(source) = pending.pop() {
            if !visited.insert(source) {
                continue;
            }
            let label = self
                .document
                .diagrams
                .values()
                .find_map(|d| d.arrows.get(&source).map(|a| a.label.clone()));
            if let Some(label) = label {
                for d in self.document.diagrams.values_mut() {
                    for a in d.arrows.values_mut() {
                        if a.label_source == Some(source) {
                            a.label = label.clone();
                            a.label_hidden = !label.is_empty();
                            pending.push(a.id);
                        }
                    }
                }
            }
        }
    }
    fn delete_object(&mut self, id: Id) -> Result<()> {
        let d = self.object_diagram(id)?;
        if let Some(child) = self.document.diagrams[&d]
            .blocks
            .get(&id)
            .and_then(|b| b.child)
        {
            self.delete_diagram(child);
        }
        let diag = self.diagram_mut(d)?;
        diag.blocks.remove(&id);
        diag.junctions.remove(&id);
        diag.arrows.remove(&id);
        let removed: Vec<_> = diag
            .arrows
            .values()
            .filter(|a| ep_has(&a.from, id) || ep_has(&a.to, id) || a.call_ref == Some(id))
            .map(|a| a.id)
            .collect();
        let removed_set: BTreeSet<_> = removed.iter().copied().chain([id]).collect();
        for a in removed {
            diag.arrows.remove(&a);
        }
        for a in diag.arrows.values_mut() {
            if a.label_source.is_some_and(|s| removed_set.contains(&s)) {
                a.label_source = None;
                a.label_hidden = false;
            }
        }
        let used: BTreeSet<_> = diag
            .arrows
            .values()
            .flat_map(|a| [&a.from, &a.to])
            .filter_map(|ep| {
                if let Anchor::Junction { id } = ep.anchor {
                    Some(id)
                } else {
                    None
                }
            })
            .collect();
        diag.junctions.retain(|id, _| used.contains(id));
        Ok(())
    }
    fn delete_diagram(&mut self, id: Id) {
        if let Some(d) = self.document.diagrams.remove(&id) {
            if d.supplement.is_none() {
                self.document
                    .diagrams
                    .retain(|_, other| !other.supplement.as_ref().is_some_and(|s| s.source == id));
            }
            for b in d.blocks.values() {
                if let Some(c) = b.child {
                    self.delete_diagram(c);
                }
            }
        }
        if !self
            .document
            .diagrams
            .values()
            .any(|d| d.supplement.is_some())
        {
            self.document.features.required.remove(SUPPLEMENT_FEATURE);
        }
    }
    fn recalculate(&mut self, d: Id, count: &mut usize) -> Result<Option<f64>> {
        let ids = self.document.diagrams[&d]
            .blocks
            .keys()
            .copied()
            .collect::<Vec<_>>();
        let mut sum = 0.;
        let mut any = false;
        for id in ids {
            let child = self.document.block(id).unwrap().child;
            if let Some(c) = child
                && let Some(p) = self.recalculate(c, count)?
            {
                let b = self.block_mut(id)?;
                if b.price != Some(p) {
                    b.price = Some(p);
                    *count += 1;
                }
            }
            if let Some(p) = self.document.block(id).unwrap().price {
                sum += p;
                any = true;
            }
        }
        Ok(any.then_some(sum))
    }
    pub(crate) fn refresh_interfaces(&mut self) -> Result<()> {
        let parents = self.order();
        for d in parents {
            let blocks = self.document.diagrams[&d]
                .blocks
                .values()
                .filter_map(|b| b.child.map(|c| (b.clone(), c)))
                .collect::<Vec<_>>();
            for (block, child) in blocks {
                let parent_arrows = self.document.diagrams[&d]
                    .arrows
                    .values()
                    .filter(|a| a.call_ref.is_none())
                    .cloned()
                    .collect::<Vec<_>>();
                let mut wanted = BTreeSet::new();
                for a in parent_arrows {
                    let ep = if ep_has(&a.from, block.id) {
                        Some(&a.from)
                    } else if ep_has(&a.to, block.id) {
                        Some(&a.to)
                    } else {
                        None
                    };
                    let Some(ep) = ep else { continue };
                    let Anchor::Block { port, t, .. } = ep.anchor else {
                        continue;
                    };
                    wanted.insert(a.id);
                    let existing = self.document.diagrams[&child]
                        .arrows
                        .values()
                        .find(|x| x.interface.as_ref().is_some_and(|i| i.parent_arrow == a.id))
                        .map(|x| x.id);
                    if let Some(id) = existing {
                        let v = self.arrow_mut(id)?;
                        v.label = if ep.tunneled {
                            String::new()
                        } else {
                            a.label.clone()
                        };
                        if let Some(i) = &mut v.interface {
                            i.port = port;
                        }
                        for e in [&mut v.from, &mut v.to] {
                            if let Anchor::Boundary { port: p, .. } = &mut e.anchor {
                                *p = port;
                                e.tunneled = ep.tunneled;
                            }
                        }
                        self.propagate_labels(id);
                    } else {
                        let edge = Endpoint {
                            anchor: Anchor::Boundary { port, t },
                            tunneled: ep.tunneled,
                        };
                        let id = self.create_arrow(
                            child,
                            edge.clone(),
                            edge,
                            if ep.tunneled { String::new() } else { a.label },
                        )?;
                        self.arrow_mut(id)?.interface = Some(Interface {
                            parent_arrow: a.id,
                            port,
                            t,
                            stub: true,
                        });
                    }
                }
                self.diagram_mut(child)?.arrows.retain(|_, a| {
                    a.interface
                        .as_ref()
                        .is_none_or(|i| wanted.contains(&i.parent_arrow))
                });
            }
        }
        Ok(())
    }
    fn sync_tunnels(&mut self, id: Id) -> Result<()> {
        let d = self.object_diagram(id)?;
        let a = self.document.diagrams[&d].arrows[&id].clone();
        if let Some(i) = a.interface
            && let Some(block) = self.document.diagrams[&d].parent_block
        {
            let tunneled = if i.port == Port::Output {
                a.to.tunneled
            } else {
                a.from.tunneled
            };
            let parent = self.arrow_mut(i.parent_arrow)?;
            if ep_has(&parent.from, block) {
                parent.from.tunneled = tunneled;
            }
            if ep_has(&parent.to, block) {
                parent.to.tunneled = tunneled;
            }
        }
        Ok(())
    }
}
fn ep_has(ep: &Endpoint, id: Id) -> bool {
    matches!(ep.anchor,Anchor::Block{id:x,..}|Anchor::Junction{id:x}if x==id)
}
pub fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn clamp_block(doc: &Document, p: Point) -> Point {
    clamp_block_position(doc.content(), p, DEFAULT_BLOCK_SIZE)
}
pub fn clamp_block_position((min, max): (Point, Point), p: Point, size: Point) -> Point {
    Point::new(
        p.x.clamp(min.x, (max.x - size.x).max(min.x)),
        p.y.clamp(min.y, (max.y - size.y).max(min.y)),
    )
}
pub fn read_document(text: &str) -> Result<Document> {
    let mut value: Value =
        serde_json::from_str(text).map_err(|e| error("invalid_document", e.to_string()))?;
    crate::format::migrate(&mut value)?;
    if value["format"] != "erlu" || value["format_version"]["major"] != 1 {
        return Err(error(
            "unsupported_format",
            "Expected erlu format major 1; legacy Qt files are not supported",
        ));
    }
    let mut doc: Document = serde_json::from_value(value.clone())
        .map_err(|e| error("invalid_document", e.to_string()))?;
    doc.preserved = crate::model::unknown_fields(&value, &serde_json::to_value(&doc).unwrap());
    for (&id, version) in &mut doc.versions {
        let snapshot = std::sync::Arc::make_mut(&mut version.snapshot);
        if !snapshot.versions.is_empty()
            || snapshot.features.optional.contains(versions::FEATURE)
            || snapshot.features.required.contains(versions::FEATURE)
        {
            return Err(error(
                "invalid_document",
                "Saved versions cannot contain version history",
            ));
        }
        snapshot.preserved = crate::model::unknown_fields(
            &value["versions"][id.to_string()]["snapshot"],
            &serde_json::to_value(&snapshot).unwrap(),
        );
        validate_structure(snapshot)?;
    }
    validate_structure(&doc)?;
    Ok(doc)
}
pub fn validate_structure(doc: &Document) -> Result<()> {
    let fail = |s: &str| error("invalid_document", s);
    if doc.format != "erlu" || doc.format_version.major != 1 {
        return Err(error("unsupported_format", "Unsupported format major"));
    }
    crate::format::check_features(doc)?;
    for f in &doc.features.required {
        if !FEATURES.contains(&f.as_str()) {
            return Err(error(
                "unsupported_feature",
                format!("Required feature: {f}"),
            ));
        }
    }
    if !doc.features.required.contains("idef0") {
        return Err(fail("idef0 must be a required feature"));
    }
    if !["A1", "A2", "A3", "A4"].contains(&doc.meta.page_size.as_str()) {
        return Err(fail("Invalid page size"));
    }
    if !["1?", "?1", "1 ?", "? 1"].contains(&doc.meta.currency_placement.as_str()) {
        return Err(fail("Invalid currency placement"));
    }
    if !doc.diagrams.contains_key(&doc.root) || doc.diagrams[&doc.root].parent_block.is_some() {
        return Err(fail("Invalid root diagram"));
    }
    let mut seen = BTreeSet::new();
    let mut child_links = BTreeSet::new();
    let mut supplements = 0;
    if doc.id_sequence < 3 || doc.id_sequence > 9_007_199_254_740_990 {
        return Err(fail("Invalid ID allocator"));
    }
    for (&id, d) in &doc.diagrams {
        if id != d.id || id == 0 || !seen.insert(id) {
            return Err(fail("Duplicate or mismatched diagram ID"));
        }
        if d.notation != "idef0" {
            return Err(error(
                "unsupported_feature",
                format!("Notation {}", d.notation),
            ));
        }
        if let Some(s) = &d.supplement {
            supplements += 1;
            if id == doc.root
                || d.parent_block.is_some()
                || doc
                    .diagrams
                    .get(&s.source)
                    .is_none_or(|source| source.supplement.is_some())
            {
                return Err(fail("Invalid supplementary diagram source"));
            }
            if s.title.trim().is_empty()
                || s.title.chars().count() > MAX_SUPPLEMENT_TITLE
                || s.title.contains(['\n', '\r'])
                || s.notes.chars().count() > MAX_FEO_NOTES
            {
                return Err(error(
                    "invalid_arguments",
                    "Invalid supplementary diagram title or notes",
                ));
            }
            if s.kind == SupplementKind::NodeTree
                && (!s.notes.is_empty()
                    || !d.blocks.is_empty()
                    || !d.junctions.is_empty()
                    || !d.arrows.is_empty())
            {
                return Err(fail("The node tree is generated from its source"));
            }
        }
        for (&id, b) in &d.blocks {
            if id != b.id || id == 0 || !seen.insert(id) || !b.pos.finite() {
                return Err(fail("Invalid block identity/position"));
            }
            if !b.size.finite()
                || !b.corner().finite()
                || b.size.x < MIN_BLOCK_SIZE.x
                || b.size.y < MIN_BLOCK_SIZE.y
            {
                return Err(fail("Invalid block size"));
            }
            if b.price
                .is_some_and(|p| !p.is_finite() || !(0.0..=1e9).contains(&p))
            {
                return Err(fail("Price outside [0, 1e9]"));
            }
            if b.color.as_ref().is_some_and(|c| !valid_color(c)) {
                return Err(fail("Invalid block color"));
            }
            if let Some(c) = b.child
                && (d.supplement.is_some()
                    || !child_links.insert(c)
                    || doc
                        .diagrams
                        .get(&c)
                        .is_none_or(|d| d.parent_block != Some(id) || d.supplement.is_some()))
            {
                return Err(fail("Invalid decomposition link"));
            }
        }
        for (&id, j) in &d.junctions {
            if id != j.id || id == 0 || !seen.insert(id) || !j.pos.finite() {
                return Err(fail("Invalid junction"));
            }
        }
        for (&id, a) in &d.arrows {
            if id != a.id
                || id == 0
                || !seen.insert(id)
                || !a.label_offset.finite()
                || a.bends.iter().any(|p| !p.finite())
            {
                return Err(fail("Invalid arrow"));
            }
            if a.color.as_ref().is_some_and(|c| !valid_color(c)) {
                return Err(fail("Invalid arrow color"));
            }
            for ep in [&a.from, &a.to] {
                match ep.anchor {
                    Anchor::Block { id, t, .. } => {
                        if !d.blocks.contains_key(&id) || !t.is_finite() || !(0.0..=1.).contains(&t)
                        {
                            return Err(fail("Invalid block endpoint"));
                        }
                    }
                    Anchor::Junction { id } => {
                        if !d.junctions.contains_key(&id) {
                            return Err(fail("Invalid junction endpoint"));
                        }
                    }
                    Anchor::Boundary { t, .. } => {
                        if !t.is_finite() || !(0.0..=1.).contains(&t) {
                            return Err(fail("Invalid boundary endpoint"));
                        }
                    }
                }
            }
            let stub = a.interface.as_ref().is_some_and(|i| i.stub);
            if d.supplement.is_none() && a.call_ref.is_none() && !stub {
                if matches!(a.from.anchor,Anchor::Block{port,..}if port!=Port::Output)
                    || matches!(
                        a.to.anchor,
                        Anchor::Block {
                            port: Port::Output,
                            ..
                        }
                    )
                {
                    return Err(fail("Invalid arrow port direction"));
                }
                if matches!(a.from.anchor, Anchor::Boundary { .. })
                    && matches!(a.to.anchor, Anchor::Boundary { .. })
                {
                    return Err(fail("Arrow cannot connect two boundaries"));
                }
            }
            if let Some(i) = &a.interface {
                if !i.t.is_finite() || !(0.0..=1.).contains(&i.t) {
                    return Err(fail("Invalid interface position"));
                }
                let Some(parent) = d.parent_block.and_then(|b| doc.diagram_of(b)) else {
                    return Err(fail("Interface requires a parent"));
                };
                if !doc.diagrams[&parent].arrows.contains_key(&i.parent_arrow) {
                    return Err(fail("Missing parent interface arrow"));
                }
            }
            if a.label_source
                .is_some_and(|s| s == id || !d.arrows.contains_key(&s))
            {
                return Err(fail("Invalid inherited label"));
            }
            if a.call_ref.is_some_and(|r| !d.blocks.contains_key(&r)) {
                return Err(fail("Missing call reference"));
            }
        }
    }
    if !doc.versions.is_empty() && !doc.features.optional.contains(versions::FEATURE) {
        return Err(fail("Version history feature missing"));
    }
    for (&id, version) in &doc.versions {
        if id == 0
            || !seen.insert(id)
            || !versions::valid_name(&version.name)
            || version.snapshot.id_sequence > id
            || !version.snapshot.versions.is_empty()
        {
            return Err(fail("Invalid saved version"));
        }
    }
    if seen.iter().any(|id| *id >= doc.id_sequence) {
        return Err(fail("ID allocator must exceed every allocated ID"));
    }
    for diagram in doc.diagrams.values() {
        for arrow in diagram.arrows.values() {
            let mut ancestry = BTreeSet::new();
            let mut source = Some(arrow.id);
            while let Some(id) = source {
                if !ancestry.insert(id) {
                    return Err(fail("Cyclic label inheritance"));
                }
                source = diagram.arrows.get(&id).and_then(|a| a.label_source);
            }
        }
    }
    // Detect cycles and disconnected diagrams before recursive traversals.
    let mut visited = BTreeSet::new();
    let mut todo = vec![(doc.root, 0)];
    while let Some((id, depth)) = todo.pop() {
        if depth > 128 {
            return Err(fail("Decomposition depth exceeds 128 levels"));
        }
        if !visited.insert(id) {
            return Err(fail("Cyclic decomposition"));
        }
        for b in doc.diagrams[&id].blocks.values() {
            if let Some(c) = b.child {
                todo.push((c, depth + 1));
            }
        }
    }
    if visited.len() + supplements != doc.diagrams.len() {
        return Err(fail("Unreachable diagram"));
    }
    let used = |f: &str| doc.features.required.contains(f);
    if supplements > 0 && !used(SUPPLEMENT_FEATURE) {
        return Err(fail("Supplementary diagram feature missing"));
    }
    if !used("idef0.decomposition") && visited.len() > 1 {
        return Err(fail("Decomposition feature missing"));
    }
    for d in doc.diagrams.values() {
        if !used("abc.costs") && d.blocks.values().any(|b| b.price.is_some()) {
            return Err(fail("Cost feature missing"));
        }
        if !used("appearance.colors")
            && (d.blocks.values().any(|b| b.color.is_some())
                || d.arrows.values().any(|a| a.color.is_some()))
        {
            return Err(fail("Color feature missing"));
        }
        if !used("idef0.tunnels") && d.arrows.values().any(|a| a.from.tunneled || a.to.tunneled) {
            return Err(fail("Tunnel feature missing"));
        }
        if !used("idef0.calls") && d.arrows.values().any(|a| a.call_ref.is_some()) {
            return Err(fail("Call feature missing"));
        }
    }
    Ok(())
}
