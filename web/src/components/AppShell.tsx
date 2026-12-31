"use client";
import { useEffect, useState } from "react";
import { usePathname } from "next/navigation";
import Sidebar from "@/components/Sidebar";
import AgentPanel from "@/components/AgentPanel";
import { pinStatus } from "@/lib/tauri";

/**
 * Zero-trust shell gate: while the PIN lock is engaged, only the lock/setup
 * screen renders — no sidebar navigation, no agent panel. Re-checks on every
 * route change so unlocking (which navigates away from /lock) restores the shell.
 * In a plain browser pinStatus falls back to unlocked demo data.
 */
export default function AppShell({ children }: { children: React.ReactNode }) {
  const path = usePathname();
  const [locked, setLocked] = useState<boolean | null>(null);

  useEffect(() => {
    let alive = true;
    pinStatus()
      .then((s) => { if (alive) setLocked(!s.unlocked && s.configured); })
      .catch(() => { if (alive) setLocked(false); });
    return () => { alive = false; };
  }, [path]);

  if (locked && path !== "/lock" && path !== "/") {
    return <main className="min-h-screen p-6">{children}</main>;
  }

  return (
    <div className="flex min-h-screen">
      <Sidebar />
      <main className="flex-1 overflow-auto p-6">{children}</main>
      <AgentPanel />
    </div>
  );
}
