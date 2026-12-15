mod instance {
    use nanika_platform::{InstanceRole, acquire_instance, signal_activate};

    #[test]
    fn second_launch_signals_the_primary() {
        let identity = format!("com.nanika.test.{}", std::process::id());
        let root = std::env::temp_dir().join(&identity);
        let primary = acquire_instance(&identity, &root).expect("primary should acquire");
        let mut instance = match primary {
            InstanceRole::Primary(instance) => instance,
            InstanceRole::Secondary => panic!("first launch became secondary")
        };
        let events = instance.take_events().expect("event receiver should exist");

        assert!(matches!(
            acquire_instance(&identity, &root).expect("second launch should acquire role"),
            InstanceRole::Secondary
        ));
        assert!(signal_activate(&identity, &root, Some(std::process::id() + 1)).is_err());
        assert!(events.try_recv().is_err());
        for _ in 0..3 {
            signal_activate(&identity, &root, Some(std::process::id()))
                .expect("targeted activation");
            assert_eq!(
                events
                    .recv_timeout(std::time::Duration::from_secs(1))
                    .expect("activation event"),
                nanika_platform::PlatformEvent::Open
            );
        }
        signal_activate(&identity, &root, None).expect("second launch should signal activation");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        loop {
            let event = events
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                .expect("primary should receive activation");
            if event == nanika_platform::PlatformEvent::Open {
                break;
            }
        }
        drop(events);
        drop(instance);

        let restarted = acquire_instance(&identity, &root).expect("restarted host should acquire");
        let InstanceRole::Primary(restarted) = restarted else {
            panic!("restarted host became secondary");
        };
        drop(restarted);

        let _ = std::fs::remove_file(root.join("nanika.instance.lock"));
        let _ = std::fs::remove_dir(root);
    }

    #[test]
    fn activation_waits_for_startup_and_absent_instances_fail() {
        let identity = format!("com.nanika.readiness.{}", std::process::id());
        let root = std::env::temp_dir().join(&identity);
        let worker_identity = identity.clone();
        let worker_root = root.clone();
        let signal = std::thread::spawn(move || {
            signal_activate(&worker_identity, &worker_root, Some(std::process::id()))
        });
        std::thread::sleep(std::time::Duration::from_millis(40));
        let InstanceRole::Primary(mut instance) =
            acquire_instance(&identity, &root).expect("acquire")
        else {
            panic!("unexpected secondary");
        };
        let events = instance.take_events().expect("events");
        signal
            .join()
            .expect("activation thread")
            .expect("activation after startup");
        assert_eq!(
            events
                .recv_timeout(std::time::Duration::from_secs(1))
                .expect("activation"),
            nanika_platform::PlatformEvent::Open
        );
        drop(instance);
        assert!(signal_activate(&identity, &root, Some(std::process::id())).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn acquires_and_signals_reject_symlinked_runtime_or_lock_paths() {
        let base =
            std::env::temp_dir().join(format!("nanika-symlink-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let outside = base.join("outside");
        let runtime_link = base.join("runtime-link");
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, &runtime_link).unwrap();
        assert!(acquire_instance("com.nanika.symlink", &runtime_link).is_err());
        assert!(signal_activate("com.nanika.symlink", &runtime_link, None).is_err());

        let runtime_dir = base.join("runtime-dir");
        std::fs::create_dir_all(&runtime_dir).unwrap();
        let outside_lock = base.join("outside-lock");
        std::fs::write(&outside_lock, [0_u8; 4]).unwrap();
        std::os::unix::fs::symlink(&outside_lock, runtime_dir.join("nanika.instance.lock"))
            .unwrap();
        assert!(acquire_instance("com.nanika.symlink", &runtime_dir).is_err());

        let outside_sock = base.join("outside.sock");
        std::fs::write(&outside_sock, b"").unwrap();
        std::os::unix::fs::symlink(&outside_sock, runtime_dir.join("nanika.instance.sock"))
            .unwrap();
        assert!(signal_activate("com.nanika.symlink", &runtime_dir, None).is_err());

        let _ = std::fs::remove_dir_all(base);
    }

    #[cfg(target_os = "macos")]
    #[allow(unsafe_code)]
    #[test]
    fn finder_alias_and_package_directory_inspect_xattrs_and_bundle_structure() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let base = std::env::temp_dir().join(format!("nanika-finder-flags-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let plain = base.join("plain.txt");
        std::fs::write(&plain, b"hello").unwrap();
        assert!(!nanika_platform::is_finder_alias(&plain));

        let set_finder_info = |path: &std::path::Path, bytes: &[u8; 32]| {
            let c_path = CString::new(path.as_os_str().as_bytes()).unwrap();
            let rc = unsafe {
                libc::setxattr(
                    c_path.as_ptr(),
                    c"com.apple.FinderInfo".as_ptr(),
                    bytes.as_ptr().cast(),
                    bytes.len(),
                    0,
                    libc::XATTR_NOFOLLOW
                )
            };
            assert_eq!(
                rc,
                0,
                "setxattr failed: {}",
                std::io::Error::last_os_error()
            );
        };

        let non_alias = base.join("non_alias.txt");
        std::fs::write(&non_alias, b"hello").unwrap();
        let mut non_alias_info = [0u8; 32];
        non_alias_info[8] = 0x20;
        set_finder_info(&non_alias, &non_alias_info);
        assert!(!nanika_platform::is_finder_alias(&non_alias));

        let file = std::fs::File::open(&non_alias).unwrap();
        use std::os::fd::AsRawFd;
        assert!(!nanika_platform::is_finder_alias_fd(file.as_raw_fd()));

        let alias = base.join("alias.txt");
        std::fs::write(&alias, b"hello").unwrap();
        let mut alias_info = [0u8; 32];
        alias_info[8] = 0x80;
        set_finder_info(&alias, &alias_info);
        assert!(nanika_platform::is_finder_alias(&alias));
        let alias_file = std::fs::File::open(&alias).unwrap();
        assert!(nanika_platform::is_finder_alias_fd(alias_file.as_raw_fd()));

        let regular_dir = base.join("folder");
        std::fs::create_dir_all(&regular_dir).unwrap();
        assert!(!nanika_platform::is_package_directory(&regular_dir));

        let bundle_dir = base.join("disguised");
        std::fs::create_dir_all(&bundle_dir).unwrap();
        let mut bundle_info = [0u8; 32];
        bundle_info[8] = 0x20;
        set_finder_info(&bundle_dir, &bundle_info);
        assert!(nanika_platform::is_package_directory(&bundle_dir));

        let plist_dir = base.join("plist_bundle");
        std::fs::create_dir_all(plist_dir.join("Contents")).unwrap();
        std::fs::write(plist_dir.join("Contents").join("Info.plist"), b"<plist/>").unwrap();
        assert!(nanika_platform::is_package_directory(&plist_dir));

        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn distinct_runtime_roots_with_same_identity_are_isolated() {
        let identity = format!("com.nanika.isolated.{}", std::process::id());
        let base = std::env::temp_dir().join(&identity);
        let _ = std::fs::remove_dir_all(&base);
        let root_a = base.join("a");
        let root_b = base.join("b");
        let role_a = acquire_instance(&identity, &root_a).expect("root A should acquire primary");
        let role_b = acquire_instance(&identity, &root_b).expect("root B should acquire primary");
        assert!(matches!(role_a, InstanceRole::Primary(_)));
        assert!(matches!(role_b, InstanceRole::Primary(_)));
        drop(role_b);
        drop(role_a);
        let _ = std::fs::remove_dir_all(base);
    }
}

mod filesystem {
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use nanika_platform::{
        atomic_replace, companion_executable, make_executable, open_regular_file, target_triple
    };

    #[test]
    fn replacement_creates_and_replaces_the_destination() {
        let root = test_root("replace");
        let source = root.join("prepared-file");
        let target = root.join("destination");
        for content in ["first", "replacement"] {
            fs::write(&source, content).expect("prepare replacement");
            atomic_replace(&source, &target).expect("replace destination");
            assert_eq!(
                fs::read_to_string(&target).expect("read destination"),
                content
            );
            assert!(!source.exists());
        }
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn missing_replacement_preserves_the_destination() {
        let root = test_root("missing");
        let source = root.join("missing-file");
        let target = root.join("destination");
        fs::write(&target, "original").expect("write destination");
        let error = atomic_replace(&source, &target).expect_err("missing replacement must fail");
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(
            fs::read_to_string(&target).expect("read destination"),
            "original"
        );
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn failed_replacement_preserves_both_source_and_destination() {
        let root = test_root("blocked");
        let source = root.join("prepared-file");
        let target = root.join("occupied-directory");
        fs::write(&source, "prepared").expect("prepare replacement");
        fs::create_dir(&target).expect("create occupied destination");
        fs::write(target.join("entry"), "original").expect("write original entry");
        atomic_replace(&source, &target)
            .expect_err("a file must not replace an occupied directory");
        assert_eq!(
            fs::read_to_string(&source).expect("read source"),
            "prepared"
        );
        assert_eq!(
            fs::read_to_string(target.join("entry")).expect("read original entry"),
            "original"
        );
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn executable_preparation_preserves_contents_and_uses_the_artifact_conventions() {
        let root = test_root("executable");
        let program = companion_executable(&root.join("host"), "extension");
        fs::write(&program, "executable contents").expect("write executable");
        make_executable(&program).expect("prepare executable");
        assert_eq!(
            fs::read_to_string(&program).expect("read executable"),
            "executable contents"
        );
        assert_eq!(program.parent(), Some(root.as_path()));
        #[cfg(target_os = "windows")]
        {
            assert_eq!(program.file_name().expect("file name"), "extension.exe");
            assert_eq!(target_triple(), "x86_64-pc-windows-msvc");
        }
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::PermissionsExt;

            assert_eq!(program.file_name().expect("file name"), "extension");
            assert_eq!(
                fs::metadata(&program)
                    .expect("executable metadata")
                    .permissions()
                    .mode()
                    & 0o777,
                0o755
            );
            assert!(matches!(
                target_triple(),
                "aarch64-apple-darwin" | "x86_64-apple-darwin"
            ));
        }
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn regular_file_open_preserves_contents_and_rejects_a_directory() {
        use std::io::Read;

        let root = test_root("regular-file");
        let path = root.join("diagnostic.log");
        fs::write(&path, "diagnostic contents").expect("write diagnostic");
        let mut file = open_regular_file(&path).expect("open regular diagnostic");
        let mut contents = String::new();
        file.read_to_string(&mut contents).expect("read diagnostic");
        assert_eq!(contents, "diagnostic contents");
        assert!(open_regular_file(&root).is_err());
        drop(file);
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn regular_file_open_rejects_a_symbolic_link() {
        let root = test_root("symlink");
        let path = root.join("diagnostic.log");
        let link = root.join("linked.log");
        fs::write(&path, "diagnostic contents").expect("write diagnostic");
        std::os::unix::fs::symlink(&path, &link).expect("create symbolic link");
        let error = open_regular_file(&link).expect_err("symbolic link must be rejected");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        fs::remove_dir_all(root).expect("remove test directory");
    }

    fn test_root(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("valid clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "nanika-platform-filesystem-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&root).expect("create unique test directory");
        root
    }
}
