use crate::mcp::McpManager;
use crate::models::{
    McpElicitationRequest, McpPromptArgument, McpPromptInfo, McpResourceInfo, McpServerConfig,
    McpToolInfo,
};
use rmcp::model::ProtocolVersion;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{oneshot, Mutex, RwLock};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

enum TransportKind {
    Stdio {
        stdin: Arc<Mutex<ChildStdin>>,
        child: Arc<Mutex<Child>>,
        pending: PendingMap,
        exit_rx: Mutex<Option<oneshot::Receiver<String>>>,
    },
    Http {
        client: reqwest::Client,
        url: String,
        headers: HashMap<String, String>,
        session_id: Arc<RwLock<Option<String>>>,
    },
}

pub struct McpConnection {
    server_id: String,
    server_name: String,
    next_id: AtomicU64,
    manager: McpManager,
    transport: TransportKind,
}

impl McpConnection {
    pub async fn connect(
        cfg: &McpServerConfig,
        manager: McpManager,
    ) -> Result<(Self, Vec<McpToolInfo>, Vec<McpResourceInfo>, Vec<McpPromptInfo>), String> {
        let transport = if cfg.transport == "http" {
            let url = cfg
                .url
                .clone()
                .filter(|u| !u.trim().is_empty())
                .ok_or_else(|| "Missing MCP HTTP endpoint URL".to_string())?;
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .map_err(|e| format!("HTTP client build failed: {e}"))?;
            TransportKind::Http {
                client,
                url,
                headers: cfg.headers.clone(),
                session_id: Arc::new(RwLock::new(None)),
            }
        } else {
            let cmd_str = cfg
                .command
                .clone()
                .filter(|c| !c.trim().is_empty())
                .ok_or_else(|| "Missing stdio command".to_string())?;

            let mut cmd = build_stdio_command(&cmd_str, &cfg.args, &cfg.env);
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let mut child = cmd
                .spawn()
                .map_err(|e| format!("Failed spawning `{cmd_str}`: {e}"))?;
            let stdin = child
                .stdin
                .take()
                .ok_or_else(|| "Failed capturing child stdin".to_string())?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| "Failed capturing child stdout".to_string())?;
            let stderr = child.stderr.take();

            let stdin_arc = Arc::new(Mutex::new(stdin));
            let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
            let (exit_tx, exit_rx) = oneshot::channel::<String>();

            // Stdout JSON-RPC reader loop (handles responses, notifications, and server-initiated elicitation requests)
            let pending_reader = pending.clone();
            let stdin_reader = stdin_arc.clone();
            let mgr_reader = manager.clone();
            let sid_reader = cfg.id.clone();
            let sname_reader = cfg.name.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                let mut exit_reason = "stdout EOF".to_string();
                loop {
                    match lines.next_line().await {
                        Ok(Some(line)) => {
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                                continue;
                            };
                            let has_method = val.get("method").and_then(|m| m.as_str()).is_some();
                            let has_id = val.get("id").is_some() && !val["id"].is_null();

                            if has_method && has_id {
                                // Server-initiated JSON-RPC request (e.g. MCP Elicitation `elicitation/create`)
                                let method = val["method"].as_str().unwrap_or("").to_string();
                                let rpc_id = val["id"].clone();
                                mgr_reader
                                    .push_log(&sid_reader, &sname_reader, "inbound", &method, val.clone(), None, false)
                                    .await;
                                let stdin_reply = stdin_reader.clone();
                                let mgr_elicit = mgr_reader.clone();
                                let sid_e = sid_reader.clone();
                                let sname_e = sname_reader.clone();
                                tokio::spawn(async move {
                                    let reply = if method == "elicitation/create" {
                                        let params = val.get("params").cloned().unwrap_or_else(|| json!({}));
                                        let mode = params
                                            .get("mode")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or(if params.get("url").is_some() { "url" } else { "form" })
                                            .to_string();
                                        let req = McpElicitationRequest {
                                            request_id: format!("elicit-{}", uuid::Uuid::new_v4()),
                                            server_id: sid_e,
                                            server_name: sname_e,
                                            mode,
                                            message: params
                                                .get("message")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("MCP server requests your input")
                                                .to_string(),
                                            requested_schema: params.get("requestedSchema").cloned(),
                                            url: params.get("url").and_then(|v| v.as_str()).map(|s| s.to_string()),
                                        };
                                        match mgr_elicit.request_elicitation(req).await {
                                            Ok(res) => json!({ "jsonrpc": "2.0", "id": rpc_id, "result": res }),
                                            Err(e) => json!({ "jsonrpc": "2.0", "id": rpc_id, "error": { "code": -32000, "message": e } }),
                                        }
                                    } else if method == "ping" {
                                        json!({ "jsonrpc": "2.0", "id": rpc_id, "result": {} })
                                    } else {
                                        json!({ "jsonrpc": "2.0", "id": rpc_id, "error": { "code": -32601, "message": format!("Unsupported client method: {method}") } })
                                    };
                                    if let Ok(mut raw) = serde_json::to_string(&reply) {
                                        raw.push('\n');
                                        let mut guard = stdin_reply.lock().await;
                                        let _ = guard.write_all(raw.as_bytes()).await;
                                        let _ = guard.flush().await;
                                    }
                                });
                            } else if let Some(id_num) = val.get("id").and_then(|v| v.as_u64()) {
                                let tx = pending_reader.lock().await.remove(&id_num);
                                if let Some(tx) = tx {
                                    if let Some(err) = val.get("error") {
                                        let msg = err
                                            .get("message")
                                            .and_then(|m| m.as_str())
                                            .unwrap_or("JSON-RPC error")
                                            .to_string();
                                        let _ = tx.send(Err(format!("{msg}: {err}")));
                                    } else {
                                        let _ = tx.send(Ok(val.get("result").cloned().unwrap_or(Value::Null)));
                                    }
                                }
                            } else if let Some(method) =
                                val.get("method").and_then(|m| m.as_str()).map(|s| s.to_string())
                            {
                                mgr_reader
                                    .push_log(&sid_reader, &sname_reader, "inbound", &method, val, None, false)
                                    .await;
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            exit_reason = format!("stdout read error: {e}");
                            break;
                        }
                    }
                }
                // Fail any pending calls
                let mut map = pending_reader.lock().await;
                for (_, tx) in map.drain() {
                    let _ = tx.send(Err("MCP server process exited".to_string()));
                }
                let _ = exit_tx.send(exit_reason);
            });

            // Capture stderr lines into developer log drawer
            if let Some(stderr) = stderr {
                let mgr_err = manager.clone();
                let sid_err = cfg.id.clone();
                let sname_err = cfg.name.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stderr).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        let t = line.trim();
                        if !t.is_empty() {
                            mgr_err
                                .push_log(&sid_err, &sname_err, "system", "stderr", json!({ "line": t }), None, false)
                                .await;
                        }
                    }
                });
            }

            TransportKind::Stdio {
                stdin: stdin_arc,
                child: Arc::new(Mutex::new(child)),
                pending,
                exit_rx: Mutex::new(Some(exit_rx)),
            }
        };

        let conn = Self {
            server_id: cfg.id.clone(),
            server_name: cfg.name.clone(),
            next_id: AtomicU64::new(1),
            manager,
            transport,
        };

        // Official MCP handshake using rmcp ProtocolVersion
        let proto_ver = format!("{:?}", ProtocolVersion::LATEST);
        let protocol_str = if proto_ver.contains("2025") {
            "2025-03-26"
        } else {
            "2024-11-05"
        };

        let _init = conn
            .request(
                "initialize",
                json!({
                    "protocolVersion": protocol_str,
                    "capabilities": {
                        "roots": { "listChanged": false },
                        "sampling": {},
                        "elicitation": {}
                    },
                    "clientInfo": {
                        "name": "Pulse Command OS",
                        "version": "1.0.0"
                    }
                }),
            )
            .await?;

        let _ = conn.notify("notifications/initialized", json!({})).await;

        // Discover Tools, Resources, Prompts (gracefully ignoring unsupported capabilities)
        let tools = match conn.request("tools/list", json!({})).await {
            Ok(v) => parse_tools(&cfg.id, &cfg.name, &v),
            Err(_) => Vec::new(),
        };
        let resources = match conn.request("resources/list", json!({})).await {
            Ok(v) => parse_resources(&cfg.id, &cfg.name, &v),
            Err(_) => Vec::new(),
        };
        let prompts = match conn.request("prompts/list", json!({})).await {
            Ok(v) => parse_prompts(&cfg.id, &cfg.name, &v),
            Err(_) => Vec::new(),
        };

        Ok((conn, tools, resources, prompts))
    }

    pub async fn take_exit_watcher(&self) -> Option<oneshot::Receiver<String>> {
        match &self.transport {
            TransportKind::Stdio { exit_rx, .. } => exit_rx.lock().await.take(),
            TransportKind::Http { .. } => None,
        }
    }

    pub async fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        let body = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        });
        self.manager
            .push_log(&self.server_id, &self.server_name, "outbound", method, body.clone(), None, false)
            .await;

        match &self.transport {
            TransportKind::Stdio { stdin, .. } => {
                let mut line = serde_json::to_string(&body).map_err(|e| e.to_string())?;
                line.push('\n');
                let mut guard = stdin.lock().await;
                guard
                    .write_all(line.as_bytes())
                    .await
                    .map_err(|e| format!("stdin write error: {e}"))?;
                guard.flush().await.map_err(|e| e.to_string())?;
                Ok(())
            }
            TransportKind::Http {
                client,
                url,
                headers,
                session_id,
            } => {
                let mut req = client
                    .post(url)
                    .header("Content-Type", "application/json")
                    .header("Accept", "application/json, text/event-stream");
                for (k, v) in headers {
                    req = req.header(k, v);
                }
                if let Some(sid) = session_id.read().await.as_ref() {
                    req = req.header("Mcp-Session-Id", sid);
                }
                let _ = req.json(&body).send().await;
                Ok(())
            }
        }
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let body = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let started = Instant::now();

        self.manager
            .push_log(
                &self.server_id,
                &self.server_name,
                "outbound",
                method,
                body.clone(),
                None,
                false,
            )
            .await;

        let result = match &self.transport {
            TransportKind::Stdio { stdin, pending, .. } => {
                let (tx, rx) = oneshot::channel();
                pending.lock().await.insert(id, tx);
                let mut line = serde_json::to_string(&body).map_err(|e| e.to_string())?;
                line.push('\n');
                {
                    let mut guard = stdin.lock().await;
                    if let Err(e) = guard.write_all(line.as_bytes()).await {
                        pending.lock().await.remove(&id);
                        return Err(format!("Failed writing to MCP process stdin: {e}"));
                    }
                    let _ = guard.flush().await;
                }
                match tokio::time::timeout(Duration::from_secs(30), rx).await {
                    Ok(Ok(res)) => res,
                    Ok(Err(_)) => Err("MCP response channel dropped".to_string()),
                    Err(_) => {
                        pending.lock().await.remove(&id);
                        Err(format!("MCP request `{method}` timed out after 30s"))
                    }
                }
            }
            TransportKind::Http {
                client,
                url,
                headers,
                session_id,
            } => {
                let mut req = client
                    .post(url)
                    .header("Content-Type", "application/json")
                    .header("Accept", "application/json, text/event-stream");
                for (k, v) in headers {
                    req = req.header(k, v);
                }
                if let Some(sid) = session_id.read().await.as_ref() {
                    req = req.header("Mcp-Session-Id", sid);
                }
                let resp = req
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| format!("HTTP request failed: {e}"))?;

                if let Some(new_sid) = resp
                    .headers()
                    .get("mcp-session-id")
                    .and_then(|v| v.to_str().ok())
                {
                    *session_id.write().await = Some(new_sid.to_string());
                }

                let status = resp.status();
                let content_type = resp
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let raw_text = resp
                    .text()
                    .await
                    .map_err(|e| format!("Failed reading HTTP body: {e}"))?;

                if !status.is_success() {
                    Err(format!("HTTP {status}: {raw_text}"))
                } else if content_type.contains("text/event-stream") {
                    extract_sse_jsonrpc_result(&raw_text)
                } else {
                    parse_jsonrpc_envelope(&raw_text)
                }
            }
        };

        let elapsed = started.elapsed().as_millis() as u64;
        match &result {
            Ok(val) => {
                self.manager
                    .push_log(
                        &self.server_id,
                        &self.server_name,
                        "inbound",
                        method,
                        val.clone(),
                        Some(elapsed),
                        false,
                    )
                    .await;
            }
            Err(err) => {
                self.manager
                    .push_log(
                        &self.server_id,
                        &self.server_name,
                        "inbound",
                        method,
                        json!({ "error": err }),
                        Some(elapsed),
                        true,
                    )
                    .await;
            }
        }
        result
    }

    pub async fn shutdown(&self) {
        if let TransportKind::Stdio { child, .. } = &self.transport {
            let mut guard = child.lock().await;
            let _ = guard.kill().await;
        }
    }
}

fn build_stdio_command(
    command: &str,
    args: &[String],
    env: &HashMap<String, String>,
) -> Command {
    #[cfg(windows)]
    {
        let lower = command.to_ascii_lowercase();
        let needs_cmd = matches!(
            lower.as_str(),
            "npx" | "npm" | "pnpm" | "yarn" | "uvx" | "python" | "python3"
        ) || lower.ends_with(".cmd")
            || lower.ends_with(".bat");

        let mut cmd = if needs_cmd {
            let mut c = Command::new("cmd.exe");
            c.arg("/C").arg(command);
            c.args(args);
            c
        } else {
            let mut c = Command::new(command);
            c.args(args);
            c
        };
        cmd.creation_flags(CREATE_NO_WINDOW);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(command);
        cmd.args(args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd
    }
}

fn parse_jsonrpc_envelope(raw: &str) -> Result<Value, String> {
    let val: Value = serde_json::from_str(raw.trim()).map_err(|e| {
        let preview: String = raw.chars().take(200).collect();
        format!("Invalid JSON-RPC response: {e} (body: {preview})")
    })?;
    if let Some(err) = val.get("error") {
        let msg = err
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("JSON-RPC error");
        return Err(format!("{msg}: {err}"));
    }
    Ok(val.get("result").cloned().unwrap_or(val))
}

fn extract_sse_jsonrpc_result(sse_text: &str) -> Result<Value, String> {
    let mut last_payload: Option<Value> = None;
    for line in sse_text.lines() {
        let trimmed = line.trim();
        if let Some(data) = trimmed.strip_prefix("data:") {
            let payload = data.trim();
            if payload.is_empty() || payload == "[DONE]" {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(payload) {
                if val.get("result").is_some() || val.get("error").is_some() {
                    last_payload = Some(val);
                }
            }
        }
    }
    let val = last_payload.ok_or_else(|| "SSE stream contained no JSON-RPC result".to_string())?;
    if let Some(err) = val.get("error") {
        return Err(format!("SSE JSON-RPC error: {err}"));
    }
    Ok(val.get("result").cloned().unwrap_or(Value::Null))
}

fn parse_tools(server_id: &str, server_name: &str, v: &Value) -> Vec<McpToolInfo> {
    v.get("tools")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    Some(McpToolInfo {
                        server_id: server_id.to_string(),
                        server_name: server_name.to_string(),
                        name,
                        description: item
                            .get("description")
                            .and_then(|d| d.as_str())
                            .map(|s| s.to_string()),
                        input_schema: item
                            .get("inputSchema")
                            .cloned()
                            .unwrap_or_else(|| json!({ "type": "object", "properties": {} })),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_resources(server_id: &str, server_name: &str, v: &Value) -> Vec<McpResourceInfo> {
    v.get("resources")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let name = item
                        .get("name")
                        .and_then(|n| n.as_str())
                        .unwrap_or(&uri)
                        .to_string();
                    Some(McpResourceInfo {
                        server_id: server_id.to_string(),
                        server_name: server_name.to_string(),
                        uri,
                        name,
                        description: item
                            .get("description")
                            .and_then(|d| d.as_str())
                            .map(|s| s.to_string()),
                        mime_type: item
                            .get("mimeType")
                            .and_then(|m| m.as_str())
                            .map(|s| s.to_string()),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_prompts(server_id: &str, server_name: &str, v: &Value) -> Vec<McpPromptInfo> {
    v.get("prompts")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    let arguments = item
                        .get("arguments")
                        .and_then(|a| a.as_array())
                        .map(|args| {
                            args.iter()
                                .filter_map(|arg| {
                                    Some(McpPromptArgument {
                                        name: arg.get("name")?.as_str()?.to_string(),
                                        description: arg
                                            .get("description")
                                            .and_then(|d| d.as_str())
                                            .map(|s| s.to_string()),
                                        required: arg.get("required").and_then(|r| r.as_bool()),
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    Some(McpPromptInfo {
                        server_id: server_id.to_string(),
                        server_name: server_name.to_string(),
                        name,
                        description: item
                            .get("description")
                            .and_then(|d| d.as_str())
                            .map(|s| s.to_string()),
                        arguments,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
