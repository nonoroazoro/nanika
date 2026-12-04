use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

/// Shell-selected executable and the PATH required by its shebang or version-manager shim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellExecutable {
    pub path: PathBuf,
    pub search_path: OsString
}

impl ShellExecutable {
    /// Parse the last framed answer, ignoring unrelated shell startup/logout text.
    /// The caller must still validate the file and probe provider identity.
    pub fn parse(output: &[u8]) -> io::Result<Option<Self>> {
        const MARKER: &[u8] = b"\0nanika-lookup-v1\0";
        if output.len() > 65_536 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "shell lookup output exceeds its limit"
            ));
        }
        let Some(offset) = output
            .windows(MARKER.len())
            .rposition(|part| part == MARKER)
        else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "shell lookup answer is missing"
            ));
        };
        let mut fields = output[offset + MARKER.len()..].splitn(3, |byte| *byte == 0);
        let path = fields.next().unwrap_or_default();
        let search_path = fields.next().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "shell lookup PATH is missing")
        })?;
        if fields.next().is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "shell lookup answer is truncated"
            ));
        }
        let path = std::str::from_utf8(path)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let search_path = std::str::from_utf8(search_path)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if path.is_empty() {
            return Ok(None);
        }
        let path = PathBuf::from(path);
        if !path.is_absolute() || search_path.len() > 32_768 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid shell lookup path"
            ));
        }
        Ok(Some(Self {
            path,
            search_path: search_path.into()
        }))
    }
}
