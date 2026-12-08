use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use nanika_protocol::{ClipboardContent, HostServiceResponse};

use crate::{BoundedWorker, ClipboardServiceCommand, PlatformError, read_png_resource};

/// Bounded native clipboard writer owned by one platform thread.
pub struct ClipboardService {
    worker: BoundedWorker<ClipboardServiceCommand>,
    budget: Arc<crate::ClipboardWriteBudget>
}

impl ClipboardService {
    pub fn spawn() -> Result<Self, PlatformError> {
        let worker = BoundedWorker::spawn(
            "clipboard",
            "nanika-clipboard-service",
            8,
            move |receiver| {
                while let Ok(ClipboardServiceCommand::Write { prepared, response }) =
                    receiver.recv()
                {
                    if response.send(write(prepared)).is_err() {
                        tracing::warn!("clipboard requester closed before receiving the result");
                    }
                }
            }
        )?;
        Ok(Self {
            worker,
            budget: Arc::default()
        })
    }

    pub fn prepare(
        &self,
        content: ClipboardContent,
        payload_root: Option<&std::path::Path>,
        cancelled: &mut dyn FnMut() -> bool
    ) -> Result<crate::PreparedClipboardWrite, PlatformError> {
        let permit = self.budget.acquire(
            matches!(&content, ClipboardContent::PngFile { .. }),
            cancelled
        )?;
        let content = match content {
            ClipboardContent::Text { value } => crate::PreparedClipboardContent::Text(value),
            ClipboardContent::Files { paths } => {
                if paths.is_empty() {
                    return Err(PlatformError::Message(
                        "Clipboard file list cannot be empty".to_owned()
                    ));
                }
                for path in &paths {
                    let candidate = std::path::Path::new(path);
                    if path.contains('\0') || !candidate.is_absolute() {
                        return Err(PlatformError::Message(format!(
                            "Clipboard file path must be absolute: {path}"
                        )));
                    }
                    if !candidate.exists() {
                        return Err(PlatformError::Message(format!(
                            "Clipboard file does not exist: {path}"
                        )));
                    }
                }
                crate::PreparedClipboardContent::Files(paths)
            }
            ClipboardContent::PngFile { path } => {
                let root = payload_root.ok_or_else(|| {
                    PlatformError::Message("clipboard image payload root is unavailable".to_owned())
                })?;
                let bytes = read_png_resource(std::path::Path::new(&path), root)
                    .map_err(|error| PlatformError::Message(error.to_string()))?;
                crate::validate_png_pixels(&bytes, cancelled)
                    .map_err(|error| PlatformError::Message(error.to_string()))?;
                crate::PreparedClipboardContent::Png(bytes)
            }
        };
        Ok(crate::PreparedClipboardWrite { content, permit })
    }

    pub fn submit(
        &self,
        prepared: crate::PreparedClipboardWrite
    ) -> Result<Receiver<Result<HostServiceResponse, String>>, PlatformError> {
        let (response, result) = mpsc::sync_channel(1);
        self.worker
            .send(ClipboardServiceCommand::Write { prepared, response })?;
        Ok(result)
    }
}

fn write(prepared: crate::PreparedClipboardWrite) -> Result<HostServiceResponse, String> {
    let crate::PreparedClipboardWrite { content, permit } = prepared;
    let result = crate::adapter::clipboard::write(content)
        .map(|revision| HostServiceResponse::ClipboardWritten { revision });
    drop(permit);
    result
}
