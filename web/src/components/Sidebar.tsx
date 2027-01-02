"use client";
import { useEffect, useState } from "react";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import {
  addProject, createWorkspace, deleteWorkspace, listProjects, listWorkspaces, pickProjectFolder,
} from "@/lib/tauri";
import type { Project, Workspace } from "@/lib/types";

const NAV = [
  { href: "/project", label: "Project & Scan", icon: "◎" },
  { href: "/skills", label: "Skills", icon: "✦" },
  { href: "/github", label: "GitHub", icon: "GH" },
  { href: "/docker", label: "Docker Environments", icon: "🐳" },
  { href: "/lab", label: "Traffic & Stress Lab", icon: "▲" },
  { href: "/certify", label: "Certification", icon: "★" },
  { href: "/history", label: "History", icon: "◷" },
  { href: "/guide", label: "Guide", icon: "?" },
  { href: "/system", label: "System Requirements", icon: "⚙" },
  { href: "/settings", label: "Settings", icon: "⚒" },
];

export default function Sidebar() {
  const path = usePathname();
  const router = useRouter();
  const [collapsed, setCollapsed] = useState(false);
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [selectedWs, setSelectedWs] = useState("");
  const [newWsName, setNewWsName] = useState("");
  const [projects, setProjects] = useState<Project[]>([]);
  const [wsMsg, setWsMsg] = useState("");

  useEffect(() => {
    try { setCollapsed(localStorage.getItem("mg-sidebar-collapsed") === "1"); } catch { /* private mode */ }
    try { setSelectedWs(localStorage.getItem("mg-selected-workspace") ?? ""); } catch { /* ignore */ }
    listWorkspaces().then(setWorkspaces).catch(() => {});
    listProjects().then(setProjects).catch(() => {});
  }, []);

  function selectWs(id: string) {
    setSelectedWs(id);
    try { localStorage.setItem("mg-selected-workspace", id); } catch { /* ignore */ }
  }

  function toggle() {
    setCollapsed((c) => {
      const next = !c;
      try { localStorage.setItem("mg-sidebar-collapsed", next ? "1" : "0"); } catch { /* ignore */ }
      return next;
    });
  }

  async function doCreateWorkspace() {
    if (!newWsName.trim()) return;
    try {
      const id = await createWorkspace(newWsName.trim());
      setWorkspaces((ws) => [...ws, { id, name: newWsName.trim() }]);
      selectWs(id);
      setNewWsName("");
      setWsMsg("Workspace created.");
    } catch (e) { setWsMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doDeleteWorkspace() {
    if (!selectedWs) return;
    if (!confirm("Delete this workspace and its project registrations? Project files on disk are NOT deleted.")) return;
    try {
      await deleteWorkspace(selectedWs);
      setWorkspaces((ws) => ws.filter((w) => w.id !== selectedWs));
      selectWs("");
      setProjects(await listProjects());
      setWsMsg("Workspace deleted.");
    } catch (e) { setWsMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function doAddProject() {
    try {
      const picked = await pickProjectFolder();
      if (!picked) return;
      const pid = await addProject(selectedWs || "default", picked);
      setProjects(await listProjects());
      router.push(`/project?id=${pid}`);
    } catch (e) { setWsMsg(e instanceof Error ? e.message : String(e)); }
  }

  const visibleProjects = selectedWs ? projects.filter((p) => p.workspace_id === selectedWs) : projects;

  return (
    <aside className={`shrink-0 border-r border-slate-200 bg-white p-3 flex flex-col gap-1 transition-all ${collapsed ? "w-16" : "w-64"}`}>
      <div className={`mb-3 flex items-center gap-2 ${collapsed ? "justify-center" : ""}`}>
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/logo.png" alt="MeerkatGuard" className={collapsed ? "h-9 w-9" : "h-10 w-10"} />
        {!collapsed && (
          <div>
            <div className="text-lg font-bold tracking-tight text-slate-900">MeerkatGuard</div>
            <div className="text-[11px] leading-tight text-slate-400">Local audit · harden · certify</div>
          </div>
        )}
      </div>

      {!collapsed && (
        <section className="mb-3 rounded-lg border border-slate-200 bg-slate-50 p-2">
          <div className="text-[11px] font-bold uppercase tracking-wide text-slate-500">Workspaces</div>
          <div className="mt-1 flex items-center gap-1">
            <select
              value={selectedWs}
              onChange={(e) => selectWs(e.target.value)}
              title="Active workspace"
              className="min-w-0 flex-1 rounded-md border border-slate-300 bg-white px-1.5 py-1 text-xs"
            >
              <option value="">All workspaces</option>
              {workspaces.map((w) => <option key={w.id} value={w.id}>{w.name}</option>)}
            </select>
            {selectedWs && (
              <button onClick={doDeleteWorkspace} title="Delete selected workspace" className="rounded-md border border-red-200 bg-white px-1.5 py-1 text-xs text-red-600">✕</button>
            )}
          </div>
          <div className="mt-1.5 flex gap-1">
            <input
              value={newWsName}
              onChange={(e) => setNewWsName(e.target.value)}
              onKeyDown={(e) => { if (e.key === "Enter") doCreateWorkspace(); }}
              placeholder="New workspace…"
              className="min-w-0 flex-1 rounded-md border border-slate-300 bg-white px-1.5 py-1 text-xs"
            />
            <button onClick={doCreateWorkspace} title="Create workspace" className="rounded-md bg-[#FF6A00] px-2 py-1 text-xs font-bold text-white">+</button>
          </div>
          <div className="mt-2 text-[11px] font-bold uppercase tracking-wide text-slate-500">Projects</div>
          <div className="mt-1 grid max-h-44 gap-0.5 overflow-y-auto">
            {visibleProjects.map((p) => (
              <Link
                key={p.id}
                href={`/project?id=${p.id}`}
                title={p.root_path}
                className={`truncate rounded-md px-2 py-1 text-xs hover:bg-slate-200 ${path === "/project" && typeof window !== "undefined" && window.location.search.includes(p.id) ? "bg-orange-50 font-semibold text-[#FF6A00]" : "text-slate-700"}`}
              >
                {p.name}
              </Link>
            ))}
            {visibleProjects.length === 0 && <span className="px-1 text-[11px] text-slate-400">No projects here yet.</span>}
          </div>
          <button onClick={doAddProject} className="mt-2 w-full rounded-md bg-black px-2 py-1.5 text-xs font-semibold text-white hover:bg-neutral-800">
            + Add project folder…
          </button>
          {wsMsg && <p className="mt-1 text-[11px] text-slate-500">{wsMsg}</p>}
        </section>
      )}

      {NAV.map((item) => (
        <Link
          key={item.href}
          href={item.href}
          title={collapsed ? item.label : undefined}
          className={`flex items-center gap-2 rounded-md px-3 py-2 text-sm hover:bg-slate-100 ${
            path === item.href ? "bg-orange-50 font-semibold text-[#FF6A00]" : "text-slate-700"
          } ${collapsed ? "justify-center px-1" : ""}`}
        >
          {item.icon === "GH" ? (
            <span className="flex h-5 w-5 items-center justify-center rounded border border-current text-[9px] font-bold" aria-hidden>GH</span>
          ) : (
            <span aria-hidden>{item.icon}</span>
          )}
          {!collapsed && <span>{item.label}</span>}
        </Link>
      ))}
      <div className="mt-auto">
        {!collapsed && (
          <p className="px-2 text-[11px] text-slate-400">Tests run locally against loopback / Docker only.</p>
        )}
        <button
          onClick={toggle}
          title={collapsed ? "Expand menu" : "Collapse menu"}
          className="mt-2 w-full rounded-md border border-slate-200 px-3 py-1.5 text-sm text-slate-600 hover:bg-slate-100"
        >
          {collapsed ? "»" : "« Collapse"}
        </button>
      </div>
    </aside>
  );
}
