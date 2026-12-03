#![cfg(not(target_arch = "wasm32"))]
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn call(dir: &Path, args: &[&str], expected: i32) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_erlu"))
        .current_dir(dir)
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(expected), "{result:?}");
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn review_and_export_without_a_display() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir).unwrap();
    let source = include_str!("../../../examples/order-fulfilment.idef0");
    fs::write(dir.join("base.idef0"), source).unwrap();
    let mut model: Value = serde_json::from_str(source).unwrap();
    model["diagrams"]["7"]["blocks"]["13"]["title"] = "Before review".into();
    fs::write(dir.join("base.idef0"), model.to_string()).unwrap();
    model["diagrams"]["7"]["blocks"]["13"]["title"] = "".into();
    fs::write(dir.join("head.idef0"), model.to_string()).unwrap();
    let report = call(&dir, &["validate", "head.idef0", "--base", "base.idef0"], 1);
    let changes = report["changed_diagrams"].as_array().unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["diagram"], 7);
    assert!(
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "block_name" && d["object"] == 13 && d["diagram"] == 7)
    );
    for (name, signature) in [("result.pdf", "%PDF"), ("result.svg", "<svg")] {
        call(
            &dir,
            &["export", "head.idef0", "-o", name, "--diagram", "7"],
            0,
        );
        assert!(
            fs::read(dir.join(name))
                .unwrap()
                .windows(signature.len())
                .any(|s| s == signature.as_bytes())
        );
    }
    fs::write(dir.join("bad.idef0"), "{").unwrap();
    assert!(call(&dir, &["validate", "bad.idef0"], 2)["error"]["code"].is_string());
    assert_eq!(
        call(&dir, &["validate", "missing.idef0"], 2)["error"]["code"],
        "read_error"
    );
    let previous = fs::read(dir.join("result.svg")).unwrap();
    call(
        &dir,
        &[
            "export",
            "head.idef0",
            "-o",
            "result.svg",
            "--diagram",
            "900",
        ],
        2,
    );
    assert_eq!(previous, fs::read(dir.join("result.svg")).unwrap());
    fs::remove_dir_all(dir).unwrap();
}
