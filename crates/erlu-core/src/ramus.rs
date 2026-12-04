//! Read Ramus project tables without extracting files or invoking external tools.
use crate::*;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::{Cursor, Read},
};
use zip::ZipArchive;

type Row = BTreeMap<String, String>;
type Table = Vec<Row>;
fn invalid(msg: impl ToString) -> Error {
    error("ramus_import", msg.to_string())
}
fn field<'a>(row: &'a Row, key: &str) -> Result<&'a str> {
    row.get(key)
        .map(String::as_str)
        .ok_or_else(|| invalid(format!("Missing {key}")))
}
fn num(row: &Row, key: &str) -> Result<i64> {
    field(row, key)?
        .parse()
        .map_err(|_| invalid(format!("Invalid {key}")))
}

fn table(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Table> {
    const LIMIT: u64 = 16 << 20;
    let file = zip.by_name(&format!("data/{name}.xml")).map_err(invalid)?;
    let mut xml = String::new();
    file.take(LIMIT + 1)
        .read_to_string(&mut xml)
        .map_err(invalid)?;
    if xml.len() as u64 > LIMIT {
        return Err(invalid("Ramus table exceeds 16 MiB"));
    }
    let doc = roxmltree::Document::parse_with_options(
        &xml,
        roxmltree::ParsingOptions {
            nodes_limit: 500_000,
            ..Default::default()
        },
    )
    .map_err(invalid)?;
    let root = doc.root_element();
    let section = |tag: &str| {
        root.children()
            .find(|n| n.has_tag_name(tag))
            .ok_or_else(|| invalid(format!("{name}: missing {tag}")))
    };
    let mut fields = BTreeMap::new();
    for f in section("fields")?.children().filter(|n| n.is_element()) {
        fields.insert(
            f.attribute("id"),
            f.attribute("name")
                .ok_or_else(|| invalid("Unnamed column"))?,
        );
    }
    section("data")?
        .children()
        .filter(|n| n.has_tag_name("row"))
        .map(|r| {
            r.children()
                .filter(|n| n.is_element())
                .map(|v| {
                    let key = fields
                        .get(&v.attribute("id"))
                        .ok_or_else(|| invalid("Unknown column"))?;
                    Ok((key.to_string(), v.text().unwrap_or("").to_owned()))
                })
                .collect()
        })
        .collect()
}

#[derive(Clone)]
pub struct Model {
    pub id: i64,
    pub title: String,
    qualifier: i64,
}
pub struct Project {
    pub models: Vec<Model>,
    classifiers: BTreeMap<i64, String>,
    elements: BTreeMap<i64, (i64, String)>,
    hierarchy: BTreeMap<i64, (i64, i64)>,
    rects: BTreeMap<i64, Row>,
    owners: BTreeMap<i64, i64>,
    streams: BTreeMap<i64, i64>,
    borders: BTreeMap<(i64, bool), Row>,
    unsupported: BTreeSet<i64>,
    foreign_blocks: BTreeSet<i64>,
    labels: BTreeMap<i64, String>,
}
pub struct Change {
    pub message: String,
    translation: Option<crate::localization::Message>,
    /// Ramus diagram owner or function whose sheet was omitted.
    pub source: Option<i64>,
    /// Imported sheet, or the closest surviving parent of an omitted sheet.
    pub diagram: Option<Id>,
}
impl Change {
    pub(crate) fn localized(
        diagram: Option<Id>,
        translation: impl Into<crate::localization::Message>,
    ) -> Self {
        let translation = translation.into();
        Self {
            message: translation.render("en"),
            translation: Some(translation),
            source: None,
            diagram,
        }
    }

    pub fn localized_message(&self, language: &str) -> String {
        self.translation.as_ref().map_or_else(
            || crate::localization::translate(language, &self.message),
            |message| message.render(language),
        )
    }

    fn at(source: i64, message: String) -> Self {
        Self {
            message,
            translation: None,
            source: Some(source),
            diagram: None,
        }
    }
}
pub struct Import {
    pub document: Document,
    pub changes: Vec<Change>,
    pub correspondence: Vec<String>,
}
impl Project {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(invalid)?;
        let mut attrs = BTreeMap::new();
        for r in table(&mut zip, "attributes")? {
            attrs.insert(
                field(&r, "ATTRIBUTE_NAME")?.to_owned(),
                num(&r, "ATTRIBUTE_ID")?,
            );
        }
        let attr = |key: &str| {
            attrs
                .get(key)
                .copied()
                .ok_or_else(|| invalid(format!("Missing {key}")))
        };
        let mut elements = BTreeMap::new();
        for r in table(&mut zip, "elements")? {
            elements.insert(
                num(&r, "ELEMENT_ID")?,
                (
                    num(&r, "QUALIFIER_ID")?,
                    field(&r, "ELEMENT_NAME")?.to_owned(),
                ),
            );
        }
        // Ramus can leave ELEMENT_NAME empty and store the displayed name in a text attribute.
        if let Some(name_attr) = attrs.get("Name")
            && zip
                .index_for_name("data/Core/attribute_texts.xml")
                .is_some()
        {
            for row in table(&mut zip, "Core/attribute_texts")? {
                if num(&row, "ATTRIBUTE_ID")? == *name_attr
                    && let Some((_, name)) = elements.get_mut(&num(&row, "ELEMENT_ID")?)
                    && let Some(value) = row.get("VALUE")
                {
                    name.clone_from(value);
                }
            }
        }
        let mut qualifiers = BTreeMap::new();
        for r in table(&mut zip, "qualifiers")? {
            if field(&r, "QUALIFIER_SYSTEM")?.eq_ignore_ascii_case("false") {
                qualifiers.insert(
                    num(&r, "QUALIFIER_ID")?,
                    field(&r, "QUALIFIER_NAME")?.to_owned(),
                );
            }
        }
        let mut models = Vec::new();
        for r in table(&mut zip, "Core/attribute_longs")? {
            if num(&r, "ATTRIBUTE_ID")? == attr("F_BASE_FUNCTION_QUALIFIER_ID")? {
                let qualifier = num(&r, "VALUE")?;
                if let Some(title) = qualifiers.get(&qualifier) {
                    models.push(Model {
                        id: num(&r, "ELEMENT_ID")?,
                        qualifier,
                        title: title.clone(),
                    });
                }
            }
        }
        let mut hierarchy = BTreeMap::new();
        for r in table(&mut zip, "Core/attribute_hierarchicals")? {
            if num(&r, "ATTRIBUTE_ID")? == attr("HierarchicalAttribute")? {
                hierarchy.insert(
                    num(&r, "ELEMENT_ID")?,
                    (
                        num(&r, "PARENT_ELEMENT_ID")?,
                        num(&r, "PREVIOUS_ELEMENT_ID")?,
                    ),
                );
            }
        }
        let mut rects = BTreeMap::new();
        for r in table(&mut zip, "IDEF0/attribute_rectangles")? {
            rects.insert(num(&r, "ELEMENT_ID")?, r);
        }
        let mut owners = BTreeMap::new();
        let mut streams = BTreeMap::new();
        for r in table(&mut zip, "Core/attribute_other_elements")? {
            let a = num(&r, "ATTRIBUTE_ID")?;
            if a == attr("F_FUNCTION_SECTOR")? {
                owners.insert(num(&r, "ELEMENT_ID")?, num(&r, "OTHER_ELEMENT")?);
            }
            if a == attr("F_SECTOR_STREAM")? {
                streams.insert(num(&r, "ELEMENT_ID")?, num(&r, "OTHER_ELEMENT")?);
            }
        }
        let mut borders = BTreeMap::new();
        for r in table(&mut zip, "IDEF0/attribute_sector_borders")? {
            let a = num(&r, "ATTRIBUTE_ID")?;
            if a == attr("F_SECTOR_BORDER_START")? || a == attr("F_SECTOR_BORDER_END")? {
                borders.insert(
                    (num(&r, "ELEMENT_ID")?, a == attr("F_SECTOR_BORDER_START")?),
                    r,
                );
            }
        }
        let mut foreign_blocks = BTreeSet::new();
        for r in table(&mut zip, "IDEF0/attribute_function_types")? {
            if !(0..=4).contains(&num(&r, "TYPE")?) {
                foreign_blocks.insert(num(&r, "ELEMENT_ID")?);
            }
        }
        let mut labels = BTreeMap::new();
        for r in table(&mut zip, "IDEF0/attribute_sectors")? {
            if let Some(text) = r.get("ALTERNATIVE_TEXT").filter(|s| !s.is_empty()) {
                labels.insert(num(&r, "ELEMENT_ID")?, text.clone());
            }
        }
        let mut unsupported = BTreeSet::new();
        if zip
            .index_for_name("data/IDEF0/attribute_decomposition_types.xml")
            .is_some()
        {
            for r in table(&mut zip, "IDEF0/attribute_decomposition_types")? {
                if num(&r, "TYPE")? != 0 {
                    unsupported.insert(num(&r, "ELEMENT_ID")?);
                }
            }
        }
        for model in &models {
            qualifiers.remove(&model.qualifier);
        }
        Ok(Self {
            classifiers: qualifiers,
            models,
            elements,
            hierarchy,
            rects,
            owners,
            streams,
            borders,
            unsupported,
            foreign_blocks,
            labels,
        })
    }
    fn attachment(
        &self,
        sector: i64,
        start: bool,
        diagram: &Diagram,
        blocks: &BTreeMap<i64, Id>,
    ) -> Result<(Attachment, i64, bool)> {
        let r = self
            .borders
            .get(&(sector, start))
            .ok_or_else(|| invalid("missing endpoint"))?;
        let cross = num(r, "CROSSPOINT")?;
        let function = num(r, "FUNCTION")?;
        let side = num(r, "BORDER_TYPE")?;
        let anchor = if function >= 0 {
            let id = *blocks
                .get(&function)
                .filter(|id| diagram.blocks.contains_key(id))
                .ok_or_else(|| invalid("missing block in diagram"))?;
            let p = port(num(r, "FUNCTION_TYPE")?)?;
            if start != (p == Port::Output) {
                return Err(invalid("invalid block port direction"));
            }
            Attachment::Block(id, p)
        } else if side >= 0 {
            let p = port(side)?;
            if start == (p == Port::Output) {
                return Err(invalid("invalid boundary direction"));
            }
            Attachment::Boundary(p)
        } else if cross >= 0 {
            Attachment::Junction(cross)
        } else {
            return Err(invalid("missing junction"));
        };
        Ok((anchor, cross, matches!(num(r, "TUNNEL_SOFT")?, 1 | 3)))
    }

    pub fn import(&self, model_id: i64) -> Result<Import> {
        let model = self
            .models
            .iter()
            .find(|m| m.id == model_id)
            .ok_or_else(|| invalid("Unknown model"))?;
        if self.unsupported.contains(&model.id) {
            return Err(invalid("Only IDEF0 models can be imported"));
        }
        let mut doc = Document::default();
        doc.diagrams.clear();
        doc.id_sequence = 2;
        doc.meta.title = model.title.clone();
        let mut changes = vec![Change { translation: None, source: None, diagram: None, message: "Block geometry is fitted to the ErLu sheet. Arrow routing, attachment positions and junction layout are regenerated. Classifiers, costs and presentation attributes are omitted.".into() }];
        let mut children: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        let mut remaining = BTreeSet::new();
        for (&id, (q, _)) in &self.elements {
            if *q == model.qualifier {
                remaining.insert(id);
                if let Some(&(parent, _)) = self.hierarchy.get(&id) {
                    children
                        .entry(if parent < 0 { model.id } else { parent })
                        .or_default()
                        .push(id);
                }
            }
        }
        let mut sheets = BTreeMap::new();
        let mut blocks = BTreeMap::new();
        let mut queue = VecDeque::from([(model.id, doc.root, None, String::new())]);
        let bounds = doc.content();
        while let Some((owner, sheet, parent, prefix)) = queue.pop_front() {
            let mut d = Diagram::empty(sheet, parent);
            sheets.insert(owner, sheet);
            d.extra = provenance(owner);
            let mut siblings = children.remove(&owner).unwrap_or_default();
            let mut previous = -1;
            let mut count = 0;
            let limit = if parent.is_none() { 1 } else { 9 };
            while !siblings.is_empty() {
                if count == limit {
                    for id in siblings.drain(..) {
                        remaining.remove(&id);
                        changes.push(Change::at(owner,format!("Diagram {owner}, block {id} omitted: diagram exceeds the limit of {limit} blocks.")));
                    }
                    break;
                }
                let index = siblings
                    .iter()
                    .position(|id| self.hierarchy[id].1 == previous)
                    .unwrap_or(0);
                let id = siblings.remove(index);
                previous = id;
                if self.foreign_blocks.contains(&id) {
                    remaining.remove(&id);
                    changes.push(Change::at(
                        owner,
                        format!("Block {id} omitted: unsupported function type."),
                    ));
                    continue;
                }
                if !remaining.remove(&id) {
                    return Err(invalid("Cyclic function hierarchy"));
                }
                let bid = allocate(&mut doc);
                count += 1;
                let number = if parent.is_none() {
                    "A0".into()
                } else {
                    format!("{prefix}{count}")
                };
                let mut child = None;
                if children.contains_key(&id)
                    && !self.unsupported.contains(&id)
                    && number.len() <= 128
                {
                    let cid = allocate(&mut doc);
                    queue.push_back((
                        id,
                        cid,
                        Some(bid),
                        if number == "A0" {
                            "A".into()
                        } else {
                            number.clone()
                        },
                    ));
                    child = Some(cid);
                }
                if child.is_none() && children.contains_key(&id) {
                    let reason = if self.unsupported.contains(&id) {
                        "unsupported decomposition notation"
                    } else {
                        "decomposition depth limit"
                    };
                    changes.push(Change::at(id, format!("Diagram {id} omitted: {reason}.")));
                }
                let (pos, size) = geometry(self.rects.get(&id), bounds, count);
                d.blocks.insert(
                    bid,
                    Block {
                        id: bid,
                        title: self.elements[&id].1.clone(),
                        number,
                        pos,
                        size,
                        price: None,
                        color: None,
                        child,
                        extra: provenance(id),
                    },
                );
                blocks.insert(id, bid);
            }
            if d.blocks.is_empty()
                && let Some(parent_id) = parent
            {
                sheets.remove(&owner);
                let parent_sheet = doc
                    .diagram_of(parent_id)
                    .ok_or_else(|| invalid("Missing decomposition owner"))?;
                doc.diagrams
                    .get_mut(&parent_sheet)
                    .unwrap()
                    .blocks
                    .get_mut(&parent_id)
                    .unwrap()
                    .child = None;
                changes.push(Change::at(
                    owner,
                    format!("Diagram {owner} omitted: no drawable functions."),
                ));
            } else {
                doc.diagrams.insert(sheet, d);
            }
        }
        if doc.diagrams[&doc.root].blocks.is_empty() {
            return Err(invalid("No drawable IDEF0 context block"));
        }
        for id in remaining {
            changes.push(Change::at(
                id,
                format!("Block {id} omitted: parent diagram could not be imported."),
            ));
        }
        let mut links: BTreeMap<(Id, i64, u8), Option<Id>> = BTreeMap::new();
        let mut junctions = BTreeMap::new();
        let mut order = sheets.iter().map(|(&s, &d)| (d, s)).collect::<Vec<_>>();
        order.sort_unstable();
        let mut sectors = BTreeMap::<_, Vec<_>>::new();
        for (&a, &owner) in &self.owners {
            sectors.entry(owner).or_default().push(a);
        }
        for (sheet, owner) in order {
            let mut inherited = BTreeSet::new();
            for sector in sectors.remove(&owner).unwrap_or_default() {
                let result = (|| {
                    let read =
                        |start| self.attachment(sector, start, &doc.diagrams[&sheet], &blocks);
                    let (from, fc, ft) = read(true)?;
                    let (to, tc, tt) = read(false)?;
                    let mut interface = None;
                    if matches!(
                        (from, to),
                        (Attachment::Boundary(_), Attachment::Boundary(_))
                    ) {
                        return Err(invalid("boundary-to-boundary arrow"));
                    }
                    for (a, c, t) in [(from, fc, ft), (to, tc, tt)] {
                        if let Attachment::Boundary(p) = a
                            && sheet != doc.root
                            && !t
                        {
                            let parent_arrow = links
                                .get(&(blocks[&owner], c, p as u8))
                                .copied()
                                .flatten()
                                .ok_or_else(|| invalid("missing or ambiguous parent interface"))?;
                            if !inherited.insert(parent_arrow) {
                                return Err(invalid(
                                    "duplicate child boundary for the same parent interface",
                                ));
                            }
                            interface = Some(Interface {
                                parent_arrow,
                                port: p,
                                t: 0.5,
                                stub: false,
                            });
                        }
                    }
                    let aid = allocate(&mut doc);
                    for (a, c) in [(from, fc), (to, tc)] {
                        if let Attachment::Block(id, p) = a {
                            links
                                .entry((id, c, p as u8))
                                .and_modify(|a| *a = None)
                                .or_insert(Some(aid));
                        }
                    }
                    let from = endpoint(&mut doc, sheet, from, ft, &mut junctions);
                    let to = endpoint(&mut doc, sheet, to, tt, &mut junctions);
                    let label = self
                        .labels
                        .get(&sector)
                        .cloned()
                        .or_else(|| {
                            self.streams
                                .get(&sector)
                                .and_then(|s| self.elements.get(s))
                                .map(|e| e.1.clone())
                        })
                        .unwrap_or_default();
                    doc.diagrams.get_mut(&sheet).unwrap().arrows.insert(
                        aid,
                        Arrow {
                            id: aid,
                            from,
                            to,
                            label,
                            interface,
                            label_offset: Point::default(),
                            label_hidden: false,
                            label_source: None,
                            bends: vec![],
                            color: None,
                            call_ref: None,
                            tunnel_parent: None,
                            extra: provenance(sector),
                        },
                    );
                    Ok(())
                })();
                if let Err(e) = result {
                    changes.push(Change::at(
                        owner,
                        format!("Diagram {owner}, arrow {sector} omitted: {}", e.message),
                    ));
                }
            }
            let d = doc.diagrams.get_mut(&sheet).unwrap();
            let removed = prune_dangling_branches(d, |arrow| {
                changes.push(Change::at(
                    owner,
                    format!(
                        "Diagram {owner}, arrow {} omitted: dangling branch.",
                        arrow.extra["ramus_id"]
                    ),
                ));
            });
            if !removed.is_empty() {
                links.retain(|_, a| !a.is_some_and(|id| removed.contains(&id)));
            }
        }
        for (owner, ids) in sectors {
            if self
                .elements
                .get(&owner)
                .is_some_and(|e| e.0 == model.qualifier)
            {
                for id in ids {
                    changes.push(Change::at(
                        owner,
                        format!("Diagram {owner}, arrow {id} omitted: no imported decomposition."),
                    ));
                }
            }
        }
        for (sheet, arrows) in doc
            .diagrams
            .iter()
            .map(|(&d, s)| (d, s.arrows.keys().copied().collect::<Vec<_>>()))
            .collect::<Vec<_>>()
        {
            for arrow in arrows {
                routing::normalize_arrow(&mut doc, sheet, arrow);
            }
        }
        let inherited: BTreeMap<_, _> = doc
            .diagrams
            .values()
            .flat_map(|d| d.arrows.values())
            .filter(|a| a.interface.is_some())
            .map(|a| (a.id, (a.label.clone(), a.from.tunneled, a.to.tunneled)))
            .collect();
        let mut engine = Engine::new(doc)?;
        engine.refresh_interfaces()?;
        for d in engine.document.diagrams.values() {
            for a in d.arrows.values() {
                let Some(interface) = &a.interface else {
                    continue;
                };
                if interface.stub {
                    changes.push(Change::at(
                        d.extra["ramus_id"].as_i64().unwrap(),
                        format!(
                            "Diagram {}, interface {} added for parent arrow {}.",
                            d.extra["ramus_id"], a.id, interface.parent_arrow
                        ),
                    ));
                } else if inherited.get(&a.id).is_some_and(|(label, from, to)| {
                    label != &a.label || *from != a.from.tunneled || *to != a.to.tunneled
                }) {
                    changes.push(Change::at(d.extra["ramus_id"].as_i64().unwrap(),format!("Diagram {}, arrow {}: label or tunnel state inherited from parent arrow {}.",d.extra["ramus_id"],a.extra["ramus_id"],interface.parent_arrow)));
                }
            }
        }
        for change in &mut changes {
            let Some(mut owner) = change.source else {
                continue;
            };
            let mut visited = BTreeSet::new();
            while visited.insert(owner) {
                if let Some(&sheet) = sheets.get(&owner) {
                    change.diagram = Some(sheet);
                    break;
                }
                let Some(&(parent, _)) = self.hierarchy.get(&owner) else {
                    break;
                };
                owner = if parent < 0 { model.id } else { parent };
            }
        }
        let mut correspondence = Vec::new();
        for diagram in engine.document.diagrams.values() {
            let owner = diagram.extra["ramus_id"].as_i64().unwrap();
            correspondence.push(format!(
                "Diagram {owner} → {} · {}",
                diagram.id,
                engine.document.node(diagram.id)
            ));
            for block in diagram.blocks.values() {
                correspondence.push(format!(
                    "Block {} → {} · {} · fitted geometry",
                    block.extra["ramus_id"], block.id, block.title
                ));
            }
            for junction in diagram.junctions.values() {
                if let Some(id) = junction.extra.get("ramus_id") {
                    correspondence.push(format!(
                        "Junction {id} → {} · regenerated layout",
                        junction.id
                    ));
                }
            }
            for arrow in diagram.arrows.values() {
                if let Some(id) = arrow.extra.get("ramus_id").and_then(|v| v.as_i64()) {
                    correspondence.push(format!("Arrow {id} → {} · regenerated route", arrow.id));
                    if let Some(stream) = self.streams.get(&id) {
                        correspondence
                            .push(format!("Stream {stream} → arrow {} · label only", arrow.id));
                    }
                }
            }
        }
        // Classifiers belong to the whole archive and can be shared by several models.
        for (id, name) in &self.classifiers {
            changes.push(Change {
                translation: None,
                source: None,
                diagram: None,
                message: format!(
                    "Project classifier {id} ({name}) omitted: classifier import is unsupported."
                ),
            });
        }
        for (id, (qualifier, name)) in &self.elements {
            if self.classifiers.contains_key(qualifier) {
                changes.push(Change{translation:None,source:None,diagram:None,message:format!("Classifier {qualifier}, item {id} ({name}) omitted: classifier import is unsupported.")});
            }
        }
        validate_structure(&engine.document)?;
        Ok(Import {
            document: engine.document,
            changes,
            correspondence,
        })
    }
}
// A junction remaining after an invalid sector was dropped needs both an
// incoming and an outgoing segment. Removing a segment can expose another end.
pub(crate) fn prune_dangling_branches(
    diagram: &mut Diagram,
    mut report: impl FnMut(&Arrow),
) -> BTreeSet<Id> {
    let mut incident = BTreeMap::<Id, (BTreeSet<Id>, BTreeSet<Id>)>::new();
    for a in diagram.arrows.values() {
        if let Anchor::Junction { id } = a.from.anchor {
            incident.entry(id).or_default().1.insert(a.id);
        }
        if let Anchor::Junction { id } = a.to.anchor {
            incident.entry(id).or_default().0.insert(a.id);
        }
    }
    let mut loose = incident
        .iter()
        .filter(|(_, (ins, outs))| ins.is_empty() || outs.is_empty())
        .map(|(&id, _)| id)
        .collect::<Vec<_>>();
    let mut removed = BTreeSet::new();
    while let Some(id) = loose.pop() {
        let Some((ins, outs)) = incident.remove(&id) else {
            continue;
        };
        diagram.junctions.remove(&id);
        for sector in ins.union(&outs) {
            let Some(a) = diagram.arrows.remove(sector) else {
                continue;
            };
            removed.insert(*sector);
            report(&a);
            for ep in [a.from, a.to] {
                if let Anchor::Junction { id } = ep.anchor
                    && let Some((ins, outs)) = incident.get_mut(&id)
                {
                    ins.remove(sector);
                    outs.remove(sector);
                    if ins.is_empty() || outs.is_empty() {
                        loose.push(id);
                    }
                }
            }
        }
    }
    diagram.junctions.retain(|id, _| incident.contains_key(id));
    removed
}
fn allocate(doc: &mut Document) -> Id {
    let id = doc.id_sequence;
    doc.id_sequence += 1;
    id
}
fn provenance(id: i64) -> Extra {
    Extra::from([("ramus_id".into(), id.into())])
}
fn geometry(r: Option<&Row>, bounds: (Point, Point), index: usize) -> (Point, Point) {
    let val = |k: &str| r?.get(k)?.parse::<f64>().ok().filter(|x| x.is_finite());
    let width = bounds.1.x - bounds.0.x;
    let height = bounds.1.y - bounds.0.y;
    let size = Point::new(
        (val("WIDTH").unwrap_or(144.) / 3.).clamp(MIN_BLOCK_SIZE.x, width),
        (val("HEIGHT").unwrap_or(80.) / 3.).clamp(MIN_BLOCK_SIZE.y, height),
    );
    let pos = Point::new(
        bounds.0.x + val("X").unwrap_or(index as f64 * 60.) / 3.,
        bounds.0.y + val("Y").unwrap_or(index as f64 * 40.) / 3.,
    );
    (clamp_block_position(bounds, pos, size), size)
}
#[derive(Clone, Copy)]
enum Attachment {
    Block(Id, Port),
    Boundary(Port),
    Junction(i64),
}
fn port(n: i64) -> Result<Port> {
    match n {
        0 => Ok(Port::Output),
        1 => Ok(Port::Mechanism),
        2 => Ok(Port::Input),
        3 => Ok(Port::Control),
        _ => Err(invalid("unsupported port")),
    }
}
fn endpoint(
    doc: &mut Document,
    sheet: Id,
    a: Attachment,
    tunneled: bool,
    junctions: &mut BTreeMap<(Id, i64), Id>,
) -> Endpoint {
    let anchor = match a {
        Attachment::Block(id, port) => Anchor::Block { id, port, t: 0.5 },
        Attachment::Boundary(port) => Anchor::Boundary { port, t: 0.5 },
        Attachment::Junction(key) => {
            let id = *junctions.entry((sheet, key)).or_insert_with(|| {
                let id = allocate(doc);
                let d = doc.diagrams.get_mut(&sheet).unwrap();
                let n = d.junctions.len();
                let pos = Point::new(
                    -90. + (n % 10) as f64 * 18.,
                    -55. + ((n / 10) % 8) as f64 * 15.,
                );
                d.junctions.insert(
                    id,
                    Junction {
                        id,
                        pos,
                        extra: provenance(key),
                    },
                );
                id
            });
            Anchor::Junction { id }
        }
    };
    Endpoint { anchor, tunneled }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &[u8] = include_bytes!("../tests/fixtures/ramus/enterprise.rsf");

    #[test]
    fn invalid_port_is_reported_and_its_child_link_is_excluded() {
        let mut project = Project::read(SAMPLE).unwrap();
        project
            .borders
            .get_mut(&(106, true))
            .unwrap()
            .insert("FUNCTION_TYPE".into(), "3".into());
        let import = project.import(project.models[0].id).unwrap();
        validate_structure(&import.document).unwrap();
        for (id, reason) in [
            (106, "invalid block port direction"),
            (645, "missing or ambiguous parent interface"),
        ] {
            assert!(
                import
                    .changes
                    .iter()
                    .any(|s| s.message.contains(&format!("arrow {id} omitted"))
                        && s.message.contains(reason))
            );
            assert!(
                !import
                    .document
                    .diagrams
                    .values()
                    .flat_map(|d| d.arrows.values())
                    .any(|a| a.extra.get("ramus_id") == Some(&id.into()))
            );
        }
        assert!(
            import
                .document
                .diagrams
                .values()
                .flat_map(|d| d.arrows.values())
                .any(|a| a.extra.get("ramus_id") == Some(&108.into()))
        );
    }

    #[test]
    fn incomplete_archive_returns_an_error() {
        assert!(Project::read(&SAMPLE[..100]).is_err());
    }
}
