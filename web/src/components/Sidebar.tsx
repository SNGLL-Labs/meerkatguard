"use client";
import Link from "next/link";
import { usePathname } from "next/navigation";

const NAV = [
  { href: "/system", label: "System Requirements" },
  { href: "/project", label: "Project & Scan" },
  { href: "/lab", label: "Traffic & Stress Lab" },
  { href: "/certify", label: "Certification" },
  { href: "/settings", label: "AI, GitHub, PIN & Updates" },
];

export default function Sidebar() {
  const path = usePathname();
  return (
    <aside className="w-64 shrink-0 border-r border-white/10 bg-panel p-4 flex flex-col gap-1">
      <div className="mb-4">
        <div className="text-xl font-bold tracking-tight">🛡️ MeerkatGuard</div>
        <div className="text-xs text-slate-400">Local audit · harden · certify — before production</div>
      </div>
      {NAV.map((item) => (
        <Link
          key={item.href}
          href={item.href}
          className={`rounded-md px-3 py-2 text-sm hover:bg-white/10 ${path === item.href ? "bg-white/10 text-accent" : "text-slate-200"}`}
        >
          {item.label}
        </Link>
      ))}
      <div className="mt-auto text-xs text-slate-500">
        <p>Tests run locally against loopback / Docker environments only.</p>
        <p className="mt-1">Nothing here deploys your app.</p>
      </div>
    </aside>
  );
}
