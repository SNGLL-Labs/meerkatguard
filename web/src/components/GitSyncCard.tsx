"use client";
import { useCallback, useEffect, useState } from "react";
import { gitCommit, gitPull, gitPush, gitStatus, gitSync } from "@/lib/tauri";
import type { GitSyncInfo } from "@/lib/types";

/**
 * Per-project GitHub sync card (shared by the GitHub menu page and Project overview):
 * branch/dirty/ahead-behind status + Commit / Push / Pull / Sync actions.
 * Auth uses the token configured in Settings when the remote is HTTPS.
 */
export default function GitSyncCard({ projectId }: { projectId: string }) {
  const [info, setInfo] = useState<GitSyncInfo | null>(null);
  const [commitMsg, setCommitMsg] = useState("");
  const [msg, setMsg] = useState("");
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    if (!projectId) { setInfo(null); return; }
    try { setInfo(await gitStatus(projectId)); }
    catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }, [projectId]);

  useEffect(() => { refresh(); }, [refresh]);

  async function act(action: "commit" | "push" | "pull" | "sync") {
    if (!projectId) { setMsg("Select a project first."); return; }
    if (action === "commit" && !commitMsg.trim()) { setMsg("Write a commit message first."); return; }
    setBusy(true); setMsg("Running git…");
    try {
      const out = action === "commit" ? await gitCommit(projectId, commitMsg.trim())
        : action === "push" ? await gitPush(projectId)
        : action === "pull" ? await gitPull(projectId)
        : await gitSync(projectId);
      setMsg(out || "Done.");
      if (action === "commit") setCommitMsg("");
      await refresh();
    } catch (e) {
      setMsg(e instanceof Error ? e.message : String(e));
    } finally { setBusy(false); }
  }

  if (!projectId) {
    return <p className="text-sm text-slate-400">Select or add a project first (sidebar → Projects, or Project &amp; Scan).</p>;
  }

  return (
    <div>
      {info === null && <p className="text-sm text-slate-400">Loading git status…</p>}
      {info && !info.is_repo && (
        <p className="text-sm text-slate-500">
          This project is not a git repository. Initialize one with <code>git init</code> or import it from GitHub below.
        </p>
      )}
      {info?.is_repo && (
        <p className="text-sm text-slate-600">
          <strong>{info.branch ?? "(detached HEAD)"}</strong> · {info.dirty_count} uncommitted change(s) · ahead {info.ahead} / behind {info.behind}
          {info.remote_url
            ? <> · <span className="text-slate-400">{info.remote_url}</span></>
            : <> · <span className="text-amber-600">no origin remote</span></>}
        </p>
      )}
      <div className="mt-3 flex flex-wrap items-center gap-2">
        <input value={commitMsg} onChange={(e) => setCommitMsg(e.target.value)} placeholder="Commit message" className="min-w-[220px] flex-1 rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm" />
        <button disabled={busy || !info?.is_repo} onClick={() => act("commit")} className="rounded-md bg-accent px-3 py-1.5 text-sm font-semibold text-ink disabled:opacity-40">Commit</button>
        <button disabled={busy || !info?.is_repo} onClick={() => act("push")} className="rounded-md bg-black px-3 py-1.5 text-sm font-semibold text-white disabled:opacity-40">Push</button>
        <button disabled={busy || !info?.is_repo} onClick={() => act("pull")} className="rounded-md bg-white px-3 py-1.5 text-sm border border-slate-300 disabled:opacity-40">Pull</button>
        <button disabled={busy || !info?.is_repo} onClick={() => act("sync")} className="rounded-md bg-white px-3 py-1.5 text-sm border border-slate-300 disabled:opacity-40">Sync (pull + push)</button>
        <button onClick={refresh} className="rounded-md border border-slate-200 bg-white px-2 py-1.5 text-xs">Refresh</button>
      </div>
      <p className="mt-2 text-[11px] text-slate-400">Push/pull use the GitHub token configured in Settings when the remote is HTTPS.</p>
      {msg && <p className="mt-2 text-sm text-slate-600">{msg}</p>}
    </div>
  );
}
