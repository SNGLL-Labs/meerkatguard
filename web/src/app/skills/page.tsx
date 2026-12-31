"use client";
import { useEffect, useMemo, useState } from "react";
import {
  createCustomSkill, deleteCustomSkill, getSkill, listSkills, saveSkillBody, setSkillEnabled,
} from "@/lib/tauri";
import type { Skill } from "@/lib/types";

const SEV_CLS: Record<string, string> = {
  critical: "bg-red-100 text-red-700",
  high: "bg-orange-100 text-orange-700",
  medium: "bg-amber-100 text-amber-700",
  low: "bg-slate-100 text-slate-600",
};
const SRC_CLS: Record<string, string> = {
  builtin: "bg-slate-100 text-slate-600",
  custom: "bg-[#FF6A00] text-white",
  override: "bg-amber-100 text-amber-700",
};

interface SkillDetail {
  slug: string; title: string; category: string; severity_default: string;
  deterministic_checks: string[]; llm_prompt: string; pass_criteria: string;
  fail_criteria: string; body: string;
}

export default function SkillsPage() {
  const [skills, setSkills] = useState<Skill[]>([]);
  const [search, setSearch] = useState("");
  const [msg, setMsg] = useState("");
  const [editing, setEditing] = useState<SkillDetail | null>(null);
  // create form
  const [title, setTitle] = useState("");
  const [category, setCategory] = useState("custom");
  const [severity, setSeverity] = useState("medium");
  const [prompt, setPrompt] = useState("");
  const [passC, setPassC] = useState("");
  const [failC, setFailC] = useState("");

  async function refresh() {
    try { setSkills(await listSkills()); }
    catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }
  useEffect(() => { refresh(); }, []);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return q ? skills.filter((s) => `${s.slug} ${s.title} ${s.category}`.toLowerCase().includes(q)) : skills;
  }, [skills, search]);
  const enabledCount = skills.filter((s) => s.enabled).length;

  async function toggle(s: Skill) {
    const next = !s.enabled;
    setSkills((prev) => prev.map((x) => x.slug === s.slug ? { ...x, enabled: next } : x));
    try { await setSkillEnabled(s.slug, next); }
    catch (e) {
      setSkills((prev) => prev.map((x) => x.slug === s.slug ? { ...x, enabled: s.enabled } : x));
      setMsg(e instanceof Error ? e.message : String(e));
    }
  }

  async function openEdit(slug: string) {
    try {
      setEditing(await getSkill(slug) as unknown as SkillDetail);
      setMsg("");
    } catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function saveEdit() {
    if (!editing) return;
    try {
      const indent = (t: string) => t.split("\n").map((l) => `  ${l}`).join("\n");
      const checks = editing.deterministic_checks.length
        ? `\ndeterministic_checks:\n${editing.deterministic_checks.map((c) => `  - ${c}`).join("\n")}`
        : "";
      const full = `---\nslug: ${editing.slug}\ntitle: ${editing.title}\ncategory: ${editing.category}\nseverity_default: ${editing.severity_default}\napplies_when: always${checks}\nllm_prompt: |\n${indent(editing.llm_prompt)}\npass_criteria: |\n${indent(editing.pass_criteria)}\nfail_criteria: |\n${indent(editing.fail_criteria)}\n---\n\n${editing.body}\n`;
      await saveSkillBody(editing.slug, full);
      setMsg(`Saved ${editing.slug} (your copy overrides the builtin).`);
      await refresh();
    } catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doCreate() {
    try {
      const slug = await createCustomSkill({ title, category, severity, llmPrompt: prompt, passCriteria: passC, failCriteria: failC });
      setMsg(`Custom skill created: ${slug}.`);
      setTitle(""); setPrompt(""); setPassC(""); setFailC("");
      await refresh();
    } catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doDelete(s: Skill) {
    if (!confirm(`Delete ${s.slug}? ${s.source === "override" ? "This restores the builtin version." : "This removes your custom skill."}`)) return;
    try { await deleteCustomSkill(s.slug); setMsg(`Deleted ${s.slug}.`); await refresh(); }
    catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }

  const inputCls = "rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm";

  return (
    <div className="mx-auto max-w-4xl">
      <h1 className="text-2xl font-bold">Skills Area</h1>
      <p className="mt-1 text-sm text-slate-500">
        Your audit rules, loaded automatically from <code>skills/*.md</code> (YAML frontmatter + prompt + pass/fail criteria).
        Toggle a skill off and it never runs — in Automatic or Manual scans. Edit creates your override copy;
        delete removes a custom skill (or restores the builtin when you delete an override).
      </p>
      <p className="mt-2 text-sm">
        <strong>{enabledCount}</strong> of <strong>{skills.length}</strong> skills enabled
        <span className="text-slate-400"> · {skills.filter((s) => s.source === "custom").length} custom · {skills.filter((s) => s.source === "override").length} overridden</span>
      </p>
      {msg && <p className="mt-3 rounded-md border border-slate-200 bg-white p-3 text-sm">{msg}</p>}

      <div className="mt-4 flex flex-wrap items-center gap-2">
        <input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search skills (name, category)…" className="min-w-[260px] flex-1 rounded-md border border-slate-300 bg-white px-3 py-2 text-sm" />
        <button onClick={refresh} className="rounded-md border border-slate-200 bg-white px-3 py-2 text-sm">Refresh</button>
      </div>

      <div className="mt-3 grid gap-2">
        {filtered.map((s) => (
          <div key={s.slug} className={`flex flex-wrap items-center gap-2 rounded-lg border bg-white px-3 py-2 shadow-sm ${s.enabled ? "border-slate-200" : "border-slate-200 opacity-60"}`}>
            <label className="flex items-center gap-2" title={s.enabled ? "Disable skill" : "Enable skill"}>
              <input type="checkbox" checked={s.enabled} onChange={() => toggle(s)} className="h-4 w-4 accent-[#FF6A00]" />
            </label>
            <span className="font-semibold">{s.slug}</span>
            <span className="flex-1 text-sm text-slate-600">{s.title}</span>
            <span className="rounded-full bg-slate-100 px-2 py-0.5 text-[10px] font-semibold text-slate-600">{s.category}</span>
            <span className={`rounded-full px-2 py-0.5 text-[10px] font-bold ${SEV_CLS[s.severity_default] ?? SEV_CLS.medium}`}>{s.severity_default}</span>
            <span className={`rounded-full px-2 py-0.5 text-[10px] font-bold ${SRC_CLS[s.source] ?? SRC_CLS.builtin}`}>{s.source}</span>
            <button onClick={() => openEdit(s.slug)} className="rounded-md bg-black px-2 py-1 text-xs font-semibold text-white">Edit / view</button>
            {s.source !== "builtin" && (
              <button onClick={() => doDelete(s)} className="rounded-md border border-red-200 bg-white px-2 py-1 text-xs text-red-600">Delete</button>
            )}
          </div>
        ))}
        {filtered.length === 0 && <p className="text-sm text-slate-400">No skills match — clear the search or create one below.</p>}
      </div>

      {editing && (
        <section className="mt-5 rounded-xl border border-orange-200 bg-white p-4 shadow-sm">
          <h2 className="font-bold">Editing: {editing.slug}</h2>
          <p className="mt-1 text-xs text-slate-400">
            Deterministic checks: {editing.deterministic_checks.length ? editing.deterministic_checks.join(", ") : "(none — LLM-evaluated only)"}
          </p>
          <div className="mt-3 grid gap-2">
            <div className="flex flex-wrap gap-2">
              <input value={editing.title} onChange={(e) => setEditing({ ...editing, title: e.target.value })} className={inputCls} placeholder="Title" />
              <input value={editing.category} onChange={(e) => setEditing({ ...editing, category: e.target.value })} className={`${inputCls} w-40`} placeholder="Category" />
              <select value={editing.severity_default} onChange={(e) => setEditing({ ...editing, severity_default: e.target.value })} className={inputCls}>
                <option>critical</option><option>high</option><option>medium</option><option>low</option>
              </select>
            </div>
            <label className="text-xs font-semibold text-slate-500">Audit prompt (LLM)
              <textarea value={editing.llm_prompt} onChange={(e) => setEditing({ ...editing, llm_prompt: e.target.value })} rows={3} className={`${inputCls} mt-1 w-full`} />
            </label>
            <div className="flex flex-wrap gap-2">
              <label className="flex-1 text-xs font-semibold text-slate-500">Pass criteria
                <textarea value={editing.pass_criteria} onChange={(e) => setEditing({ ...editing, pass_criteria: e.target.value })} rows={2} className={`${inputCls} mt-1 w-full`} />
              </label>
              <label className="flex-1 text-xs font-semibold text-slate-500">Fail criteria
                <textarea value={editing.fail_criteria} onChange={(e) => setEditing({ ...editing, fail_criteria: e.target.value })} rows={2} className={`${inputCls} mt-1 w-full`} />
              </label>
            </div>
            <label className="text-xs font-semibold text-slate-500">Body (markdown)
              <textarea value={editing.body} onChange={(e) => setEditing({ ...editing, body: e.target.value })} rows={5} className={`${inputCls} mt-1 w-full font-mono text-xs`} />
            </label>
            <div className="flex gap-2">
              <button onClick={saveEdit} className="rounded-md bg-[#FF6A00] px-4 py-2 text-sm font-semibold text-white">Save my copy</button>
              <button onClick={() => setEditing(null)} className="rounded-md border border-slate-200 bg-white px-3 py-2 text-sm">Close</button>
            </div>
          </div>
        </section>
      )}

      <section className="mt-5 rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-bold">Create a custom skill</h2>
        <p className="mt-1 text-sm text-slate-500">Your own audit question. It joins the list above immediately and runs like any other skill.</p>
        <div className="mt-3 grid gap-2">
          <div className="flex flex-wrap gap-2">
            <input value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Skill title*" className={inputCls} />
            <input value={category} onChange={(e) => setCategory(e.target.value)} placeholder="Category" className={`${inputCls} w-40`} />
            <select value={severity} onChange={(e) => setSeverity(e.target.value)} className={inputCls}>
              <option>critical</option><option>high</option><option>medium</option><option>low</option>
            </select>
          </div>
          <textarea value={prompt} onChange={(e) => setPrompt(e.target.value)} rows={3} placeholder="Audit prompt: what exactly should be checked?…" className={inputCls} />
          <div className="flex flex-wrap gap-2">
            <textarea value={passC} onChange={(e) => setPassC(e.target.value)} rows={2} placeholder="Pass criteria…" className={`${inputCls} flex-1`} />
            <textarea value={failC} onChange={(e) => setFailC(e.target.value)} rows={2} placeholder="Fail criteria…" className={`${inputCls} flex-1`} />
          </div>
          <button onClick={doCreate} className="w-fit rounded-md bg-[#FF6A00] px-4 py-2 text-sm font-semibold text-white">Create skill</button>
        </div>
      </section>
    </div>
  );
}
