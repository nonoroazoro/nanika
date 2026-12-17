use nanika_extension_sdk::RuntimePaths;
use std::path::PathBuf;

#[test]
fn parses_absolute_data_and_cache_roots() {
    let data = std::env::temp_dir().join("sdk-paths-data");
    let cache = std::env::temp_dir().join("sdk-paths-cache");
    let paths = RuntimePaths::from_args([
        format!("--data-root={}", data.display()),
        format!("--cache-root={}", cache.display())
    ])
    .unwrap();
    assert_eq!(paths.data_root, data);
    assert_eq!(paths.cache_root, cache);
    assert_eq!(paths.data_file("items.db"), data.join("items.db"));
    assert_eq!(paths.data_subdir("payloads"), data.join("payloads"));
    assert_eq!(paths.cache_file("index.db"), cache.join("index.db"));
    assert_eq!(paths.cache_subdir("thumbnails"), cache.join("thumbnails"));
    assert_eq!(paths.icon_root(), cache.join("icons"));
}

#[test]
fn rejects_relative_unknown_or_missing_roots() {
    let abs = std::env::temp_dir().join("sdk-paths-abs");
    assert!(RuntimePaths::from_args([format!("--data-root={}", abs.display())]).is_err());
    assert!(RuntimePaths::from_args(["--data-root=relative/path".to_owned()]).is_err());
    assert!(RuntimePaths::from_args(["--cache-root=relative/path".to_owned()]).is_err());
    assert!(
        RuntimePaths::from_args([
            format!("--data-root={}", abs.display()),
            format!("--cache-root={}", abs.display()),
            "--unexpected=1".to_owned()
        ])
        .is_err()
    );
    let _check: PathBuf = abs;
}
