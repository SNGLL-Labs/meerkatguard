"use client";
import { useEffect, useState } from "react";
import {
  dockerPauseContainer, dockerPing, dockerRemoveContainer, dockerResumeContainer,
  dockerStartExisting, dockerUpdateContainer, listContainers, listProjects, seedTestContainer,
  startService, startTestContainer, stopTestContainer,
} from "@/lib/tauri";
import type { ContainerInfo, Project } from "@/lib/types";

const SERVICES: [string, number, string[]][] = [
  ["postgres", 5432, ["18", "17", "16", "15", "14"]],
  ["mysql", 3306, ["9.1", "8.4", "8.0"]],
  ["mariadb", 3306, ["11.4", "11", "10.11"]],
  ["mongo", 27017, ["8", "7", "6"]],
  ["redis", 6379, ["8", "7.4", "7.2"]],
  ["valkey", 6379, ["8", "7.2"]],
  ["nginx", 80, ["1.27", "1.26", "1.25"]],
  ["caddy", 2019, ["2"]],
];
const DB_KINDS = ["postgres", "mysql", "mariadb"];

export default function DockerPage() {
  const [runtime, setRuntime] = useState<string>("");
  const [projects, setProjects] = useState<Project[]>([]);
  const [containers, setContainers] = useState<ContainerInfo[]>([]);
  const [msg, setMsg] = useState("");
  const [busyId, setBusyId] = useState("");
  // install form
  const [projectId, setProjectId] = useState("");
  const [kind, setKind] = useState("postgres");
  const [version, setVersion] = useState("16");
  const [hostPort, setHostPort] = useState(5432);
  // seed form (shared row inputs)
  const [seedTable, setSeedTable] = useState("users");
  const [seedRows, setSeedRows] = useState(1000);

  const suggestions = SERVICES.find(([k]) => k === kind)?.[2] ?? [];

  async function refreshRuntime() {
    try { setRuntime(`running — Docker ${await dockerPing()}`); }
    catch (e) { setRuntime(`not running (${e instanceof Error ? e.message : e})`); }
  }
  async function refreshContainers() {
    try { setContainers(await listContainers()); }
    catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }
  useEffect(() => {
    refreshRuntime();
    refreshContainers();
    listProjects().then((ps) => { setProjects(ps); if (ps[0]) setProjectId(ps[0].id); }).catch(() => {});
  }, []);

  async function act(id: string, label: string, fn: () => Promise<unknown>) {
    setBusyId(id); setMsg(`${label}…`);
    try {
      await fn();
      setMsg(`${label} — done.`);
      await refreshContainers();
      await refreshRuntime();
    } catch (e) {
      setMsg(e instanceof Error ? e.message : String(e));
    } finally { setBusyId(""); }
  }

  async function doInstall() {
    if (!projectId) { setMsg("Select a project first (add one from the sidebar Projects section)."); return; }
    setMsg(`Installing ${kind}:${version} on port ${hostPort} (pulling image)…`);
    try {
      const c = await startTestContainer(projectId, kind, version.trim() || "latest", hostPort);
      setMsg(`Started ${c.name} (${c.image}) on ${c.ports.join(", ")}.`);
      await refreshContainers();
    } catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }

  const managed = containers.filter((c) => c.managed_by_meerkat);
  const unmanaged = containers.filter((c) => !c.managed_by_meerkat);

  return (
    <div className="mx-auto max-w-4xl">
      <h1 className="text-2xl font-bold">Docker Environments</h1>
      <p className="mt-1 text-sm text-slate-500">
        Your complete local test-lab suite: install the database or server <strong>version you choose</strong>,
        then pause, resume, stop, start, update or delete it. Only MeerkatGuard-managed containers are touched — never production data.
      </p>
      {msg && <p className="mt-3 rounded-md border border-slate-200 bg-white p-3 text-sm">{msg}</p>}

      <section className="mt-5 rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="font-bold">Container engine</h2>
          <span className="text-sm text-slate-500">Docker: {runtime || "checking…"}</span>
          <span className="ml-auto flex gap-2">
            <button onClick={() => { refreshRuntime(); refreshContainers(); }} className="rounded-md border border-slate-200 bg-white px-3 py-1.5 text-sm">Refresh</button>
            <button onClick={async () => {
              try { setMsg(await startService("docker")); setTimeout(refreshRuntime, 2000); }
              catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
            }} className="rounded-md bg-black px-3 py-1.5 text-sm font-semibold text-white">Start Docker service</button>
          </span>
        </div>
      </section>

      <section className="mt-4 rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-bold">Install a service (pick the version you want)</h2>
        <div className="mt-3 flex flex-wrap items-end gap-2">
          <label className="text-sm text-slate-600">Project:
            <select value={projectId} onChange={(e) => setProjectId(e.target.value)} className="ml-2 rounded-md border border-slate-300 bg-white px-2 py-2 text-sm">
              <option value="">Select a project…</option>
              {projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
            </select>
          </label>
          <label className="text-sm text-slate-600">Service:
            <select value={kind} onChange={(e) => {
              setKind(e.target.value);
              setHostPort(SERVICES.find(([k]) => k === e.target.value)?.[1] ?? 8080);
              setVersion(SERVICES.find(([k]) => k === e.target.value)?.[2][0] ?? "latest");
            }} className="ml-2 rounded-md border border-slate-300 bg-white px-2 py-2 text-sm">
              {SERVICES.map(([k, port]) => <option key={k} value={k}>{k} (default port {port})</option>)}
            </select>
          </label>
          <label className="text-sm text-slate-600">Version:
            <input value={version} onChange={(e) => setVersion(e.target.value)} list="version-suggestions" placeholder="latest" className="ml-2 w-28 rounded-md border border-slate-300 bg-white px-2 py-2 text-sm" />
            <datalist id="version-suggestions">
              {suggestions.map((v) => <option key={v} value={v} />)}
              <option value="latest" />
            </datalist>
          </label>
          <label className="text-sm text-slate-600">Host port:
            <input type="number" value={hostPort} onChange={(e) => setHostPort(Number(e.target.value))} className="ml-2 w-24 rounded-md border border-slate-300 bg-white px-2 py-2 text-sm" />
          </label>
          <button onClick={doInstall} className="rounded-md bg-[#FF6A00] px-4 py-2 font-semibold text-white">Install &amp; start</button>
        </div>
        <p className="mt-2 text-xs text-slate-400">
          Databases start with test credentials <code>meerkat_test</code> on loopback only.
          Suggestions are a starting point — type any exact tag the registry publishes.
        </p>
        <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-slate-100 pt-3">
          <span className="text-xs font-semibold uppercase tracking-wide text-slate-400">Seed a running database:</span>
          <input value={seedTable} onChange={(e) => setSeedTable(e.target.value)} placeholder="table (id,email,name)" className="w-36 rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm" />
          <input type="number" value={seedRows} onChange={(e) => setSeedRows(Number(e.target.value))} className="w-24 rounded-md border border-slate-300 bg-white px-2 py-1.5 text-sm" />
          <span className="text-xs text-slate-400">rows — use the Seed button on a running PostgreSQL/MySQL/MariaDB container below.</span>
        </div>
      </section>

      <section className="mt-4 rounded-xl border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-bold">Managed containers ({managed.length})</h2>
        <div className="mt-3 grid gap-2">
          {managed.map((c) => {
            const isDb = DB_KINDS.some((k) => c.image.startsWith(k));
            return (
              <div key={c.id} className="flex flex-wrap items-center gap-2 rounded-lg border border-slate-200 px-3 py-2">
                <span>🐳</span>
                <span className="font-semibold">{c.name}</span>
                <span className="text-sm text-slate-500">{c.image}</span>
                <span className={`rounded-full px-2 py-0.5 text-[10px] font-bold uppercase ${c.state === "running" ? "bg-emerald-100 text-emerald-700" : c.state === "paused" ? "bg-amber-100 text-amber-700" : "bg-slate-100 text-slate-500"}`}>{c.state}</span>
                <span className="text-xs text-slate-400">{c.ports.join(" ")}</span>
                <span className="ml-auto flex flex-wrap gap-1">
                  {c.state === "running" && <button disabled={busyId === c.id} onClick={() => act(c.id, "Pausing", () => dockerPauseContainer(c.id))} className="rounded-md border border-slate-300 bg-white px-2 py-1 text-xs">Pause</button>}
                  {c.state === "paused" && <button disabled={busyId === c.id} onClick={() => act(c.id, "Resuming", () => dockerResumeContainer(c.id))} className="rounded-md bg-black px-2 py-1 text-xs font-semibold text-white">Resume</button>}
                  {c.state === "running" && <button disabled={busyId === c.id} onClick={() => act(c.id, "Stopping", () => stopTestContainer(c.id))} className="rounded-md border border-slate-300 bg-white px-2 py-1 text-xs">Stop</button>}
                  {c.state !== "running" && c.state !== "paused" && <button disabled={busyId === c.id} onClick={() => act(c.id, "Starting", () => dockerStartExisting(c.id))} className="rounded-md bg-black px-2 py-1 text-xs font-semibold text-white">Start</button>}
                  <button disabled={busyId === c.id} onClick={() => act(c.id, "Updating (pull + recreate)", () => dockerUpdateContainer(c.id))} className="rounded-md border border-slate-300 bg-white px-2 py-1 text-xs">Update</button>
                  {isDb && c.state === "running" && (
                    <button disabled={busyId === c.id} onClick={() => act(c.id, "Seeding", () => seedTestContainer(projectId || "", c.id, DB_KINDS.find((k) => c.image.startsWith(k)) ?? "postgres", seedTable, "id,email,name", seedRows))} className="rounded-md border border-slate-300 bg-white px-2 py-1 text-xs">Seed</button>
                  )}
                  <button disabled={busyId === c.id} onClick={async () => {
                    if (!confirm(`Delete container ${c.name}? This removes the container (test data inside it is lost).`)) return;
                    await act(c.id, "Deleting", () => dockerRemoveContainer(c.id));
                  }} className="rounded-md border border-red-200 bg-white px-2 py-1 text-xs text-red-600">Delete</button>
                </span>
              </div>
            );
          })}
          {managed.length === 0 && <p className="text-sm text-slate-400">No MeerkatGuard containers yet — install one above.</p>}
        </div>
        {unmanaged.length > 0 && (
          <>
            <h3 className="mt-4 text-sm font-semibold text-slate-500">Other containers on this Docker (read-only)</h3>
            <div className="mt-2 grid gap-1">
              {unmanaged.map((c) => (
                <div key={c.id} className="flex items-center gap-2 px-2 py-1 text-xs text-slate-400">
                  <span>{c.name}</span><span>{c.image}</span><span className="uppercase">{c.state}</span>
                </div>
              ))}
            </div>
          </>
        )}
      </section>
    </div>
  );
}
