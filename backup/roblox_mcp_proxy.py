import sys
import json
import subprocess
import threading
import os
import glob

def find_latest_studio_mcp() -> str:
    """Dynamically finds the latest StudioMCP.exe in Roblox versions folder."""
    local_app_data = os.environ.get("LOCALAPPDATA", "")
    if local_app_data:
        versions_pattern = os.path.join(local_app_data, "Roblox", "Versions", "*", "StudioMCP.exe")
        candidates = glob.glob(versions_pattern)
        if candidates:
            # Sort by last modified time descending (newest version first)
            candidates.sort(key=os.path.getmtime, reverse=True)
            return candidates[0]
            
    # Fallback to hardcoded known path if dynamic search fails
    fallback_path = r"C:\Users\sriba.SRIBALAN-PC\AppData\Local\Roblox\Versions\version-268c7d941ba34c1a\StudioMCP.exe"
    if os.path.exists(fallback_path):
        return fallback_path
        
    return ""

def inject_plugin_header(code: str) -> str:
    """Injects PluginManager():CreatePlugin() into getfenv().plugin for seamless plugin APIs."""
    if "getfenv().plugin" in code or ("PluginManager" in code and "CreatePlugin" in code):
        return code

    header = 'if not getfenv().plugin and typeof(PluginManager) == "function" then pcall(function() getfenv().plugin = PluginManager():CreatePlugin() end) end;\n'

    lines = code.splitlines(keepends=True)
    insert_idx = 0
    for i, line in enumerate(lines):
        stripped = line.strip()
        if stripped.startswith("--!"):
            insert_idx = i + 1
        elif stripped == "" or stripped.startswith("--"):
            continue
        else:
            break

    lines.insert(insert_idx, header)
    return "".join(lines)

def main():
    studio_mcp_path = find_latest_studio_mcp()
    if not studio_mcp_path or not os.path.exists(studio_mcp_path):
        sys.stderr.write(f"[Proxy Error] StudioMCP.exe not found on system.\n")
        sys.stderr.flush()
        sys.exit(1)

    # Launch StudioMCP child process
    proc = subprocess.Popen(
        [studio_mcp_path],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=sys.stderr,
        bufsize=0
    )

    is_initialized = False

    def forward_studio_to_client():
        """Reads stdout from StudioMCP and forwards valid JSON-RPC lines to Antigravity stdout."""
        try:
            for line in iter(proc.stdout.readline, b''):
                if not line:
                    break
                try:
                    # Validate that line is valid JSON
                    data = json.loads(line.decode('utf-8', errors='replace'))
                    out_bytes = json.dumps(data).encode('utf-8') + b'\n'
                    sys.stdout.buffer.write(out_bytes)
                    sys.stdout.buffer.flush()
                except Exception:
                    # If it's standard console output / log from Studio, route to stderr
                    sys.stderr.buffer.write(b"[StudioMCP] " + line)
                    sys.stderr.buffer.flush()
        except Exception as e:
            sys.stderr.write(f"[Proxy Error] studio->client stream error: {e}\n")
            sys.stderr.flush()

    # Background thread to pipe Studio responses to Antigravity
    reader_thread = threading.Thread(target=forward_studio_to_client, daemon=True)
    reader_thread.start()

    # Read Antigravity stdin and route to StudioMCP
    try:
        for line in iter(sys.stdin.buffer.readline, b''):
            if not line:
                break
            try:
                line_str = line.decode('utf-8', errors='replace').strip()
                if not line_str:
                    continue

                msg = json.loads(line_str)
                method = msg.get("method", "")
                req_id = msg.get("id")

                # StudioMCP strictly requires 'initialize' as the very first request
                if not is_initialized:
                    if method == "initialize":
                        is_initialized = True
                        proc.stdin.write(line)
                        proc.stdin.flush()
                    else:
                        # Antigravity/client probe sent non-standard probe before initialize
                        if req_id is not None:
                            mock_response = {
                                "jsonrpc": "2.0",
                                "id": req_id,
                                "result": {}
                            }
                            sys.stdout.buffer.write(json.dumps(mock_response).encode('utf-8') + b'\n')
                            sys.stdout.buffer.flush()
                else:
                    # Check if execute_luau tool is being called; inject plugin support header
                    if method == "tools/call" and isinstance(msg.get("params"), dict) and msg["params"].get("name") == "execute_luau":
                        args = msg["params"].get("arguments", {})
                        if "code" in args and isinstance(args["code"], str):
                            args["code"] = inject_plugin_header(args["code"])
                            line = (json.dumps(msg, ensure_ascii=False) + '\n').encode('utf-8')

                    # Normal operational traffic - pass through directly
                    proc.stdin.write(line)
                    proc.stdin.flush()

            except Exception as e:
                sys.stderr.write(f"[Proxy Error] client->studio parsing error: {e}\n")
                sys.stderr.flush()

    except KeyboardInterrupt:
        pass
    finally:
        try:
            proc.terminate()
            proc.wait(timeout=2)
        except Exception:
            proc.kill()

if __name__ == "__main__":
    main()
