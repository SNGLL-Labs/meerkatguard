"use client";
import { useEffect, useState } from "react";
import {
  githubImportRepo, githubListRepos, githubPushFix, listProjects, listWorkspaces,
} from "@/lib/tauri";
import type { Project, Workspace } from "@/lib/types";
import GitSyncCard from "@/components/GitSyncCard";
import GitHubTokenHelp from "@/components/GitHubTokenHelp";

export default function GitHubPage() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [selectedPid, setSelectedPid] = useState("");
  const [importWs, setImportWs] = useState("");
  const [repos, setRepos] = useState<{ full_name: string; name: string; html_url: string; private: boolean }[]>([]);
  const [ownerRepo, setOwnerRepo] = useState("");
  const [baseBranch, setBaseBranch] = useState("main");
  const [planId, setPlanId] = useState("");
  const [msg, setMsg] = useState("");

  useEffect(() => {
    listProjects().then((ps) => { setProjects(ps); if (ps[0]) setSelectedPid(ps[0].id); }).catch(() => {});
    listWorkspaces().then(setWorkspaces).catch(() => {});
  }, []);

  const inputCls = "rounded-md bg-black/40 border border-slate-300 px-2 py-2 text-sm";

  return (
    <div className="mx-auto max-w-3xl">
      <h1 className="text-2xl font-bold">GitHub</h1>
      <p className="mt-1 text-sm text-slate-500">
        Manage your repositories from here: import a repo to audit it, sync your working project
        (commit / push / pull), and push approved fixes as a branch + PR.
        Account connection (token) lives in <a href="/settings" className="font-semibold text-[#FF6A00]">Settings</a>.
      </p>
      {msg && <p className="mt-3 rounded-md border border-slate-200 bg-white p-3 text-sm">{msg}</p>}

      <section className="mt-5 rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-bold">Connect your GitHub account</h2>
        <p className="mt-1 text-sm text-slate-500">
          MeerkatGuard acts on <strong>your</strong> account with <strong>your</strong> token — there is no default account or repository.
          Create a fine-grained token with exactly these permissions, then paste it in Settings:
        </p>
        <div className="mt-3">
          <GitHubTokenHelp />
        </div>
        <a href="/settings" className="mt-3 inline-block rounded-md bg-[#FF6A00] px-3 py-1.5 text-sm font-semibold text-white">
          Open Settings to save the token →
        </a>
      </section>

      <section className="mt-4 rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-bold">Import a repository</h2>
        <p className="mt-1 text-sm text-slate-500">Once connected, read your repos and bring one in to work on it here.</p>
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <label className="text-sm text-slate-600">Import into:
            <select value={importWs} onChange={(e) => setImportWs(e.target.value)} className="ml-2 rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm">
              <option value="">(default workspace)</option>
              {workspaces.map((w) => <option key={w.id} value={w.id}>{w.name}</option>)}
            </select>
          </label>
          <button onClick={async () => {
            try { setRepos(await githubListRepos()); }
            catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
          }} className="rounded-md bg-black px-3 py-1.5 text-sm font-semibold text-white">List my repositories</button>
        </div>
        <div className="mt-2 grid gap-1">
          {repos.map((r) => (
            <div key={r.full_name} className="flex items-center gap-2 rounded bg-slate-50 px-2 py-1.5 text-xs">
              <span className="flex-1">{r.full_name} {r.private ? "(private)" : "(public)"}</span>
              <button onClick={async () => {
                try {
                  const pid = await githubImportRepo(importWs || "default", r.full_name);
                  setMsg(`Imported ${r.full_name} as project ${pid}.`);
                  const ps = await listProjects();
                  setProjects(ps); setSelectedPid(pid);
                } catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
              }} className="rounded bg-[#FF6A00] px-2 py-1 font-semibold text-white">Import</button>
            </div>
          ))}
          {repos.length === 0 && <p className="text-xs text-slate-400">Connect your token in Settings first, then list your repositories.</p>}
        </div>
      </section>

      <section className="mt-4 rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-bold">Project sync</h2>
        <p className="mt-1 text-sm text-slate-500">Commit, push, pull and sync the selected local project with its GitHub remote.</p>
        <label className="mt-3 block text-sm text-slate-600">Project:
          <select value={selectedPid} onChange={(e) => setSelectedPid(e.target.value)} className="ml-2 rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm">
            <option value="">Select a project…</option>
            {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
        </label>
        <div className="mt-3">
          <GitSyncCard projectId={selectedPid} />
        </div>
      </section>

      <section className="mt-4 rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-bold">Push fix branch + PR</h2>
        <p className="mt-1 text-sm text-slate-500">
          Send an <strong>approved</strong> Execution Plan to a new branch and open a pull request.
          Enter <em>your</em> owner/repo — nothing is pre-filled.
        </p>
        <div className="mt-3 grid gap-2">
          <input value={ownerRepo} onChange={(e) => setOwnerRepo(e.target.value)} placeholder="owner/repo — your GitHub account and repo" className={inputCls} />
          <div className="flex flex-wrap gap-2">
            <input value={baseBranch} onChange={(e) => setBaseBranch(e.target.value)} placeholder="base branch" className="flex-1 rounded-md bg-black/40 border border-slate-300 px-2 py-2 text-sm" />
            <input value={planId} onChange={(e) => setPlanId(e.target.value)} placeholder="plan id (from Execution Plan)" className="flex-1 rounded-md bg-black/40 border border-slate-300 px-2 py-2 text-sm" />
          </div>
          <button onClick={async () => {
            try {
              const r = await githubPushFix(selectedPid, planId, ownerRepo, baseBranch);
              setMsg(`Pushed branch ${r.branch} — PR: ${r.pr_url}`);
            } catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
          }} className="w-fit rounded-md bg-[#FF6A00] px-4 py-2 font-semibold text-white">Push fix branch + PR</button>
        </div>
      </section>
    </div>
  );
}
