pub(super) use crate::jsonrpc::{
    JsonRpcConnection as AcpConnection, JsonRpcError as AcpRpcError, JsonRpcMessage as AcpMessage
};
use crate::{
    ProviderAccount, ProviderAdapter, ProviderModes, ProviderPrompt,
    adapter_support::{self, EncodedPromptPart}
};
use futures_lite::io::{AsyncRead, AsyncWrite};
use nanika_protocol::ViewMetadata;
use serde_json::{Value, json};
use std::{io, num::NonZeroUsize, time::Duration};

const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
pub(super) const CONTROL_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) fn connection<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: R,
    writer: W
) -> AcpConnection<R, W> {
    let limit = NonZeroUsize::new(MAX_FRAME_BYTES).expect("non-zero ACP frame limit");
    AcpConnection::versioned(reader, writer, limit, "Antigravity")
}

pub(super) fn next_id(request: &mut u32) -> io::Result<u32> {
    crate::jsonrpc::next_id(request, "Antigravity")
}

pub(super) async fn initialize<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32
) -> io::Result<Value> {
    exchange_observed(
        connection,
        request,
        "initialize",
        json!({
            "protocolVersion": 1,
            "clientCapabilities": {}
        }),
        |_, _| Ok(())
    )
    .await
}

pub(super) async fn exchange_observed<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    method: &str,
    params: Value,
    mut notify: impl FnMut(&str, &Value) -> io::Result<()>
) -> io::Result<Value> {
    exchange_observed_with(connection, request, method, params, &mut notify, |_, _| {
        Ok(())
    })
    .await
}

pub(super) async fn exchange_observed_with<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    method: &str,
    params: Value,
    notify: impl FnMut(&str, &Value) -> io::Result<()>,
    mut on_other_response: impl FnMut(u32, Result<Value, AcpRpcError>) -> io::Result<()>
) -> io::Result<Value> {
    connection
        .exchange(
            request,
            method,
            params,
            crate::jsonrpc::JsonRpcExchangeOptions {
                max_frames: 512,
                max_bytes: 8_388_608,
                timeout: CONTROL_TIMEOUT,
                byte_budget_error: "Antigravity control response exceeded its byte budget.",
                frame_budget_error: "Antigravity control response exceeded its frame budget.",
                timeout_error: "Antigravity operation completion was not confirmed."
            },
            notify,
            |response, result| {
                if let Some(other_id) = response
                    .as_u64()
                    .and_then(|value| u32::try_from(value).ok())
                {
                    on_other_response(other_id, result)?;
                }
                Ok(())
            }
        )
        .await
}

pub(super) fn parse_account(init: &Value) -> ProviderAccount {
    let Some(account) = init
        .pointer("/agentInfo/account")
        .or_else(|| init.get("account"))
    else {
        return ProviderAccount::Unknown;
    };
    for key in ["email", "name", "username"] {
        if let Some(label) = account
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            return ProviderAccount::Known(label.into());
        }
    }
    ProviderAccount::Unknown
}

pub(super) fn policy_metadata(modes: Option<&ProviderModes>) -> Vec<ViewMetadata> {
    let Some(modes) = modes else {
        return Vec::new();
    };
    let current_name = modes
        .available_modes
        .iter()
        .find(|mode| mode.id == modes.current_mode_id)
        .map(|mode| mode.name.as_str())
        .unwrap_or(&modes.current_mode_id);
    adapter_support::approval_policy_metadata(current_name)
}

pub(super) fn supports_image(init_result: &Value) -> bool {
    let Some(prompt_caps) = init_result.pointer("/agentCapabilities/promptCapabilities") else {
        return true;
    };
    prompt_caps.get("image").and_then(Value::as_bool) != Some(false)
}

pub(super) fn prompt_blocks(prompt: &ProviderPrompt, allow_image: bool) -> Vec<Value> {
    let mut blocks: Vec<Value> = adapter_support::encode_prompt_parts(prompt, allow_image)
        .into_iter()
        .map(|part| match part {
            EncodedPromptPart::Text(text) => json!({"type": "text", "text": text}),
            EncodedPromptPart::Image { media_type, data } => json!({
                "type": "image",
                "data": data,
                "mimeType": media_type
            })
        })
        .collect();
    if blocks.is_empty() {
        blocks.push(json!({"type": "text", "text": prompt.text()}));
    }
    blocks
}

pub(super) fn is_remote_error(error: &io::Error) -> bool {
    crate::jsonrpc::is_remote_error(error)
}

pub(super) fn is_auth_error(error: &io::Error) -> bool {
    let Some(rpc) = error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<AcpRpcError>())
    else {
        return false;
    };
    if super::AntigravityAdapter
        .explain_error(&rpc.to_string())
        .is_some()
    {
        return true;
    }
    if let Some(data) = &rpc.data
        && super::AntigravityAdapter
            .explain_error(&data.to_string())
            .is_some()
    {
        return true;
    }
    rpc.code == -32000 && rpc.message.to_ascii_lowercase().contains("auth")
}
