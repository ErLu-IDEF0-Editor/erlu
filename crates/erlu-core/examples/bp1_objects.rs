//! Inspect the verified subset of BP1 object tables; name bytes retain their source encoding.
use erlu_core::bp1::inspect_objects;
use std::{env, error::Error, fs};
fn main() -> Result<(), Box<dyn Error>> {
    for path in env::args_os().skip(1) {
        let bytes = fs::read(&path)?;
        let objects = inspect_objects(&bytes)?;
        println!("{}", serde_json::to_string(&objects)?);
    }
    Ok(())
}
