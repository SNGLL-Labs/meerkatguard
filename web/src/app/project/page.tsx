"use client";
import { Suspense, useEffect, useState } from "react";
import { useSearchParams } from "next/navigation";
import {
  addProject, applyPlan, auditPackages, createCustomSkill, createWorkspace, deleteWorkspace, generatePlan, getLatestPlan, getSkill,
  gitCommit, gitPull, gitPush, gitStatus, gitSync,
  listContainers, listProjects, listSkills, listWorkspaces, openPreview, previewDevtools, revertPlan, runBrowserFlow,
  runHttpProbes, runScan, saveSkillBody, seedTestContainer, startTestContainer, stopTestContainer, upgradePackages,
} from "@/lib/tauri";
import type { ContainerInfo, Finding, PackageAudit, Plan, Project, ScanSummary, Skill, Workspace } from "@/lib/types";

const TABS = ["Overview", "Scan", "Execution Plan", "Browser", "Packages", "Docker"] as const;
const DOCKER_KINDS: [string, number][] = [
  ["postgres", 5432], ["mysql", 3306], ["mariadb", 3306], ["mongo", 27017],
  ["redis", 6379], ["valkey", 6379], ["nginx", 80], ["caddy", 2019],
];

function verdictColor(v: string) {
  return v === "pass" ? "text-emerald-300" : v === "fail" ? "text-danger" : v === "unknown" ? "text-warn" : "text-slate-400";
}

function ProjectInner() {
  const params = useSearchParams();
  const projectId = params.get("id") ?? "";
  const [tab, setTab] = useState<(typeof TABS)[number]>("Overview");
  const [projects, setProjects] = useState<Project[]>([]);
  const [skills, setSkills] = useState<Skill[]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [mode, setMode] = useState<"automatic" | "manual">("automatic");
  const [summary, setSummary] = useState<ScanSummary | null>(null);
  const [targetUrl, setTargetUrl] = useState("http://localhost:3000");
  const [probeOut, setProbeOut] = useState("");
  const [busy, setBusy] = useState(false);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [planMsg, setPlanMsg] = useState("");
  const [packages, setPackages] = useState<PackageAudit[]>([]);
  const [dockerKind, setDockerKind] = useState("postgres");
  const [dockerVersion, setDockerVersion] = useState("latest");
  const [containers, setContainers] = useState<ContainerInfo[]>([]);
  const [dockerMsg, setDockerMsg] = useState("");
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [selectedWs, setSelectedWs] = useState("");
  const [newWsName, setNewWsName] = useState("");
  const [wsMsg, setWsMsg] = useState("");
  const [skillTitle, setSkillTitle] = useState("");
  const [skillCategory, setSkillCategory] = useState("custom");
  const [skillSeverity, setSkillSeverity] = useState("medium");
  const [skillPrompt, setSkillPrompt] = useState("");
  const [skillPass, setSkillPass] = useState("");
  const [skillFail, setSkillFail] = useState("");
  const [skillMsg, setSkillMsg] = useState("");
  const [editSlug, setEditSlug] = useState("");
  const [editBody, setEditBody] = useState("");
  const [editPrompt, setEditPrompt] = useState("");
  const [editPass, setEditPass] = useState("");
  const [editFail, setEditFail] = useState("");
  const [seedTable, setSeedTable] = useState("users");
  const [seedRows, setSeedRows] = useState(1000);
  const [gitInfo, setGitInfo] = useState<{ is_repo: boolean; branch: string | null; dirty_count: number; ahead: number; behind: number; has_upstream: boolean; remote_url: string | null } | null>(null);
  const [commitMsg, setCommitMsg] = useState("");
  const [gitMsg, setGitMsg] = useState("");
  const [gitBusy, setGitBusy] = useState(false);

  useEffect(() => {
    listProjects().then(setProjects).catch(() => {});
    listSkills().then((s) => { setSkills(s); setSelected(new Set(s.map((x) => x.slug))); }).catch(() => {});
    listWorkspaces().then((ws) => { setWorkspaces(ws); if (ws[0]) setSelectedWs(ws[0].id); }).catch(() => {});
  }, []);

  async function doCreateWorkspace() {
    if (!newWsName.trim()) return;
    try {
      const id = await createWorkspace(newWsName.trim());
      setWorkspaces((w) => [...w, { id, name: newWsName.trim() }]);
      setSelectedWs(id);
      setWsMsg(`Workspace created.`);
      setNewWsName("");
    } catch (e) { setWsMsg(e instanceof Error ? e.message : String(e)); }
  }

  function currentProjectId() {
    return projectId || projects[0]?.id || "";
  }

  async function refreshGitStatus() {
    const pid = currentProjectId();
    if (!pid) return;
    try { setGitInfo(await gitStatus(pid)); }
    catch (e) { setGitMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doGitAction(action: "commit" | "push" | "pull" | "sync") {
    const pid = currentProjectId();
    if (!pid) { setGitMsg("Add/open a project first."); return; }
    if (action === "commit" && !commitMsg.trim()) { setGitMsg("Write a commit message first."); return; }
    setGitBusy(true); setGitMsg("Running git…");
    try {
      const out = action === "commit" ? await gitCommit(pid, commitMsg.trim())
        : action === "push" ? await gitPush(pid)
        : action === "pull" ? await gitPull(pid)
        : await gitSync(pid);
      setGitMsg(out || "Done.");
      if (action === "commit") setCommitMsg("");
      await refreshGitStatus();
    } catch (e) {
      setGitMsg(e instanceof Error ? e.message : String(e));
    } finally { setGitBusy(false); }
  }

  async function doCreateSkill() {
    try {
      const slug = await createCustomSkill({
        title: skillTitle, category: skillCategory, severity: skillSeverity,
        llmPrompt: skillPrompt, passCriteria: skillPass, failCriteria: skillFail,
      });
      setSkillMsg(`Custom skill created: ${slug}. It now appears in Manual mode.`);
      const s = await listSkills();
      setSkills(s);
      setSelected(new Set(s.map((x) => x.slug)));
    } catch (e) { setSkillMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doLoadSkillForEdit(slug: string) {
    setEditSlug(slug);
    try {
      const s = await getSkill(slug) as unknown as { llm_prompt: string; pass_criteria: string; fail_criteria: string; body: string };
      setEditPrompt(s.llm_prompt); setEditPass(s.pass_criteria); setEditFail(s.fail_criteria); setEditBody(s.body);
      setSkillMsg("");
    } catch (e) { setSkillMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doSaveSkillEdit() {
    try {
      const meta = skills.find((x) => x.slug === editSlug);
      const indent = (t: string) => t.split("\n").map((l) => `  ${l}`).join("\n");
      const full = `---\nslug: ${editSlug}\ntitle: ${meta?.title ?? editSlug}\ncategory: ${meta?.category ?? "custom"}\nseverity_default: ${meta?.severity_default ?? "medium"}\napplies_when: always\ndeterministic_checks: []\nllm_prompt: |\n${indent(editPrompt)}\npass_criteria: |\n${indent(editPass)}\nfail_criteria: |\n${indent(editFail)}\n---\n\n${editBody}\n`;
      await saveSkillBody(editSlug, full);
      setSkillMsg(`Skill ${editSlug} saved (your copy overrides the builtin).`);
    } catch (e) { setSkillMsg(e instanceof Error ? e.message : String(e)); }
  }

  useEffect(() => {
    if (tab === "Docker") refreshContainers();
    if (tab === "Overview") refreshGitStatus();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab, projectId]);

  useEffect(() => {
    if (projects.length > 0 && tab === "Overview") refreshGitStatus();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [projects]);

  async function refreshContainers() {
    try { setContainers(await listContainers()); }
    catch (e) { setDockerMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doStartContainer() {
    setDockerMsg("Starting container (pulling image if needed)…");
    try {
      const pid = projectId || projects[0]?.id || "demo";
      const port = DOCKER_KINDS.find(([k]) => k === dockerKind)?.[1] ?? 0;
      const c = await startTestContainer(pid, dockerKind, dockerVersion, port);
      setDockerMsg(`Started ${c.name} (${c.image}) on ${c.ports.join(", ")}`);
      await refreshContainers();
    } catch (e) {
      setDockerMsg(e instanceof Error ? e.message : String(e));
    }
  }

  async function doStopContainer(id: string) {
    try {
      await stopTestContainer(id);
      setDockerMsg("Container stopped.");
      await refreshContainers();
    } catch (e) {
      setDockerMsg(e instanceof Error ? e.message : String(e));
    }
  }

  async function doScan() {
    setBusy(true);
    try {
      const pid = projectId || projects[0]?.id || "demo";
      setSummary(await runScan(pid, mode, mode === "manual" ? [...selected] : undefined));
    } catch (e) {
      setSummary({
        found: 0, fixed: 0, action_required: [e instanceof Error ? e.message : String(e)],
        findings: [], tree_hash: "",
      });
    } finally { setBusy(false); }
  }

  async function doGeneratePlan() {
    setPlanMsg("Generating plan… (AI provider if configured, otherwise deterministic fixes)");
    try {
      const pid = projectId || projects[0]?.id || "demo";
      const p = (await generatePlan(pid)) as unknown as Plan;
      setPlan(p);
      setPlanMsg(`Plan ${p.id} — ${p.steps.length} step(s). Review the diffs, then Apply.`);
    } catch (e) {
      setPlanMsg(e instanceof Error ? e.message : String(e));
    }
  }

  async function doApplyPlan() {
    if (!plan) return;
    try {
      const p = (await applyPlan(plan.id)) as unknown as Plan;
      setPlan(p);
      setPlanMsg("Applied. Run Re-Scan & Re-Test in Overview to verify the findings flipped.");
    } catch (e) { setPlanMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doRevertPlan() {
    if (!plan) return;
    try {
      const p = (await revertPlan(plan.id)) as unknown as Plan;
      setPlan(p);
      setPlanMsg("Reverted from stored backups.");
    } catch (e) { setPlanMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doAuditPackages() {
    try {
      const pid = projectId || projects[0]?.id || "demo";
      setPackages(await auditPackages(pid));
    } catch (e) {
      setPlanMsg(e instanceof Error ? e.message : String(e));
    }
  }

  async function doUpgradePackages() {
    try {
      const pid = projectId || projects[0]?.id || "demo";
      const code = await upgradePackages(pid);
      setPlanMsg(`Upgrade command finished with exit code ${code}. Re-auditing…`);
      await doAuditPackages();
    } catch (e) { setPlanMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function runProbes() {
    setProbeOut("Running HTTP/browser probes…");
    try {
      const r = await runHttpProbes(targetUrl);
      setProbeOut(JSON.stringify(r, null, 2));
    } catch (e) {
      setProbeOut(`error: ${e instanceof Error ? e.message : e}\n(in a plain browser, run the desktop app or use the MCP get_project_files tool)`);
    }
  }

  const findings: Finding[] = summary?.findings ?? [];

  return (
    <div>
      <h1 className="text-2xl font-bold">Project</h1>
      <p className="text-sm text-slate-400">Workspaces & local projects · Rescan loop until every pillar is green.</p>

      <section className="mt-4 rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-bold">Workspaces &amp; Projects</h2>
        <p className="mt-1 text-sm text-slate-500">
          Create a workspace, select it, then add local project folders to it. Projects below belong to the selected workspace.
        </p>
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <label className="text-sm text-slate-600">Workspace:
            <select value={selectedWs} onChange={(e) => setSelectedWs(e.target.value)} className="ml-2 rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm">
              <option value="">(default — created on first add)</option>
              {workspaces.map((w) => <option key={w.id} value={w.id}>{w.name}</option>)}
            </select>
          </label>
          <input value={newWsName} onChange={(e) => setNewWsName(e.target.value)} placeholder="New workspace name" className="rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm" />
          <button onClick={doCreateWorkspace} className="rounded-md bg-accent px-3 py-1.5 text-sm font-semibold text-ink">Create workspace</button>
          {selectedWs && (
            <button onClick={async () => {
              if (!confirm("Delete this workspace and its project registrations? Project files on disk are NOT deleted.")) return;
              try {
                await deleteWorkspace(selectedWs);
                setWorkspaces((ws) => ws.filter((w) => w.id !== selectedWs));
                setSelectedWs("");
                listProjects().then(setProjects).catch(() => {});
                setWsMsg("Workspace deleted.");
              } catch (e) { setWsMsg(e instanceof Error ? e.message : String(e)); }
            }} className="rounded-md border border-red-200 bg-white px-3 py-1.5 text-sm text-red-600">Delete workspace</button>
          )}
          {wsMsg && <span className="text-xs text-slate-500">{wsMsg}</span>}
        </div>
        <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-slate-100 pt-3">
          {projects.filter((p) => !selectedWs || p.workspace_id === selectedWs).map((p) => (
            <a key={p.id} href={`/project?id=${p.id}`} className="rounded-md bg-slate-100 px-3 py-1.5 text-sm hover:bg-slate-200">{p.name}</a>
          ))}
          {projects.filter((p) => !selectedWs || p.workspace_id === selectedWs).length === 0 && (
            <span className="text-sm text-slate-400">No projects in this workspace yet — add one:</span>
          )}
          <AddProjectButton workspaceId={selectedWs || "default"} onDone={() => listProjects().then(setProjects).catch(() => {})} />
        </div>
      </section>

      <div className="mt-5 flex gap-2 border-b border-white/10">
        {TABS.map((t) => (
          <button key={t} onClick={() => setTab(t)}
            className={`px-3 py-2 text-sm ${tab === t ? "text-accent border-b-2 border-accent" : "text-slate-300"}`}>{t}</button>
        ))}
      </div>

      {tab === "Overview" && (
        <div className="mt-4">
          {summary ? (
            <div className="grid grid-cols-3 gap-3">
              <div className="rounded-lg bg-panel p-4"><div className="text-3xl font-bold text-danger">{summary.found}</div><div className="text-sm text-slate-400">Found (fail)</div></div>
              <div className="rounded-lg bg-panel p-4"><div className="text-3xl font-bold text-emerald-300">{summary.fixed}</div><div className="text-sm text-slate-400">Fixed this iteration</div></div>
              <div className="rounded-lg bg-panel p-4"><div className="text-3xl font-bold text-warn">{summary.action_required.length}</div><div className="text-sm text-slate-400">Action required by you</div></div>
              {summary.action_required.map((a) => <p key={a} className="col-span-3 text-sm text-warn">⚠️ {a}</p>)}
            </div>
          ) : <p className="text-slate-400">Run a scan to populate the executive summary.</p>}
          <button onClick={doScan} disabled={busy} className="mt-4 rounded-md bg-accent px-4 py-2 font-semibold text-ink disabled:opacity-40">
            {busy ? "Scanning…" : "Re-Scan & Re-Test"}
          </button>

          <section className="mt-6 max-w-2xl rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
            <div className="flex items-center justify-between">
              <h3 className="font-bold">GitHub sync</h3>
              <button onClick={refreshGitStatus} className="rounded-md border border-slate-200 bg-white px-2 py-1 text-xs">Refresh status</button>
            </div>
            {gitInfo === null && <p className="mt-2 text-sm text-slate-400">Loading git status…</p>}
            {gitInfo && !gitInfo.is_repo && (
              <p className="mt-2 text-sm text-slate-500">This project is not a git repository. Initialize one or import it from GitHub in Settings.</p>
            )}
            {gitInfo?.is_repo && (
              <p className="mt-2 text-sm text-slate-600">
                <strong>{gitInfo.branch ?? "(detached)"}</strong> · {gitInfo.dirty_count} uncommitted change(s) · ahead {gitInfo.ahead} / behind {gitInfo.behind}
                {gitInfo.remote_url ? <> · <span className="text-slate-400">{gitInfo.remote_url}</span></> : <> · <span className="text-warn">no origin remote</span></>}
              </p>
            )}
            <div className="mt-3 flex flex-wrap items-center gap-2">
              <input value={commitMsg} onChange={(e) => setCommitMsg(e.target.value)} placeholder="Commit message" className="min-w-[220px] flex-1 rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm" />
              <button disabled={gitBusy || !gitInfo?.is_repo} onClick={() => doGitAction("commit")} className="rounded-md bg-accent px-3 py-1.5 text-sm font-semibold text-ink disabled:opacity-40">Commit</button>
              <button disabled={gitBusy || !gitInfo?.is_repo} onClick={() => doGitAction("push")} className="rounded-md bg-black px-3 py-1.5 text-sm font-semibold text-white disabled:opacity-40">Push</button>
              <button disabled={gitBusy || !gitInfo?.is_repo} onClick={() => doGitAction("pull")} className="rounded-md bg-white px-3 py-1.5 text-sm border border-slate-300 disabled:opacity-40">Pull</button>
              <button disabled={gitBusy || !gitInfo?.is_repo} onClick={() => doGitAction("sync")} className="rounded-md bg-white px-3 py-1.5 text-sm border border-slate-300 disabled:opacity-40">Sync (pull + push)</button>
            </div>
            <p className="mt-2 text-[11px] text-slate-400">Push/pull use the GitHub token from Settings when the remote is HTTPS. Connect it there first.</p>
            {gitMsg && <p className="mt-2 text-sm text-slate-600">{gitMsg}</p>}
          </section>
        </div>
      )}

      {tab === "Scan" && (
        <div className="mt-4">
          <div className="flex items-center gap-3">
            <select value={mode} onChange={(e) => setMode(e.target.value as "automatic" | "manual")} className="rounded-md bg-black/40 border border-white/10 px-2 py-1.5 text-sm">
              <option value="automatic">Automatic — all 25 skills</option>
              <option value="manual">Manual — selected subset</option>
            </select>
            <button onClick={doScan} disabled={busy} className="rounded-md bg-accent px-4 py-2 font-semibold text-ink disabled:opacity-40">{busy ? "Scanning…" : "Run Scan"}</button>
          </div>
          {mode === "manual" && (
            <div className="mt-3 grid gap-1">
              {skills.map((s) => (
                <label key={s.slug} className="flex items-center gap-2 text-sm">
                  <input type="checkbox" checked={selected.has(s.slug)} onChange={(e) => {
                    const next = new Set(selected);
                    if (e.target.checked) next.add(s.slug); else next.delete(s.slug);
                    setSelected(next);
                  }} />
                  <span className="font-medium">{s.slug}</span> {s.title}
                </label>
              ))}
              {skills.length === 0 && <p className="text-slate-500 text-sm">No skills loaded (desktop build loads /skills/*.md).</p>}
            </div>
          )}
          <div className="mt-4 rounded-lg border border-slate-200 bg-white p-3 shadow-sm">
            <h3 className="font-semibold text-sm">Custom skills</h3>
            <p className="text-xs text-slate-500 mt-1">Create your own audit questions (saved in your user skills folder, merged over the builtins) or edit an existing skill — saving creates your override copy.</p>
            <div className="mt-2 grid gap-2">
              <div className="flex flex-wrap gap-2">
                <input value={skillTitle} onChange={(e) => setSkillTitle(e.target.value)} placeholder="Skill title*" className="rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
                <input value={skillCategory} onChange={(e) => setSkillCategory(e.target.value)} placeholder="Category" className="w-36 rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
                <select value={skillSeverity} onChange={(e) => setSkillSeverity(e.target.value)} className="rounded-md border border-slate-300 px-2 py-1.5 text-sm">
                  <option>critical</option><option>high</option><option>medium</option><option>low</option>
                </select>
              </div>
              <textarea value={skillPrompt} onChange={(e) => setSkillPrompt(e.target.value)} rows={2} placeholder="Audit prompt (what to check)…" className="rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
              <div className="flex flex-wrap gap-2">
                <textarea value={skillPass} onChange={(e) => setSkillPass(e.target.value)} rows={2} placeholder="Pass criteria…" className="flex-1 rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
                <textarea value={skillFail} onChange={(e) => setSkillFail(e.target.value)} rows={2} placeholder="Fail criteria…" className="flex-1 rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
              </div>
              <button onClick={doCreateSkill} className="w-fit rounded-md bg-accent px-3 py-1.5 text-sm font-semibold text-ink">Create custom skill</button>
              <div className="flex flex-wrap items-center gap-2 border-t border-slate-100 pt-2">
                <span className="text-sm text-slate-500">Edit:</span>
                <select value={editSlug} onChange={(e) => doLoadSkillForEdit(e.target.value)} className="rounded-md border border-slate-300 px-2 py-1.5 text-sm">
                  <option value="">Select a skill…</option>
                  {skills.map((s) => <option key={s.slug} value={s.slug}>{s.slug}</option>)}
                </select>
              </div>
              {editSlug && (
                <div className="grid gap-2">
                  <textarea value={editPrompt} onChange={(e) => setEditPrompt(e.target.value)} rows={2} placeholder="LLM prompt" className="rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
                  <div className="flex flex-wrap gap-2">
                    <textarea value={editPass} onChange={(e) => setEditPass(e.target.value)} rows={2} placeholder="Pass criteria" className="flex-1 rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
                    <textarea value={editFail} onChange={(e) => setEditFail(e.target.value)} rows={2} placeholder="Fail criteria" className="flex-1 rounded-md border border-slate-300 px-2 py-1.5 text-sm" />
                  </div>
                  <textarea value={editBody} onChange={(e) => setEditBody(e.target.value)} rows={4} placeholder="Skill body (markdown)…" className="rounded-md border border-slate-300 px-2 py-1.5 text-sm font-mono" />
                  <button onClick={doSaveSkillEdit} className="w-fit rounded-md bg-white/10 border border-slate-200 px-3 py-1.5 text-sm">Save my copy of this skill</button>
                </div>
              )}
              {skillMsg && <p className="text-xs text-slate-500">{skillMsg}</p>}
            </div>
          </div>
          <div className="mt-4 grid gap-2">
            {findings.map((f) => (
              <div key={f.skill_slug} className="rounded-lg border border-white/10 bg-panel p-3">
                <div className="flex justify-between"><strong>{f.title}</strong><span className={verdictColor(f.verdict)}>{f.verdict}</span></div>
                {f.evidence.map((e, i) => <div key={i} className="text-xs text-slate-400">{e.path}:{e.line ?? ""} — {e.probe} · {e.detail}</div>)}
              </div>
            ))}
            {!summary && <p className="text-slate-500">No scan yet.</p>}
          </div>
        </div>
      )}

      {tab === "Execution Plan" && (
        <div className="mt-4 text-sm text-slate-300">
          <p>Repairs are proposed as an ordered plan with unified diffs. Nothing is written until you click
          <strong> Apply</strong>; applying writes only sanitized project-relative paths, stores backups, and records a git ref so it can be reverted.
          With an AI provider configured (Settings), the agent proposes full-file fixes; otherwise deterministic safe fixes are generated (secrets → env vars, wildcard CORS, cookie flags, credential logging).</p>
          <div className="mt-3 flex flex-wrap gap-2">
            <button onClick={doGeneratePlan} className="rounded-md bg-accent px-4 py-2 font-semibold text-ink">Generate Plan from Latest Scan</button>
            <button onClick={() => getLatestPlan(projectId || projects[0]?.id || "demo").then((p) => setPlan(p as Plan | null)).catch(() => {})} className="rounded-md bg-white/10 px-3 py-2">Load Latest Plan</button>
            <button onClick={doApplyPlan} disabled={!plan || plan.status === "applied"} className="rounded-md bg-emerald-500/20 px-3 py-2 disabled:opacity-40">Apply Plan</button>
            <button onClick={doRevertPlan} disabled={!plan || plan.status !== "applied"} className="rounded-md bg-danger/20 px-3 py-2 disabled:opacity-40">Revert</button>
          </div>
          {planMsg && <p className="mt-3 text-slate-300">{planMsg}</p>}
          {plan && (
            <div className="mt-4 grid gap-3">
              <p className="text-xs text-slate-500">Plan {plan.id} · status {plan.status} · scan {plan.scan_run_id}</p>
              {plan.steps.map((s) => (
                <div key={s.id} className="rounded-lg border border-white/10 bg-panel p-3">
                  <div className="flex justify-between"><strong>{s.title}</strong><span className="text-xs">{s.status}</span></div>
                  <p className="mt-1 text-xs text-slate-400">{s.rationale}</p>
                  <pre className="mt-2 max-h-72 overflow-auto rounded bg-black/60 p-2 text-[11px] leading-relaxed text-slate-100">{s.diff_text}</pre>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {tab === "Browser" && (
        <div className="mt-4">
          <p className="text-sm text-slate-300">
            Embedded preview: the desktop build shows your localhost app in a child WebView (native DevTools where the
            platform WebView supports it). Automated checks drive external Chrome over CDP — cookie flags, headers,
            XSS reflection, leaked keys, console errors.
          </p>
          <div className="mt-3 flex gap-2">
            <input value={targetUrl} onChange={(e) => setTargetUrl(e.target.value)} className="flex-1 rounded-md bg-black/40 border border-white/10 px-3 py-2 text-sm" />
            <button onClick={runProbes} className="rounded-md bg-accent px-4 py-2 font-semibold text-ink">Run Browser/HTTP Probes</button>
            <button onClick={async () => {
              setProbeOut("Launching automated Chrome (CDP)…");
              try {
                const pid = projectId || projects[0]?.id || "demo";
                const r = await runBrowserFlow(pid, targetUrl);
                setProbeOut(JSON.stringify(r, null, 2));
              } catch (e) {
                setProbeOut(`CDP flow error: ${e instanceof Error ? e.message : e}`);
              }
            }} className="rounded-md bg-white/10 px-3 py-2 border border-slate-200">Run automated CDP flow</button>
          </div>
          <div className="mt-3 flex gap-2">
            <button onClick={() => openPreview(targetUrl).catch((e) => setProbeOut(`preview: ${e instanceof Error ? e.message : e}`))} className="rounded-md bg-white/10 px-3 py-1.5 text-sm">Open Preview Window</button>
            <button onClick={() => previewDevtools().catch((e) => setProbeOut(`devtools: ${e instanceof Error ? e.message : e}`))} className="rounded-md bg-white/10 px-3 py-1.5 text-sm">Open Native DevTools</button>
          </div>
          <div className="mt-3 h-80 rounded-lg border border-dashed border-white/20 bg-black/30 p-4 text-sm text-slate-500">
            The preview opens as a native Tauri WebView window over <code>{targetUrl}</code> (WKWebView / WebView2 / WebKitGTK per OS).
            Automated CDP probes below drive external Chrome — they never attach to the embedded WebView.
          </div>
          {probeOut && <pre className="mt-3 max-h-80 overflow-auto rounded-md bg-black/60 p-3 text-xs text-emerald-200">{probeOut}</pre>}
        </div>
      )}

      {tab === "Packages" && (
        <div className="mt-4 text-sm text-slate-300">
          <p>Installed vs latest from npm/PyPI/Go/crates.io registries, with OSV CVE flags.
          “Upgrade” runs the allowlisted update command in the project dir (streamed to System log), then re-audits.</p>
          <div className="mt-3 flex gap-2">
            <button onClick={doAuditPackages} className="rounded-md bg-accent px-4 py-2 font-semibold text-ink">Audit Packages (registries + OSV)</button>
            <button onClick={doUpgradePackages} className="rounded-md bg-white/10 px-3 py-2">Upgrade with Agent</button>
          </div>
          {planMsg && <p className="mt-2">{planMsg}</p>}
          <div className="mt-3 grid gap-1">
            {packages.map((p) => (
              <div key={`${p.ecosystem}:${p.name}`} className="flex items-center gap-3 rounded-md border border-white/10 bg-panel px-3 py-2 text-sm">
                <span className="w-16 text-xs text-slate-400">{p.ecosystem}</span>
                <span className="flex-1">{p.name}</span>
                <span>{p.installed}{p.latest ? ` → ${p.latest}` : ""}</span>
                {p.outdated && <span className="text-warn">outdated</span>}
                {p.cves.length > 0 && <span className="text-danger">CVEs: {p.cves.join(", ")}</span>}
                {!p.outdated && p.cves.length === 0 && <span className="text-emerald-300">ok</span>}
              </div>
            ))}
            {packages.length === 0 && <p className="text-slate-500">No audit yet — click Audit.</p>}
          </div>
        </div>
      )}

      {tab === "Docker" && (
        <div className="mt-4 text-sm text-slate-300">
          <p>Local test environments managed by MeerkatGuard (labelled containers, loopback ports only).
          Pick a service and exact version, then Start. Databases get test credentials <code>meerkat_test</code> by default.</p>
          <div className="mt-3 flex flex-wrap items-end gap-2">
            <label>Service
              <select value={dockerKind} onChange={(e) => setDockerKind(e.target.value)} className="ml-2 rounded-md bg-black/40 border border-white/10 px-2 py-1.5">
                {DOCKER_KINDS.map(([k]) => <option key={k} value={k}>{k}</option>)}
              </select>
            </label>
            <label>Version
              <input value={dockerVersion} onChange={(e) => setDockerVersion(e.target.value)} placeholder="latest" className="ml-2 w-28 rounded-md bg-black/40 border border-white/10 px-2 py-1.5" />
            </label>
            <button onClick={doStartContainer} className="rounded-md bg-accent px-4 py-2 font-semibold text-ink">Start container</button>
            <button onClick={refreshContainers} className="rounded-md bg-white/10 px-3 py-2">Refresh list</button>
          </div>
          {dockerMsg && <p className="mt-2">{dockerMsg}</p>}
          <div className="mt-3 grid gap-1">
            {containers.map((c) => (
              <div key={c.id} className="flex items-center gap-3 rounded-md border border-white/10 bg-panel px-3 py-2">
                <span>{c.managed_by_meerkat ? "🛡" : "•"}</span>
                <span className="flex-1">{c.name} <span className="text-slate-400">({c.image})</span></span>
                <span className="text-xs text-slate-400">{c.state} {c.ports.join(" ")}</span>
                {c.managed_by_meerkat && (c.image.startsWith("postgres") || c.image.startsWith("mysql") || c.image.startsWith("mariadb")) && (
                  <span className="flex items-center gap-1">
                    <input value={seedTable} onChange={(e) => setSeedTable(e.target.value)} className="w-24 rounded-md bg-black/40 border border-white/10 px-2 py-1 text-xs" placeholder="table" />
                    <input type="number" value={seedRows} onChange={(e) => setSeedRows(Number(e.target.value))} className="w-20 rounded-md bg-black/40 border border-white/10 px-2 py-1 text-xs" placeholder="rows" />
                    <button onClick={async () => {
                      try {
                        const kind = c.image.startsWith("postgres") ? "postgres" : c.image.startsWith("mariadb") ? "mariadb" : "mysql";
                        const out = await seedTestContainer(projectId || projects[0]?.id || "demo", c.id, kind, seedTable, "id,email,name", seedRows);
                        setDockerMsg(`Seeded: ${out.slice(0, 200)}`);
                      } catch (e) { setDockerMsg(e instanceof Error ? e.message : String(e)); }
                    }} className="rounded-md bg-white/10 px-2 py-1 text-xs">Seed</button>
                  </span>
                )}
                {c.managed_by_meerkat && (
                  <button onClick={() => doStopContainer(c.id)} className="rounded-md bg-white/10 px-2 py-1 text-xs">Stop</button>
                )}
              </div>
            ))}
            {containers.length === 0 && <p className="text-slate-500">No containers found (is Docker running? see System Requirements).</p>}
          </div>
        </div>
      )}
    </div>
  );
}

function AddProjectButton({ workspaceId, onDone }: { workspaceId: string; onDone: () => void }) {
  const [path, setPath] = useState("");
  const [err, setErr] = useState("");
  async function browse() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const picked = await open({ directory: true, multiple: false, title: "Select project folder" });
      if (typeof picked === "string" && picked) setPath(picked);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  }
  return (
    <form className="flex flex-wrap items-center gap-2" onSubmit={async (e) => { e.preventDefault(); try { await addProject(workspaceId, path); setPath(""); onDone(); } catch (err2) { setErr(err2 instanceof Error ? err2.message : String(err2)); } }}>
      <input value={path} onChange={(e) => setPath(e.target.value)} placeholder="C:\\path\\to\\project" className="rounded-md bg-black/40 border border-slate-300 px-2 py-1.5 text-sm" />
      <button type="button" onClick={browse} className="rounded-md bg-black px-3 py-1.5 text-sm font-semibold text-white">Browse…</button>
      <button className="rounded-md bg-accent px-3 py-1.5 text-sm font-semibold text-ink">Add project folder</button>
      {err && <span className="text-xs text-red-600">{err}</span>}
    </form>
  );
}

export default function ProjectPage() {
  return (
    <Suspense fallback={<p className="text-slate-400">Loading project…</p>}>
      <ProjectInner />
    </Suspense>
  );
}
