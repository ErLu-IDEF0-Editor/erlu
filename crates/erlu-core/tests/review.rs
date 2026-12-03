use erlu_core::{Engine, review};
use serde_json::{Value, json};

#[test]
fn package_keeps_the_named_snapshot_and_its_persistent_identity() {
    let mut engine =
        Engine::from_file(include_str!("../../../examples/order-fulfilment.idef0")).unwrap();
    let title = "Orders </script> & returns";
    engine
        .call("block_update", json!({"id":2,"title":title}), None)
        .unwrap();
    let version = engine
        .call("version_create", json!({"name":"For review"}), None)
        .unwrap()
        .result["id"]
        .as_u64()
        .unwrap();
    let document_id = review::document_id(&engine.document).unwrap().to_owned();
    engine
        .call("block_update", json!({"id":2,"title":"Working copy"}), None)
        .unwrap();
    let reopened = Engine::from_file(&engine.serialize_document()).unwrap();
    let html = review::package(&reopened.document, version, "ru").unwrap();
    let (_, script) = html.split_once("id=\"package\">").unwrap();
    let (data, _) = script.split_once("</script>").unwrap();
    let data: Value = serde_json::from_str(data).unwrap();
    assert_eq!(data["document_id"], document_id);
    assert_eq!(data["version_id"], version);
    assert_eq!(
        data["snapshot"]["diagrams"]["1"]["blocks"]["2"]["title"],
        title
    );
    assert_eq!(data["sheets"].as_array().unwrap().len(), 2);
    assert_eq!(data["snapshot_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(
        html,
        review::package(&engine.document, version, "ru").unwrap()
    );
}

fn payload(html: &str) -> Value {
    let script = html
        .split_once("id=\"package\">")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    serde_json::from_str(script).unwrap()
}

#[test]
fn author_cycle_preserves_responses_and_shows_the_removed_arrow() {
    let mut e =
        Engine::from_file(include_str!("../../../examples/order-fulfilment.idef0")).unwrap();
    let v = e
        .call("version_create", json!({"name":"Review"}), None)
        .unwrap()
        .result["id"]
        .as_u64()
        .unwrap();
    let package = payload(&review::package(&e.document, v, "en").unwrap());
    let id = "1ea18749-d360-4767-9277-953309ef25f3";
    let second = "220627c1-4eb5-42dc-a394-30c19bce76f0";
    let mut file = json!({"format":"erlu-review-comments","schema":1,"version_id":v,"document_id":package["document_id"],"snapshot_sha256":package["snapshot_sha256"],"comments":[
        {"id":id,"diagram_id":7,"object_id":8,"object_kind":"arrow","text":"Remove outdated input"},
        {"id":second,"diagram_id":1,"object_id":2,"object_kind":"block","text":"Clarify the name"}
    ]});
    for key in ["document_id", "snapshot_sha256"] {
        let mut wrong = file.clone();
        wrong[key] = json!("wrong");
        assert!(review::import(&e.document, &wrong.to_string()).is_err());
    }
    let mut wrong = file.clone();
    wrong["comments"][1]["diagram_id"] = json!(7);
    assert!(review::import(&e.document, &wrong.to_string()).is_err());
    assert!(review::threads(&e.document).unwrap().is_empty());
    let (count, command) = review::import(&e.document, &file.to_string()).unwrap();
    assert_eq!(count, 2);
    e.dispatch(command.unwrap(), None).unwrap();
    e.dispatch(
        review::respond(&e.document, id, "Removed in revision 2", true).unwrap(),
        None,
    )
    .unwrap();
    assert!(
        review::import(&e.document, &file.to_string())
            .unwrap()
            .1
            .is_none()
    );
    file["comments"][0]["text"] = json!("conflicting text");
    assert!(review::import(&e.document, &file.to_string()).is_err());
    e.call(
        "block_update",
        json!({"id":2,"title":"Fulfil approved orders"}),
        None,
    )
    .unwrap();
    e.call("objects_delete", json!({"ids":[8]}), None).unwrap();
    let next = e
        .call("version_create", json!({"name":"Revised"}), None)
        .unwrap()
        .result["id"]
        .as_u64()
        .unwrap();
    let e = Engine::from_file(&e.serialize_document()).unwrap();
    let p = payload(&review::package(&e.document, next, "en").unwrap());
    let deleted = &p["history"][0];
    assert_eq!(deleted["current_diagram"], Value::Null);
    assert_eq!(deleted["thread"]["reply"], "Removed in revision 2");
    assert_eq!(deleted["thread"]["resolved"], true);
    let orig = &p["origins"][deleted["origin"].as_str().unwrap()];
    assert_eq!(orig["diagram"]["arrows"]["8"]["id"], 8);
    assert!(
        orig["diff"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["id"] == 8 && o["kind"] == "removed")
    );
    assert_eq!(p["history"][1]["current_diagram"], 1);
    assert_eq!(
        p["snapshot"]["diagrams"]["1"]["blocks"]["2"]["title"],
        "Fulfil approved orders"
    );
    assert!(
        payload(&review::package(&e.document, v, "en").unwrap())["history"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn ramus_review_fingerprint_survives_a_disk_round_trip() {
    let project =
        erlu_core::ramus::Project::read(include_bytes!("fixtures/ramus/enterprise.rsf")).unwrap();
    let mut e = Engine::new(project.import(project.models[0].id).unwrap().document).unwrap();
    let v = e
        .call("version_create", json!({"name":"Enterprise"}), None)
        .unwrap()
        .result["id"]
        .as_u64()
        .unwrap();
    let first = payload(&review::package(&e.document, v, "ru").unwrap());
    let reopened = Engine::from_file(&e.serialize_document()).unwrap();
    let second = payload(&review::package(&reopened.document, v, "ru").unwrap());
    assert_eq!(first["snapshot_sha256"], second["snapshot_sha256"]);
}
