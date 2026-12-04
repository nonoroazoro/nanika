//! Deterministic CLI protocol fixture. Compiled only into the isolated E2E application.
use serde_json::{Value, json};
use std::io::{BufRead, Write};

pub(super) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut output = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line?)?;
        let Some(id) = request.get("id") else {
            continue;
        };
        let method = request["method"].as_str().unwrap_or_default();
        let result = match method {
            "account/read" => json!({"account":{"type":"apiKey"},"requiresOpenaiAuth":false}),
            "config/read" => json!({"config":{"model":"markdown-fixture"}}),
            "model/list" => {
                json!({"data":[{"id":"markdown-fixture","model":"markdown-fixture","displayName":"Markdown Fixture","isDefault":true}],"nextCursor":null})
            }
            "thread/list" => {
                // Exercise visible pending search, including the empty query after deletion.
                std::thread::sleep(std::time::Duration::from_millis(600));
                let query = request
                    .pointer("/params/searchTerm")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_lowercase();
                let rows = [
                    json!({"id":"navigation-thread","name":"Navigation continuity fixture","cwd":std::env::current_dir()?}),
                    json!({"id":"window-thread","name":"Long transcript fixture","cwd":std::env::current_dir()?})
                ];
                let rows: Vec<_> = rows
                    .into_iter()
                    .filter(|row| {
                        row["name"]
                            .as_str()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(&query)
                    })
                    .collect();
                json!({"data":rows,"nextCursor":null})
            }
            "thread/read" => json!({"thread":{"id":request.pointer("/params/threadId")}}),
            "thread/turns/list" => {
                let index = request
                    .pointer("/params/cursor")
                    .and_then(Value::as_str)
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(
                        if request.pointer("/params/threadId").and_then(Value::as_str)
                            == Some("window-thread")
                        {
                            80
                        } else {
                            3
                        }
                    );
                if index == 0 {
                    json!({"data":[],"nextCursor":null})
                } else {
                    json!({"data":[{"id":format!("turn-{index}"),"status":"completed","itemsView":"full","items":[
                        {"id":format!("question-{index}"),"type":"userMessage","content":[{"type":"text","text":format!("Navigation question {index}")}]},
                        {"id":format!("answer-{index}"),"type":"agentMessage","text":format!("Answer {index}. Stable transcript paragraph.\n\n").repeat(28)}
                    ]}],"nextCursor":if index > 1 { Some((index-1).to_string()) } else {None}})
                }
            }
            "thread/start" | "thread/resume" => json!({
                "thread":{"id":if method == "thread/resume" { request.pointer("/params/threadId").and_then(Value::as_str).unwrap_or("navigation-thread") } else { "markdown-thread" }},"cwd":std::env::current_dir()?,
                "model":"markdown-fixture","modelProvider":"fixture","approvalPolicy":"on-request",
                "sandbox":{"type":"workspaceWrite","writableRoots":[],"networkAccess":false}
            }),
            "turn/start" => {
                json!({"turn":{"id":"markdown-turn","status":"inProgress","startedAt":1700000000}})
            }
            _ => json!({})
        };
        _write(&mut output, json!({"id":id,"result":result}))?;
        if method == "turn/start" {
            _write(
                &mut output,
                json!({"method":"item/completed","params":{"threadId":"markdown-thread","turnId":"markdown-turn","item":{"id":"markdown-user","type":"userMessage","content":[{"type":"text","text":request.pointer("/params/input/0/text").and_then(Value::as_str).unwrap_or("")},{"type":"image","url":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGMwq/0PRAwQCgAsYgbJo2jMvwAAAABJRU5ErkJggg=="}]}}})
            )?;
            _write(
                &mut output,
                json!({"method":"item/completed","params":{"threadId":"markdown-thread","turnId":"markdown-turn","item":{"id":"markdown-tool","type":"commandExecution","command":"fixture inspect","aggregatedOutput":"RICH_TOOL_OUTPUT","exitCode":0,"status":"completed","durationMs":1250}}})
            )?;
            let text = format!(
                "{}\n\n{}\n\nDUMMY_MARKDOWN_COMPLETE",
                std::fs::read_to_string("markdown-fixture.md")?,
                "A stable paragraph for transport boundaries.\n\n".repeat(420)
            );
            let characters: Vec<_> = text.chars().collect();
            for chunk in characters.chunks(128) {
                let delta: String = chunk.iter().collect();
                _write(
                    &mut output,
                    json!({"method":"item/agentMessage/delta","params":{"threadId":"markdown-thread","turnId":"markdown-turn","itemId":"markdown-message","delta":delta}})
                )?;
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            _write(
                &mut output,
                json!({"method":"turn/completed","params":{"threadId":"markdown-thread","turn":{"id":"markdown-turn","status":"completed"}}})
            )?;
        }
    }
    Ok(())
}

fn _write(output: &mut impl Write, value: Value) -> std::io::Result<()> {
    serde_json::to_writer(&mut *output, &value)?;
    writeln!(output)?;
    output.flush()
}
