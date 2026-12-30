use crate::ShellExecutable;

#[test]
fn framed_answer_preserves_spaces_unicode_and_shell_path() {
    let expected = std::env::temp_dir().join("工具 bin").join("agent");
    let output = format!(
        "startup noise\n\0nanika-lookup-v1\0{}\0/opt/runtime bin:/usr/bin\0logout noise",
        expected.to_str().unwrap()
    );
    let answer = ShellExecutable::parse(output.as_bytes()).unwrap().unwrap();
    assert_eq!(answer.path, expected);
    assert_eq!(answer.search_path, "/opt/runtime bin:/usr/bin");
}

#[test]
fn malformed_and_oversized_answers_fail_instead_of_selecting_another_installation() {
    let valid_path = std::env::temp_dir().join("agent");
    let valid_path = valid_path.to_str().unwrap().as_bytes();
    let mut bad_utf8_path = b"\0nanika-lookup-v1\0".to_vec();
    bad_utf8_path.extend_from_slice(valid_path);
    bad_utf8_path.extend_from_slice(b"\0\xff\0");

    let mut truncated = b"\0nanika-lookup-v1\0".to_vec();
    truncated.extend_from_slice(valid_path);
    truncated.extend_from_slice(b"\0/path");

    for output in [
        b"startup noise".as_slice(),
        truncated.as_slice(),
        b"\0nanika-lookup-v1\0alias agent\0/path\0",
        bad_utf8_path.as_slice()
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
