use nanika_extension_chat::ProviderDiscovery;
use nanika_platform::ExecutableResolver;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

pub struct DiscoveryFixture {
    pub root: PathBuf
}

impl DiscoveryFixture {
    pub fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "nanika-discovery-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        Self { root }
    }

    pub fn executable(&self, name: &str, version: &str, help: &str) -> PathBuf {
        let path = self.root.join(name);
        std::fs::write(&path, format!("#!/bin/sh\ncase \"$1\" in\n--version) printf '%s\\n' '{version}' ;;\n--help) printf '%s\\n' '{help}' ;;\n*) exit 7 ;;\nesac\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    pub fn discovery(&self) -> ProviderDiscovery {
        ProviderDiscovery::new(ExecutableResolver {
            home: self.root.clone(),
            // These fixtures test explicit paths and provider-owned locations, not the real account shell.
            shell: Some(self.root.join("unavailable-shell")),
            search_path: self.root.as_os_str().to_owned(),
            path_extensions: "".into()
        })
    }
}

impl Drop for DiscoveryFixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}
