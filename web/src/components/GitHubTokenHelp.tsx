"use client";
import { openExternal } from "@/lib/tauri";

export const GITHUB_TOKEN_URL = "https://github.com/settings/personal-access-tokens/new";

/**
 * Exact instructions + permissions to create the fine-grained PAT MeerkatGuard
 * needs. Shared by Settings (configuration) and the GitHub menu page.
 */
export default function GitHubTokenHelp() {
  return (
    <div className="grid gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <button
          onClick={() => openExternal(GITHUB_TOKEN_URL).catch(() => window.open(GITHUB_TOKEN_URL, "_blank"))}
          className="rounded-md bg-black px-3 py-1.5 font-semibold text-white hover:bg-neutral-800"
        >
          Create a GitHub token →
        </button>
        <span className="text-xs text-slate-500">opens github.com/settings/personal-access-tokens/new in your browser</span>
      </div>
      <details className="rounded-md bg-slate-50 p-3 text-xs leading-relaxed text-slate-600">
        <summary className="cursor-pointer font-semibold text-slate-700">Exact permissions needed (1 minute)</summary>
        <ol className="mt-2 list-decimal space-y-1 pl-5">
          <li>Open the link above → <em>Generate new token</em>. Name it (e.g. “MeerkatGuard”) and pick an expiration (90 days recommended).</li>
          <li><strong>Repository access:</strong> choose <em>Only select repositories</em> and pick the repos MeerkatGuard should work with (or <em>All repositories</em> for your personal account).</li>
          <li>Under <strong>Permissions → Repository permissions</strong>, set exactly:
            <ul className="mt-1 list-disc space-y-0.5 pl-5">
              <li><strong>Contents: Read and write</strong> — clone/import, commit and push code, fix branches.</li>
              <li><strong>Pull requests: Read and write</strong> — open PRs from MeerkatGuard fix branches.</li>
              <li><strong>Metadata: Read-only</strong> — auto-selected by GitHub, required for the token to work.</li>
            </ul>
            No other permissions are needed. Account permissions: none.
          </li>
          <li>Click <em>Generate token</em>, copy it once (GitHub shows it only once), and paste it below / in Settings.</li>
        </ol>
      </details>
    </div>
  );
}
