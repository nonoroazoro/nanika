use nanika_extension_chat::{Provider, provider_command};
use nanika_platform::{ExecutableCandidate, ResolvedExecutable};
use std::ffi::OsStr;

#[test]
fn provider_launch_preserves_selected_cli_path_and_explicit_directory() {
    let root = std::env::temp_dir();
    let cli = ResolvedExecutable {
        candidate: ExecutableCandidate::inspect(&std::env::current_exe().unwrap()).unwrap(),
        search_path: std::env::join_paths([root.join("selected-cli-bin"), root.join("system-bin")])
            .unwrap()
    };
    for provider in Provider::ALL {
        assert_eq!(
            provider_command(provider, &cli, std::path::Path::new("relative"))
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidInput
        );
        if provider != Provider::Codex {
            assert_eq!(
                provider_command(provider, &cli, &root).unwrap_err().kind(),
                std::io::ErrorKind::Unsupported
            );
            continue;
        }
        let command = provider_command(provider, &cli, &root).unwrap();
        assert_eq!(command.get_current_dir(), Some(root.as_path()));
        assert_eq!(command.get_program(), cli.candidate.launch_path.as_os_str());
        let env: std::collections::BTreeMap<_, _> = command.get_envs().collect();
        assert_eq!(
            env.get(OsStr::new("PATH")),
            Some(&Some(cli.search_path.as_os_str()))
        );
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["app-server", "--stdio"]);
    }
}
