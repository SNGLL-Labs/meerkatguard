"use client";

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
      <h2 className="text-base font-bold">{title}</h2>
      <div className="mt-2 space-y-2 text-sm leading-relaxed text-slate-600">{children}</div>
    </section>
  );
}

export default function GuidePage() {
  return (
    <div className="mx-auto max-w-3xl">
      <h1 className="text-2xl font-bold">MeerkatGuard User Guide</h1>
      <p className="mt-1 text-sm text-slate-500">
        Complete section-by-section guide. Extended version in the repo: <code>docs/GUIDE.md</code>.
      </p>

      <div className="mt-4 grid gap-3">
        <Section title="1. Overall flow (start here)">
          <ol className="list-decimal space-y-1 pl-5">
            <li><strong>PIN (first run):</strong> create a 4–12 character PIN and confirm it. It locks the app and protects your AI/GitHub keys. Forgotten PIN means re-setup — there is no backdoor.</li>
            <li><strong>Settings:</strong> add your AI provider (OpenRouter/DeepSeek/OpenAI) — optional but recommended.</li>
            <li><strong>Project &amp; Scan:</strong> create a workspace, add your local project, and run a <em>Scan</em>.</li>
            <li><strong>Execution Plan:</strong> generate the fix plan, review the diffs, and apply only what you approve.</li>
            <li><strong>Re-Scan &amp; Re-Test:</strong> repeat until no applicable skill stays red.</li>
            <li><strong>Browser / Lab / Packages / Docker:</strong> live probes, load testing, dependency audit and local test containers.</li>
            <li><strong>Certification:</strong> when all 5 pillars are green, export the “Ready for Real Production” report.</li>
            <li><strong>GitHub (Settings):</strong> import repos and push approved fixes as a branch + PR — never automatically.</li>
          </ol>
        </Section>

        <Section title="2. Project & Scan">
          <p><strong>Workspaces:</strong> managed directly in the <strong>left sidebar</strong> (top section): select the active workspace, create one with +, delete it with ✕, see its projects, and <em>+ Add project folder…</em> (native folder picker). They live in the menu only — the Project page just lists project chips for selection. The stack (Node/Rust/Python/Go…) is detected automatically.</p>
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Overview:</strong> per-iteration summary — Found (failures), Fixed (applied fixes) and <em>Action Required by You</em> (e.g. rotating a leaked API key).</li>
            <li><strong>Scan:</strong> <em>Automatic</em> evaluates all 30 skills; <em>Manual</em> only the checked subset. Verdicts: <code>pass</code>, <code>fail</code>, <code>not_applicable</code> (surface absent), <code>unknown</code> (insufficient evidence — blocks certification). Every finding cites <code>path:line</code> evidence.</li>
            <li><strong>Custom skills:</strong> below the toggles you can create your own audit skills (title, category, severity, audit prompt, pass/fail criteria) and edit any skill — saving creates your user copy that overrides the builtin. Custom skills appear in Manual mode immediately.</li>
            <li><strong>Execution Plan:</strong> <em>Generate Plan</em> proposes steps with unified diffs (AI when configured; otherwise safe deterministic fixes: secrets→env vars, wildcard CORS, cookie flags, credential logging). <em>Apply</em> writes only sanitized project paths, stores backups and records a git ref; <em>Revert</em> restores. Nothing applies without your click.</li>
            <li><strong>Browser:</strong> <em>Open Preview Window</em> shows your localhost app in a native window (<em>Open Native DevTools</em> for Console/Network/Elements). <em>Run Browser/HTTP Probes</em> checks cookie flags, security headers, inert XSS reflection and leaked keys. <em>Run automated CDP flow</em> drives headless Chrome end-to-end and stores the result.</li>
            <li><strong>Packages:</strong> <em>Audit</em> compares installed vs. latest on npm/PyPI/Go/crates.io and flags OSV CVEs. <em>Upgrade with Agent</em> runs the allowlisted update command in your project and re-audits.</li>
            <li><strong>Docker:</strong> environments live in their own left-menu suite (<strong>Docker Environments</strong>) — install the exact database/server version you want, then pause, resume, stop, start, update or delete it from there (Project no longer has a Docker tab).</li>
          </ul>
        </Section>

        <Section title="2b. Skills Area (left menu)">
          <p>The <strong>Skills</strong> item in the left menu is the home of your audit rules — all 30 defaults loaded from <code>skills/*.md</code>, plus your custom ones:</p>
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Toggle:</strong> the checkbox enables/disables a skill <em>persistently</em> — disabled skills never run, in Automatic or Manual scans.</li>
            <li><strong>Badges:</strong> severity (critical→low) and origin — <em>builtin</em>, <em>custom</em> (yours), <em>override</em> (your edited copy of a builtin).</li>
            <li><strong>Edit / view:</strong> inspect and change the audit prompt, pass/fail criteria and body; saving stores your override copy (builtins on disk are never modified).</li>
            <li><strong>Delete:</strong> removes a custom skill, or an override (which restores the builtin). Builtins themselves can only be disabled.</li>
            <li><strong>Create:</strong> write your own audit question at the bottom — it joins the list and Manual scans immediately.</li>
            <li><strong>Organize &amp; filter:</strong> skills are grouped by category by default (collapsible headers, ordered critical→low inside each group). Filter by <strong>severity</strong> chips (critical / high / medium / low, with counts) and by <strong>category</strong> dropdown, search by text, and switch organization to <em>grouped by severity</em> or flat A–Z. When creating a skill, pick its severity with the pills and its category from the existing ones — or choose <em>+ New category…</em> to create a new group.</li>
          </ul>
        </Section>

        <Section title="3. Traffic & Stress Lab">
          <p>Load-test your <strong>local</strong> app — never production:</p>
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Pattern:</strong> Smoke, Sustained, Viral Spike (10× ramp) or Soak (endurance).</li>
            <li><strong>Concurrent visitors:</strong> slider + number; the effective cap depends on your machine and is shown in the result.</li>
            <li><strong>Chaos Check:</strong> injects latency and synthetic 503s in front of your test target.</li>
            <li><strong>Container metrics:</strong> tick MeerkatGuard-managed containers to sample live CPU/RAM per bucket alongside RPS and p50/p95/p99.</li>
            <li><em>Send bottleneck to Execution Plan</em> turns the detected bottleneck into a reviewable plan step. Non-local targets require explicitly confirming the host name.</li>
          </ul>
        </Section>

        <Section title="4. Certification">
          <p>All 5 pillars must be green on the <strong>current</strong> code tree: Skills Security, Up-to-Date Packages, Functional + Browser/DevTools Tests, Large-Scale Traffic Performance, and Resilience. Any code change invalidates the badge until you re-scan (the report pins the evaluated tree hash). When green, download the Markdown or JSON report: <em>“This app is ready for real production”</em>.</p>
        </Section>

        <Section title="4a. GitHub (left menu — management; Settings holds the configuration)">
          <p>The <strong>GitHub</strong> item in the left menu is where you <em>manage</em> GitHub; <strong>Settings</strong> only holds the <em>configuration</em> (your token).</p>
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Connect:</strong> in Settings, click <em>Create a GitHub token</em> (opens github.com in your browser) and follow the exact permissions listed there: Repository access = your repos; Repository permissions = <strong>Contents: Read and write</strong>, <strong>Pull requests: Read and write</strong>, <strong>Metadata: Read-only</strong> (auto-required). Paste the token in Settings and save it — it never leaves your OS keychain.</li>
            <li><strong>Import:</strong> back in the GitHub page, <em>List my repositories → Import</em> clones one into your imports folder and registers it as a project.</li>
            <li><strong>Sync a project:</strong> pick the project and use Commit (with your message), Push, Pull or Sync (pull + push). Status shows branch, uncommitted changes and ahead/behind.</li>
            <li><strong>Push fix branch + PR:</strong> send an approved Execution Plan to a new branch and open a PR against your own <code>owner/repo</code> (nothing is pre-filled — there is no default account).</li>
          </ul>
        </Section>

        <Section title="4b. History">
          <p>The <strong>History</strong> tab is the audit trail persisted in local SQLite: every scan, plan generate/apply/revert, Docker action and GitHub push, with project and timestamp. Filter by project to also see its scan runs (status + tree hash). It fills automatically as you use the app — if it looks empty, run a scan first.</p>
        </Section>

        <Section title="5. System Requirements">
          <p>Pre-flight for your machine: Docker/Podman, Chrome/Chromium, Git and your project runtimes (Node/npm/pnpm/yarn/bun, Rust, Python/uv, Go) — presence, version, service state, and latest-stable comparison from public registries. <em>Install Now / Update</em> show the exact allowlisted command (brew/winget/apt…) before running it, with a live log. <em>Start Service</em> launches Docker Desktop / the Docker service. Docker Desktop may still need a restart or license acceptance done by hand.</p>
        </Section>

        <Section title="6. Settings (all configuration)">
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Appearance:</strong> Light theme by default; collapse the sidebar with « (saved), toggle the agent from its floating button.</li>
            <li><strong>MCP Server:</strong> expose scans/findings to external agents via <code>meerkat-mcp</code> (see <code>docs/MCP.md</code>).</li>
            <li><strong>AI Providers:</strong> OpenRouter (free models), DeepSeek or OpenAI. Keys live in the OS keychain — never plaintext in SQLite.</li>
            <li><strong>GitHub:</strong> save a fine-grained PAT (Contents + Pull requests), <em>List my repositories</em> and <em>Import</em> to clone + register a project, or <em>Push fix branch + PR</em> for an approved plan. Never automatic.</li>
            <li><strong>PIN:</strong> change PIN (current + new) or lock now; auto-lock after 15 minutes wipes the in-memory key.</li>
            <li><strong>Updates:</strong> signed updater checks GitHub Releases of SNGLL-Labs/meerkatguard and installs in one click.</li>
          </ul>
        </Section>

        <Section title="7. Agent (right panel)">
          <p>The black floating <strong>Agent</strong> button (bottom right) opens/closes the chat panel:</p>
          <ul className="list-disc space-y-1 pl-5">
            <li><strong>Plan:</strong> read-only — inspects and proposes Execution Plans; modifies nothing.</li>
            <li><strong>Build:</strong> proposes concrete changes as an Execution Plan for your approval in Project.</li>
            <li><strong>Attachments 📎:</strong> images (vision when the model supports it), text documents (excerpt sent as untrusted data), videos (referenced by name — attach frames as images to analyze content). Max 5 per message.</li>
            <li>When you are on a project page, the agent also receives that project&apos;s stack and latest failing findings as local context. Enter sends (Shift+Enter newline).</li>
          </ul>
        </Section>

        <Section title="8. Common errors">
          <ul className="list-disc space-y-1 pl-5">
            <li><em>No AI provider configured:</em> complete Settings → AI Providers and save the key.</li>
            <li><em>Locked:</em> the shell hides navigation until you unlock with your PIN — go to the PIN screen.</li>
            <li><em>Docker is not running:</em> System Requirements → Start Service (or open Docker Desktop).</li>
            <li><em>Blank preview:</em> your local app must be running on the port entered in Browser.</li>
            <li><em>Certification blocked by “unknown”:</em> that skill needs more evidence (Browser/Lab or review the finding).</li>
            <li><em>Forgot PIN:</em> no recovery exists; re-setup loses stored keys.</li>
          </ul>
        </Section>
      </div>
    </div>
  );
}
