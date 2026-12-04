use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// Native shells with owned startup files, independent of the developer's ZDOTDIR and plugins.
pub struct ShellLookupFixture {
    pub root: PathBuf
}

impl ShellLookupFixture {
    pub fn new() -> Self {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "nanika-shell-lookup-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        let fixture = Self { root };
        std::fs::create_dir(fixture.root.join("bin")).unwrap();
        std::os::unix::fs::symlink("/bin/sh", fixture.root.join("bin/sh")).unwrap();
        let literal = fixture.root.to_str().unwrap().replace('\'', "'\\''");
        std::fs::write(fixture.root.join(".zshenv"), "unsetopt GLOBAL_RCS\n").unwrap();
        for profile in [".zshrc", ".bash_profile"] {
            std::fs::write(
                fixture.root.join(profile),
                format!("export PATH='{literal}/bin:/bin:/usr/bin'\nprintf 'startup noise\\n'\n")
            )
            .unwrap();
        }
        for name in ["zsh", "bash"] {
            let wrapper = fixture.root.join(name);
            std::fs::write(
                &wrapper,
                format!("#!/bin/sh\nexport ZDOTDIR='{literal}'\nexec /bin/{name} \"$@\"\n")
            )
            .unwrap();
            std::fs::set_permissions(wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        fixture
    }
}

impl Drop for ShellLookupFixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}
