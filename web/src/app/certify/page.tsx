"use client";
import { useState } from "react";
import { evaluateCertification } from "@/lib/tauri";
import type { Pillars } from "@/lib/types";

const NAMES: [keyof Pillars, string][] = [
  ["skills_security", "Skills Security"],
  ["packages_fresh", "Up-to-Date Packages"],
  ["browser_tests", "Functional + Browser/DevTools Tests"],
  ["load_performance", "Large-Scale Traffic Performance"],
  ["resilience", "Resilience"],
];

export default function CertifyPage() {
  const [pillars, setPillars] = useState<Pillars | null>(null);
  const [report, setReport] = useState("");
  const [reportJson, setReportJson] = useState("");
  const [error, setError] = useState("");

  async function evaluate() {
    setError("");
    try {
      const r = await evaluateCertification("demo");
      setPillars(r.pillars);
      setReport(r.report_md);
      setReportJson(r.report_json);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Certification unavailable — run scan, browser tests, and a load test first.");
    }
  }

  const ready = pillars && Object.values(pillars).every(Boolean);

  return (
    <div>
      <h1 className="text-2xl font-bold">“Ready for Real Production” Certification</h1>
      <p className="mt-1 text-sm text-slate-400">
        All five pillars must be green on the <em>current</em> code tree. Any code change invalidates the badge
        until you re-scan — the report records the exact tree hash it evaluated.
      </p>
      <button onClick={evaluate} className="mt-4 rounded-md bg-accent px-4 py-2 font-semibold text-ink">Evaluate Certification</button>
      {error && <p className="mt-3 text-sm text-danger">{error}</p>}
      {pillars && (
        <div className="mt-4 grid gap-2">
          {NAMES.map(([k, label]) => (
            <div key={k} className="flex items-center gap-2 rounded-lg border border-white/10 bg-panel p-3">
              <span>{pillars[k] ? "🟢" : "🔴"}</span> {label}
            </div>
          ))}
          {ready ? (
            <div className="rounded-lg border border-emerald-400/40 bg-emerald-400/10 p-4 font-semibold">
              🏆 This app is ready for real production
              <div className="mt-2 flex gap-2">
                <a className="rounded-md bg-white/10 px-3 py-1.5 text-sm" href={`data:text/markdown;charset=utf-8,${encodeURIComponent(report)}`} download="meerkatguard-certification.md">Download Markdown report</a>
                <a className="rounded-md bg-white/10 px-3 py-1.5 text-sm" href={`data:application/json;charset=utf-8,${encodeURIComponent(reportJson)}`} download="meerkatguard-certification.json">Download JSON report</a>
              </div>
            </div>
          ) : (
            <p className="text-sm text-warn">Not ready yet — red pillars above block certification.</p>
          )}
        </div>
      )}
    </div>
  );
}
