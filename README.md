# Roblox-Antigravity-MCP

Standalone desktop manager and MCP bridge connecting **Google Antigravity** to **Roblox Studio** via the Model Context Protocol (MCP).

## Overview

`Roblox-Antigravity-MCP` provides a lightweight Tkinter GUI manager (`roblox_mcp_manager.py`) and an in-memory MCP proxy so you can activate, monitor, and manage the Roblox Studio MCP server entry in your Antigravity configuration (`~/.gemini/config/mcp_config.json`).

## Project Structure

| File / Directory | Purpose |
|---|---|
| `roblox_mcp_manager.py` | Tkinter desktop manager that activates/deactivates the bridge and updates `~/.gemini/config/mcp_config.json` |
| `roblox_mcp_proxy.py` | Standalone MCP proxy script |
| `launch_roblox_mcp.bat` | Launches `roblox_mcp_manager.py` in the background using `pythonw` |
| `build_roblox_mcp.bat` | Checks Python/PyInstaller and builds `RobloxMCPManager.exe` |
| `RobloxMCPManager.spec` | PyInstaller build specification |
| `plugin exposed to mcp/` | Roblox Studio plugin resources exposed to the MCP bridge |

## Quick Start

### Option 1: Standalone Executable (Windows)
1. Download **`RobloxMCPManager.exe`** from the [Releases](https://github.com/sribalan98/Roblox-Antigravity-MCP/releases) page.
2. Run `RobloxMCPManager.exe` and click to activate the bridge.
3. The manager automatically writes the `roblox_studio` server entry to:
   ```text
   %USERPROFILE%\.gemini\config\mcp_config.json
   ```
4. Ensure Python is available on `PATH` when the MCP server runs through `mcp_config.json`.

### Option 2: Run from Source
```bat
launch_roblox_mcp.bat
```
Or run directly with Python:
```powershell
python roblox_mcp_manager.py
```

## Building from Source

Requires Python 3 installed and added to `PATH`.

```bat
build_roblox_mcp.bat
```

The script installs PyInstaller if missing, runs `RobloxMCPManager.spec`, outputs `dist\RobloxMCPManager.exe`, and copies it to the project root directory.
