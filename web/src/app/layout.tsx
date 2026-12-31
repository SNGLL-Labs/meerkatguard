import type { Metadata } from "next";
import "./globals.css";
import Sidebar from "@/components/Sidebar";
import AgentPanel from "@/components/AgentPanel";

export const metadata: Metadata = {
  title: "MeerkatGuard",
  description: "Local security & scalability auditor — certify before production.",
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <body>
        <div className="flex min-h-screen">
          <Sidebar />
          <main className="flex-1 p-6 overflow-auto">{children}</main>
          <AgentPanel />
        </div>
      </body>
    </html>
  );
}
