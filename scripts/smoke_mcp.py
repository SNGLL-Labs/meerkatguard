#!/usr/bin/env python3
"""Smoke-test meerkat-mcp over stdio: initialize, tools/list, run_rescan on fixture."""
import json, os, subprocess, sys, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
exe_name = "meerkat-mcp.exe" if os.name == "nt" else "meerkat-mcp"
exe = ROOT / "target" / "debug" / exe_name
if not exe.exists():
    sys.exit(f"binary not found: {exe} (run: cargo build -p meerkat-mcp)")

env = dict(os.environ)
project_arg = sys.argv[1] if len(sys.argv) > 1 else "vulnerable-app"
env["MEERKATGUARD_PROJECT"] = str(ROOT / "fixtures" / project_arg)
env["MEERKATGUARD_SKILLS"] = str(ROOT / "skills")
env["MEERKATGUARD_MCP_ALLOW_WRITE"] = "1"

proc = subprocess.Popen([str(exe)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=env)

def call(obj):
    proc.stdin.write(json.dumps(obj) + "\n")
    proc.stdin.flush()
    line = proc.stdout.readline()
    assert line, "no response from meerkat-mcp"
    return json.loads(line)

init = call({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})
assert init["result"]["serverInfo"]["name"] == "meerkat-mcp", init
print("initialize ok:", init["result"]["serverInfo"])

tools = call({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})
names = [t["name"] for t in tools["result"]["tools"]]
print("tools:", names)
assert "run_rescan" in names and len(names) == 9

rescan = call({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"name": "run_rescan", "arguments": {}}})
text = rescan["result"]["content"][0]["text"]
data = json.loads(text)
verdicts = {f["skill"]: f["verdict"] for f in data["findings"]}
print("rescan verdicts (fail count):", sum(1 for v in verdicts.values() if v == "fail"), "/", len(verdicts))
# The vulnerable fixture must fail the password-storage skill; the clean one must pass it.
pw_skill = [k for k in verdicts if k.startswith("02-")][0]
expected = "pass" if project_arg == "clean-app" else "fail"
assert verdicts[pw_skill] == expected, verdicts
assert data["tree_hash"], "tree_hash missing"
print("SMOKE OK — vulnerable fixture correctly flagged, tree_hash:", data["tree_hash"][:16] + "…")

proc.stdin.close()
proc.wait(timeout=10)
