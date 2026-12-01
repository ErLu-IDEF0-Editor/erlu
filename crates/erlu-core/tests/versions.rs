use erlu_core::*;
use serde_json::{Value, json};

fn apply(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine.call(name, args, None).unwrap().result
}

#[test]
fn named_versions_compare_changes_and_restore_with_undo() {
    let mut engine = Engine::default();
    apply(&mut engine, "decompose", json!({"block":2}));
    let child = engine.view.diagram;
    let first = apply(
        &mut engine,
        "block_create",
        json!({"pos":{"x":-60,"y":0},"title":"First"}),
    )["id"]
        .as_u64()
        .unwrap();
    let removed = apply(
        &mut engine,
        "block_create",
        json!({"pos":{"x":20,"y":10},"title":"Remove"}),
    )["id"]
        .as_u64()
        .unwrap();
    let arrow = apply(
        &mut engine,
        "arrow_create",
        json!({
            "from":{"anchor":{"kind":"boundary","port":"input","t":0.5}},
            "to":{"anchor":{"kind":"block","id":first,"port":"input","t":0.5}},
            "label":"Input",
        }),
    )["id"]
        .as_u64()
        .unwrap();
    let tree = apply(
        &mut engine,
        "supplement_create",
        json!({"source":child,"kind":"node_tree","title":"Branch"}),
    )["diagram"]
        .as_u64()
        .unwrap();
    let baseline = apply(
        &mut engine,
        "version_create",
        json!({"name":"  Baseline  "}),
    )["id"]
        .as_u64()
        .unwrap();

    apply(
        &mut engine,
        "objects_move",
        json!({"positions":{first.to_string():{"x":-50,"y":15}}}),
    );
    apply(
        &mut engine,
        "block_update",
        json!({"id":first,"title":"Renamed"}),
    );
    apply(&mut engine, "objects_delete", json!({"ids":[removed]}));
    let added = apply(
        &mut engine,
        "block_create",
        json!({"pos":{"x":10,"y":0},"title":"Added"}),
    )["id"]
        .as_u64()
        .unwrap();
    let latest = apply(
        &mut engine,
        "version_create",
        json!({"name":"After review"}),
    )["id"]
        .as_u64()
        .unwrap();
    let revision = engine.revision;
    let diff = apply(
        &mut engine,
        "version_compare",
        json!({"before":baseline,"diagram":child}),
    );
    let expected = [
        json!({"id":first,"kind":"modified","object":"block"}),
        json!({"id":removed,"kind":"removed","object":"block"}),
        json!({"id":added,"kind":"added","object":"block"}),
        json!({"id":arrow,"kind":"modified","object":"arrow"}),
    ];
    assert_eq!(diff["objects"], json!(expected));
    assert_eq!(
        diff,
        apply(
            &mut engine,
            "version_compare",
            json!({"before":baseline,"after":latest,"diagram":child})
        )
    );
    assert_eq!(engine.revision, revision);
    assert!(
        apply(
            &mut engine,
            "version_compare",
            json!({"before":baseline,"diagram":tree})
        )["objects"]
            .as_array()
            .unwrap()
            .contains(&json!({"id":first,"kind":"modified","object":"block"}))
    );

    let text = engine.serialize_document();
    assert!(!serde_json::from_str::<Value>(&text).unwrap()["versions"][baseline.to_string()]["snapshot"]
        .as_object().unwrap().contains_key("versions"));
    let mut engine = Engine::from_file(&text).unwrap();
    assert_eq!(
        apply(&mut engine, "version_list", json!({})),
        json!([
            {"id":baseline,"name":"Baseline"},{"id":latest,"name":"After review"},
        ])
    );
    apply(&mut engine, "version_restore", json!({"id":baseline}));
    assert_eq!(engine.document.block(first).unwrap().title, "First");
    assert!(engine.document.block(removed).is_some());
    assert!(engine.document.block(added).is_none());
    assert_eq!(engine.document.versions.len(), 2);
    apply(&mut engine, "undo", json!({}));
    assert!(engine.document.block(added).is_some());
    apply(&mut engine, "redo", json!({}));
    let next = apply(
        &mut engine,
        "block_create",
        json!({"diagram":child,"pos":{"x":10,"y":10}}),
    )["id"]
        .as_u64()
        .unwrap();
    assert!(next > latest);
}

#[test]
fn compares_removed_diagrams_and_rejects_invalid_saved_snapshots() {
    let mut engine = Engine::default();
    let child = apply(&mut engine, "decompose", json!({"block":2}))["diagram"]
        .as_u64()
        .unwrap();
    let baseline = apply(&mut engine, "version_create", json!({"name":"Baseline"}))["id"]
        .as_u64()
        .unwrap();
    apply(&mut engine, "objects_delete", json!({"ids":[2]}));
    let diff = apply(
        &mut engine,
        "version_compare",
        json!({"before":baseline,"diagram":child}),
    );
    assert_eq!(diff["diagram_change"], "removed");
    let later = apply(
        &mut engine,
        "version_create",
        json!({"name":"After deletion"}),
    )["id"]
        .as_u64()
        .unwrap();
    let diff = apply(
        &mut engine,
        "version_compare",
        json!({"before":later,"after":baseline,"diagram":child}),
    );
    assert_eq!(diff["diagram_change"], "added");

    let mut text: Value = serde_json::from_str(&engine.serialize_document()).unwrap();
    let mut invalid_allocator = text.clone();
    invalid_allocator["versions"][baseline.to_string()]["snapshot"]["id_sequence"] =
        json!(baseline + 1);
    assert!(Engine::from_file(&invalid_allocator.to_string()).is_err());
    text["versions"][baseline.to_string()]["snapshot"]["root"] = json!(9999);
    assert!(Engine::from_file(&text.to_string()).is_err());
}
