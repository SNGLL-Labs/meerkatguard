"use client";
import { useState } from "react";
import {
  checkAppUpdate, githubPushFix, githubSaveToken, pinLock, saveAiProvider,
} from "@/lib/tauri";

export default function SettingsPage() {
  const [provider, setProvider] = useState("openrouter");
  const [baseUrl, setBaseUrl] = useState("https://openrouter.ai/api/v1");
  const [model, setModel] = useState("openai/gpt-4o-mini");
  const [key, setKey] = useState("");
  const [msg, setMsg] = useState("");
  const [ghToken, setGhToken] = useState("");
  const [ownerRepo, setOwnerRepo] = useState("snglllabs/meerkatguard");
  const [baseBranch, setBaseBranch] = useState("main");
  const [projectId, setProjectId] = useState("");
  const [planId, setPlanId] = useState("");
  const [updateMsg, setUpdateMsg] = useState("");

  async function saveProvider() {
    try {
      await saveAiProvider(provider, baseUrl, model, key);
      setKey("");
      setMsg(`Saved ${provider}/${model}. Key stored in the OS keychain (never in SQLite plaintext).`);
    } catch (e) {
      setMsg(e instanceof Error ? e.message : String(e));
    }
  }

  async function saveGhToken() {
    try {
      await githubSaveToken(ghToken);
      setGhToken("");
      setMsg("GitHub token saved in the OS keychain.");
    } catch (e) {
      setMsg(e instanceof Error ? e.message : String(e));
    }
  }

  async function pushFix() {
    try {
      const r = await githubPushFix(projectId, planId, ownerRepo, baseBranch);
      setMsg(`Pushed branch ${r.branch} — PR: ${r.pr_url}`);
    } catch (e) {
      setMsg(e instanceof Error ? e.message : String(e));
    }
  }

  async function checkUpdate() {
    setUpdateMsg("Checking GitHub Releases via the signed updater…");
    try {
      const r = await checkAppUpdate();
      setUpdateMsg(r.available ? `Update ${r.version} downloaded and installed — restart MeerkatGuard.` : "MeerkatGuard is up to date.");
    } catch (e) {
      setUpdateMsg(e instanceof Error ? e.message : String(e));
    }
  }

  return (
    <div className="max-w-2xl">
      <div className="flex items-center gap-3">
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/logo.png" alt="MeerkatGuard" className="h-14 w-14" />
        <div>
          <h1 className="text-2xl font-bold leading-tight">MeerkatGuard — Settings</h1>
          <p className="text-sm text-slate-400">Todas las configuraciones de la app en un solo lugar.</p>
        </div>
      </div>
      {msg && <p className="mt-3 rounded-md bg-white/5 border border-white/10 p-3 text-sm">{msg}</p>}

      <section className="mt-5 rounded-lg border border-slate-200 bg-white p-4 text-sm shadow-sm">
        <h2 className="font-semibold">Appearance</h2>
        <p className="mt-1 text-slate-500">
          Tema: <strong>Claro</strong> (por defecto en MeerkatGuard). El menú lateral se puede colapsar con el botón
          « de abajo a la izquierda (queda guardado), y el agente se abre/cierra desde el botón flotante inferior derecho.
        </p>
      </section>

      <section className="mt-4 rounded-lg border border-slate-200 bg-white p-4 text-sm shadow-sm">
        <h2 className="font-semibold">MCP Server (para agentes externos)</h2>
        <p className="mt-1 text-slate-500">
          El binario <code>meerkat-mcp</code> expone tus scans/hallazgos por Model Context Protocol (stdio).
          Ejemplo de configuración para un cliente MCP:
        </p>
        <pre className="mt-2 overflow-auto rounded bg-slate-900 p-3 text-[11px] leading-relaxed text-slate-100">{`{
  "mcpServers": {
    "meerkatguard": {
      "command": "meerkat-mcp",
      "env": {
        "MEERKATGUARD_DB": "<app-data>/meerkatguard.db",
        "MEERKATGUARD_PROJECT": "/ruta/a/tu/proyecto"
      }
    }
  }
}`}</pre>
        <p className="mt-2 text-slate-500">Ver detalle completo en <code>docs/MCP.md</code> del repo.</p>
      </section>

      <section className="mt-5 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-semibold">AI provider (OpenAI-compatible)</h2>
        <p className="mt-1 text-sm text-slate-400">Keys go to the OS keychain only. Used for plan generation; deterministic fixes always available without a key.</p>
        <div className="mt-3 grid gap-2">
          <select value={provider} onChange={(e) => { setProvider(e.target.value); setBaseUrl(e.target.value === "openrouter" ? "https://openrouter.ai/api/v1" : e.target.value === "deepseek" ? "https://api.deepseek.com/v1" : "https://api.openai.com/v1"); }} className="rounded-md bg-black/40 border border-white/10 px-2 py-2 text-sm">
            <option value="openrouter">OpenRouter (free models available)</option>
            <option value="deepseek">DeepSeek</option>
            <option value="openai">OpenAI</option>
          </select>
          <input value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} placeholder="Base URL" className="rounded-md bg-black/40 border border-white/10 px-2 py-2 text-sm" />
          <input value={model} onChange={(e) => setModel(e.target.value)} placeholder="Model id" className="rounded-md bg-black/40 border border-white/10 px-2 py-2 text-sm" />
          <input type="password" value={key} onChange={(e) => setKey(e.target.value)} placeholder="API key" className="rounded-md bg-black/40 border border-white/10 px-2 py-2 text-sm" />
          <button onClick={saveProvider} className="rounded-md bg-accent px-4 py-2 font-semibold text-ink">Save provider key</button>
        </div>
      </section>

      <section className="mt-4 rounded-lg border border-white/10 bg-panel p-4 text-sm">
        <h2 className="font-semibold">GitHub integration</h2>
        <p className="mt-1 text-slate-400">Fine-grained PAT with Contents + Pull requests read/write. Stored in the keychain. Push sends the approved plan files to a new branch and opens a PR — never automatic.</p>
        <div className="mt-3 grid gap-2">
          <input type="password" value={ghToken} onChange={(e) => setGhToken(e.target.value)} placeholder="GitHub token" className="rounded-md bg-black/40 border border-white/10 px-2 py-2" />
          <button onClick={saveGhToken} className="rounded-md bg-white/10 px-3 py-1.5 w-fit">Save GitHub token</button>
          <input value={ownerRepo} onChange={(e) => setOwnerRepo(e.target.value)} placeholder="owner/repo" className="rounded-md bg-black/40 border border-white/10 px-2 py-2" />
          <div className="flex gap-2">
            <input value={baseBranch} onChange={(e) => setBaseBranch(e.target.value)} placeholder="base branch" className="flex-1 rounded-md bg-black/40 border border-white/10 px-2 py-2" />
            <input value={projectId} onChange={(e) => setProjectId(e.target.value)} placeholder="project id" className="flex-1 rounded-md bg-black/40 border border-white/10 px-2 py-2" />
            <input value={planId} onChange={(e) => setPlanId(e.target.value)} placeholder="plan id" className="flex-1 rounded-md bg-black/40 border border-white/10 px-2 py-2" />
          </div>
          <button onClick={pushFix} className="rounded-md bg-accent px-4 py-2 font-semibold text-ink w-fit">Push fix branch + PR</button>
        </div>
      </section>

      <section className="mt-4 rounded-lg border border-white/10 bg-panel p-4 text-sm">
        <h2 className="font-semibold">PIN security</h2>
        <p className="mt-1 text-slate-400">Auto-lock wipes the in-memory unlock key after 15 minutes of inactivity.</p>
        <button onClick={() => { pinLock(); location.href = "/lock"; }} className="mt-3 rounded-md bg-white/10 px-3 py-1.5">Lock now</button>
      </section>

      <section className="mt-4 rounded-lg border border-white/10 bg-panel p-4 text-sm">
        <h2 className="font-semibold">MeerkatGuard updates</h2>
        <p className="mt-1 text-slate-400">Signed Tauri updater checking GitHub Releases (SNGLL-Labs/meerkatguard).</p>
        <button onClick={checkUpdate} className="mt-3 rounded-md bg-white/10 px-3 py-1.5">Check for updates</button>
        {updateMsg && <p className="mt-2 text-slate-300">{updateMsg}</p>}
      </section>

      <section className="mt-4 flex items-center gap-3 rounded-lg border border-slate-200 bg-white p-4 text-sm shadow-sm">
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/logo.png" alt="MeerkatGuard" className="h-12 w-12" />
        <div>
          <p className="font-semibold">About MeerkatGuard v0.1.0</p>
          <p className="text-slate-500">
            Auditor local de seguridad y escalabilidad — todo corre en tu máquina (SQLite local, Docker/CDP locales).
            Repo: <code>SNGLL-Labs/meerkatguard</code>.
          </p>
        </div>
      </section>
    </div>
  );
}
