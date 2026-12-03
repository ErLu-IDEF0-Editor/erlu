use erlu_core::*;
use serde_json::json;
use std::collections::BTreeSet;

fn load(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/validation")
        .join(format!("{name}.idef0"));
    Engine::from_file(&std::fs::read_to_string(path).unwrap()).unwrap()
}
#[test]
fn printing_and_tracing_diagnostics_refer_to_the_offending_attachment() {
    let good = load("icom-trace-valid");
    assert!(
        validation::validate(&good.document).is_empty(),
        "{:?}",
        validation::validate(&good.document)
    );
    for (code, diagram, object, severity) in [
        ("icom_ambiguous_position", 1, 16, "warning"),
        ("invalid_tunnel_target", 26, 32, "error"),
    ] {
        let report = validation::validate(&load(code).document);
        assert_eq!(report.len(), 1, "{report:?}");
        assert_eq!(
            (
                &*report[0].code,
                report[0].diagram,
                report[0].object,
                &*report[0].severity
            ),
            (code, diagram, Some(object), severity)
        );
    }
}
#[test]
fn trace_crosses_direct_interfaces_junctions_and_only_explicit_remote_tunnels() {
    let mut e = load("icom-trace-valid");
    let normal = icom::trace(&e.document, 28);
    assert_eq!(
        normal,
        [(1, [3].into()), (6, [7].into()), (26, [28].into())].into()
    );
    let tunnel = icom::trace(&e.document, 5);
    assert_eq!(tunnel, [(1, [5].into()), (26, [32].into())].into());
    assert_eq!(icom::trace(&e.document, 32), tunnel);
    e.call("tunnel_link", json!({"arrow":32,"parent":null}), None)
        .unwrap();
    let mut e = Engine::from_file(&e.serialize_document()).unwrap();
    assert_eq!(icom::trace(&e.document, 32), [(26, [32].into())].into());
    assert!(
        e.call("tunnel_link", json!({"arrow":32,"parent":4}), None)
            .is_err()
    );
    e.call("tunnel_link", json!({"arrow":32,"parent":5}), None)
        .unwrap();
    assert_eq!(icom::trace(&e.document, 32), tunnel);
    let r=e.call("arrow_branch",json!({"id":32,"point":{"x":-40.0,"y":-12.0},"target":{"anchor":{"kind":"block","id":31,"port":"input","t":0.3}}}),None).unwrap().result;
    let trace = icom::trace(&e.document, 5);
    assert_eq!(trace[&26].len(), 3, "{r}");
    for id in &trace[&26] {
        assert_eq!(icom::trace(&e.document, *id), trace);
    }
}
#[test]
fn splitting_the_ancestor_preserves_the_remote_link_at_the_box() {
    let mut e = load("icom-trace-valid");
    e.call(
        "arrow_branch",
        json!({"id":5,"point":{"x":-60.0,"y":0.0},"target":null}),
        None,
    )
    .unwrap();
    let new_parent = e.document.diagrams[&26].arrows[&32].tunnel_parent.unwrap();
    assert_ne!(new_parent, 5);
    assert_eq!(
        icom::trace(&e.document, 32)[&1],
        BTreeSet::from([5, new_parent])
    );
    e.call("undo", json!({}), None).unwrap();
    assert_eq!(e.document.diagrams[&26].arrows[&32].tunnel_parent, Some(5));
}

#[test]
fn splitting_a_parent_control_keeps_its_connected_child_and_grandchild() {
    let mut e = load("icom-trace-valid");
    e.call(
        "arrow_branch",
        json!({"id":3,"point":{"x":-30.0,"y":-18.0},"target":null}),
        None,
    )
    .unwrap();
    let child = e.document.diagrams[&6].arrows[&7]
        .interface
        .as_ref()
        .unwrap();
    assert!(!child.stub);
    assert_ne!(child.parent_arrow, 3);
    let path = icom::trace(&e.document, 3);
    assert!(path[&1].contains(&child.parent_arrow));
    assert_eq!(path[&6], BTreeSet::from([7]));
    assert_eq!(path[&26], BTreeSet::from([28]));
}
fn printed(doc: &Document, sheet: Id) -> BTreeSet<String> {
    render::scene(doc, sheet, false, None)
        .primitives
        .into_iter()
        .filter_map(|p| match p {
            render::Primitive::Text { text, .. } if is_code(&text) => Some(text),
            _ => None,
        })
        .collect()
}
fn is_code(s: &str) -> bool {
    s.len() > 1
        && matches!(s.as_bytes()[0], b'I' | b'C' | b'O' | b'M')
        && s.as_bytes()[1..].iter().all(u8::is_ascii_digit)
}
fn expected(sheet: Id) -> BTreeSet<String> {
    let labels: &[&str] = match sheet {
        1 => &[],
        6 => &["C1", "C2", "M1", "O1", "I2"],
        26 => &["C1", "M1", "O1"],
        _ => unreachable!(),
    };
    labels.iter().map(|s| s.to_string()).collect()
}
#[test]
fn printed_codes_follow_parent_geometry_and_restart_at_each_level() {
    let mut e = load("icom-trace-valid");
    for sheet in [1, 6, 26] {
        assert_eq!(printed(&e.document, sheet), expected(sheet));
    }
    let codes = icom::codes(&e.document, &e.document.diagrams[&6]);
    assert_eq!(codes[&(16, Port::Control as u8)], "C1");
    assert_eq!(codes[&(3, Port::Control as u8)], "C2");
    if let Anchor::Block { t, .. } = &mut e
        .document
        .diagrams
        .get_mut(&1)
        .unwrap()
        .arrows
        .get_mut(&16)
        .unwrap()
        .to
        .anchor
    {
        *t = 0.9;
    }
    assert_eq!(
        icom::codes(&e.document, &e.document.diagrams[&6])[&(16, Port::Control as u8)],
        "C2"
    );
}
#[test]
fn coincident_child_boundaries_print_codes_at_distinct_positions() {
    let mut e = load("icom-trace-valid");
    let d = e.document.diagrams.get_mut(&6).unwrap();
    d.arrows.get_mut(&17).unwrap().from = d.arrows[&7].from.clone();
    let controls: Vec<_> = render::scene(&e.document, 6, false, None)
        .primitives
        .into_iter()
        .filter_map(|p| match p {
            render::Primitive::Text { pos, text, .. } if text == "C1" || text == "C2" => Some(pos),
            _ => None,
        })
        .collect();
    assert_eq!(controls.len(), 2);
    assert!(controls[0].distance(controls[1]) > 3.);
}
#[test]
#[ignore = "requires Poppler pdftotext on PATH"]
fn extract_printed_codes_from_each_pdf_page() {
    let e = load("icom-trace-valid");
    let sheets = [1, 6, 26];
    let bytes = render::pdf(&e.document, &sheets, true, false).unwrap();
    let path = std::env::temp_dir().join(format!("erlu-icom-{}.pdf", uuid::Uuid::new_v4()));
    std::fs::write(&path, bytes).unwrap();
    let pdf = std::process::Command::new("pdftotext")
        .arg("-raw")
        .arg(&path)
        .arg("-")
        .output()
        .unwrap();
    assert!(pdf.status.success());
    let text = String::from_utf8(pdf.stdout).unwrap();
    let pages: Vec<_> = text.trim_end().split('\x0c').collect();
    assert_eq!(pages.len(), 3);
    for (page, sheet) in pages.iter().zip(sheets) {
        let actual: Vec<_> = page
            .split_whitespace()
            .filter(|word| is_code(word))
            .collect();
        let wanted = expected(sheet);
        assert_eq!(actual.len(), wanted.len(), "{page}");
        assert_eq!(
            actual
                .into_iter()
                .map(str::to_owned)
                .collect::<BTreeSet<_>>(),
            wanted
        );
    }
    println!("Verified PDF: {}", path.display());
}
