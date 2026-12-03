use erlu_core::{Command, Engine, Error, error, versions};
use serde_json::{Value, json};
use std::{fs, path::Path};

const USAGE: &str = "erlu validate MODEL [--base BASE_MODEL] [--json]\nerlu export MODEL --output FILE.pdf|FILE.svg [--diagram ID] [--json]";

fn load(path: &str) -> Result<Engine, Error> {
    let text = fs::read_to_string(path).map_err(|e| error("read_error", format!("{path}: {e}")))?;
    Engine::from_file(&text).map_err(|e| error(&e.code, format!("{path}: {}", e.message)))
}

fn run(args: &[String]) -> Result<(i32, Value, String), Error> {
    let invalid = || error("usage", USAGE);
    let validate = args[0] == "validate";
    let mut base = None;
    let mut diagram = None;
    let mut output = None;
    let mut input = None;
    let mut options = true;
    let mut it = args[1..].iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--" if options => options = false,
            "--json" if options => {}
            "--base" if options && validate && base.is_none() => {
                base = Some(it.next().ok_or_else(invalid)?)
            }
            "--output" | "-o" if options && !validate && output.is_none() => {
                output = Some(it.next().ok_or_else(invalid)?)
            }
            "--diagram" if options && !validate && diagram.is_none() => {
                diagram = Some(
                    it.next()
                        .ok_or_else(invalid)?
                        .parse()
                        .map_err(|_| invalid())?,
                )
            }
            s if options && s.starts_with('-') => return Err(invalid()),
            _ if input.is_none() => input = Some(arg),
            _ => return Err(invalid()),
        }
    }
    let input = input.ok_or_else(invalid)?;
    let mut engine = load(input)?;
    if validate {
        let diagnostics = engine.dispatch(Command::Validate {}, None)?.result;
        let mut text = String::new();
        let mut errors = 0;
        for d in diagnostics.as_array().expect("validate returns a list") {
            if d["severity"] == "error" {
                errors += 1;
            }
            text.push_str(&format!(
                "{} {} diagram={} object={}: {}\n",
                d["severity"].as_str().unwrap(),
                d["code"].as_str().unwrap(),
                d["diagram"],
                d["object"],
                d["message"].as_str().unwrap()
            ));
        }
        let diagrams: Vec<_> = engine
            .document
            .diagrams
            .keys()
            .map(|id| json!({"diagram":id,"node":engine.document.node(*id)}))
            .collect();
        let mut report =
            json!({"file":input,"errors":errors,"diagnostics":diagnostics,"diagrams":diagrams});
        if let Some(base) = base {
            let old = load(base)?.document;
            let new = &engine.document;
            let mut changes = Vec::new();
            for id in versions::diagram_ids(&old, new) {
                let diff = versions::compare(&old, new, id)?;
                if diff.diagram_change.is_none()
                    && diff.objects.is_empty()
                    && old.diagrams.get(&id) == new.diagrams.get(&id)
                {
                    continue;
                }
                let doc = if new.diagrams.contains_key(&id) {
                    new
                } else {
                    &old
                };
                let kind = diff
                    .diagram_change
                    .unwrap_or(versions::ChangeKind::Modified);
                text.push_str(&format!(
                    "Changed diagram {} (ID {id}): {kind:?}\n",
                    doc.node(id)
                ));
                changes.push(
                    json!({"diagram":id,"node":doc.node(id),"change":kind,"objects":diff.objects}),
                );
            }
            report["changed_diagrams"] = json!(changes);
        }
        text.push_str(&format!("Errors: {errors}"));
        return Ok((i32::from(errors > 0), report, text));
    }
    let path = Path::new(output.ok_or_else(invalid)?);
    let format = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if fs::canonicalize(input)
        .ok()
        .zip(fs::canonicalize(path).ok())
        .is_some_and(|(a, b)| a == b)
    {
        return Err(error(
            "output_conflict",
            "Output would overwrite the input model",
        ));
    }
    if let Some(diagram) = diagram {
        engine.dispatch(Command::Navigate { diagram }, None)?;
    }
    let bytes = match format.as_str() {
        "pdf" => serde_json::from_value(
            engine
                .dispatch(
                    Command::ExportPdf {
                        all: diagram.is_none(),
                        number_pages: true,
                        light: true,
                    },
                    None,
                )?
                .result["bytes"]
                .take(),
        )
        .map_err(|e| error("export_error", e.to_string()))?,
        "svg" => engine
            .dispatch(
                Command::ExportSvg {
                    diagram,
                    light: true,
                },
                None,
            )?
            .result["text"]
            .as_str()
            .expect("SVG text")
            .as_bytes()
            .to_vec(),
        _ => return Err(invalid()),
    };
    erlu_app::atomic_write(path, &bytes)
        .map_err(|e| error("write_error", format!("{}: {e}", path.display())))?;
    Ok((
        0,
        json!({"file":input,"output":path,"format":format,"bytes":bytes.len()}),
        format!("Exported {}", path.display()),
    ))
}

pub fn entry(args: &[String]) -> i32 {
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        println!("{USAGE}");
        return 0;
    }
    let json = args
        .iter()
        .take_while(|s| s.as_str() != "--")
        .any(|s| s == "--json");
    match run(args) {
        Ok((code, report, text)) => {
            if json {
                println!("{report}")
            } else {
                println!("{text}")
            };
            code
        }
        Err(e) => {
            if json {
                println!("{}", json!({"error":e}))
            } else {
                eprintln!("{e}")
            };
            2
        }
    }
}
