use std::path::Path;

include!("src/ipc/command_manifest.rs");
include!("src/ipc/isolation_script.rs");

macro_rules! stringify_commands {
    ($($cmd:ident),+ $(,)?) => {
        &[$(stringify!($cmd)),+]
    };
}

const COMMANDS: &[&str] = for_each_shell_command!(stringify_commands);

fn _verify_isolation_allowlist(path: &Path) {
    let Ok(source) = std::fs::read_to_string(path) else {
        panic!("Missing isolation script at {}", path.display());
    };
    let normalized = source.replace("\r\n", "\n");
    let expected = _render_isolation_script(COMMANDS);
    if normalized != expected {
        panic!(
            "isolation/index.js is out of sync with src/ipc/command_manifest.rs and src/ipc/isolation_script.rs. Run bun run types:update."
        );
    }
}

fn main() {
    println!("cargo:rerun-if-changed=src/ipc/command_manifest.rs");
    println!("cargo:rerun-if-changed=src/ipc/isolation_script.rs");
    // Isolation is embedded by codegen, including development builds.
    println!("cargo:rerun-if-changed=isolation");
    println!("cargo:rerun-if-changed=isolation/index.js");
    println!("cargo:rerun-if-env-changed=NANIKA_TYPES_OUTPUT");
    let generating_types = std::env::var_os("CARGO_FEATURE_TYPESCRIPT").is_some()
        && std::env::var_os("NANIKA_TYPES_OUTPUT").is_some_and(|value| !value.is_empty());
    if !generating_types {
        _verify_isolation_allowlist(Path::new("isolation/index.js"));
    }
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .codegen(tauri_build::CodegenContext::new())
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS))
    )
    .expect("tauri build configuration");
}
