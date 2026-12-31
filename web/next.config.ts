import type { NextConfig } from "next";

// MeerkatGuard ships the Next.js 16 frontend as a static export embedded in
// the Tauri v2 WebView (plan D1): no server actions, API routes, or SSR data
// fetching. All backend access goes through typed Tauri IPC (src/lib/tauri.ts).
const nextConfig: NextConfig = {
  output: "export",
  images: { unoptimized: true },
  reactStrictMode: true,
  turbopack: { root: __dirname },
};

export default nextConfig;
