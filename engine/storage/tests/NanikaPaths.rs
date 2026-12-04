use crate::NanikaPaths;

#[test]
fn paths_keep_config_and_generated_data_separate() {
    let paths = NanikaPaths::from_roots("local-data", "cache", "synced-config");
    assert_eq!(paths.app_data_root(), std::path::Path::new("local-data"));
    assert_eq!(paths.cache_root(), std::path::Path::new("cache"));
    assert_eq!(paths.config_root(), std::path::Path::new("synced-config"));
    assert!(paths.host_database().starts_with(paths.app_data_root()));
    assert!(
        paths
            .extension_state_database("com.example.test")
            .unwrap()
            .starts_with(paths.app_data_root())
    );
    assert_ne!(
        paths.extension_state_database("com.example.test").unwrap(),
        paths.host_database()
    );
    assert!(paths.bootstrap_file().starts_with(paths.app_data_root()));
}

#[test]
fn default_paths_use_the_product_name_and_separate_configuration() {
    let paths = NanikaPaths::discover().expect("platform paths should resolve");

    assert_eq!(
        paths
            .app_data_root()
            .file_name()
            .and_then(|name| name.to_str()),
        Some("Nanika")
    );
    assert_eq!(paths.config_root(), paths.app_data_root().join("config"));
    assert_eq!(
        paths
            .cache_root()
            .file_name()
            .and_then(|name| name.to_str()),
        Some(if cfg!(target_os = "windows") {
            "cache"
        } else {
            "Nanika"
        })
    );
}

#[test]
fn extension_roots_are_distinct_and_reject_path_injection() {
    let paths = NanikaPaths::from_roots("data", "cache", "config");
    for id in [
        "com.nanika.chat",
        "com.nanika.clipboard",
        "com.example.external"
    ] {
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
            std::path::Path::new("cache/extensions").join(id)
        );
    }
    assert_ne!(
        paths.extension_data_root("com.nanika.chat").unwrap(),
        paths.extension_data_root("com.nanika.clipboard").unwrap()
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
