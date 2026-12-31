"use client";
import { useEffect, useState } from "react";
import { detectTools, installTool, listenEvent, startService } from "@/lib/tauri";
import type { ToolStatus } from "@/lib/types";
import LogConsole from "@/components/LogConsole";

export default function SystemPage() {
  const [tools, setTools] = useState<ToolStatus[]>([]);
  const [log, setLog] = useState<string[]>([]);
  const [loading, setLoading] = useState(true);
  const [errMsg, setErrMsg] = useState("");

  async function refresh() {
    setLoading(true);
    setErrMsg("");
    try { setTools(await detectTools(["node", "npm", "go", "python3", "rustup"])); }
    catch (e) {
      const m = e instanceof Error ? e.message : String(e);
      setErrMsg(m.toLowerCase().includes("lock")
        ? "MeerkatGuard is locked — unlock it with your PIN to run system checks."
        : `Detection failed: ${m}`);
    }
    finally { setLoading(false); }
  }
  useEffect(() => { refresh(); }, []);

  async function install(tool: string) {
    const unlisten = await listenEvent<string>("system://log", (line) => setLog((l) => [...l.slice(-200), line]));
    setLog((l) => [...l, `$ installing ${tool} (allowlisted command, shown in log)…`]);
    try { await installTool(tool); } catch (e) { setLog((l) => [...l, `error: ${e instanceof Error ? e.message : e}`]); }
    unlisten();
    refresh();
  }

  return (
    <div>
      <h1 className="text-2xl font-bold">System Requirements — Pre-Flight Manager</h1>
      <p className="mt-1 text-sm text-slate-400">
        Detection is local. Installs use OS allowlisted commands (<code>brew</code> / <code>winget</code> /{" "}
        <code>apt|dnf|pacman</code>), are previewed before running, and stream to the console below.
        Docker Desktop may still require a restart or license acceptance.
      </p>
      <button onClick={refresh} className="mt-4 rounded-md bg-white/10 px-3 py-1.5 text-sm">Re-check</button>
      {errMsg && (
        <p className="mt-3 rounded-md border border-red-200 bg-red-50 p-3 text-sm text-red-700">
          {errMsg}{" "}
          <a href="/lock" className="font-semibold underline">Go to PIN lock</a>
        </p>
      )}
      {!errMsg && tools.length > 0 && (
        <p className="mt-2 text-xs text-slate-400">
          “latest” comes from public registries/GitHub/vendor APIs; when a check fails it shows as unknown, never as up-to-date.
        </p>
      )}
      <div className="mt-4 grid gap-3">
        {(loading ? [] : tools).map((t) => (
          <div key={t.id} className="flex items-center gap-3 rounded-lg border border-white/10 bg-panel p-3">
            <span>{t.found ? "✅" : "⚠️"}</span>
            <div className="flex-1">
              <div className="font-medium">{t.label}</div>
              <div className="text-xs text-slate-400">
                {t.found ? (t.version ?? "found") : "not found"}
                {t.service_running !== null && t.service_running !== undefined ? (t.service_running ? " · service running" : " · service NOT running") : ""}
                {t.latest ? ` · latest: ${t.latest}` : ""}
                {t.update_available ? " · update available" : ""}
              </div>
            </div>
            {!t.found && (
              <button onClick={() => install(t.id)} className="rounded-md bg-accent px-3 py-1.5 text-sm font-semibold text-ink">Install Now</button>
            )}
            {t.update_available && (
              <button onClick={() => install(t.id)} className="rounded-md bg-white/10 px-3 py-1.5 text-sm">Update</button>
            )}
            {t.found && t.service_running === false && (
              <button onClick={async () => {
                try {
                  const note = await startService(t.id);
                  setLog((l) => [...l, `$ ${note}`]);
                } catch (e) {
                  setLog((l) => [...l, `error: ${e instanceof Error ? e.message : e}`]);
                }
                setTimeout(refresh, 2500);
              }} className="rounded-md bg-white/10 px-3 py-1.5 text-sm">Start Service</button>
            )}
          </div>
        ))}
        {loading && <p className="text-slate-400">Detecting tools…</p>}
      </div>
      <h2 className="mt-6 font-semibold">Installer log</h2>
      <div className="mt-2"><LogConsole lines={log} /></div>
    </div>
  );
}
