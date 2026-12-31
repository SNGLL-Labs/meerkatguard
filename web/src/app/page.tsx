"use client";
import { useEffect } from "react";
import { useRouter } from "next/navigation";
import { pinStatus } from "@/lib/tauri";

export default function Home() {
  const router = useRouter();
  useEffect(() => {
    pinStatus()
      // PIN is voluntary: unconfigured goes straight to the app; configured+locked goes to /lock.
      .then((s) => router.replace(s.configured && !s.unlocked ? "/lock" : "/project"))
      .catch(() => router.replace("/project"));
  }, [router]);
  return <p className="text-slate-400">Loading MeerkatGuard…</p>;
}
