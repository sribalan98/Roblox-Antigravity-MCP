# Roblox Studio MCP Manager (Rust)

Standalone native **Rust (`eframe`/`egui`)** desktop manager and universal MCP proxy connecting **Roblox Studio** (`StudioMCP.exe`) to all major AI clients — with **Standard MCP**, **Code Mode (Rhai)**, and **Hybrid** modes.

## Features

- **Single Zero-Dependency Executable (`RobloxMCPManager.exe`)**: Native dark `eframe`/`egui` GUI (~11.3 MB), no Python required.
- **Dynamic `StudioMCP.exe` Discovery**: Automatically finds the newest `StudioMCP.exe` in `%LOCALAPPDATA%\Roblox\Versions\*`.
- **Initialize-Order Guard**: Answers pre-`initialize` probes cleanly and forwards non-JSON Studio output to stderr.
- **Triple Protocol Mode**:
  - **Standard MCP (`--server`, default)**: Transparent guarded stdio proxy to `StudioMCP.exe`.
  - **Code Mode (`--code-mode`)**: Compact `search_tools`, `get_tool_schema`, and `execute` (Rhai sandbox) wrapping Roblox Studio tools.
  - **Hybrid (`--hybrid`)**: Both direct tools and Rhai Code Mode meta-tools.
- **Universal AI Client Support** (one-click Activate / Remove, auto `.bak` backup):
  - Google Antigravity / Antigravity IDE (`~/.gemini/config/mcp_config.json`)
  - Claude Code (`~/.claude.json`) & Claude Desktop (`%APPDATA%\Claude\claude_desktop_config.json`)
  - OpenAI Codex CLI (`~/.codex/config.toml`)
  - Cursor (`~/.cursor/mcp.json`), Windsurf (`~/.codeium/windsurf/mcp_config.json`)
  - VS Code Copilot (`%APPDATA%\Code\User\mcp.json`), Cline (VS Code globalStorage)
  - One-click **Copy JSON** / **Copy TOML** snippets for any other client.

## Quick Start

1. Download **`RobloxMCPManager.exe`** from [Releases](https://github.com/sribalan98/Roblox-Antigravity-MCP/releases).
2. Launch `RobloxMCPManager.exe`, confirm `STUDIOMCP FOUND`, and activate your AI client(s).

## CLI Flags

```text
RobloxMCPManager.exe --server       # Guarded Standard MCP proxy (stdio)
RobloxMCPManager.exe --code-mode    # Rhai Code Mode proxy (stdio)
RobloxMCPManager.exe --hybrid       # Hybrid MCP + Rhai Code Mode (stdio)
RobloxMCPManager.exe --activate     # Register across detected AI clients
RobloxMCPManager.exe --deactivate   # Remove from all AI clients
```

## Source Code

Self-contained Cargo workspace inside this repo (`crates/mcp-roblox` + `mcp-core`, `mcp-clients`, `mcp-ui` from [`sribalan98/mcp-lib`](https://github.com/sribalan98/mcp-lib)). Build locally with `cargo build --release`.
