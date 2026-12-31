"use client";
import { useEffect } from "react";
import { useRouter } from "next/navigation";
import { pinStatus } from "@/lib/tauri";

export default function Home() {
  const router = useRouter();
  useEffect(() => {
    pinStatus()
      .then((s) => router.replace(s.unlocked ? "/project" : "/lock"))
      .catch(() => router.replace("/lock"));
  }, [router]);
  return <p className="text-slate-400">Loading MeerkatGuard…</p>;
}
