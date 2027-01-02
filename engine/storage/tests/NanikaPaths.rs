use crate::NanikaPaths;

#[test]
fn paths_keep_host_and_extension_data_separate() {
    let paths = NanikaPaths::from_home("home");
    assert_eq!(paths.config_root(), std::path::Path::new("home/config"));
    assert_eq!(paths.data_root(), std::path::Path::new("home/data"));
    assert_eq!(paths.cache_root(), std::path::Path::new("home/cache"));
    assert_eq!(paths.logs_root(), std::path::Path::new("home/logs"));
    assert!(!paths.runtime_root().starts_with("home"));
    assert_ne!(
        paths.runtime_root(),
        NanikaPaths::from_home("other-home").runtime_root()
    );
    assert_eq!(
        paths.config_backups_dir(),
        std::path::Path::new("home/cache/backups/config")
    );
    assert_eq!(
        paths.packages_dir(),
        std::path::Path::new("home/data/packages")
    );
    assert_eq!(
        paths.host_database(),
        std::path::Path::new("home/data/host.db")
    );
    assert!(
        paths
            .extension_state_database("com.example.test")
            .unwrap()
            .starts_with(paths.data_root())
    );
    assert_ne!(
        paths.extension_state_database("com.example.test").unwrap(),
        paths.host_database()
    );
    assert_ne!(paths.packages_dir(), paths.extension_data_dir());
}

#[test]
fn default_paths_follow_platform_layout() {
    let paths = NanikaPaths::discover().expect("platform paths should resolve");

    let shared_root = paths
        .data_root()
        .parent()
        .expect("data root should live under shared home root");
    assert_eq!(
        shared_root.file_name().and_then(|name| name.to_str()),
        Some(".nanika")
    );
    assert_eq!(paths.config_root(), shared_root.join("config"));
    assert_eq!(
        paths.data_root().file_name().and_then(|name| name.to_str()),
        Some("data")
    );
    assert_eq!(paths.cache_root(), shared_root.join("cache"));
    assert_eq!(paths.logs_root(), shared_root.join("logs"));
    assert!(!paths.runtime_root().starts_with(shared_root));
    assert!(paths.runtime_root().starts_with(std::env::temp_dir()));
}

#[test]
fn extension_roots_are_distinct_and_reject_path_injection() {
    let paths = NanikaPaths::from_home("home");
    for id in ["nanika.chat", "nanika.clipboard", "com.example.external"] {
        assert_eq!(
            paths.extension_state_database(id).unwrap(),
            paths.extension_data_root(id).unwrap().join("state.db")
        );
        assert_ne!(
            paths.extension_state_database(id).unwrap(),
            paths.host_database()
        );
        assert_eq!(
            paths.extension_cache_root(id).unwrap(),
            std::path::Path::new("home/cache/extensions").join(id)
        );
    }
    assert_ne!(
        paths.extension_data_root("nanika.chat").unwrap(),
        paths.extension_data_root("nanika.clipboard").unwrap()
    );
    for id in [
        "../escape",
        "/absolute",
        "com\\other",
        "com.Test",
        "com.example/../../other",
        "con.example",
        ""
    ] {
        assert!(paths.extension_data_root(id).is_err());
        assert!(paths.extension_cache_root(id).is_err());
        assert!(paths.extension_state_database(id).is_err());
    }
}
