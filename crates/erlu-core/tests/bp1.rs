use erlu_core::bp1::read_header;
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

/// Set BP1_SAMPLES to the Samples directory from the Modeler r7.3 installation.
#[test]
#[ignore = "requires the vendor's local BP1 sample corpus"]
fn read_vendor_headers() {
    let root = PathBuf::from(std::env::var_os("BP1_SAMPLES").expect("set BP1_SAMPLES"));
    for row in include_str!("fixtures/bp1/vendor-samples.tsv")
        .lines()
        .skip(1)
    {
        let fields: Vec<_> = row.split('\t').collect();
        let data = fs::read(root.join(fields[0])).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&data)),
            fields[1],
            "{}",
            fields[0]
        );
        let header = read_header(&data).unwrap();
        assert_eq!(format!("{:04x}", header.layout), fields[2]);
        assert_eq!(header.model_name, fields[3].as_bytes(), "{}", fields[0]);
        if fields[0] == "Standard/GENERIC.bp1" {
            let e = erlu_core::bp1::inspect_objects(&data).unwrap_err();
            assert_eq!(e.code, "unsupported_bp1_layout");
            assert!(e.message.contains("0x3a"));
        }
    }
}

#[test]
#[ignore = "requires the vendor's local BP1 sample corpus"]
fn read_vendor_objects_and_detect_broken_links() {
    use erlu_core::bp1::inspect_objects;
    let root = PathBuf::from(std::env::var_os("BP1_SAMPLES").unwrap()).join("Standard");
    let mut data = fs::read(root.join("Procmod.bp1")).unwrap();
    let model = inspect_objects(&data).unwrap();
    assert_eq!(
        (
            model.activities.len(),
            model.arrow_names.len(),
            model.sheets.len()
        ),
        (6, 3, 2)
    );
    let root_output = model.sheets[0]
        .segments
        .iter()
        .find(|s| s.arrow == 1)
        .unwrap();
    assert_eq!(
        model.arrow_names[root_output.name_slot],
        b"Completed Context Diagram"
    );
    assert_eq!(root_output.from_activity, Some(0));
    let child = &model.sheets[1];
    assert_eq!(child.parent_activity, Some(0));
    assert_eq!(model.activities[2], b"LABEL CONTEXT\r\nACTIVITY");
    let route: Vec<_> = child.segments.iter().filter(|s| s.arrow == 2).collect();
    assert_eq!(route.len(), 3);
    for (start, end, from, to) in [
        ([405, 255], [425, 255], Some(2), None),
        ([425, 255], [425, 335], None, None),
        ([425, 335], [445, 335], None, Some(3)),
    ] {
        assert!(route.iter().any(|s| (s.start,s.end,s.from_activity,s.to_activity)==(start,end,from,to)));
    }
    // Corrupt the source reference of the first leg, keeping its coordinates.
    let offset = 6785 + 28;
    assert_eq!(&data[offset..offset + 4], &2i32.to_le_bytes());
    for id in [3i32, 999] {
        data[offset..offset + 4].copy_from_slice(&id.to_le_bytes());
        assert!(inspect_objects(&data).is_err());
    }

    let data = fs::read(root.join("Datamod2.bp1")).unwrap();
    let model = inspect_objects(&data).unwrap();
    assert_eq!(
        (
            model.activities.len(),
            model.arrow_names.len(),
            model.sheets.len()
        ),
        (30, 36, 7)
    );
    let child = model.sheets.iter().find(|s| s.path == "0.0.5").unwrap();
    assert_eq!(child.parent_activity, Some(24));

    let data = fs::read(root.join("Procords.bp1")).unwrap();
    let model = inspect_objects(&data).unwrap();
    assert_eq!(
        (
            model.activities.len(),
            model.arrow_names.len(),
            model.sheets.len()
        ),
        (6, 19, 2)
    );
    assert!(
        model.sheets[1]
            .segments
            .iter()
            .any(|s| s.arrow == 24 && s.from_activity == Some(5))
    );
}

#[test]
#[ignore = "requires the vendor's local BP1 sample corpus"]
fn import_vendor_idef0_and_open_in_erlu() {
    use erlu_core::{Command, bp1::import_idef0, engine::Engine};
    let root = PathBuf::from(std::env::var_os("BP1_SAMPLES").unwrap());
    for (file, sheets, interfaces) in [
        ("Procmod.bp1", 2, 3),
        ("Procords.bp1", 2, 11),
        ("Datamod2.bp1", 7, 5),
    ] {
        let bytes = fs::read(root.join("Standard").join(file)).unwrap();
        let import = import_idef0(&bytes).unwrap_or_else(|e| panic!("{file}: {e}"));
        let serialized = serde_json::to_string(&import.document).unwrap();
        let mut editor = Engine::default();
        editor
            .dispatch(
                Command::DocumentOpen {
                    json: serialized,
                    discard: true,
                },
                None,
            )
            .unwrap();
        let reopened = Engine::from_file(&editor.serialize_document()).unwrap();
        let doc = &reopened.document;
        assert_eq!(doc.diagrams.len(), sheets, "{file}");
        let context = &doc.diagrams[&doc.root];
        let child = context.blocks.values().next().unwrap().child.unwrap();
        let links: Vec<_> = doc.diagrams[&child]
            .arrows
            .values()
            .filter_map(|a| {
                a.interface
                    .as_ref()
                    .filter(|i| !i.stub)
                    .map(|i| (a, &context.arrows[&i.parent_arrow]))
            })
            .collect();
        assert_eq!(
            links.len(),
            interfaces,
            "{file}; changes: {:?}",
            import
                .changes
                .iter()
                .map(|c| &c.message)
                .collect::<Vec<_>>()
        );
        if file == "Procords.bp1" {
            assert!(
                links
                    .iter()
                    .any(|(child, parent)| child.extra["bp1_slots"][0] == 7
                        && parent.extra["bp1_slots"][0] == 0)
            );
        }
        if file == "Datamod2.bp1" {
            assert!(
                links
                    .iter()
                    .any(|(child, parent)| child.label == "User Input"
                        && parent.label == child.label)
            );
            assert!(
                context
                    .arrows
                    .values()
                    .any(|a| a.label == "Standards/Policies" && a.to.tunneled)
            );
        }
        if file == "Procmod.bp1" {
            assert!(
                links
                    .iter()
                    .any(|(child, parent)| child.label == "Completed Context Diagram"
                        && parent.label == child.label)
            );
        }
    }
    let mut specimen = fs::read(root.join("Standard/Procmod.bp1")).unwrap();
    assert!(import_idef0(&specimen[..specimen.len() / 2]).is_err());
    // The tag sits just before the counted context path "0".
    let tag = 3956 - 131;
    assert_eq!(specimen[tag], 0);
    specimen[tag] = 2;
    assert_eq!(
        import_idef0(&specimen).err().unwrap().code,
        "unsupported_bp1_notation"
    );

    let other = fs::read(root.join("Arena/ACME Medical Equipment40.bp1")).unwrap();
    assert!(import_idef0(&other).is_err());
}

#[test]
#[ignore = "requires the local warehouse DFD model (BP1_DFD_SAMPLE)"]
fn convert_warehouse_dfd() {
    use erlu_core::bp1::{import_dfd, inspect_objects};
    let path = std::env::var_os("BP1_DFD_SAMPLE").expect("set BP1_DFD_SAMPLE");
    let bytes = fs::read(path).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(&bytes)),
        "c6b0b2b6c93c3db758f7048910f293271bda3e06c78923affc6377cb543dc630"
    );
    let objects = inspect_objects(&bytes).unwrap();
    assert_eq!(
        objects
            .sheets
            .iter()
            .map(|s| (s.path.as_str(), s.methodology, s.boxes.len()))
            .collect::<Vec<_>>(),
        [
            ("0", 1, 1),
            ("0.0", 1, 3),
            ("0.0.1", 1, 5),
            ("0.0.2", 1, 3),
            ("0.0.3", 1, 4)
        ]
    );
    let import = import_dfd(&bytes, "windows-1251").unwrap();
    let model = import.document;
    assert_eq!(model["format"], "erlu-dfd");
    assert_eq!(model["title"], "Деятельность склада");
    let sheets = model["diagrams"].as_object().unwrap();
    assert_eq!(sheets.len(), 5);
    let mut totals = std::collections::BTreeMap::<&str, usize>::new();
    let mut flows = 0;
    let mut stored = false;
    for sheet in sheets.values() {
        let nodes = sheet["nodes"].as_object().unwrap();
        for node in nodes.values() {
            *totals.entry(node["kind"].as_str().unwrap()).or_default() += 1;
        }
        for flow in sheet["flows"].as_object().unwrap().values() {
            flows += 1;
            if flow["label"] == "Данные о продукции" {
                let from = &nodes[&flow["from"]["id"].to_string()];
                let to = &nodes[&flow["to"]["id"].to_string()];
                assert_eq!(from["title"], "Занесение данных о продукции в БД");
                assert_eq!(from["kind"], "process");
                assert_eq!(to["title"], "База данных");
                assert_eq!(to["kind"], "store");
                stored = true;
            }
        }
    }
    assert!(stored);
    assert_eq!(
        totals,
        [("external", 11), ("process", 13), ("store", 3)].into()
    );
    assert_eq!(flows, 81);
    assert!(
        import
            .changes
            .iter()
            .all(|change| !change.contains("omitted ("))
    );
    assert!(import_dfd(&bytes[..bytes.len() / 2], "windows-1251").is_err());
    assert_eq!(
        erlu_core::bp1::import_idef0(&bytes).err().unwrap().code,
        "unsupported_bp1_notation"
    );
}

#[test]
#[ignore = "requires the vendor's local BP1 sample corpus"]
fn bp1_preview_messages_are_localized() {
    use erlu_core::{bp1::import_idef0, localization::LANGUAGES, validation};
    let samples = PathBuf::from(std::env::var_os("BP1_SAMPLES").unwrap()).join("Standard");
    let bytes = fs::read(samples.join("Procmod.bp1")).unwrap();
    let preview = import_idef0(&bytes).unwrap();
    let diagnostics = validation::validate(&preview.document);
    assert!(diagnostics.iter().any(|d| d.code == "missing_control"));
    assert!(diagnostics.iter().any(|d| d.code == "model_viewpoint"));
    let legacy = fs::read(samples.join("GENERIC.bp1")).unwrap();
    let error = import_idef0(&legacy).err().unwrap();

    for (lang, _) in LANGUAGES.into_iter().filter(|(lang, _)| *lang != "en") {
        for change in &preview.changes {
            assert_ne!(change.localized_message(lang), change.message, "{lang}");
        }
        for d in &diagnostics {
            let message = d.localized_message(lang);
            assert_ne!(message, d.message, "{lang}: {}", d.code);
            if let Some(number) = d
                .object
                .and_then(|id| preview.document.block(id))
                .map(|b| &b.number)
            {
                assert!(message.contains(number), "{lang}: {message}");
            }
        }
        let message = error.localized_message(lang);
        assert_ne!(message, error.message, "{lang}");
        assert!(message.contains("0x3a"), "{lang}: {message}");
    }
}
