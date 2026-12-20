//! Links the extensions' native halves: every `extensions/<name>/native/` is a crate the app depends on and uses,
//! so what it registers reaches the app's lists. Cargo cannot take dependencies from a folder scan, so the line in
//! `Cargo.toml` is written by hand, and this stops the build with that line when a folder has none.

use std::fs;
use std::path::Path;

fn main() {
    let manifest = fs::read_to_string("Cargo.toml").expect("native/Cargo.toml");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=../extensions");
    let mut folders: Vec<String> = fs::read_dir("../extensions")
        .expect("extensions/")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        // A dot or underscore folder is parked, as the server's loader has it.
        .filter(|name| !name.starts_with(['.', '_']))
        .filter(|name| Path::new(&format!("../extensions/{name}/native/Cargo.toml")).exists())
        .collect();
    folders.sort();
    let mut uses = String::new();
    for name in &folders {
        let line =
            format!("pi-durable-agent-{name} = {{ path = \"../extensions/{name}/native\" }}");
        assert!(
            manifest.contains(&line),
            "extensions/{name}/native is not linked: add this line to native/Cargo.toml's [dependencies]:\n{line}"
        );
        // An unused crate is not linked, and its `register!` with it.
        uses.push_str(&format!(
            "use pi_durable_agent_{} as _;\n",
            name.replace('-', "_")
        ));
    }
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    fs::write(Path::new(&out).join("extensions.rs"), uses).expect("extensions.rs");
}
