"use client";
import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { pinSetup, pinStatus, pinUnlock } from "@/lib/tauri";

export default function LockPage() {
  const router = useRouter();
  const [pin, setPin] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [configured, setConfigured] = useState<boolean | null>(null);

  useEffect(() => {
    pinStatus().then((s) => setConfigured(s.configured)).catch(() => setConfigured(false));
  }, []);

  async function submit() {
    setBusy(true); setError("");
    try {
      const status = await pinStatus();
      if (!status.configured) {
        if (pin !== confirm) { setError("PINs do not match."); return; }
        await pinSetup(pin);
      } else {
        await pinUnlock(pin);
      }
      router.replace("/project");
    } catch (e) {
      setError(e instanceof Error ? e.message : "Unlock failed. Check the PIN (4–12 alphanumeric characters).");
    } finally { setBusy(false); }
  }

  return (
    <div className="mx-auto mt-24 max-w-sm rounded-xl border border-slate-200 bg-white p-6 shadow-sm">
      <h1 className="text-xl font-bold">🔒 MeerkatGuard PIN</h1>
      <p className="mt-1 text-sm text-slate-500">
        {configured === false
          ? "A PIN is optional. Set one to lock the app and protect stored keys — or continue without one (keys then rely on your OS keychain)."
          : "Enter your PIN to unlock. Forgotten PIN means re-setup and loss of stored keys — there is no backdoor."}
      </p>
      <label className="mt-4 block text-sm">PIN
        <input type="password" inputMode="text" autoComplete="off" value={pin}
          onChange={(e) => setPin(e.target.value)}
          className="mt-1 w-full rounded-md bg-black/40 border border-slate-300 px-3 py-2" />
      </label>
      {configured === false && (
        <label className="mt-3 block text-sm">Confirm PIN
          <input type="password" autoComplete="off" value={confirm}
            onChange={(e) => setConfirm(e.target.value)}
            className="mt-1 w-full rounded-md bg-black/40 border border-slate-300 px-3 py-2" />
        </label>
      )}
      {error && <p className="mt-3 text-sm text-red-600">{error}</p>}
      <button disabled={busy || pin.length < 4} onClick={submit}
        className="mt-4 w-full rounded-md bg-accent px-4 py-2 font-semibold text-ink disabled:opacity-40">
        {busy ? "Checking…" : configured === false ? "Set up PIN & continue" : "Unlock"}
      </button>
      {configured === false && (
        <button onClick={() => router.replace("/project")}
          className="mt-2 w-full rounded-md border border-slate-300 px-4 py-2 text-sm text-slate-600 hover:bg-slate-50">
          Continue without PIN
        </button>
      )}
    </div>
  );
}
