// Mirrors of the Rust serde types in meerkat-core. Keep in sync manually:
// tooling note — generate from Rust with ts-rs in a later phase if churn grows.

export interface ToolStatus {
  id: string;
  label: string;
  found: boolean;
  version: string | null;
  path: string | null;
  service_running: boolean | null;
  latest: string | null;
  update_available: boolean | null;
}

export interface Workspace {
  id: string;
  name: string;
}

export interface Project {
  id: string;
  workspace_id: string;
  name: string;
  root_path: string;
  stack_json: string;
}

export type Verdict = "pass" | "fail" | "not_applicable" | "unknown";

export interface Evidence {
  path: string;
  line: number | null;
  probe: string;
  detail: string;
}

export interface Finding {
  skill_slug: string;
  verdict: Verdict;
  severity: string;
  title: string;
  evidence: Evidence[];
}

export interface ScanSummary {
  found: number;
  fixed: number;
  action_required: string[];
  findings: Finding[];
  tree_hash: string;
}

export interface Skill {
  slug: string;
  title: string;
  category: string;
  severity_default: string;
  enabled: boolean;
  source: string; // builtin | custom | override
}

export interface LoadBucket {
  second: number;
  rps: number;
  p50_ms: number;
  p95_ms: number;
  p99_ms: number;
  err_rate: number;
  cpu_pct: number;
  mem_bytes: number;
}

export interface LoadResult {
  total_requests: number;
  errors: number;
  error_rate: number;
  rps: number;
  p50_ms: number;
  p95_ms: number;
  p99_ms: number;
  aborted_early: boolean;
  effective_virtual_users: number;
  buckets: LoadBucket[];
}

export interface Pillars {
  skills_security: boolean;
  packages_fresh: boolean;
  browser_tests: boolean;
  load_performance: boolean;
  resilience: boolean;
}

export interface PlanStep {
  id: string;
  title: string;
  rationale: string;
  target_path: string;
  diff_text: string;
  status: string;
}

export interface Plan {
  id: string;
  project_id: string;
  scan_run_id: string;
  status: string;
  steps: PlanStep[];
}

export interface PackageAudit {
  ecosystem: string;
  name: string;
  installed: string;
  latest: string | null;
  outdated: boolean;
  cves: string[];
}

export interface GitSyncInfo {
  is_repo: boolean;
  branch: string | null;
  dirty_count: number;
  ahead: number;
  behind: number;
  has_upstream: boolean;
  remote_url: string | null;
}

export interface AgentAttachment {
  name: string;
  kind: "image" | "document" | "video";
  text_excerpt?: string;
  data_url?: string;
}

export interface ContainerInfo {
  id: string;
  name: string;
  image: string;
  state: string;
  ports: string[];
  managed_by_meerkat: boolean;
}
