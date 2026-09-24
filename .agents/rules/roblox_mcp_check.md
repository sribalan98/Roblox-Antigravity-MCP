# Roblox Studio MCP Check Trigger

## Trigger
* Whenever `check_roblox_mcp.md` is dragged into chat, attached, referenced, or mentioned by the user:

## Execution Steps
1. Call `roblox_studio` MCP tool `list_roblox_studios` with `{}` arguments.
2. If any studio instance is found:
   - Call `get_studio_state` with `{"studio_id": "<active_studio_id>"}`.
   - Format a clear status report in English showing:
     - **MCP Connection**: ✅ Connected
     - **Place / Project Name & ID**
     - **Studio ID**
     - **Mode** (Edit / Play)
     - **Active DataModels** (Client / Server)
3. If no studio is connected or if tool execution fails:
   - Report that Roblox Studio MCP is disconnected or unreachable.
   - Provide quick troubleshooting steps (Ensure Roblox Studio is running with the MCP plugin enabled and Rojo/MCP port connected).
