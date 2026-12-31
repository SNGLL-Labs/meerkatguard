"use client";
import { useEffect, useState } from "react";
import { getScanHistory, listHistory, listProjects } from "@/lib/tauri";
import type { Project } from "@/lib/types";

interface HistoryEntry {
  id: string;
  kind: string;
  summary: string;
  created_at: string;
  project_name: string | null;
}

const KIND_LABEL: Record<string, string> = {
  scan: "Scan",
  plan: "Execution Plan",
  repair: "Repair applied",
  revert: "Revert",
  docker: "Docker",
  github: "GitHub",
};

export default function HistoryPage() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [filter, setFilter] = useState<string>("");
  const [entries, setEntries] = useState<HistoryEntry[]>([]);
  const [scans, setScans] = useState<{ id: string; status: string; started_at: string; tree_hash: string }[]>([]);
  const [msg, setMsg] = useState("");

  useEffect(() => {
    listProjects().then(setProjects).catch(() => {});
  }, []);

  useEffect(() => {
    listHistory(filter || undefined)
      .then(setEntries)
      .catch((e) => setMsg(e instanceof Error ? e.message : String(e)));
    if (filter) {
      getScanHistory(filter).then((s) => setScans(s as typeof scans)).catch(() => setScans([]));
    } else {
      setScans([]);
    }
  }, [filter]);

  return (
    <div className="mx-auto max-w-4xl">
      <h1 className="text-2xl font-bold">History</h1>
      <p className="mt-1 text-sm text-slate-500">
        Complete audit trail persisted in local SQLite: every scan, plan, applied/reverted repair,
        Docker action and GitHub push — what was fixed and what happened, per project.
      </p>

      <div className="mt-4 flex items-center gap-2">
        <label className="text-sm">Project:
          <select value={filter} onChange={(e) => setFilter(e.target.value)} className="ml-2 rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm">
            <option value="">All projects</option>
            {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
        </label>
        <button onClick={() => listHistory(filter || undefined).then(setEntries).catch(() => {})} className="rounded-md bg-white/10 px-3 py-1.5 text-sm text-slate-700 border border-slate-200">Refresh</button>
      </div>
      {msg && <p className="mt-2 text-sm text-red-600">{msg}</p>}

      <h2 className="mt-6 font-semibold">Activity</h2>
      <div className="mt-2 grid gap-2">
        {entries.map((e) => (
          <div key={e.id} className="flex items-start gap-3 rounded-lg border border-slate-200 bg-white p-3 shadow-sm">
            <span className="rounded-full bg-orange-100 px-2 py-0.5 text-[11px] font-semibold text-[#FF6A00]">
              {KIND_LABEL[e.kind] ?? e.kind}
            </span>
            <div className="flex-1">
              <span className="text-sm">{e.summary}</span>
              <div className="text-xs text-slate-400">
                {e.project_name ? `${e.project_name} · ` : ""}{new Date(e.created_at).toLocaleString()}
              </div>
            </div>
          </div>
        ))}
        {entries.length === 0 && (
          <p className="text-sm text-slate-500">
            No history yet. Entries appear automatically when you run scans, generate/apply plans, start containers or push fixes.
          </p>
        )}
      </div>

      {filter && (
        <>
          <h2 className="mt-6 font-semibold">Scan runs</h2>
          <div className="mt-2 grid gap-2">
            {scans.map((s) => (
              <div key={s.id} className="rounded-lg border border-slate-200 bg-white p-3 text-sm shadow-sm">
                <span className="font-medium">{s.status}</span>{" "}
                <span className="text-slate-400">{new Date(s.started_at).toLocaleString()}</span>{" "}
                <code className="text-xs text-slate-500">tree {s.tree_hash.slice(0, 12)}…</code>
              </div>
            ))}
            {scans.length === 0 && <p className="text-sm text-slate-500">No scans recorded for this project yet.</p>}
          </div>
        </>
      )}
    </div>
  );
}
