# MeerkatGuard MCP server (`meerkat-mcp`)

Model Context Protocol server (protocol `2025-03-26`) so AI agents can safely inspect
local audit state: workspaces/projects, scan history and findings, browser/load
results, containers — read-first, with a gated rescan.

## Run (stdio — what agents spawn)

```bash
cargo run -p meerkat-mcp --release
# env:
#   MEERKATGUARD_DB=/path/to/meerkatguard.db
#   MEERKATGUARD_PROJECT=/path/to/project
#   MEERKATGUARD_SKILLS=/path/to/skills        (for run_rescan)
#   MEERKATGUARD_MCP_ALLOW_WRITE=1             (optional, enables run_rescan)
```

Example client config (Claude Desktop / generic MCP client):

```json
{
  "mcpServers": {
    "meerkatguard": {
      "command": "meerkat-mcp",
      "env": {
        "MEERKATGUARD_DB": "/home/you/.local/share/MeerkatGuard/meerkatguard.db",
        "MEERKATGUARD_PROJECT": "/home/you/dev/my-app"
      }
    }
  }
}
```

## Run (HTTP, loopback only)

```bash
MEERKATGUARD_MCP_TOKEN=secret cargo run -p meerkat-mcp -- --http 127.0.0.1:8787
curl -X POST http://127.0.0.1:8787 -H "Authorization: Bearer secret" \
  -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```

Non-loopback binds are refused. The HTTP mode is a minimal JSON-RPC POST handler
intended for local bridges.

## Tools

| Tool | Write? | Purpose |
|---|---|---|
| `list_workspaces` | no | Workspaces from local SQLite |
| `list_projects` | no | Registered projects |
| `get_project_files` | no | Gitignore-aware file listing |
| `read_project_file` | no | One file, path-sanitized, redacted, ≤256 KiB |
| `get_scan_history` | no | Recent scans + summaries |
| `get_findings` | no | Findings with evidence for a scan |
| `get_load_metrics` | no | Latest load test result |
| `list_containers` | no | Docker containers (managed flagged) |
| `run_rescan` | **yes** | Deterministic rescan (needs `ALLOW_WRITE=1`) |

All file reads stay inside the project root; all outputs are secret-redacted.
