use std::io::Read;
use std::path::{Component, Path, PathBuf};

use super::LocalFileAction;

const MAX_LOCAL_FILE_TARGET_BYTES: usize = 4096;

/// Resolves and classifies a local file link (`file://` URL or bare absolute path) into a safe
/// host action: normal documents/media/directories open in the OS default handler, while
/// executables, scripts, installers, and application bundles reveal in Finder/Explorer.
pub(crate) fn resolve_local_file_action(raw: &str) -> Result<LocalFileAction, String> {
    if raw.is_empty()
        || raw.len() > MAX_LOCAL_FILE_TARGET_BYTES
        || raw.chars().any(char::is_control)
    {
        return Err("Invalid local file target.".to_owned());
    }

    let resolved = if _has_file_scheme_prefix(raw) {
        _resolve_file_url(raw)?
    } else {
        _resolve_bare_path(raw)?
    };

    let canonical = std::fs::canonicalize(&resolved)
        .map_err(|_| "Local file could not be found.".to_owned())?;
    if canonical.parent().is_none() {
        return Err("Root directory cannot be opened.".to_owned());
    }
    _require_local_disk_prefix(&canonical)?;

    let metadata = std::fs::metadata(&canonical)
        .map_err(|_| "Local file could not be accessed.".to_owned())?;

    if metadata.is_dir() {
        if _is_bundle_or_special_directory(&canonical) {
            return Ok(LocalFileAction::Reveal(_shell_open_path(canonical)));
        }
        return Ok(LocalFileAction::Open(_shell_open_path(canonical)));
    }

    if !metadata.is_file() {
        return Err("Unsupported local file type.".to_owned());
    }

    if !_is_safe_open_extension(&canonical) {
        return Ok(LocalFileAction::Reveal(_shell_open_path(canonical)));
    }

    let Ok(mut file) = nanika_platform::open_nonblocking_regular_file(&canonical) else {
        return Ok(LocalFileAction::Reveal(_shell_open_path(canonical)));
    };
    let Ok(fd_meta) = file.metadata() else {
        return Ok(LocalFileAction::Reveal(_shell_open_path(canonical)));
    };
    if !fd_meta.is_file()
        || _is_unix_executable(&fd_meta)
        || _has_executable_magic_reader(&mut file)
        || _is_finder_alias(&file, &canonical)
    {
        return Ok(LocalFileAction::Reveal(_shell_open_path(canonical)));
    }

    Ok(LocalFileAction::Open(_shell_open_path(canonical)))
}

fn _has_file_scheme_prefix(raw: &str) -> bool {
    raw.get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"))
}

fn _resolve_file_url(raw: &str) -> Result<PathBuf, String> {
    if _url_has_parent_segment(raw) {
        return Err("Parent directory segments are not allowed.".to_owned());
    }
    let url = tauri::Url::parse(raw).map_err(|_| "Invalid local file URL.".to_owned())?;
    if url.scheme() != "file" || !url.username().is_empty() || url.password().is_some() {
        return Err("Invalid local file URL.".to_owned());
    }
    match url.host_str() {
        None | Some("") => {}
        Some(host) if host.eq_ignore_ascii_case("localhost") => {}
        Some(_) => return Err("Remote file URLs are not supported.".to_owned())
    }
    let base_path = url
        .to_file_path()
        .map_err(|()| "Invalid local file URL.".to_owned())?;
    _reject_parent_dir(&base_path)?;
    _require_local_disk_prefix(&base_path)?;

    if (!base_path.exists() || base_path.is_dir())
        && let Some(fragment) = url.fragment()
        && let Some(with_hash) = _reattach_literal_hash(&base_path, fragment)
        && with_hash.exists()
    {
        return Ok(with_hash);
    }

    if !base_path.exists()
        && let Some(raw_str) = base_path.to_str()
        && let Some(without_line) = _strip_line_col_suffix(raw_str)
    {
        let trimmed = PathBuf::from(without_line);
        if _validate_bare_absolute(&trimmed).is_ok() && trimmed.exists() {
            return Ok(trimmed);
        }
    }

    Ok(base_path)
}

fn _url_has_parent_segment(raw: &str) -> bool {
    let without_fragment = raw.split(['#', '?']).next().unwrap_or(raw);
    let after_scheme = without_fragment.get(5..).unwrap_or("");
    let path_part = if let Some(rest) = after_scheme.strip_prefix("//") {
        rest.find(['/', '\\']).map_or("", |idx| &rest[idx..])
    } else {
        after_scheme
    };
    path_part
        .split(['/', '\\'])
        .any(|segment| _percent_decode_utf8(segment).is_some_and(|decoded| decoded == ".."))
}

fn _reattach_literal_hash(base_path: &Path, raw_fragment: &str) -> Option<PathBuf> {
    let decoded = _percent_decode_utf8(raw_fragment)?;
    if decoded.contains('/') || decoded.contains('\\') || decoded.contains('\0') {
        return None;
    }
    let candidate = if base_path
        .to_str()
        .is_some_and(|raw| raw.ends_with('/') || raw.ends_with('\\'))
    {
        base_path.join(format!("#{decoded}"))
    } else {
        let file_name = base_path.file_name()?.to_str()?;
        let rebuilt_name = format!("{file_name}#{decoded}");
        base_path.with_file_name(rebuilt_name)
    };
    if _reject_parent_dir(&candidate).is_err() {
        return None;
    }
    Some(candidate)
}

fn _percent_decode_utf8(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = _hex_val(*bytes.get(i + 1)?)?;
            let lo = _hex_val(*bytes.get(i + 2)?)?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn _hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None
    }
}

fn _resolve_bare_path(raw: &str) -> Result<PathBuf, String> {
    if raw.starts_with("//") || raw.starts_with(r"\\") {
        return Err("Network paths are not supported.".to_owned());
    }
    let literal = PathBuf::from(raw);
    _validate_bare_absolute(&literal)?;
    if literal.exists() {
        return Ok(literal);
    }

    if let Some((prefix, fragment)) = raw.rsplit_once('#')
        && !prefix.is_empty()
        && !fragment.contains('/')
        && !fragment.contains('\\')
    {
        let trimmed = PathBuf::from(prefix);
        if _validate_bare_absolute(&trimmed).is_ok() && trimmed.exists() {
            return Ok(trimmed);
        }
    }

    if let Some(without_line) = _strip_line_col_suffix(raw) {
        let trimmed = PathBuf::from(without_line);
        if _validate_bare_absolute(&trimmed).is_ok() && trimmed.exists() {
            return Ok(trimmed);
        }
    }

    Ok(literal)
}

fn _strip_line_col_suffix(raw: &str) -> Option<&str> {
    let (prefix, last) = raw.rsplit_once(':')?;
    if last.is_empty() || !last.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some((earlier, mid)) = prefix.rsplit_once(':')
        && !mid.is_empty()
        && mid.bytes().all(|b| b.is_ascii_digit())
    {
        return Some(earlier);
    }
    Some(prefix)
}

fn _validate_bare_absolute(path: &Path) -> Result<(), String> {
    _reject_parent_dir(path)?;
    _require_local_disk_prefix(path)?;
    #[cfg(unix)]
    {
        let raw = path
            .to_str()
            .ok_or_else(|| "Invalid local file path.".to_owned())?;
        if !raw.starts_with('/') || raw.starts_with("//") || raw == "/" {
            return Err("Path must be an absolute local file path.".to_owned());
        }
    }
    #[cfg(not(unix))]
    {
        if !path.is_absolute() {
            return Err("Path must be an absolute local file path.".to_owned());
        }
    }
    Ok(())
}

fn _reject_parent_dir(path: &Path) -> Result<(), String> {
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("Parent directory segments are not allowed.".to_owned());
    }
    Ok(())
}

fn _require_local_disk_prefix(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        match path.components().next() {
            Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) => {}
            _ => return Err("Network or non-disk paths are not supported.".to_owned())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
    Ok(())
}

fn _shell_open_path(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        let mut parts = path.components();
        if let Some(Component::Prefix(prefix)) = parts.next()
            && let Prefix::VerbatimDisk(drive) = prefix.kind()
        {
            let mut result = PathBuf::from(format!("{}:\\", drive as char));
            for part in parts {
                if !matches!(part, Component::RootDir) {
                    result.push(part.as_os_str());
                }
            }
            if _is_safe_win32_dos_path(&result) {
                return result;
            }
        }
    }
    path
}

#[cfg(windows)]
fn _is_safe_win32_dos_path(path: &Path) -> bool {
    let Some(text) = path.to_str() else {
        return false;
    };
    if text.encode_utf16().count() >= 260 {
        return false;
    }
    for component in path.components() {
        if let Component::Normal(segment) = component {
            let Some(name) = segment.to_str() else {
                return false;
            };
            if name.ends_with('.') || name.ends_with(' ') {
                return false;
            }
            let stem = name.split('.').next().unwrap_or(name);
            if matches!(
                stem.to_ascii_uppercase().as_str(),
                "CON"
                    | "PRN"
                    | "AUX"
                    | "NUL"
                    | "COM1"
                    | "COM2"
                    | "COM3"
                    | "COM4"
                    | "COM5"
                    | "COM6"
                    | "COM7"
                    | "COM8"
                    | "COM9"
                    | "LPT1"
                    | "LPT2"
                    | "LPT3"
                    | "LPT4"
                    | "LPT5"
                    | "LPT6"
                    | "LPT7"
                    | "LPT8"
                    | "LPT9"
            ) {
                return false;
            }
        }
    }
    true
}

fn _is_bundle_or_special_directory(path: &Path) -> bool {
    if _is_windows_clsid_name(path) {
        return true;
    }
    if path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "action"
                    | "app"
                    | "appex"
                    | "bundle"
                    | "framework"
                    | "kext"
                    | "mdimporter"
                    | "mpkg"
                    | "osax"
                    | "pkg"
                    | "plugin"
                    | "prefpane"
                    | "qlgenerator"
                    | "saver"
                    | "scptd"
                    | "service"
                    | "sparsebundle"
                    | "wdgt"
                    | "workflow"
                    | "xpc"
            )
        })
    {
        return true;
    }
    nanika_platform::is_package_directory(path)
}

fn _is_windows_clsid_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
        return false;
    };
    let Some((_, brace)) = name.rsplit_once(".{") else {
        return false;
    };
    let Some(uuid) = brace.strip_suffix('}') else {
        return false;
    };
    let parts: Vec<&str> = uuid.split('-').collect();
    parts.len() == 5
        && [8usize, 4, 4, 4, 12]
            .into_iter()
            .zip(parts)
            .all(|(expected_len, part)| {
                part.len() == expected_len && part.bytes().all(|b| b.is_ascii_hexdigit())
            })
}

fn _is_safe_open_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "aac"
            | "avif"
            | "avi"
            | "bmp"
            | "c"
            | "cc"
            | "cfg"
            | "conf"
            | "cpp"
            | "cs"
            | "css"
            | "csv"
            | "diff"
            | "docx"
            | "epub"
            | "flac"
            | "ftl"
            | "gif"
            | "go"
            | "gql"
            | "graphql"
            | "h"
            | "heic"
            | "heif"
            | "hh"
            | "hpp"
            | "ico"
            | "ini"
            | "java"
            | "jpeg"
            | "jpg"
            | "json"
            | "jsonc"
            | "jsx"
            | "kt"
            | "kts"
            | "less"
            | "log"
            | "m"
            | "m4a"
            | "markdown"
            | "md"
            | "mkv"
            | "mm"
            | "mov"
            | "mp3"
            | "mp4"
            | "odp"
            | "ods"
            | "odt"
            | "ogg"
            | "patch"
            | "pdf"
            | "php"
            | "png"
            | "pptx"
            | "proto"
            | "rs"
            | "rtf"
            | "scss"
            | "sql"
            | "svelte"
            | "swift"
            | "tif"
            | "tiff"
            | "toml"
            | "ts"
            | "tsv"
            | "tsx"
            | "txt"
            | "vue"
            | "wav"
            | "webm"
            | "webp"
            | "xlsx"
            | "xml"
            | "yaml"
            | "yml"
    )
}

fn _is_unix_executable(metadata: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        false
    }
}

fn _is_finder_alias(file: &std::fs::File, path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd as _;
        let _ = path;
        nanika_platform::is_finder_alias_fd(file.as_raw_fd())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = file;
        nanika_platform::is_finder_alias(path)
    }
}

fn _has_executable_magic_reader(reader: &mut impl Read) -> bool {
    let mut header = [0u8; 4];
    let mut filled = 0usize;
    while filled < header.len() {
        match reader.read(&mut header[filled..]) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            // Fail closed on read error so unreadable files reveal instead of open.
            Err(_) => return true
        }
    }
    if filled >= 2 && (&header[..2] == b"#!" || &header[..2] == b"MZ") {
        return true;
    }
    if filled == 4
        && (header == *b"\x7fELF"
            || header == *b"book"
            || header == [0xfe, 0xed, 0xfa, 0xce]
            || header == [0xfe, 0xed, 0xfa, 0xcf]
            || header == [0xce, 0xfa, 0xed, 0xfe]
            || header == [0xcf, 0xfa, 0xed, 0xfe]
            || header == [0xca, 0xfe, 0xba, 0xbe]
            || header == [0xca, 0xfe, 0xba, 0xbf]
            || header == [0xbe, 0xba, 0xfe, 0xca]
            || header == [0xbf, 0xba, 0xfe, 0xca])
    {
        return true;
    }
    false
}

#[cfg(test)]
#[path = "../../tests/launcher/local_file_link.rs"]
mod tests;
