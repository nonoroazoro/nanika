use super::ClaudeAdapter;
use crate::{ProviderAdapter, ProviderInput, ProviderPrompt};
use nanika_platform::{ExecutableCandidate, ResolvedExecutable};
use nanika_protocol::ConversationPromptPart;

#[test]
fn slash_commands_route_local_and_native_commands_explicitly() {
    let adapter: &dyn ProviderAdapter = &ClaudeAdapter;
    let native = vec!["/compact".to_owned(), "/review ".to_owned()];

    assert_eq!(
        adapter.parse_input(&"/clear".into(), &native),
        Ok(ProviderInput::New)
    );
    assert_eq!(
        adapter.parse_input(&"/resume".into(), &native),
        Ok(ProviderInput::History)
    );
    assert_eq!(
        adapter.parse_input(&"/permissions".into(), &native),
        Ok(ProviderInput::Permissions)
    );
    assert_eq!(
        adapter.parse_input(&"/compact".into(), &native),
        Ok(ProviderInput::Prompt("/compact".into()))
    );
    assert_eq!(
        adapter.parse_input(&"/review src/lib.rs".into(), &native),
        Ok(ProviderInput::Prompt("/review src/lib.rs".into()))
    );
    assert!(adapter.parse_input(&"/unknown".into(), &native).is_err());
    assert!(
        adapter
            .parse_input(&"/clear extra".into(), &native)
            .is_err()
    );

    let attachment = ProviderPrompt {
        parts: vec![
            ConversationPromptPart::Text {
                text: "/compact".into()
            },
            ConversationPromptPart::File {
                id: "1".into(),
                name: "a.rs".into(),
                path: "/tmp/a.rs".into(),
                size: 10,
                image: false
            },
        ]
    };
    assert!(adapter.parse_input(&attachment, &native).is_err());
}

#[test]
fn launch_command_includes_stream_json_and_optional_resume() {
    let executable = ResolvedExecutable {
        candidate: ExecutableCandidate::inspect(&std::env::current_exe().unwrap()).unwrap(),
        search_path: "/usr/local/bin:/usr/bin".into()
    };
    let dir = std::env::temp_dir();

    let fresh = ClaudeAdapter::launch_command(&executable, &dir, None).unwrap();
    let args: Vec<_> = fresh
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.windows(2)
            .any(|w| w == ["--input-format", "stream-json"])
    );
    assert!(
        args.windows(2)
            .any(|w| w == ["--output-format", "stream-json"])
    );
    assert!(
        args.windows(2)
            .any(|w| w == ["--permission-prompt-tool", "stdio"])
    );
    assert!(
        args.iter()
            .any(|arg| arg == "--allow-dangerously-skip-permissions")
    );
    assert!(!args.iter().any(|arg| arg == "--resume"));

    let resumed = ClaudeAdapter::launch_command(&executable, &dir, Some("sess-123")).unwrap();
    let resume_args: Vec<_> = resumed
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert!(
        resume_args
            .windows(2)
            .any(|w| w == ["--resume", "sess-123"])
    );
    for invalid in [
        "",
        "../escape",
        "/tmp/sess",
        "--dangerously-skip-permissions"
    ] {
        assert!(ClaudeAdapter::launch_command(&executable, &dir, Some(invalid)).is_err());
    }
}
