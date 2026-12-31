"use client";
import { useEffect, useState } from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";

const NAV = [
  { href: "/project", label: "Project & Scan", icon: "◎" },
  { href: "/lab", label: "Traffic & Stress Lab", icon: "▲" },
  { href: "/certify", label: "Certification", icon: "★" },
  { href: "/history", label: "History", icon: "◷" },
  { href: "/guide", label: "Guide", icon: "?" },
  { href: "/system", label: "System Requirements", icon: "⚙" },
  { href: "/settings", label: "Settings", icon: "⚒" },
];

export default function Sidebar() {
  const path = usePathname();
  const [collapsed, setCollapsed] = useState(false);

  useEffect(() => {
    try { setCollapsed(localStorage.getItem("mg-sidebar-collapsed") === "1"); } catch { /* private mode */ }
  }, []);

  function toggle() {
    setCollapsed((c) => {
      const next = !c;
      try { localStorage.setItem("mg-sidebar-collapsed", next ? "1" : "0"); } catch { /* ignore */ }
      return next;
    });
  }

  return (
    <aside className={`shrink-0 border-r border-slate-200 bg-white p-3 flex flex-col gap-1 transition-all ${collapsed ? "w-16" : "w-64"}`}>
      <div className={`mb-4 flex items-center gap-2 ${collapsed ? "justify-center" : ""}`}>
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/logo.png" alt="MeerkatGuard" className={collapsed ? "h-9 w-9" : "h-10 w-10"} />
        {!collapsed && (
          <div>
            <div className="text-lg font-bold tracking-tight text-slate-900">MeerkatGuard</div>
            <div className="text-[11px] leading-tight text-slate-400">Local audit · harden · certify</div>
          </div>
        )}
      </div>
      {NAV.map((item) => (
        <Link
          key={item.href}
          href={item.href}
          title={collapsed ? item.label : undefined}
          className={`flex items-center gap-2 rounded-md px-3 py-2 text-sm hover:bg-slate-100 ${
            path === item.href ? "bg-orange-50 font-semibold text-[#FF6A00]" : "text-slate-700"
          } ${collapsed ? "justify-center px-1" : ""}`}
        >
          <span aria-hidden>{item.icon}</span>
          {!collapsed && <span>{item.label}</span>}
        </Link>
      ))}
      <div className="mt-auto">
        {!collapsed && (
          <p className="px-2 text-[11px] text-slate-400">Tests run locally against loopback / Docker only.</p>
        )}
        <button
          onClick={toggle}
          title={collapsed ? "Expand menu" : "Collapse menu"}
          className="mt-2 w-full rounded-md border border-slate-200 px-3 py-1.5 text-sm text-slate-600 hover:bg-slate-100"
        >
          {collapsed ? "»" : "« Collapse"}
        </button>
      </div>
    </aside>
  );
}
