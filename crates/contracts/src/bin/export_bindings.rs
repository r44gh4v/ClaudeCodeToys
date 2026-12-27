//! Writes the generated TypeScript contract. Run with `pnpm contracts`.

use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join(cct_contracts::bindings::OUTPUT_PATH);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let generated = cct_contracts::bindings::generate();
    let unchanged = std::fs::read_to_string(&path).is_ok_and(|current| current.replace("\r\n", "\n") == generated);
    if unchanged {
        println!("contract bindings are up to date");
    } else {
        std::fs::write(&path, generated)?;
        println!("wrote {}", cct_contracts::bindings::OUTPUT_PATH);
    }
    Ok(())
}
