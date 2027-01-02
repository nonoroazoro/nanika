use super::{
    _has_executable_magic_reader, _shell_open_path, LocalFileAction, resolve_local_file_action
};

struct TempWorkspace {
    root: std::path::PathBuf
}

impl TempWorkspace {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "nanika-local-file-link-{tag}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let canonical = _shell_open_path(std::fs::canonicalize(&dir).unwrap());
        Self { root: canonical }
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn _file_url(path: &std::path::Path) -> String {
    tauri::Url::from_file_path(path).unwrap().to_string()
}

#[test]
fn resolves_normal_files_and_directories_to_open() {
    let temp = TempWorkspace::new("open");
    for name in ["notes.md", "readme.txt", "main.rs", "preview.png"] {
        let path = temp.root.join(name);
        std::fs::write(&path, b"plain content").unwrap();
        let url = _file_url(&path);
        assert_eq!(
            resolve_local_file_action(&url).unwrap(),
            LocalFileAction::Open(path.clone())
        );
        assert_eq!(
            resolve_local_file_action(path.to_str().unwrap()).unwrap(),
            LocalFileAction::Open(path)
        );
    }

    let subdir = temp.root.join("docs");
    std::fs::create_dir_all(&subdir).unwrap();
    assert_eq!(
        resolve_local_file_action(&_file_url(&subdir)).unwrap(),
        LocalFileAction::Open(subdir.clone())
    );
    assert_eq!(
        resolve_local_file_action(subdir.to_str().unwrap()).unwrap(),
        LocalFileAction::Open(subdir)
    );
}

#[test]
fn resolves_line_anchors_literal_hashes_and_unicode_spaces() {
    let temp = TempWorkspace::new("anchors");
    let source = temp.root.join("lib.rs");
    std::fs::write(&source, b"fn main() {}\n").unwrap();

    let with_url_anchor = format!("{}#L10-L20", _file_url(&source));
    assert_eq!(
        resolve_local_file_action(&with_url_anchor).unwrap(),
        LocalFileAction::Open(source.clone())
    );

    let with_bare_anchor = format!("{}#L10-L20", source.to_str().unwrap());
    assert_eq!(
        resolve_local_file_action(&with_bare_anchor).unwrap(),
        LocalFileAction::Open(source.clone())
    );

    let with_line_col = format!("{}:42:10", source.to_str().unwrap());
    assert_eq!(
        resolve_local_file_action(&with_line_col).unwrap(),
        LocalFileAction::Open(source.clone())
    );
    let url_line_col = format!("{}:42:10", _file_url(&source));
    assert_eq!(
        resolve_local_file_action(&url_line_col).unwrap(),
        LocalFileAction::Open(source)
    );

    let hash_file = temp.root.join("issue#1.md");
    std::fs::write(&hash_file, b"# Issue 1\n").unwrap();
    let root_url = _file_url(&temp.root);
    let trimmed_root_url = root_url.trim_end_matches('/');
    let raw_hash_url = format!("{trimmed_root_url}/issue%231.md");
    let unescaped_hash_url = format!("{trimmed_root_url}/issue#1.md");
    assert_eq!(
        resolve_local_file_action(&raw_hash_url).unwrap(),
        LocalFileAction::Open(hash_file.clone())
    );
    assert_eq!(
        resolve_local_file_action(&unescaped_hash_url).unwrap(),
        LocalFileAction::Open(hash_file.clone())
    );
    assert_eq!(
        resolve_local_file_action(hash_file.to_str().unwrap()).unwrap(),
        LocalFileAction::Open(hash_file)
    );

    let leading_hash = temp.root.join("#readme.md");
    std::fs::write(&leading_hash, b"leading hash").unwrap();
    let leading_hash_url = format!("{trimmed_root_url}/#readme.md");
    assert_eq!(
        resolve_local_file_action(&leading_hash_url).unwrap(),
        LocalFileAction::Open(leading_hash)
    );

    let unicode_file = temp.root.join("中文 笔记.md");
    std::fs::write(&unicode_file, b"hello").unwrap();
    let unicode_url = _file_url(&unicode_file);
    assert!(unicode_url.contains("%E4%B8%AD%E6%96%87%20"));
    assert_eq!(
        resolve_local_file_action(&unicode_url).unwrap(),
        LocalFileAction::Open(unicode_file)
    );
}

#[test]
fn classifies_dangerous_extensions_executables_and_shebangs_as_reveal() {
    let temp = TempWorkspace::new("reveal");

    for name in [
        "run.command",
        "install.sh",
        "Disk.dmg",
        "Setup.pkg",
        "app.exe",
        "script.bat",
        "task.ps1",
        "shortcut.lnk",
        "bookmark.webloc",
        "archive.iso",
        "macro.xlsm",
        "unknown.customext",
        "noextension"
    ] {
        let path = temp.root.join(name);
        std::fs::write(&path, b"echo safe").unwrap();
        assert_eq!(
            resolve_local_file_action(path.to_str().unwrap()).unwrap(),
            LocalFileAction::Reveal(path)
        );
    }

    let app_bundle = temp.root.join("Fake.app");
    std::fs::create_dir_all(&app_bundle).unwrap();
    assert_eq!(
        resolve_local_file_action(app_bundle.to_str().unwrap()).unwrap(),
        LocalFileAction::Reveal(app_bundle)
    );

    #[cfg(target_os = "macos")]
    {
        let disguised_bundle = temp.root.join("DisguisedBundle");
        std::fs::create_dir_all(disguised_bundle.join("Contents")).unwrap();
        std::fs::write(
            disguised_bundle.join("Contents").join("Info.plist"),
            b"<plist/>"
        )
        .unwrap();
        assert_eq!(
            resolve_local_file_action(disguised_bundle.to_str().unwrap()).unwrap(),
            LocalFileAction::Reveal(disguised_bundle)
        );
    }

    let clsid_dir = temp
        .root
        .join("GodMode.{ED7BA470-8E54-465E-825C-99712043E01C}");
    std::fs::create_dir_all(&clsid_dir).unwrap();
    assert_eq!(
        resolve_local_file_action(clsid_dir.to_str().unwrap()).unwrap(),
        LocalFileAction::Reveal(clsid_dir)
    );

    let alias_file = temp.root.join("alias_notes.md");
    std::fs::write(&alias_file, b"book\x00\x00\x00\x00alias payload").unwrap();
    assert_eq!(
        resolve_local_file_action(alias_file.to_str().unwrap()).unwrap(),
        LocalFileAction::Reveal(alias_file)
    );

    let shebang = temp.root.join("shebang.txt");
    std::fs::write(&shebang, b"#!/bin/sh\necho hi\n").unwrap();
    assert_eq!(
        resolve_local_file_action(shebang.to_str().unwrap()).unwrap(),
        LocalFileAction::Reveal(shebang)
    );

    let elf = temp.root.join("binary.dat");
    std::fs::write(&elf, b"\x7fELF\x02\x01\x01\x00").unwrap();
    assert_eq!(
        resolve_local_file_action(elf.to_str().unwrap()).unwrap(),
        LocalFileAction::Reveal(elf)
    );

    let pe = temp.root.join("payload.bin");
    std::fs::write(&pe, b"MZ\x90\x00").unwrap();
    assert_eq!(
        resolve_local_file_action(pe.to_str().unwrap()).unwrap(),
        LocalFileAction::Reveal(pe)
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let exec_txt = temp.root.join("exec.txt");
        std::fs::write(&exec_txt, b"plain").unwrap();
        let mut perms = std::fs::metadata(&exec_txt).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&exec_txt, perms).unwrap();
        assert_eq!(
            resolve_local_file_action(exec_txt.to_str().unwrap()).unwrap(),
            LocalFileAction::Reveal(exec_txt)
        );

        let evil = temp.root.join("evil.command");
        std::fs::write(&evil, b"echo evil").unwrap();
        let spoof = temp.root.join("readme.md");
        std::os::unix::fs::symlink(&evil, &spoof).unwrap();
        assert_eq!(
            resolve_local_file_action(spoof.to_str().unwrap()).unwrap(),
            LocalFileAction::Reveal(evil)
        );

        let app_dir = temp.root.join("Spoofed.app");
        std::fs::create_dir_all(&app_dir).unwrap();
        let spoof_dir = temp.root.join("notes.md");
        std::os::unix::fs::symlink(&app_dir, &spoof_dir).unwrap();
        assert_eq!(
            resolve_local_file_action(spoof_dir.to_str().unwrap()).unwrap(),
            LocalFileAction::Reveal(app_dir)
        );

        let unreadable = temp.root.join("unreadable.md");
        std::fs::write(&unreadable, b"secret").unwrap();
        let mut perms = std::fs::metadata(&unreadable).unwrap().permissions();
        perms.set_mode(0o000);
        std::fs::set_permissions(&unreadable, perms).unwrap();
        assert_eq!(
            resolve_local_file_action(unreadable.to_str().unwrap()).unwrap(),
            LocalFileAction::Reveal(unreadable.clone())
        );
        let mut restore = std::fs::metadata(&unreadable).unwrap().permissions();
        restore.set_mode(0o644);
        let _ = std::fs::set_permissions(&unreadable, restore);
    }
}

#[test]
fn rejects_remote_urls_traversal_missing_paths_and_control_characters() {
    let temp = TempWorkspace::new("reject");
    let existing = temp.root.join("doc.md");
    std::fs::write(&existing, b"ok").unwrap();
    let subdir = temp.root.join("sub");
    std::fs::create_dir_all(&subdir).unwrap();

    let dotdot_bare = format!("{}/../doc.md", subdir.to_str().unwrap());
    let dotdot_url = format!("{}/../doc.md", _file_url(&subdir));
    let hash_dir = temp.root.join("project");
    std::fs::create_dir_all(&hash_dir).unwrap();
    let hash_dir_missing = format!("{}/project#2/missing.md", temp.root.to_str().unwrap());

    for invalid in [
        "",
        "/",
        "/./",
        "file:///",
        "file://localhost/",
        "relative/path.md",
        "file://evil.example/share/a.md",
        "file://user:pass@localhost/tmp/a.md",
        "//server/share/a.md",
        r"\\server\share\a.md",
        &dotdot_bare,
        &dotdot_url,
        &hash_dir_missing,
        temp.root.join("missing.md").to_str().unwrap(),
        &format!("{}\0", existing.to_str().unwrap()),
        &format!("{}\n", existing.to_str().unwrap())
    ] {
        assert!(
            resolve_local_file_action(invalid).is_err(),
            "expected error for {invalid:?}"
        );
    }
}

#[test]
fn executable_magic_reader_handles_short_reads_and_eof_safely() {
    struct ChunkedReader<'a> {
        bytes: &'a [u8],
        pos: usize,
        chunk: usize
    }

    impl std::io::Read for ChunkedReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.pos >= self.bytes.len() {
                return Ok(0);
            }
            let take = self.chunk.min(buf.len()).min(self.bytes.len() - self.pos);
            buf[..take].copy_from_slice(&self.bytes[self.pos..self.pos + take]);
            self.pos += take;
            Ok(take)
        }
    }

    let mut short_elf = ChunkedReader {
        bytes: b"\x7fELF\x02",
        pos: 0,
        chunk: 1
    };
    assert!(_has_executable_magic_reader(&mut short_elf));

    let mut plain = ChunkedReader {
        bytes: b"hi",
        pos: 0,
        chunk: 1
    };
    assert!(!_has_executable_magic_reader(&mut plain));
}
