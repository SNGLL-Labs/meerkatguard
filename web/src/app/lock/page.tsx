"use client";
import { useState } from "react";
import { useRouter } from "next/navigation";
import { pinSetup, pinStatus, pinUnlock } from "@/lib/tauri";

export default function LockPage() {
  const router = useRouter();
  const [pin, setPin] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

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
    <div className="mx-auto mt-24 max-w-sm rounded-xl border border-white/10 bg-panel p-6">
      <h1 className="text-xl font-bold">🔒 MeerkatGuard PIN</h1>
      <p className="mt-1 text-sm text-slate-400">
        First run: choose a PIN. It locks the app and protects AI provider keys.
        Forgotten PIN means re-setup and loss of stored keys — there is no backdoor.
      </p>
      <label className="mt-4 block text-sm">PIN
        <input type="password" inputMode="text" autoComplete="off" value={pin}
          onChange={(e) => setPin(e.target.value)}
          className="mt-1 w-full rounded-md bg-black/40 border border-white/10 px-3 py-2" />
      </label>
      <label className="mt-3 block text-sm">Confirm PIN (first setup)
        <input type="password" autoComplete="off" value={confirm}
          onChange={(e) => setConfirm(e.target.value)}
          className="mt-1 w-full rounded-md bg-black/40 border border-white/10 px-3 py-2" />
      </label>
      {error && <p className="mt-3 text-sm text-danger">{error}</p>}
      <button disabled={busy || pin.length < 4} onClick={submit}
        className="mt-4 w-full rounded-md bg-accent px-4 py-2 font-semibold text-ink disabled:opacity-40">
        {busy ? "Checking…" : "Unlock"}
      </button>
    </div>
  );
}
