use crate::Provider;
use nanika_platform::ResolvedExecutable;
use std::io;
use std::path::Path;
use std::process::Command;

/// Construct one provider launch without selecting, installing or substituting executables.
/// The caller owns supervision and must choose cwd explicitly or restore its native session cwd.
pub fn provider_command(
    provider: Provider,
    executable: &ResolvedExecutable,
    directory: &Path
) -> io::Result<Command> {
    if !directory.is_absolute() || !directory.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "conversation directory must be an existing absolute directory"
        ));
    }
    let mut command = Command::new(&executable.candidate.launch_path);
    command
        .current_dir(directory)
        .env("PATH", &executable.search_path)
        .env("NO_COLOR", "1");
    command.args(provider.adapter()?.launch_arguments());
    Ok(command)
}
