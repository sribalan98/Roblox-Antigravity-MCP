use anyhow::{Context, Result};
use rhai::{Dynamic, Engine, Map, Scope};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMode {
    /// Expose every tool directly via tools/list.
    Standard,
    /// Expose only search_tools, get_tool_schema, and execute (Rhai sandbox).
    CodeMode,
    /// Expose both direct tools and Code Mode meta-tools.
    Hybrid,
}

impl ServerMode {
    pub fn as_flag(self) -> &'static str {
        match self {
            ServerMode::Standard => "--server",
            ServerMode::CodeMode => "--code-mode",
            ServerMode::Hybrid => "--hybrid",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ServerMode::Standard => "Standard MCP",
            ServerMode::CodeMode => "Code Mode (Rhai)",
            ServerMode::Hybrid => "Hybrid (MCP + Code)",
        }
    }

    pub fn from_args(args: &[String]) -> Option<Self> {
        if args.iter().any(|a| a == "--hybrid") {
            Some(ServerMode::Hybrid)
        } else if args.iter().any(|a| a == "--code-mode") {
            Some(ServerMode::CodeMode)
        } else if args.iter().any(|a| a == "--server") {
            Some(ServerMode::Standard)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

impl ToolDef {
    pub fn new(name: impl Into<String>, description: impl Into<String>, input_schema: Value) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            input_schema,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToolResult {
    pub content: Vec<Value>,
    pub is_error: bool,
}

impl ToolResult {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            content: vec![json!({ "type": "text", "text": text.into() })],
            is_error: false,
        }
    }

    pub fn json_pretty(val: &Value) -> Self {
        Self::text(serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string()))
    }

    pub fn error(msg: impl Into<String>) -> Self {
        Self {
            content: vec![json!({ "type": "text", "text": msg.into() })],
            is_error: true,
        }
    }

    pub fn to_mcp_value(&self) -> Value {
        json!({
            "content": self.content,
            "isError": self.is_error,
        })
    }

    pub fn first_text_json(&self) -> Value {
        for item in &self.content {
            if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                if let Ok(parsed) = serde_json::from_str::<Value>(t) {
                    return parsed;
                }
                return Value::String(t.to_string());
            }
        }
        Value::Null
    }
}

pub trait ToolBackend: Send {
    fn list_tools(&mut self) -> Vec<ToolDef>;
    fn call_tool(&mut self, name: &str, args: Value) -> ToolResult;
}

pub fn code_mode_meta_tools() -> Vec<ToolDef> {
    vec![
        ToolDef::new(
            "search_tools",
            "Search available engine tools by keyword in name or description. Returns matching tool names and short descriptions to save context tokens.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Case-insensitive search keyword (empty lists all names)" },
                    "limit": { "type": "integer", "description": "Maximum results (default 25)" }
                },
                "required": []
            }),
        ),
        ToolDef::new(
            "get_tool_schema",
            "Return the full JSON input schema and description for a single tool name.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Exact tool name" }
                },
                "required": ["name"]
            }),
        ),
        ToolDef::new(
            "execute",
            "Execute a Rhai script inside a sandboxed host with access to `call(tool_name, #{ ... })` to invoke engine tools and chain multi-step operations in a single turn. Use `print(val)` to emit logs.",
            json!({
                "type": "object",
                "properties": {
                    "code": { "type": "string", "description": "Rhai script to run" }
                },
                "required": ["code"]
            }),
        ),
    ]
}

fn json_to_dynamic(val: &Value) -> Dynamic {
    rhai::serde::to_dynamic(val).unwrap_or(Dynamic::UNIT)
}

fn dynamic_to_json(val: Dynamic) -> Value {
    rhai::serde::from_dynamic::<Value>(&val).unwrap_or(Value::Null)
}

pub fn run_code_mode<B: ToolBackend + 'static>(backend: Arc<Mutex<B>>, code: &str) -> ToolResult {
    let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let mut engine = Engine::new();
    engine.set_max_operations(50_000);
    engine.set_max_call_levels(32);

    let logs_ref = Arc::clone(&logs);
    engine.register_fn("print", move |msg: Dynamic| {
        if let Ok(mut guard) = logs_ref.lock() {
            guard.push(msg.to_string());
        }
    });

    let backend_ref = Arc::clone(&backend);
    engine.register_fn("call", move |tool_name: &str, args: Map| -> Result<Dynamic, Box<rhai::EvalAltResult>> {
        let json_args = rhai::serde::from_dynamic::<Value>(&Dynamic::from_map(args))
            .unwrap_or_else(|_| json!({}));
        let res = match backend_ref.lock() {
            Ok(mut b) => b.call_tool(tool_name, json_args),
            Err(_) => return Err("backend lock poisoned".into()),
        };
        if res.is_error {
            let msg = res.first_text_json().to_string();
            return Err(format!("tool '{}' failed: {}", tool_name, msg).into());
        }
        Ok(json_to_dynamic(&res.first_text_json()))
    });

    let backend_ref2 = Arc::clone(&backend);
    engine.register_fn("call", move |tool_name: &str| -> Result<Dynamic, Box<rhai::EvalAltResult>> {
        let res = match backend_ref2.lock() {
            Ok(mut b) => b.call_tool(tool_name, json!({})),
            Err(_) => return Err("backend lock poisoned".into()),
        };
        if res.is_error {
            let msg = res.first_text_json().to_string();
            return Err(format!("tool '{}' failed: {}", tool_name, msg).into());
        }
        Ok(json_to_dynamic(&res.first_text_json()))
    });

    let mut scope = Scope::new();
    match engine.eval_with_scope::<Dynamic>(&mut scope, code) {
        Ok(val) => {
            let collected = logs.lock().map(|g| g.clone()).unwrap_or_default();
            ToolResult::json_pretty(&json!({
                "ok": true,
                "result": dynamic_to_json(val),
                "logs": collected,
            }))
        }
        Err(err) => {
            let collected = logs.lock().map(|g| g.clone()).unwrap_or_default();
            ToolResult {
                content: vec![json!({
                    "type": "text",
                    "text": serde_json::to_string_pretty(&json!({
                        "ok": false,
                        "error": err.to_string(),
                        "logs": collected,
                    })).unwrap_or_else(|_| err.to_string())
                })],
                is_error: true,
            }
        }
    }
}

fn handle_meta_call<B: ToolBackend + 'static>(backend: Arc<Mutex<B>>, name: &str, args: &Value) -> Option<ToolResult> {
    match name {
        "search_tools" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(25) as usize;
            let tools = backend.lock().ok()?.list_tools();
            let matches: Vec<Value> = tools
                .into_iter()
                .filter(|t| {
                    query.is_empty()
                        || t.name.to_lowercase().contains(&query)
                        || t.description.to_lowercase().contains(&query)
                })
                .take(limit)
                .map(|t| {
                    let short_desc: String = t.description.chars().take(120).collect();
                    json!({ "name": t.name, "description": short_desc })
                })
                .collect();
            Some(ToolResult::json_pretty(&json!({ "count": matches.len(), "tools": matches })))
        }
        "get_tool_schema" => {
            let target = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let tools = backend.lock().ok()?.list_tools();
            match tools.into_iter().find(|t| t.name == target) {
                Some(t) => Some(ToolResult::json_pretty(&serde_json::to_value(t).unwrap_or(Value::Null))),
                None => Some(ToolResult::error(format!("Tool '{}' not found", target))),
            }
        }
        "execute" => {
            let code = args.get("code").and_then(|v| v.as_str()).unwrap_or("");
            if code.trim().is_empty() {
                return Some(ToolResult::error("Missing 'code' parameter"));
            }
            Some(run_code_mode(backend, code))
        }
        _ => None,
    }
}

fn send_json(out: &mut impl Write, val: &Value) {
    if let Ok(line) = serde_json::to_string(val) {
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

fn make_error(code: i64, message: &str, id: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

pub fn serve_stdio<B: ToolBackend + 'static>(
    server_name: &str,
    version: &str,
    mode: ServerMode,
    backend: B,
) -> Result<()> {
    eprintln!("[{server_name}] Starting MCP server in {:?} mode...", mode);
    let backend = Arc::new(Mutex::new(backend));
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                send_json(&mut stdout, &make_error(-32700, &format!("Parse error: {e}"), Value::Null));
                continue;
            }
        };

        let req_id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        match method {
            "initialize" => {
                send_json(
                    &mut stdout,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "protocolVersion": "2024-11-05",
                            "serverInfo": { "name": server_name, "version": version },
                            "capabilities": { "tools": {} }
                        }
                    }),
                );
            }
            "notifications/initialized" | "notifications/cancelled" => {}
            "ping" => {
                send_json(&mut stdout, &json!({ "jsonrpc": "2.0", "id": req_id, "result": {} }));
            }
            "tools/list" => {
                let mut tools = Vec::new();
                if matches!(mode, ServerMode::Standard | ServerMode::Hybrid) {
                    if let Ok(mut b) = backend.lock() {
                        tools.extend(b.list_tools());
                    }
                }
                if matches!(mode, ServerMode::CodeMode | ServerMode::Hybrid) {
                    tools.extend(code_mode_meta_tools());
                }
                send_json(
                    &mut stdout,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": { "tools": tools }
                    }),
                );
            }
            "tools/call" => {
                let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let tool_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

                let result = if matches!(mode, ServerMode::CodeMode | ServerMode::Hybrid) {
                    if let Some(meta_res) = handle_meta_call(Arc::clone(&backend), tool_name, &tool_args) {
                        meta_res
                    } else if mode == ServerMode::CodeMode {
                        ToolResult::error(format!(
                            "Tool '{tool_name}' is not directly exposed in Code Mode. Use `execute` with `call(\"{tool_name}\", #{{ ... }})`."
                        ))
                    } else {
                        match backend.lock() {
                            Ok(mut b) => b.call_tool(tool_name, tool_args),
                            Err(_) => ToolResult::error("Backend lock poisoned"),
                        }
                    }
                } else {
                    match backend.lock() {
                        Ok(mut b) => b.call_tool(tool_name, tool_args),
                        Err(_) => ToolResult::error("Backend lock poisoned"),
                    }
                };

                send_json(
                    &mut stdout,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": result.to_mcp_value()
                    }),
                );
            }
            _ => {
                if !req_id.is_null() {
                    send_json(&mut stdout, &make_error(-32601, &format!("Method not found: {method}"), req_id));
                }
            }
        }
    }
    Ok(())
}

/// Spawns a child MCP stdio server and exposes it as a `ToolBackend`
/// (handles initialize-first guard and filters non-JSON noise to stderr).
pub struct ChildMcpBackend {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    initialized: bool,
    cached_tools: Option<Vec<ToolDef>>,
}

impl ChildMcpBackend {
    pub fn spawn(program: &str, args: &[&str], envs: &[(&str, &str)]) -> Result<Self> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let mut child = cmd
            .spawn()
            .with_context(|| format!("failed to spawn child MCP server '{program}'"))?;
        let stdin = child.stdin.take().context("child stdin missing")?;
        let stdout = BufReader::new(child.stdout.take().context("child stdout missing")?);
        Ok(Self {
            child,
            stdin,
            stdout,
            next_id: 1,
            initialized: false,
            cached_tools: None,
        })
    }

    fn send_line(&mut self, val: &Value) -> Result<()> {
        let line = serde_json::to_string(val)?;
        writeln!(self.stdin, "{line}")?;
        self.stdin.flush()?;
        Ok(())
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        self.send_line(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        }))?;
        let mut buf = String::new();
        loop {
            buf.clear();
            let n = self.stdout.read_line(&mut buf)?;
            if n == 0 {
                anyhow::bail!("child MCP server closed stdout");
            }
            let trimmed = buf.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(trimmed) {
                Ok(msg) => {
                    if msg.get("id").and_then(|v| v.as_u64()) == Some(id) {
                        return Ok(msg);
                    }
                    // Ignore asynchronous notifications/logs
                }
                Err(_) => {
                    eprintln!("[child-mcp] {trimmed}");
                }
            }
        }
    }

    fn ensure_initialized(&mut self) -> Result<()> {
        if self.initialized {
            return Ok(());
        }
        let _ = self.request(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "mcp-suite-rs", "version": "0.1.0" }
            }),
        )?;
        let _ = self.send_line(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        }));
        self.initialized = true;
        Ok(())
    }
}

impl ToolBackend for ChildMcpBackend {
    fn list_tools(&mut self) -> Vec<ToolDef> {
        if let Some(ref c) = self.cached_tools {
            return c.clone();
        }
        if let Err(e) = self.ensure_initialized() {
            eprintln!("[child-mcp] init failed: {e}");
            return Vec::new();
        }
        match self.request("tools/list", json!({})) {
            Ok(resp) => {
                let parsed: Vec<ToolDef> = resp
                    .pointer("/result/tools")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                self.cached_tools = Some(parsed.clone());
                parsed
            }
            Err(e) => {
                eprintln!("[child-mcp] tools/list failed: {e}");
                Vec::new()
            }
        }
    }

    fn call_tool(&mut self, name: &str, args: Value) -> ToolResult {
        if let Err(e) = self.ensure_initialized() {
            return ToolResult::error(format!("Failed to initialize child MCP server: {e}"));
        }
        match self.request("tools/call", json!({ "name": name, "arguments": args })) {
            Ok(resp) => {
                if let Some(err) = resp.get("error") {
                    return ToolResult::error(err.to_string());
                }
                let content = resp
                    .pointer("/result/content")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                let is_error = resp
                    .pointer("/result/isError")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                ToolResult { content, is_error }
            }
            Err(e) => ToolResult::error(format!("child MCP call failed: {e}")),
        }
    }
}

impl Drop for ChildMcpBackend {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Fast transparent proxy for Standard MCP mode with the StudioMCP initialize guard.
pub fn serve_guarded_proxy(program: &str, args: &[&str], envs: &[(&str, &str)]) -> Result<()> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to spawn '{program}'"))?;
    let mut c_stdin = child.stdin.take().context("child stdin missing")?;
    let c_stdout = child.stdout.take().context("child stdout missing")?;

    let reader = thread::spawn(move || {
        let mut stdout = io::stdout().lock();
        for line in BufReader::new(c_stdout).lines().map_while(Result::ok) {
            if serde_json::from_str::<Value>(&line).is_ok() {
                let _ = writeln!(stdout, "{line}");
                let _ = stdout.flush();
            } else {
                eprintln!("[Proxy] {line}");
            }
        }
    });

    let mut is_initialized = false;
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if !is_initialized {
            let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");
            if method == "initialize" {
                is_initialized = true;
                let _ = writeln!(c_stdin, "{trimmed}");
                let _ = c_stdin.flush();
            } else if let Some(id) = msg.get("id") {
                send_json(&mut stdout, &json!({ "jsonrpc": "2.0", "id": id, "result": {} }));
            }
        } else {
            let _ = writeln!(c_stdin, "{trimmed}");
            let _ = c_stdin.flush();
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    let _ = reader.join();
    Ok(())
}
