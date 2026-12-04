use crate::executable_search_paths;
use std::ffi::OsStr;

#[test]
fn search_preserves_path_priority_and_deduplicates_without_inspecting_files() {
    let home = std::env::temp_dir().join("nanika discovery 中文");
    let first = home.join("first bin");
    let second = home.join("second bin");
    let path = std::env::join_paths([first.as_path(), second.as_path(), first.as_path()]).unwrap();
    let candidates =
        executable_search_paths("codex", &path, &home, OsStr::new(".EXE;.CMD")).unwrap();
    assert!(candidates[0].starts_with(&first));
    assert!(
        candidates
            .iter()
            .position(|path| path.starts_with(&second))
            .unwrap()
            > 0
    );
    let unique: std::collections::HashSet<_> = candidates.iter().collect();
    assert_eq!(candidates.len(), unique.len());
    assert!(candidates.iter().all(|path| path.is_absolute()));
}

#[test]
fn search_rejects_command_injection_and_oversized_environment() {
    let home = std::env::temp_dir();
    for command in [
        "",
        "../agent",
        "agent;touch",
        "agent.exe",
        "a/b",
        "a\\b",
        "$(id)"
    ] {
        assert!(executable_search_paths(command, OsStr::new(""), &home, OsStr::new("")).is_err());
    }
    assert!(
        executable_search_paths(
            "agent",
            OsStr::new(&"x".repeat(32_769)),
            &home,
            OsStr::new("")
        )
        .is_err()
    );
}

#[test]
fn search_ignores_relative_path_entries_and_bounds_candidate_count() {
    let home = std::env::temp_dir();
    let relative = std::env::join_paths([".", "relative"]).unwrap();
    let empty = executable_search_paths("agent", OsStr::new(""), &home, OsStr::new("")).unwrap();
    assert_eq!(
        executable_search_paths("agent", &relative, &home, OsStr::new("")).unwrap(),
        empty
    );
    let directories: Vec<_> = (0..257).map(|i| home.join(i.to_string())).collect();
    let path = std::env::join_paths(directories).unwrap();
    assert!(executable_search_paths("agent", &path, &home, OsStr::new("")).is_err());

    // 255 distinct PATH entries plus platform fallback directories and multiple extensions must succeed.
    let bounded: Vec<_> = (0..255).map(|i| home.join(format!("dir-{i}"))).collect();
    let path = std::env::join_paths(bounded).unwrap();
    let candidates =
        executable_search_paths("agent", &path, &home, OsStr::new(".COM;.EXE;.BAT;.CMD")).unwrap();
    assert!(candidates.len() >= 255);
}

#[test]
fn shell_lookup_rejects_injection_before_constructing_a_process() {
    let root = std::env::temp_dir();
    assert!(crate::executable_shell_lookup(&root.join("zsh"), "agent;id", &root).is_err());
    assert!(crate::executable_shell_lookup(std::path::Path::new("zsh"), "agent", &root).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn supported_shells_receive_command_names_as_arguments() {
    let root = std::env::temp_dir();
    for shell in ["zsh", "bash", "fish"] {
        let process = crate::executable_shell_lookup(&root.join(shell), "codex", &root)
            .unwrap()
            .unwrap();
        assert_eq!(process.get_args().last().unwrap(), "codex");
        assert_eq!(process.get_current_dir(), Some(root.as_path()));
    }
    assert!(
        crate::executable_shell_lookup(&root.join("unknown-shell"), "codex", &root)
            .unwrap()
            .is_none()
    );
}
