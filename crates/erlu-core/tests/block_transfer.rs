use erlu_core::*;
use serde_json::{Value, json};

fn model() -> Engine {
    Engine::from_file(include_str!("fixtures/validation/function-transfer.idef0")).unwrap()
}
fn run(e: &mut Engine, cmd: &str, args: Value) -> Value {
    e.call(cmd, args, None).unwrap().result
}
fn transfer(e: &mut Engine, block: Id, destination: Id) -> Value {
    run(
        e,
        "block_transfer",
        json!({ "block":block,"destination":destination }),
    )
}
#[test]
fn preview_matches_commit_and_save_with_one_history_entry() {
    let mut e = model();
    let args = json!({"block":40,"destination":26});
    let before = e.serialize_document();
    let original = e.document.clone();
    let rev = e.revision;
    let preview = run(&mut e, "block_transfer_preview", args.clone());
    assert_eq!(e.serialize_document(), before);
    assert!(!e.dirty());
    assert_eq!(e.revision, rev);
    assert_eq!(preview["changes"].as_array().unwrap().len(), 4);
    assert_eq!(preview["diagnostics"][0]["code"], "unrelated_block");
    assert_eq!(preview["diagnostics"][0]["object"], 40);
    let applied = e.call("block_transfer", args.clone(), Some(rev)).unwrap();
    assert_eq!(applied.result, preview);
    assert_eq!(applied.revision, rev + 1);
    let after = e.serialize_document();
    let reopened = Engine::from_file(&after).unwrap();
    assert_eq!(reopened.document.diagram_of(40), Some(26));
    for id in [41, 42] {
        let trace = icom::trace(&reopened.document, id);
        assert_eq!(trace[&26].len(), 1);
    }
    assert!(e.call("block_transfer", args, Some(rev)).is_err());
    run(&mut e, "undo", json!({}));
    assert_eq!(original, e.document);
    run(&mut e, "redo", json!({}));
    assert_eq!(after, e.serialize_document());
    transfer(&mut e, 40, 6);
    assert_eq!(e.document.diagram_of(40), Some(6));
    assert_eq!(
        e.document.diagrams[&6].arrows[&41].to.anchor,
        model().document.diagrams[&6].arrows[&41].to.anchor
    );
    assert!(validation::validate(&e.document).is_empty());
}
#[test]
fn subtree_and_interfaces_follow_a_move_between_sibling_sheets() {
    let mut e = model();
    // Create a sibling sheet and decompose the function being moved.
    let sibling = run(&mut e, "decompose", json!({"block":11}))["diagram"]
        .as_u64()
        .unwrap();
    let subtree = run(&mut e, "decompose", json!({"block":40}))["diagram"]
        .as_u64()
        .unwrap();
    let part = run(
        &mut e,
        "block_create",
        json!({"diagram":subtree,"pos":{"x":0.,"y":0.},"title":"Check"}),
    )["id"]
        .as_u64()
        .unwrap();
    let mapped = e.document.diagrams[&subtree]
        .arrows
        .values()
        .find(|a| a.interface.as_ref().unwrap().parent_arrow == 41)
        .unwrap()
        .id;
    run(
        &mut e,
        "interface_connect",
        json!({"id":mapped,"endpoint":{"anchor":{"kind":"block","id":part,"port":"control","t":0.5}}}),
    );
    transfer(&mut e, 40, 26);
    // Arrow 41 touches owner 11. Its inherited stub must be connected before moving there.
    let args = json!({"block":40,"destination":sibling});
    let before = e.serialize_document();
    assert!(e.call("block_transfer", args.clone(), None).is_err());
    assert_eq!(before, e.serialize_document());
    let target = run(
        &mut e,
        "block_create",
        json!({"diagram":sibling,"pos":{"x":0.,"y":0.},"title":"Collect"}),
    )["id"]
        .as_u64()
        .unwrap();
    for (parent, port) in [(41, "output"), (42, "input")] {
        let stub = e.document.diagrams[&sibling]
            .arrows
            .values()
            .find(|a| a.interface.as_ref().unwrap().parent_arrow == parent)
            .unwrap()
            .id;
        run(
            &mut e,
            "interface_connect",
            json!({"id":stub,"endpoint":{"anchor":{"kind":"block","id":target,"port":port,"t":0.5}}}),
        );
    }
    run(&mut e, "block_transfer", args);
    assert_eq!(e.document.block(40).unwrap().child, Some(subtree));
    assert_eq!(e.document.diagram_of(part), Some(subtree));
    assert_eq!(e.document.diagram_of(40), Some(sibling));
    assert!(
        !e.document.diagrams[&subtree].arrows[&mapped]
            .interface
            .as_ref()
            .unwrap()
            .stub
    );
    assert!(icom::trace(&e.document, mapped).contains_key(&sibling));
    validate_structure(&e.document).unwrap();
}
#[test]
fn invalid_targets_and_local_calls_leave_the_source_untouched() {
    let mut e = model();
    let before = e.serialize_document();
    for (block, destination) in [(2, 26), (40, 1), (40, 6), (10, 26), (11, 26), (41, 26)] {
        let a = json!({"block":block,"destination":destination});
        assert!(e.call("block_transfer_preview", a.clone(), None).is_err());
        assert!(e.call("block_transfer", a, None).is_err());
    }
    assert_eq!(e.serialize_document(), before);
    assert_eq!(e.revision, 0);
}

#[test]
fn chooses_clear_space_and_refuses_a_full_destination() {
    let mut e = model();
    let pos = e.document.diagrams[&26].blocks[&30].pos;
    run(&mut e, "objects_move", json!({"positions":{"40":pos}}));
    let report = transfer(&mut e, 40, 26);
    let b = e.document.block(40).unwrap();
    assert_eq!(report["position"], json!(b.pos));
    for peer in e.document.diagrams[&26]
        .blocks
        .values()
        .filter(|p| p.id != 40)
    {
        assert!(
            b.corner().x <= peer.pos.x
                || peer.corner().x <= b.pos.x
                || b.corner().y <= peer.pos.y
                || peer.corner().y <= b.pos.y
        );
    }
    let mut full = model();
    for _ in 0..7 {
        run(
            &mut full,
            "block_create",
            json!({"diagram":26,"pos":{"x":0,"y":0},"title":"Peer"}),
        );
    }
    let before = full.document.clone();
    assert!(
        full.call("block_transfer", json!({"block":40,"destination":26}), None)
            .is_err()
    );
    assert_eq!(full.document, before);
}

#[test]
fn remote_tunnel_follows_its_attachment_in_the_transferred_subtree() {
    let mut e = model();
    let mut control = e.document.diagrams[&6].arrows[&41].to.clone();
    control.tunneled = true;
    run(&mut e, "arrow_update", json!({"id":41,"to":control}));
    run(&mut e, "decompose", json!({"block":40}));
    let middle = run(
        &mut e,
        "block_create",
        json!({"pos":{"x":0,"y":0},"title":"Check"}),
    )["id"]
        .as_u64()
        .unwrap();
    let deep = run(&mut e, "decompose", json!({"block":middle}))["diagram"]
        .as_u64()
        .unwrap();
    let leaf = run(
        &mut e,
        "block_create",
        json!({"pos":{"x":0,"y":0},"title":"Measure"}),
    )["id"]
        .as_u64()
        .unwrap();
    let remote = run(&mut e,"arrow_create",json!({
        "from":{"anchor":{"kind":"boundary","port":"control","t":0.3},"tunneled":true},
        "to":{"anchor":{"kind":"block","id":leaf,"port":"control","t":0.3}},"label":"Inspection request"
    }))["id"].as_u64().unwrap();
    run(&mut e, "tunnel_link", json!({"arrow":remote,"parent":41}));
    let report = transfer(&mut e, 40, 26);
    let row = report["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["arrow"] == remote)
        .unwrap();
    assert_eq!(row["before"]["tunnel_parent"], 41);
    let new_parent = row["after"]["tunnel_parent"].as_u64().unwrap();
    assert_ne!(new_parent, 41);
    let reopened = Engine::from_file(&e.serialize_document()).unwrap();
    assert_eq!(reopened.document.diagram_of(new_parent), Some(26));
    assert!(icom::trace(&reopened.document, 41)[&deep].contains(&remote));
    assert!(
        !validation::validate(&reopened.document)
            .iter()
            .any(|d| d.code == "invalid_tunnel_target")
    );
}
