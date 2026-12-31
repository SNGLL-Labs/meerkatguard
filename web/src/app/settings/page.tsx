"use client";
import { useEffect, useState } from "react";
import {
  changePin, checkAppUpdate, deleteAiProvider, disablePin, githubSaveToken, listAiProviders,
  pinLock, pinSetup, pinStatus, saveAiProvider, setActiveAiProvider, setAiProviderEnabled,
  type AiProvider,
} from "@/lib/tauri";
import GitHubTokenHelp from "@/components/GitHubTokenHelp";

const PRESET_BASE: Record<string, string> = {
  openrouter: "https://openrouter.ai/api/v1",
  deepseek: "https://api.deepseek.com/v1",
  openai: "https://api.openai.com/v1",
  custom: "",
};
export default function SettingsPage() {
  const [msg, setMsg] = useState("");
  // PIN state
  const [pinConfigured, setPinConfigured] = useState<boolean | null>(null);
  const [oldPin, setOldPin] = useState("");
  const [newPin, setNewPin] = useState("");
  const [confirmPin, setConfirmPin] = useState("");
  // AI providers
  const [providers, setProviders] = useState<AiProvider[]>([]);
  const [editId, setEditId] = useState<string>("");
  const [pLabel, setPLabel] = useState("");
  const [pKind, setPKind] = useState("openrouter");
  const [pBase, setPBase] = useState(PRESET_BASE.openrouter);
  const [pModel, setPModel] = useState("openai/gpt-4o-mini");
  const [pKey, setPKey] = useState("");
  // GitHub (configuration only — management lives in the GitHub menu page)
  const [ghToken, setGhToken] = useState("");
  const [updateMsg, setUpdateMsg] = useState("");

  async function refreshProviders() {
    try { setProviders(await listAiProviders()); }
    catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }
  async function refreshPin() {
    try { setPinConfigured((await pinStatus()).configured); }
    catch { setPinConfigured(false); }
  }
  useEffect(() => { refreshPin(); refreshProviders(); }, []);

  async function saveProvider() {
    try {
      await saveAiProvider({
        id: editId || undefined, label: pLabel, kind: pKind, baseUrl: pBase,
        model: pModel, apiKey: pKey.trim() ? pKey : undefined,
      });
      setPKey(""); setEditId(""); setPLabel("");
      setMsg(`Saved provider ${pLabel || pKind}/${pModel}.`);
      await refreshProviders();
    } catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
  }

  async function saveGhToken() {
    try {
      await githubSaveToken(ghToken);
      setGhToken("");
      setMsg("GitHub token saved in the OS keychain.");
    } catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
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

  const inputCls = "rounded-md bg-black/40 border border-slate-300 px-2 py-2 text-sm";

  return (
    <div className="max-w-2xl">
      <div className="flex items-center gap-3">
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/logo.png" alt="MeerkatGuard" className="h-14 w-14" />
        <div>
          <h1 className="text-2xl font-bold leading-tight">MeerkatGuard — Settings</h1>
          <p className="text-sm text-slate-400">All app configuration in one place.</p>
        </div>
      </div>
      {msg && <p className="mt-3 rounded-md bg-white/5 border border-slate-200 p-3 text-sm">{msg}</p>}

      <section className="mt-5 rounded-lg border border-slate-200 bg-white p-4 text-sm shadow-sm">
        <h2 className="font-semibold">Appearance</h2>
        <p className="mt-1 text-slate-500">
          Theme: <strong>Light</strong> (default in MeerkatGuard). Collapse/expand the sidebar with the « button at the
          bottom left (your choice is saved), and open/close the agent from the floating button at the bottom right.
        </p>
      </section>

      <section className="mt-4 rounded-lg border border-slate-200 bg-white p-4 text-sm shadow-sm">
        <h2 className="font-semibold">MCP Server (for external agents)</h2>
        <p className="mt-1 text-slate-500">
          The <code>meerkat-mcp</code> binary exposes your scans/findings over the Model Context Protocol (stdio).
          Example client configuration:
        </p>
        <pre className="mt-2 overflow-auto rounded bg-slate-900 p-3 text-[11px] leading-relaxed text-slate-100">{`{
  "mcpServers": {
    "meerkatguard": {
      "command": "meerkat-mcp",
      "env": {
        "MEERKATGUARD_DB": "<app-data>/meerkatguard.db",
        "MEERKATGUARD_PROJECT": "/path/to/your/project"
      }
    }
  }
}`}</pre>
        <p className="mt-2 text-slate-500">Full details in <code>docs/MCP.md</code> in the repo.</p>
      </section>

      <section className="mt-5 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
        <h2 className="font-semibold">AI providers</h2>
        <p className="mt-1 text-sm text-slate-400">
          Add as many providers as you need (same kind twice is fine), edit model/key anytime,
          activate the one the agent and plan generator should use, or disable one temporarily.
          Keys live in the OS keychain only — never in SQLite plaintext.
        </p>
        <div className="mt-3 grid gap-2">
          {providers.map((p) => (
            <div key={p.id} className={`flex flex-wrap items-center gap-2 rounded-md border px-3 py-2 text-sm ${p.is_active ? "border-orange-300 bg-orange-50" : "border-slate-200 bg-slate-50"}`}>
              <span className="font-semibold">{p.label || p.kind}</span>
              <span className="text-slate-500">{p.kind} · {p.default_model}</span>
              {p.is_active && <span className="rounded-full bg-[#FF6A00] px-2 py-0.5 text-[10px] font-bold text-white">ACTIVE</span>}
              {!p.enabled && <span className="rounded-full bg-slate-300 px-2 py-0.5 text-[10px] font-bold text-slate-700">DISABLED</span>}
              {!p.has_key && <span className="rounded-full bg-red-100 px-2 py-0.5 text-[10px] font-bold text-red-700">NO KEY</span>}
              <span className="ml-auto flex gap-1">
                {!p.is_active && <button onClick={async () => { await setActiveAiProvider(p.id); refreshProviders(); }} className="rounded bg-black px-2 py-1 text-xs font-semibold text-white">Set active</button>}
                <button onClick={async () => { await setAiProviderEnabled(p.id, !p.enabled); refreshProviders(); }} className="rounded bg-white px-2 py-1 text-xs border border-slate-300">{p.enabled ? "Disable" : "Enable"}</button>
                <button onClick={() => { setEditId(p.id); setPLabel(p.label); setPKind(p.kind); setPBase(p.base_url); setPModel(p.default_model); setPKey(""); }} className="rounded bg-white px-2 py-1 text-xs border border-slate-300">Edit</button>
                <button onClick={async () => { if (confirm(`Delete provider ${p.label || p.kind}? Its key is removed from the keychain.`)) { await deleteAiProvider(p.id); refreshProviders(); } }} className="rounded bg-white px-2 py-1 text-xs border border-red-200 text-red-600">Delete</button>
              </span>
            </div>
          ))}
          {providers.length === 0 && <p className="text-sm text-slate-400">No providers yet — add your first one below.</p>}
        </div>
        <div className="mt-3 grid gap-2 border-t border-slate-100 pt-3">
          <p className="text-sm font-medium">{editId ? "Edit provider" : "Add provider"}</p>
          <input value={pLabel} onChange={(e) => setPLabel(e.target.value)} placeholder="Label (e.g. OpenRouter free, DeepSeek main)" className={inputCls} />
          <select value={pKind} onChange={(e) => { setPKind(e.target.value); setPBase(PRESET_BASE[e.target.value] ?? ""); }} className={inputCls}>
            <option value="openrouter">OpenRouter (free models available)</option>
            <option value="deepseek">DeepSeek</option>
            <option value="openai">OpenAI</option>
            <option value="custom">Custom OpenAI-compatible</option>
          </select>
          <input value={pBase} onChange={(e) => setPBase(e.target.value)} placeholder="Base URL" className={inputCls} />
          <input value={pModel} onChange={(e) => setPModel(e.target.value)} placeholder="Model id" className={inputCls} />
          <input type="password" value={pKey} onChange={(e) => setPKey(e.target.value)} placeholder={editId ? "API key (leave empty to keep current)" : "API key"} className={inputCls} />
          <div className="flex gap-2">
            <button onClick={saveProvider} className="rounded-md bg-accent px-4 py-2 font-semibold text-ink">{editId ? "Save changes" : "Add provider"}</button>
            {editId && <button onClick={() => { setEditId(""); setPLabel(""); setPKey(""); }} className="rounded-md bg-white/10 px-3 py-2 border border-slate-200">Cancel edit</button>}
          </div>
        </div>
      </section>

      <section className="mt-4 rounded-lg border border-slate-200 bg-white p-4 text-sm shadow-sm">
        <h2 className="font-semibold">GitHub connection (configuration)</h2>
        <p className="mt-1 text-slate-400">
          Connect <strong>your own</strong> GitHub account — there is no default account or repository.
          The token is stored in the OS keychain only. Managing repositories, syncing projects
          (commit / push / pull) and pushing fixes lives in the <strong>GitHub</strong> item of the left menu.
        </p>
        <div className="mt-3 grid gap-2">
          <GitHubTokenHelp />
          <input type="password" value={ghToken} onChange={(e) => setGhToken(e.target.value)} placeholder="Paste your GitHub token here" className={inputCls} />
          <button onClick={saveGhToken} className="rounded-md bg-black px-3 py-1.5 w-fit font-semibold text-white">Save GitHub token</button>
        </div>
      </section>

      <section className="mt-4 rounded-lg border border-slate-200 bg-white p-4 text-sm shadow-sm">
        <h2 className="font-semibold">PIN security <span className="text-xs font-normal text-slate-400">(optional)</span></h2>
        {pinConfigured === null && <p className="mt-1 text-slate-400">Checking PIN status…</p>}
        {pinConfigured === false && (
          <>
            <p className="mt-1 text-slate-400">No PIN is set — the app runs unlocked and keys rely on your OS keychain. You can enable a PIN any time.</p>
            <div className="mt-3 grid max-w-sm gap-2">
              <input type="password" value={newPin} onChange={(e) => setNewPin(e.target.value)} placeholder="New PIN (4-12 alphanumeric)" className={inputCls} />
              <input type="password" value={confirmPin} onChange={(e) => setConfirmPin(e.target.value)} placeholder="Confirm PIN" className={inputCls} />
              <button onClick={async () => {
                try {
                  if (newPin !== confirmPin) { setMsg("PINs do not match."); return; }
                  await pinSetup(newPin); setNewPin(""); setConfirmPin(""); setPinConfigured(true); setMsg("PIN enabled.");
                } catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
              }} className="rounded-md bg-accent px-3 py-1.5 font-semibold text-ink w-fit">Set up PIN</button>
            </div>
          </>
        )}
        {pinConfigured === true && (
          <>
            <p className="mt-1 text-slate-400">PIN is enabled. Auto-lock wipes the in-memory unlock key after 15 minutes of inactivity.</p>
            <div className="mt-3 grid max-w-sm gap-2">
              <input type="password" value={oldPin} onChange={(e) => setOldPin(e.target.value)} placeholder="Current PIN" className={inputCls} />
              <input type="password" value={newPin} onChange={(e) => setNewPin(e.target.value)} placeholder="New PIN (4-12 alphanumeric)" className={inputCls} />
              <div className="flex flex-wrap gap-2">
                <button onClick={async () => {
                  try { await changePin(oldPin, newPin); setOldPin(""); setNewPin(""); setMsg("PIN changed."); }
                  catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
                }} className="rounded-md bg-accent px-3 py-1.5 font-semibold text-ink">Change PIN</button>
                <button onClick={async () => {
                  try { await disablePin(oldPin); setOldPin(""); setPinConfigured(false); setMsg("PIN disabled — the app now runs without a PIN."); }
                  catch (e) { setMsg(e instanceof Error ? e.message : String(e)); }
                }} className="rounded-md bg-white px-3 py-1.5 border border-red-300 text-red-600">Disable PIN</button>
                <button onClick={() => { pinLock(); location.href = "/lock"; }} className="rounded-md bg-white/10 px-3 py-1.5 border border-slate-200">Lock now</button>
              </div>
            </div>
          </>
        )}
      </section>

      <section className="mt-4 rounded-lg border border-slate-200 bg-white p-4 text-sm shadow-sm">
        <h2 className="font-semibold">MeerkatGuard updates</h2>
        <p className="mt-1 text-slate-400">Signed Tauri updater checking GitHub Releases (SNGLL-Labs/meerkatguard).</p>
        <button onClick={checkUpdate} className="mt-3 rounded-md bg-white/10 px-3 py-1.5 border border-slate-200">Check for updates</button>
        {updateMsg && <p className="mt-2 text-slate-600">{updateMsg}</p>}
      </section>

      <section className="mt-4 flex items-center gap-3 rounded-lg border border-slate-200 bg-white p-4 text-sm shadow-sm">
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/logo.png" alt="MeerkatGuard" className="h-12 w-12" />
        <div>
          <p className="font-semibold">About MeerkatGuard v0.1.0</p>
          <p className="text-slate-500">
            Local security &amp; scalability auditor — everything runs on your machine (local SQLite, Docker/CDP).
            Repo: <code>SNGLL-Labs/meerkatguard</code>.
          </p>
        </div>
      </section>
    </div>
  );
}
