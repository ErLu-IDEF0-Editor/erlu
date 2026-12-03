//! Inspect the header of a real BP1 without starting Wine or Modeler.
use std::{env, error::Error, fs};

fn main() -> Result<(), Box<dyn Error>> {
    for file in env::args_os().skip(1) {
        let data = fs::read(&file)?;
        let header = erlu_core::bp1::read_header(&data)?;
        println!(
            "{}",
            serde_json::json!({"file":file.to_string_lossy(),"layout":header.layout,
            "name_ascii":header.model_name.is_ascii().then(|| std::str::from_utf8(header.model_name).unwrap()),
            "name_bytes":header.model_name})
        );
    }
    Ok(())
}
