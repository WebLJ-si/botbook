//! Default-off, read-only local MCP server speaking newline-delimited JSON-RPC 2.0 over stdio.
use botbook_core::{Error, Event, Result, Secret, Uuid, task_list::TaskStateFilter};
use botbook_store::Store;
use serde_json::{Map, Value, json};
use std::io::{BufRead, Write};

pub const MAX_MCP_LINE_BYTES: usize = 64 * 1024;
pub const MAX_MCP_EVENT_DATA_BYTES: usize = 16 * 1024;
const MAX_TOKEN_BYTES: usize = 1024;
const SUPPORTED_PROTOCOL_VERSIONS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];
const DEFAULT_PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CliOptions {
    pub org: Option<Uuid>,
    pub token_stdin: bool,
}

enum LineReadError {
    TooLarge,
    InvalidUtf8,
    Io,
}

pub fn parse_cli_options(args: &[&str]) -> Result<CliOptions> {
    let mut options = CliOptions {
        org: None,
        token_stdin: false,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index] {
            "--org" if options.org.is_none() => {
                let raw = args.get(index + 1).ok_or(Error::InvalidInput)?;
                let org = Uuid::parse_str(raw).map_err(|_| Error::InvalidInput)?;
                options.org = Some(org);
                index += 2;
            }
            "--token-stdin" if !options.token_stdin => {
                options.token_stdin = true;
                index += 1;
            }
            _ => return Err(Error::InvalidInput),
        }
    }
    Ok(options)
}

pub fn format_bounded_event(mut event: Event) -> (Value, bool) {
    let data_truncated = if event.data.len() > MAX_MCP_EVENT_DATA_BYTES {
        let mut boundary = MAX_MCP_EVENT_DATA_BYTES;
        while !event.data.is_char_boundary(boundary) {
            boundary -= 1;
        }
        event.data.truncate(boundary);
        true
    } else {
        false
    };
    (
        json!({
            "id": event.id,
            "task_id": event.task_id,
            "kind": event.kind,
            "data": event.data,
            "data_truncated": data_truncated,
        }),
        data_truncated,
    )
}

pub fn run_stdio<R: BufRead, W: Write>(
    store: &Store,
    options: CliOptions,
    env_token: Option<Secret>,
    reader: &mut R,
    writer: &mut W,
) -> Result<()> {
    let org_id = match options.org {
        Some(id) => id,
        None => crate::primary_org(store)?,
    };
    let token = resolve_token(options.token_stdin, env_token, reader)?;
    {
        let org = store.open(org_id)?;
        let actor = org.authenticate(&token)?;
        actor.read(true)?;
    }

    loop {
        let line = match read_bounded_line(reader, MAX_MCP_LINE_BYTES) {
            Ok(Some(line)) => line,
            Ok(None) => return Ok(()),
            Err(LineReadError::TooLarge) => {
                write_json_line(
                    writer,
                    &jsonrpc_error(Value::Null, -32600, "invalid_request"),
                )?;
                continue;
            }
            Err(LineReadError::InvalidUtf8) => {
                write_json_line(writer, &jsonrpc_error(Value::Null, -32700, "parse_error"))?;
                continue;
            }
            Err(LineReadError::Io) => return Err(Error::Storage),
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = handle_request_line(store, org_id, &token, &line) {
            write_json_line(writer, &response)?;
        }
    }
}

fn resolve_token<R: BufRead>(
    token_stdin: bool,
    env_token: Option<Secret>,
    reader: &mut R,
) -> Result<Secret> {
    let secret = if token_stdin {
        if env_token
            .as_ref()
            .is_some_and(|value| !value.expose().is_empty())
        {
            return Err(Error::InvalidInput);
        }
        let line = match read_bounded_line(reader, MAX_TOKEN_BYTES) {
            Ok(Some(line)) => line,
            Ok(None) => return Err(Error::Unauthorized),
            Err(LineReadError::TooLarge | LineReadError::InvalidUtf8) => {
                return Err(Error::InvalidInput);
            }
            Err(LineReadError::Io) => return Err(Error::Storage),
        };
        if line.is_empty() {
            return Err(Error::Unauthorized);
        }
        Secret::new(line)
    } else {
        match env_token {
            Some(value) if !value.expose().is_empty() => value,
            _ => return Err(Error::Unauthorized),
        }
    };
    let exposed = secret.expose();
    if exposed.len() > MAX_TOKEN_BYTES || exposed.chars().any(char::is_control) {
        return Err(Error::InvalidInput);
    }
    Ok(secret)
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> std::result::Result<Option<String>, LineReadError> {
    let mut buffer = Vec::new();
    let mut too_large = false;
    loop {
        let available = reader.fill_buf().map_err(|_| LineReadError::Io)?;
        if available.is_empty() {
            if buffer.is_empty() && !too_large {
                return Ok(None);
            }
            break;
        }
        if let Some(newline_pos) = available.iter().position(|byte| *byte == b'\n') {
            let chunk_len = newline_pos;
            if !too_large {
                if buffer.len().saturating_add(chunk_len) > max_bytes {
                    too_large = true;
                    buffer.clear();
                } else {
                    buffer.extend_from_slice(&available[..chunk_len]);
                }
            }
            reader.consume(newline_pos + 1);
            break;
        }
        let chunk_len = available.len();
        if !too_large {
            if buffer.len().saturating_add(chunk_len) > max_bytes {
                too_large = true;
                buffer.clear();
            } else {
                buffer.extend_from_slice(available);
            }
        }
        reader.consume(chunk_len);
    }
    if too_large {
        return Err(LineReadError::TooLarge);
    }
    if buffer.last().is_some_and(|byte| *byte == b'\r') {
        buffer.pop();
    }
    String::from_utf8(buffer)
        .map(Some)
        .map_err(|_| LineReadError::InvalidUtf8)
}

fn write_json_line<W: Write>(writer: &mut W, value: &Value) -> Result<()> {
    let serialized = serde_json::to_string(value).map_err(|_| Error::Storage)?;
    writeln!(writer, "{serialized}").map_err(|_| Error::Storage)?;
    writer.flush().map_err(|_| Error::Storage)
}

fn jsonrpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn jsonrpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

fn handle_request_line(store: &Store, org_id: Uuid, token: &Secret, line: &str) -> Option<Value> {
    let parsed: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(_) => return Some(jsonrpc_error(Value::Null, -32700, "parse_error")),
    };
    let object = match parsed.as_object() {
        Some(object) => object,
        None => return Some(jsonrpc_error(Value::Null, -32600, "invalid_request")),
    };

    let id = match object.get("id") {
        None => None,
        Some(value @ (Value::Null | Value::String(_) | Value::Number(_))) => Some(value.clone()),
        Some(_) => return Some(jsonrpc_error(Value::Null, -32600, "invalid_request")),
    };
    let error_id = id.clone().unwrap_or(Value::Null);

    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(jsonrpc_error(error_id, -32600, "invalid_request"));
    }
    let method = match object.get("method").and_then(Value::as_str) {
        Some(method) if !method.is_empty() => method,
        _ => return Some(jsonrpc_error(error_id, -32600, "invalid_request")),
    };
    let params = object.get("params");

    if method == "notifications/initialized" || method == "initialized" {
        return id.map(|request_id| jsonrpc_result(request_id, json!({})));
    }

    let request_id = id?;

    if matches!(method, "initialize" | "ping" | "tools/list") {
        let auth_ok = store
            .open(org_id)
            .and_then(|db| db.authenticate(token))
            .and_then(|actor| actor.read(true))
            .is_ok();
        if !auth_ok {
            return Some(jsonrpc_error(request_id, -32001, "unauthorized"));
        }
    }

    match method {
        "initialize" => Some(handle_initialize(request_id, params)),
        "ping" => Some(jsonrpc_result(request_id, json!({}))),
        "tools/list" => Some(handle_tools_list(request_id, params)),
        "tools/call" => Some(handle_tools_call(store, org_id, token, request_id, params)),
        _ => Some(jsonrpc_error(request_id, -32601, "method_not_found")),
    }
}

fn handle_initialize(id: Value, params: Option<&Value>) -> Value {
    let protocol_version = match params {
        None | Some(Value::Null) => DEFAULT_PROTOCOL_VERSION,
        Some(Value::Object(map)) => match map.get("protocolVersion") {
            None | Some(Value::Null) => DEFAULT_PROTOCOL_VERSION,
            Some(Value::String(requested)) => SUPPORTED_PROTOCOL_VERSIONS
                .iter()
                .copied()
                .find(|candidate| *candidate == requested)
                .unwrap_or(DEFAULT_PROTOCOL_VERSION),
            Some(_) => return jsonrpc_error(id, -32602, "invalid_params"),
        },
        Some(_) => return jsonrpc_error(id, -32602, "invalid_params"),
    };

    jsonrpc_result(
        id,
        json!({
            "protocolVersion": protocol_version,
            "capabilities": {
                "tools": {
                    "listChanged": false
                }
            },
            "serverInfo": {
                "name": "botbook-mcp-stdio",
                "version": env!("CARGO_PKG_VERSION")
            }
        }),
    )
}

fn handle_tools_list(id: Value, params: Option<&Value>) -> Value {
    if !matches!(params, None | Some(Value::Null) | Some(Value::Object(_))) {
        return jsonrpc_error(id, -32602, "invalid_params");
    }
    jsonrpc_result(
        id,
        json!({
            "tools": [
                {
                    "name": "list_tasks",
                    "description": "List bounded task metadata summaries in the bound organization (read-only; omits prompts and outputs).",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "before": {
                                "type": "integer",
                                "minimum": 1,
                                "description": "Optional enqueue sequence cursor to page older tasks."
                            },
                            "state": {
                                "type": "string",
                                "enum": [
                                    "awaiting_approval",
                                    "waiting_bus",
                                    "waiting_question",
                                    "queued",
                                    "running",
                                    "completed",
                                    "failed"
                                ],
                                "description": "Optional task state filter."
                            },
                            "limit": {
                                "type": "integer",
                                "minimum": 1,
                                "maximum": 100,
                                "default": 50,
                                "description": "Maximum number of task metadata rows to return (1..=100, default 50)."
                            }
                        },
                        "additionalProperties": false
                    }
                },
                {
                    "name": "list_task_events",
                    "description": "List up to 100 bounded events for a visible task after a cursor (read-only; truncates event data at 16 KiB UTF-8).",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "task_id": {
                                "type": "string",
                                "format": "uuid",
                                "description": "Task UUID to inspect."
                            },
                            "after": {
                                "type": "integer",
                                "minimum": 0,
                                "default": 0,
                                "description": "Nonnegative event ID cursor (default 0)."
                            }
                        },
                        "required": ["task_id"],
                        "additionalProperties": false
                    }
                }
            ]
        }),
    )
}

fn handle_tools_call(
    store: &Store,
    org_id: Uuid,
    token: &Secret,
    id: Value,
    params: Option<&Value>,
) -> Value {
    let Some(params_obj) = params.and_then(Value::as_object) else {
        return jsonrpc_error(id, -32602, "invalid_params");
    };
    if params_obj
        .keys()
        .any(|key| key != "name" && key != "arguments" && key != "_meta")
    {
        return jsonrpc_error(id, -32602, "invalid_params");
    }
    let Some(name) = params_obj.get("name").and_then(Value::as_str) else {
        return jsonrpc_error(id, -32602, "invalid_params");
    };
    let empty = Map::new();
    let arguments = match params_obj.get("arguments") {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(map)) => map,
        Some(_) => return jsonrpc_error(id, -32602, "invalid_params"),
    };

    let outcome = match name {
        "list_tasks" => call_list_tasks(store, org_id, token, arguments),
        "list_task_events" => call_list_task_events(store, org_id, token, arguments),
        _ => return jsonrpc_error(id, -32602, "unknown_tool"),
    };

    match outcome {
        Ok(payload) => match serde_json::to_string(&payload) {
            Ok(text) => jsonrpc_result(
                id,
                json!({
                    "content": [{
                        "type": "text",
                        "text": text,
                    }],
                    "structuredContent": payload,
                    "isError": false,
                }),
            ),
            Err(_) => jsonrpc_error(id, -32603, "internal_error"),
        },
        Err(error) => map_store_error(id, &error),
    }
}

fn call_list_tasks(
    store: &Store,
    org_id: Uuid,
    token: &Secret,
    arguments: &Map<String, Value>,
) -> Result<Value> {
    if arguments
        .keys()
        .any(|key| key != "before" && key != "state" && key != "limit")
    {
        return Err(Error::InvalidInput);
    }
    let before = match arguments.get("before") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let cursor = value.as_i64().ok_or(Error::InvalidInput)?;
            if cursor <= 0 {
                return Err(Error::InvalidInput);
            }
            Some(cursor)
        }
    };
    let state = match arguments.get("state") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let raw = value.as_str().ok_or(Error::InvalidInput)?;
            Some(match raw {
                "awaiting_approval" => TaskStateFilter::AwaitingApproval,
                "waiting_bus" => TaskStateFilter::WaitingBus,
                "waiting_question" => TaskStateFilter::WaitingQuestion,
                "queued" => TaskStateFilter::Queued,
                "running" => TaskStateFilter::Running,
                "completed" => TaskStateFilter::Completed,
                "failed" => TaskStateFilter::Failed,
                _ => return Err(Error::InvalidInput),
            })
        }
    };
    let limit = match arguments.get("limit") {
        None | Some(Value::Null) => 50,
        Some(value) => {
            let raw = value.as_i64().ok_or(Error::InvalidInput)?;
            let parsed = u16::try_from(raw).map_err(|_| Error::InvalidInput)?;
            if !(1..=100).contains(&parsed) {
                return Err(Error::InvalidInput);
            }
            parsed
        }
    };

    let org = store.open(org_id)?;
    let actor = org.authenticate(token)?;
    let page = org.list_tasks(&actor, before, state, limit)?;
    serde_json::to_value(page).map_err(|_| Error::Storage)
}

fn call_list_task_events(
    store: &Store,
    org_id: Uuid,
    token: &Secret,
    arguments: &Map<String, Value>,
) -> Result<Value> {
    if arguments
        .keys()
        .any(|key| key != "task_id" && key != "after")
    {
        return Err(Error::InvalidInput);
    }
    let raw_task_id = arguments
        .get("task_id")
        .and_then(Value::as_str)
        .ok_or(Error::InvalidInput)?;
    let task_id = Uuid::parse_str(raw_task_id).map_err(|_| Error::InvalidInput)?;
    let after = match arguments.get("after") {
        None | Some(Value::Null) => 0,
        Some(value) => {
            let cursor = value.as_i64().ok_or(Error::InvalidInput)?;
            if cursor < 0 {
                return Err(Error::InvalidInput);
            }
            cursor
        }
    };

    let org = store.open(org_id)?;
    let actor = org.authenticate(token)?;
    let events = org.events(&actor, task_id, after)?;
    let next_after = events.last().map(|event| event.id);
    let bounded = events
        .into_iter()
        .map(format_bounded_event)
        .collect::<Vec<_>>();
    let data_truncated = bounded.iter().any(|(_, truncated)| *truncated);
    let events = bounded
        .into_iter()
        .map(|(event, _)| event)
        .collect::<Vec<_>>();
    Ok(json!({
        "events": events,
        "next_after": next_after,
        "data_truncated": data_truncated,
    }))
}

fn map_store_error(id: Value, error: &Error) -> Value {
    match error {
        Error::Unauthorized => jsonrpc_error(id, -32001, "unauthorized"),
        Error::Forbidden => jsonrpc_error(id, -32003, "forbidden"),
        Error::NotFound => jsonrpc_error(id, -32004, "not_found"),
        Error::InvalidInput => jsonrpc_error(id, -32602, "invalid_input"),
        _ => jsonrpc_error(id, -32603, "internal_error"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botbook_core::{Role, Scope};
    use std::io::Cursor;

    fn run_session(
        store: &Store,
        options: CliOptions,
        env_token: Option<Secret>,
        input: &str,
    ) -> Result<Vec<Value>> {
        let mut reader = Cursor::new(input.as_bytes());
        let mut output = Vec::new();
        run_stdio(store, options, env_token, &mut reader, &mut output)?;
        let text = String::from_utf8(output).unwrap();
        Ok(text
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect())
    }

    #[test]
    fn mcp_stdio_initialize_list_and_read_tools_work_without_writes() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org_id, owner_token) = store
            .bootstrap(
                "McpOrg",
                "owner",
                &Secret::new("owner mcp test password".into()),
            )
            .unwrap();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let reader_token = db
            .create_user(
                &owner,
                "reader",
                &Secret::new("reader mcp test password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let shared = db
            .enqueue(&owner, "sensitive shared prompt", true, false, "mcp-shared")
            .unwrap();
        let private = db
            .enqueue(
                &owner,
                "sensitive private prompt",
                false,
                false,
                "mcp-private",
            )
            .unwrap();
        let claimed = db.claim().unwrap().unwrap();
        let oversized_answer = format!("{}🙂", "x".repeat(MAX_MCP_EVENT_DATA_BYTES));
        db.complete(claimed.id, &oversized_answer).unwrap();
        let audit_before = db.verify_audit().unwrap();

        let requests = [
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {"protocolVersion": "2024-11-05", "capabilities": {}}
            })
            .to_string(),
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            })
            .to_string(),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/list"
            })
            .to_string(),
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "list_tasks",
                    "arguments": {"limit": 10}
                }
            })
            .to_string(),
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "list_task_events",
                    "arguments": {"task_id": claimed.id, "after": 0}
                }
            })
            .to_string(),
        ]
        .join("\n")
            + "\n";

        let responses = run_session(
            &store,
            CliOptions {
                org: Some(org_id),
                token_stdin: false,
            },
            Some(reader_token),
            &requests,
        )
        .unwrap();

        // Notification produces no response; 4 requests produce 4 responses.
        assert_eq!(responses.len(), 4);

        assert_eq!(responses[0]["id"], 1);
        assert_eq!(responses[0]["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(
            responses[0]["result"]["capabilities"]["tools"]["listChanged"],
            false
        );
        assert_eq!(
            responses[0]["result"]["serverInfo"]["name"],
            "botbook-mcp-stdio"
        );

        assert_eq!(responses[1]["id"], 2);
        let tools = responses[1]["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["name"], "list_tasks");
        assert_eq!(tools[1]["name"], "list_task_events");

        assert_eq!(responses[2]["id"], 3);
        let tasks_payload = &responses[2]["result"]["structuredContent"];
        let tasks = tasks_payload["tasks"].as_array().unwrap();
        assert_eq!(tasks.len(), 2);
        let tasks_text = serde_json::to_string(tasks_payload).unwrap();
        assert!(!tasks_text.contains("sensitive"));
        assert!(tasks_text.contains(&shared.id.to_string()));
        assert!(tasks_text.contains(&private.id.to_string()));

        assert_eq!(responses[3]["id"], 4);
        let events_payload = &responses[3]["result"]["structuredContent"];
        assert!(events_payload["data_truncated"].as_bool().unwrap());
        assert!(events_payload["next_after"].as_i64().is_some());
        let events = events_payload["events"].as_array().unwrap();
        let answer_event = events
            .iter()
            .find(|event| event["kind"] == "answer")
            .unwrap();
        assert!(answer_event["data_truncated"].as_bool().unwrap());
        let answer_text = answer_event["data"].as_str().unwrap();
        assert!(answer_text.len() <= MAX_MCP_EVENT_DATA_BYTES);
        assert!(answer_text.is_char_boundary(answer_text.len()));

        // Zero writes/mutations occurred during the read-only MCP session.
        assert_eq!(db.verify_audit().unwrap(), audit_before);
    }

    #[test]
    fn guest_token_can_complete_the_mcp_handshake() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org_id, owner_token) = store
            .bootstrap(
                "McpGuest",
                "owner",
                &Secret::new("owner guest test password".into()),
            )
            .unwrap();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let guest_token = db
            .create_user(
                &owner,
                "guest",
                &Secret::new("guest handshake test password".into()),
                Role::Guest,
                Scope::Read,
            )
            .unwrap();
        let requests = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}).to_string(),
            json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}).to_string(),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}).to_string(),
        ]
        .join("\n")
            + "\n";
        let responses = run_session(
            &store,
            CliOptions {
                org: Some(org_id),
                token_stdin: false,
            },
            Some(guest_token),
            &requests,
        )
        .unwrap();
        assert_eq!(responses.len(), 3);
        for response in &responses {
            assert!(
                response.get("error").is_none(),
                "handshake failed: {response}"
            );
        }
    }

    #[test]
    fn mcp_stdio_rejects_unknown_tools_and_invalid_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org_id, owner_token) = store
            .bootstrap(
                "McpReject",
                "owner",
                &Secret::new("owner reject test password".into()),
            )
            .unwrap();
        let requests = [
            json!({
                "jsonrpc": "2.0",
                "id": "u1",
                "method": "tools/call",
                "params": {"name": "create_task", "arguments": {"input": "nope"}}
            })
            .to_string(),
            json!({
                "jsonrpc": "2.0",
                "id": "u2",
                "method": "tools/call",
                "params": {"name": "list_tasks", "arguments": {"limit": 101}}
            })
            .to_string(),
            json!({
                "jsonrpc": "2.0",
                "id": "u3",
                "method": "tools/call",
                "params": {"name": "list_tasks", "arguments": {"extra": true}}
            })
            .to_string(),
            json!({
                "jsonrpc": "2.0",
                "id": "u4",
                "method": "tools/call",
                "params": {"name": "list_task_events", "arguments": {"task_id": Uuid::new_v4(), "after": -1}}
            })
            .to_string(),
            json!({
                "jsonrpc": "2.0",
                "id": "u5",
                "method": "unknown/method"
            })
            .to_string(),
        ]
        .join("\n")
            + "\n";

        let responses = run_session(
            &store,
            CliOptions {
                org: Some(org_id),
                token_stdin: false,
            },
            Some(owner_token),
            &requests,
        )
        .unwrap();

        assert_eq!(responses.len(), 5);
        assert_eq!(responses[0]["error"]["code"], -32602);
        assert_eq!(responses[0]["error"]["message"], "unknown_tool");
        assert_eq!(responses[1]["error"]["code"], -32602);
        assert_eq!(responses[1]["error"]["message"], "invalid_input");
        assert_eq!(responses[2]["error"]["code"], -32602);
        assert_eq!(responses[2]["error"]["message"], "invalid_input");
        assert_eq!(responses[3]["error"]["code"], -32602);
        assert_eq!(responses[3]["error"]["message"], "invalid_input");
        assert_eq!(responses[4]["error"]["code"], -32601);
        assert_eq!(responses[4]["error"]["message"], "method_not_found");
    }

    #[test]
    fn mcp_stdio_enforces_auth_and_scope_role_denials() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org_id, owner_token) = store
            .bootstrap(
                "McpAuth",
                "owner",
                &Secret::new("owner auth test password".into()),
            )
            .unwrap();
        let mut db = store.open(org_id).unwrap();
        let owner = db.authenticate(&owner_token).unwrap();
        let guest_token = db
            .create_user(
                &owner,
                "guest",
                &Secret::new("guest auth test password".into()),
                Role::Guest,
                Scope::Read,
            )
            .unwrap();
        let shared = db
            .enqueue(&owner, "shared task", true, false, "auth-shared")
            .unwrap();
        let private = db
            .enqueue(&owner, "private task", false, false, "auth-private")
            .unwrap();

        // Missing and invalid credentials fail closed before entering the loop.
        assert!(matches!(
            run_session(
                &store,
                CliOptions {
                    org: Some(org_id),
                    token_stdin: false
                },
                None,
                ""
            ),
            Err(Error::Unauthorized)
        ));
        assert!(matches!(
            run_session(
                &store,
                CliOptions {
                    org: Some(org_id),
                    token_stdin: false
                },
                Some(Secret::new("invalid-token".into())),
                ""
            ),
            Err(Error::Unauthorized)
        ));

        // Guest with read scope sees only shared metadata and is denied private task events.
        let guest_requests = [
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {"name": "list_tasks", "arguments": {}}
            })
            .to_string(),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {"name": "list_task_events", "arguments": {"task_id": private.id}}
            })
            .to_string(),
        ]
        .join("\n")
            + "\n";
        let guest_responses = run_session(
            &store,
            CliOptions {
                org: Some(org_id),
                token_stdin: false,
            },
            Some(guest_token),
            &guest_requests,
        )
        .unwrap();
        assert_eq!(guest_responses.len(), 2);
        let guest_tasks = guest_responses[0]["result"]["structuredContent"]["tasks"]
            .as_array()
            .unwrap();
        assert_eq!(guest_tasks.len(), 1);
        assert_eq!(guest_tasks[0]["id"], shared.id.to_string());
        assert_eq!(guest_responses[1]["error"]["code"], -32003);
        assert_eq!(guest_responses[1]["error"]["message"], "forbidden");

        // Token passed on first stdin line works, and mid-session revocation denies next call.
        let revocable = db
            .create_user(
                &owner,
                "reader2",
                &Secret::new("reader2 auth test password".into()),
                Role::Reader,
                Scope::Read,
            )
            .unwrap();
        let revocable_principal = db.authenticate(&revocable).unwrap();
        let stdin_input = format!(
            "{}\n{}\n",
            revocable.expose(),
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
        );
        let stdin_responses = run_session(
            &store,
            CliOptions {
                org: Some(org_id),
                token_stdin: true,
            },
            None,
            &stdin_input,
        )
        .unwrap();
        assert_eq!(stdin_responses.len(), 1);
        assert_eq!(
            stdin_responses[0]["result"]["tools"]
                .as_array()
                .unwrap()
                .len(),
            2
        );

        db.revoke_token(&owner, revocable_principal.token_id)
            .unwrap();
        assert!(matches!(
            run_session(
                &store,
                CliOptions {
                    org: Some(org_id),
                    token_stdin: false
                },
                Some(revocable),
                ""
            ),
            Err(Error::Unauthorized)
        ));
    }

    #[test]
    fn mcp_stdio_cli_options_and_line_bounds_are_strict() {
        let org = Uuid::new_v4();
        let parsed = parse_cli_options(&["--org", &org.to_string(), "--token-stdin"]).unwrap();
        assert_eq!(parsed.org, Some(org));
        assert!(parsed.token_stdin);
        assert_eq!(
            parse_cli_options(&[]).unwrap(),
            CliOptions {
                org: None,
                token_stdin: false
            }
        );
        for invalid in [
            &["--org"][..],
            &["--org", "not-a-uuid"][..],
            &["--org", &org.to_string(), "--org", &org.to_string()][..],
            &["--token-stdin", "--token-stdin"][..],
            &["--token", "secret"][..],
        ] {
            assert!(parse_cli_options(invalid).is_err(), "accepted {invalid:?}");
        }

        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path()).unwrap();
        let (org_id, owner_token) = store
            .bootstrap(
                "McpBounds",
                "owner",
                &Secret::new("owner bounds test password".into()),
            )
            .unwrap();
        let oversized = "a".repeat(MAX_MCP_LINE_BYTES + 32);
        let ping = json!({"jsonrpc": "2.0", "id": 9, "method": "ping"}).to_string();
        let input = format!("{oversized}\n{ping}\n");
        let responses = run_session(
            &store,
            CliOptions {
                org: Some(org_id),
                token_stdin: false,
            },
            Some(owner_token),
            &input,
        )
        .unwrap();
        assert_eq!(responses.len(), 2);
        assert_eq!(responses[0]["error"]["code"], -32600);
        assert_eq!(responses[0]["error"]["message"], "invalid_request");
        assert_eq!(responses[1]["id"], 9);
        assert_eq!(responses[1]["result"], json!({}));
    }
}
