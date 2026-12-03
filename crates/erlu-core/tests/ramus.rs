use erlu_core::ramus::Project;
use erlu_core::{Anchor, Engine, Port};

#[test]
fn sold_goods_crosses_the_decomposition_after_reopening() {
    let project = Project::read(include_bytes!("fixtures/ramus/enterprise.rsf")).unwrap();
    let result = project.import(project.models[0].id).unwrap();
    let imported = Engine::new(result.document).unwrap();
    let reopened = Engine::from_file(&imported.serialize_document()).unwrap();
    let doc = &reopened.document;
    assert_eq!(doc.diagrams.len(), 8);
    assert_eq!(
        doc.diagrams.values().map(|d| d.blocks.len()).sum::<usize>(),
        24
    );
    let context = &doc.diagrams[&doc.root];
    let outer = &doc.diagrams[&context.blocks.values().next().unwrap().child.unwrap()];
    let block = outer
        .blocks
        .values()
        .find(|b| b.title == "Basic processes")
        .unwrap();
    let inner = &doc.diagrams[&block.child.unwrap()];
    assert_eq!(inner.parent_block, Some(block.id));
    let source = inner
        .blocks
        .values()
        .find(|b| b.title == "Storage and finished goods realisation")
        .unwrap();
    let child = inner
        .arrows
        .values()
        .find(|a| a.extra["ramus_id"] == 645)
        .unwrap();
    let interface = child.interface.as_ref().unwrap();
    assert_eq!(interface.port, Port::Output);
    assert!(!interface.stub);
    let parent = &outer.arrows[&interface.parent_arrow];
    assert_eq!(parent.extra["ramus_id"], 106);
    let svg = erlu_core::render::svg(doc, inner.id, false, None);
    assert!(svg.contains("Sold goods"));
    for (arrow, origin) in [(parent, block), (child, source)] {
        assert_eq!(arrow.label, "Sold goods");
        assert!(
            matches!(arrow.from.anchor, Anchor::Block {id, port: Port::Output, ..} if id == origin.id)
        );
        assert!(matches!(
            arrow.to.anchor,
            Anchor::Boundary {
                port: Port::Output,
                ..
            }
        ));
    }
}

#[derive(serde::Deserialize)]
struct Expected {
    sheets: Vec<i64>,
    blocks: Vec<(i64, i64, String)>,
    arrows: Vec<(i64, i64, String, String, Option<i64>, String, bool, bool)>,
    omitted_leaf_sectors: Vec<(i64, i64)>,
}

fn anchor_key(sheet: &erlu_core::Diagram, anchor: &Anchor) -> String {
    match anchor {
        Anchor::Block { id, port, .. } => {
            format!("block:{}:{port:?}", sheet.blocks[id].extra["ramus_id"])
        }
        Anchor::Junction { id } => format!("junction:{}", sheet.junctions[id].extra["ramus_id"]),
        Anchor::Boundary { port, .. } => format!("boundary:{port:?}"),
    }
    .to_ascii_lowercase()
}

fn check_manifest(project: &Project, model: i64, manifest: &str) {
    let expected: Expected = serde_json::from_str(manifest).unwrap();
    let result = project.import(model).unwrap();
    let reopened =
        Engine::from_file(&Engine::new(result.document).unwrap().serialize_document()).unwrap();
    let doc = &reopened.document;
    let mut sheets = Vec::new();
    let mut blocks = Vec::new();
    let mut arrows = Vec::new();
    for d in doc.diagrams.values() {
        let owner = d.extra["ramus_id"].as_i64().unwrap();
        sheets.push(owner);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tests/fixtures/ramus/ramus-png/sheet-{owner}.png"));
        let png = std::fs::read(path).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        for b in d.blocks.values() {
            let id = b.extra["ramus_id"].as_i64().unwrap();
            blocks.push((id, owner, b.title.clone()));
            assert_eq!(
                b.child
                    .map(|child| doc.diagrams[&child].extra["ramus_id"].as_i64().unwrap()),
                expected.sheets.contains(&id).then_some(id)
            );
        }
        for a in d.arrows.values() {
            let id = a.extra["ramus_id"].as_i64().unwrap();
            let parent = a.interface.as_ref().map(|i| {
                let parent = &doc.diagrams[&doc.diagram_of(i.parent_arrow).unwrap()];
                parent.arrows[&i.parent_arrow].extra["ramus_id"]
                    .as_i64()
                    .unwrap()
            });
            arrows.push((
                id,
                owner,
                anchor_key(d, &a.from.anchor),
                anchor_key(d, &a.to.anchor),
                parent,
                a.label.clone(),
                a.from.tunneled,
                a.to.tunneled,
            ));
        }
    }
    sheets.sort();
    blocks.sort();
    arrows.sort();
    assert_eq!(sheets, expected.sheets);
    assert_eq!(blocks, expected.blocks);
    assert_eq!(arrows.len(), expected.arrows.len());
    for (actual, wanted) in arrows.iter().zip(&expected.arrows) {
        assert_eq!(actual, wanted);
    }
    for (sector, owner) in expected.omitted_leaf_sectors {
        let change = result
            .changes
            .iter()
            .find(|c| {
                c.source == Some(owner) && c.message.contains(&format!("arrow {sector} omitted:"))
            })
            .unwrap();
        let sheet = &doc.diagrams[&change.diagram.unwrap()];
        assert!(sheet.blocks.values().any(|b| b.extra["ramus_id"] == owner));
    }
}

#[test]
fn control_archives_match_the_ramus_inventory() {
    let original = Project::read(include_bytes!("fixtures/ramus/enterprise.rsf")).unwrap();
    let multi = Project::read(include_bytes!("fixtures/ramus/two-models.rsf")).unwrap();
    assert_eq!(original.models.len(), 1);
    assert_eq!(multi.models.len(), 2);
    for p in [&original, &multi] {
        check_manifest(
            p,
            3,
            include_str!("fixtures/ramus/enterprise.expected.json"),
        );
    }
    assert!(
        multi
            .models
            .iter()
            .any(|m| m.id == 819 && m.title == "Контроль поставки")
    );
    check_manifest(
        &multi,
        819,
        include_str!("fixtures/ramus/supply.expected.json"),
    );
    assert!(Project::read(include_bytes!("fixtures/ramus/truncated.rsf")).is_err());
}

#[test]
fn project_classifier_losses_are_identified_by_source_id() {
    #[derive(serde::Deserialize)]
    struct Classifier {
        name: String,
        items: std::collections::BTreeMap<i64, String>,
    }
    let classifiers: std::collections::BTreeMap<i64, Classifier> =
        serde_json::from_str(include_str!("fixtures/ramus/classifiers.expected.json")).unwrap();
    let project = Project::read(include_bytes!("fixtures/ramus/enterprise.rsf")).unwrap();
    let imported = project.import(3).unwrap();
    let changes: Vec<_> = imported
        .changes
        .iter()
        .filter(|c| c.diagram.is_none())
        .map(|c| c.message.as_str())
        .collect();
    for (id, c) in classifiers {
        for prefix in std::iter::once(format!("Project classifier {id} ({}) omitted:", c.name))
            .chain(
                c.items
                    .into_iter()
                    .map(|(item, name)| format!("Classifier {id}, item {item} ({name}) omitted:")),
            )
        {
            assert!(
                changes.iter().any(|message| message.starts_with(&prefix)),
                "{prefix}"
            );
        }
    }
}
