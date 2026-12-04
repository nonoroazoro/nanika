use crate::ShellExecutable;

#[test]
fn framed_answer_preserves_spaces_unicode_and_shell_path() {
    let output = "startup noise\n\0nanika-lookup-v1\0/opt/工具 bin/agent\0/opt/runtime bin:/usr/bin\0logout noise";
    let answer = ShellExecutable::parse(output.as_bytes()).unwrap().unwrap();
    assert_eq!(answer.path, std::path::PathBuf::from("/opt/工具 bin/agent"));
    assert_eq!(answer.search_path, "/opt/runtime bin:/usr/bin");
}

#[test]
fn malformed_and_oversized_answers_fail_instead_of_selecting_another_installation() {
    for output in [
        b"startup noise".as_slice(),
        b"\0nanika-lookup-v1\0/agent\0/path",
        b"\0nanika-lookup-v1\0alias agent\0/path\0",
        b"\0nanika-lookup-v1\0/agent\0\xff\0"
    ] {
        assert!(ShellExecutable::parse(output).is_err());
    }
    assert!(ShellExecutable::parse(&vec![b'x'; 65_537]).is_err());
    assert!(
        ShellExecutable::parse(b"\0nanika-lookup-v1\0\0/bin\0")
            .unwrap()
            .is_none()
    );
}
