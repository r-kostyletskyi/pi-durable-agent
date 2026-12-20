//! Links the extensions' native halves: every `extensions/<name>/native/` is a crate the app depends on, and
//! `halves` (written to `OUT_DIR`) calls each one's `half::<S>()`. Cargo cannot take dependencies from a folder
//! scan, so the line in `Cargo.toml` is written by hand, and this stops the build with that line when a folder has
//! none.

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
    let mut halves = String::from(
        "/// Every half, by its folder's name, in the folders' order.\n\
         pub fn halves<S: pi_durable_agent_native_sdk::Host>() -> Vec<(&'static str, pi_durable_agent_native_sdk::Half<S>)> {\n    vec![\n",
    );
    for name in &folders {
        let line =
            format!("pi-durable-agent-{name} = {{ path = \"../extensions/{name}/native\" }}");
        assert!(
            manifest.contains(&line),
            "extensions/{name}/native is not linked: add this line to native/Cargo.toml's [dependencies]:\n{line}"
        );
        halves.push_str(&format!(
            "        (\"{name}\", pi_durable_agent_{}::half::<S>()),\n",
            name.replace('-', "_")
        ));
    }
    halves.push_str("    ]\n}\n");
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    fs::write(Path::new(&out).join("halves.rs"), halves).expect("halves.rs");
}
