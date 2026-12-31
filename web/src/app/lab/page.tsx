"use client";
import { useEffect, useState } from "react";
import { listContainers, listProjects, runLoadTest, sendBottleneckToPlan } from "@/lib/tauri";
import type { LoadBucket, LoadResult } from "@/lib/types";

const PATTERNS = [
  { id: "smoke", label: "Smoke Test" },
  { id: "sustained", label: "Sustained Load Test" },
  { id: "viral_spike", label: "Viral Spike Test" },
  { id: "soak", label: "Soak (Endurance) Test" },
];

export default function LabPage() {
  const [pattern, setPattern] = useState("smoke");
  const [vus, setVus] = useState(10);
  const [duration, setDuration] = useState(30);
  const [target, setTarget] = useState("http://localhost:3000/");
  const [chaos, setChaos] = useState(false);
  const [result, setResult] = useState<LoadResult | null>(null);
  const [buckets, setBuckets] = useState<LoadBucket[]>([]);
  const [busy, setBusy] = useState(false);
  const [bottleneckMsg, setBottleneckMsg] = useState("");
  const [managedContainers, setManagedContainers] = useState<{ id: string; name: string }[]>([]);
  const [selectedContainers, setSelectedContainers] = useState<string[]>([]);

  useEffect(() => {
    listContainers().then((cs) => {
      const managed = cs.filter((c) => c.managed_by_meerkat).map((c) => ({ id: c.id, name: c.name }));
      setManagedContainers(managed);
      setSelectedContainers(managed.map((c) => c.id));
    }).catch(() => {});
  }, []);

  async function start() {
    setBusy(true); setBuckets([]); setResult(null);
    try {
      const r = await runLoadTest(
        { pattern, virtual_users: vus, duration_secs: duration, target_url: target, chaos, container_ids: selectedContainers },
        (b) => setBuckets((prev) => [...prev.slice(-60), b as LoadBucket]),
      );
      setResult(r);
    } catch (e) {
      setResult(null);
      alert(e instanceof Error ? e.message : "Load test failed (is the desktop backend running and the target reachable?)");
    } finally { setBusy(false); }
  }

  const last = buckets[buckets.length - 1];

  return (
    <div>
      <h1 className="text-2xl font-bold">Traffic, Stress & Resilience Lab</h1>
      <p className="mt-1 text-sm text-slate-400">
        Targets are loopback / Docker test environments by default. Non-local targets require explicit host-name
        confirmation (never load-test servers you do not own). Virtual users are capped by a machine-derived limit shown in the result.
      </p>

      <div className="mt-4 grid max-w-2xl gap-3 rounded-lg border border-white/10 bg-panel p-4">
        <label className="text-sm">Pattern
          <select value={pattern} onChange={(e) => setPattern(e.target.value)} className="mt-1 w-full rounded-md bg-black/40 border border-white/10 px-2 py-2">
            {PATTERNS.map((p) => <option key={p.id} value={p.id}>{p.label}</option>)}
          </select>
        </label>
        <label className="text-sm">Concurrent visitors: {vus}
          <input type="range" min={1} max={2000} value={vus} onChange={(e) => setVus(Number(e.target.value))} className="w-full" />
          <input type="number" min={1} value={vus} onChange={(e) => setVus(Number(e.target.value))} className="mt-1 w-full rounded-md bg-black/40 border border-white/10 px-2 py-1.5" />
        </label>
        <label className="text-sm">Duration (seconds)
          <input type="number" min={1} value={duration} onChange={(e) => setDuration(Number(e.target.value))} className="mt-1 w-full rounded-md bg-black/40 border border-white/10 px-2 py-1.5" />
        </label>
        <label className="text-sm">Target URL
          <input value={target} onChange={(e) => setTarget(e.target.value)} className="mt-1 w-full rounded-md bg-black/40 border border-white/10 px-2 py-1.5" />
        </label>
        <label className="flex items-center gap-2 text-sm">
          <input type="checkbox" checked={chaos} onChange={(e) => setChaos(e.target.checked)} />
          Chaos Check (inject latency/failures into the test environment)
        </label>
        {managedContainers.length > 0 && (
          <div className="text-sm">
            <span className="text-slate-400">Container metrics (CPU/RAM sampled live):</span>
            <div className="mt-1 flex flex-wrap gap-2">
              {managedContainers.map((c) => (
                <label key={c.id} className="flex items-center gap-1 rounded bg-slate-100 px-2 py-1 text-xs">
                  <input type="checkbox" checked={selectedContainers.includes(c.id)} onChange={(e) => {
                    setSelectedContainers((prev) => e.target.checked ? [...prev, c.id] : prev.filter((x) => x !== c.id));
                  }} />
                  {c.name}
                </label>
              ))}
            </div>
          </div>
        )}
        <button onClick={start} disabled={busy} className="rounded-md bg-accent px-4 py-2 font-semibold text-ink disabled:opacity-40">
          {busy ? "Running…" : "Start Load Test"}
        </button>
      </div>

      {last && (
        <div className="mt-4 grid grid-cols-4 gap-3 text-center">
          <div className="rounded-lg bg-panel p-3"><div className="text-xl font-bold">{last.rps.toFixed(1)}</div><div className="text-xs text-slate-400">RPS</div></div>
          <div className="rounded-lg bg-panel p-3"><div className="text-xl font-bold">{last.p95_ms.toFixed(0)} ms</div><div className="text-xs text-slate-400">p95 latency</div></div>
          <div className="rounded-lg bg-panel p-3"><div className="text-xl font-bold">{last.p99_ms.toFixed(0)} ms</div><div className="text-xs text-slate-400">p99 latency</div></div>
          <div className="rounded-lg bg-panel p-3"><div className="text-xl font-bold">{(last.err_rate * 100).toFixed(1)}%</div><div className="text-xs text-slate-400">error rate</div></div>
        </div>
      )}

      {result && (
        <div className="mt-4 rounded-lg border border-white/10 bg-panel p-4 text-sm">
          <p>Completed: {result.total_requests} requests · {result.errors} errors · effective VUs {result.effective_virtual_users}
          {result.aborted_early ? " · aborted early (error-rate guard)" : ""}</p>
          <p className="mt-1 text-slate-400">p50 {result.p50_ms.toFixed(0)} ms · p95 {result.p95_ms.toFixed(0)} ms · p99 {result.p99_ms.toFixed(0)} ms</p>
          {result.buckets.length > 0 && (
            <p className="mt-1 text-slate-400">
              Containers (last bucket): CPU {result.buckets[result.buckets.length - 1].cpu_pct.toFixed(1)}% ·
              RAM {(result.buckets[result.buckets.length - 1].mem_bytes / 1048576).toFixed(0)} MB
            </p>
          )}
          <button
            onClick={async () => {
              try {
                const projects = await listProjects();
                const pid = projects[0]?.id;
                if (!pid) { setBottleneckMsg("No project found — add one in Project & Scan first."); return; }
                const summary = `Load test ${result.total_requests} req against ${target}: p95 ${result.p95_ms.toFixed(0)} ms, p99 ${result.p99_ms.toFixed(0)} ms, error rate ${(result.error_rate * 100).toFixed(1)}%, effective VUs ${result.effective_virtual_users}, pattern ${pattern}. Investigate pooling/timeouts/slow queries accordingly.`;
                const planId = await sendBottleneckToPlan(pid, summary);
                setBottleneckMsg(`Bottleneck sent to Execution Plan ${planId} — review it in Project & Scan → Execution Plan.`);
              } catch (e) {
                setBottleneckMsg(e instanceof Error ? e.message : String(e));
              }
            }}
            className="mt-3 rounded-md bg-white/10 px-3 py-1.5">Send bottleneck to Execution Plan</button>
          {bottleneckMsg && <p className="mt-2">{bottleneckMsg}</p>}
        </div>
      )}
    </div>
  );
}
