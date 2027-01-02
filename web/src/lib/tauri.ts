"use client";
// Single typed bridge to the Rust backend. In a plain browser (next dev)
// Tauri IPC is unavailable, so calls fall back to clearly-marked demo data —
// the backend is never faked silently in the desktop build.

import type {
  ContainerInfo, Finding, LoadResult, Pillars, Project, ScanSummary, Skill, ToolStatus, Workspace,
} from "./types";

function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri()) throw new Error("__demo__");
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

async function tryInvoke<T>(cmd: string, args: Record<string, unknown> | undefined, demo: T): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    if (e instanceof Error && e.message === "__demo__") return demo;
    throw e;
  }
}

export async function listenEvent<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
  if (!inTauri()) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  const unlisten = await listen<T>(event, (e) => cb(e.payload));
  return unlisten;
}

// --- PIN / session -------------------------------------------------------
export const pinStatus = () =>
  tryInvoke<{ configured: boolean; unlocked: boolean }>("pin_status", undefined, { configured: true, unlocked: true });
export const pinSetup = (pin: string) => invoke("pin_setup", { pin });
export const pinUnlock = (pin: string) => invoke("pin_unlock", { pin });
export const pinLock = () => { try { invoke("pin_lock"); } catch { /* demo mode */ } };

// --- Workspaces / projects ----------------------------------------------
export const listWorkspaces = () =>
  tryInvoke<Workspace[]>("list_workspaces", undefined, [{ id: "demo-ws", name: "Demo workspace (browser preview)" }]);
export const createWorkspace = (name: string) =>
  tryInvoke<string>("create_workspace", { name }, "demo-ws");
export const listProjects = (workspaceId?: string) =>
  tryInvoke<Project[]>("list_projects", { workspaceId }, [
    { id: "demo-proj", workspace_id: "demo-ws", name: "demo-app", root_path: "C:\\demo-app", stack_json: "{}" },
  ]);
export const addProject = (workspaceId: string, rootPath: string) =>
  invoke<string>("add_project", { workspaceId, rootPath });

// --- System / pre-flight --------------------------------------------------
export const detectTools = (contextTools: string[] = []) =>
  tryInvoke<ToolStatus[]>("detect_tools", { contextTools }, [
    { id: "docker", label: "Docker / container engine", found: true, version: "Docker 29.x", path: "docker", service_running: true, latest: null, update_available: null },
    { id: "chrome", label: "Google Chrome / Chromium", found: true, version: "Chrome (demo)", path: "chrome", service_running: null, latest: null, update_available: null },
    { id: "git", label: "Git", found: true, version: "git version (demo)", path: "git", service_running: null, latest: null, update_available: null },
  ]);
export const installTool = (tool: string) =>
  invoke<{ ok: boolean }>("install_tool", { tool });

// --- Skills / scan --------------------------------------------------------
export const listSkills = () =>
  tryInvoke<Skill[]>("list_skills", undefined, []);
export const runScan = (projectId: string, mode: "automatic" | "manual", skillSlugs?: string[]) =>
  invoke<ScanSummary>("run_scan", { projectId, mode, skillSlugs });
export const getScanHistory = (projectId: string) =>
  tryInvoke<unknown[]>("get_scan_history", { projectId }, []);

// --- Docker ---------------------------------------------------------------
export const listContainers = () =>
  tryInvoke<ContainerInfo[]>("list_containers", undefined, []);
export const runHttpProbes = (targetUrl: string) =>
  invoke<unknown>("run_http_probes", { targetUrl });

// --- Load lab -------------------------------------------------------------
export const runLoadTest = (
  config: { pattern: string; virtual_users: number; duration_secs: number; target_url: string; chaos: boolean; path?: string; container_ids?: string[] },
  onBucket: (b: unknown) => void,
) =>
  invoke<LoadResult>("run_load_test", { config, projectId: "demo" }).then((r) => r);

// --- Certification --------------------------------------------------------
export const evaluateCertification = (projectId: string) =>
  invoke<{ pillars: Pillars; ready: boolean; report_md: string; report_json: string }>("evaluate_certification", { projectId });

// --- Execution Plan -------------------------------------------------------
export const generatePlan = (projectId: string, scanRunId?: string) =>
  invoke<{ id: string; status: string; steps: unknown[] }>("generate_plan", { projectId, scanRunId });
export const getLatestPlan = (projectId: string) =>
  tryInvoke<unknown>("get_latest_plan", { projectId }, null);
export const applyPlan = (planId: string) => invoke("apply_plan", { planId });
export const revertPlan = (planId: string) => invoke("revert_plan", { planId });

// --- Packages ---------------------------------------------------------------
export const auditPackages = (projectId: string) =>
  invoke<{ ecosystem: string; name: string; installed: string; latest: string | null; outdated: boolean; cves: string[] }[]>(
    "audit_packages", { projectId });
export const upgradePackages = (projectId: string) =>
  invoke<number>("upgrade_packages", { projectId });

// --- Preview ----------------------------------------------------------------
export const openPreview = (url: string) => invoke("open_preview", { url });
export const previewDevtools = () => invoke("preview_devtools");

// --- Settings: AI / GitHub / updater ----------------------------------------
export interface AiProvider {
  id: string;
  kind: string;
  label: string;
  base_url: string;
  default_model: string;
  enabled: boolean;
  is_active: boolean;
  has_key: boolean;
}
export const listAiProviders = () => invoke<AiProvider[]>("list_ai_providers");
export const saveAiProvider = (v: { id?: string; label: string; kind: string; baseUrl: string; model: string; apiKey?: string }) =>
  invoke<string>("save_ai_provider", v);
export const deleteAiProvider = (id: string) => invoke("delete_ai_provider", { id });
export const setActiveAiProvider = (id: string) => invoke("set_active_ai_provider", { id });
export const setAiProviderEnabled = (id: string, enabled: boolean) =>
  invoke("set_ai_provider_enabled", { id, enabled });
export const disablePin = (currentPin: string) =>
  invoke("disable_pin", { currentPin });
export const gitStatus = (projectId: string) =>
  invoke<{ is_repo: boolean; branch: string | null; dirty_count: number; ahead: number; behind: number; has_upstream: boolean; remote_url: string | null }>("git_status", { projectId });
export const gitCommit = (projectId: string, message: string) =>
  invoke<string>("git_commit", { projectId, message });
export const gitPush = (projectId: string) => invoke<string>("git_push", { projectId });
export const gitPull = (projectId: string) => invoke<string>("git_pull", { projectId });
export const gitSync = (projectId: string) => invoke<string>("git_sync", { projectId });
export const deleteWorkspace = (workspaceId: string) =>
  invoke("delete_workspace", { workspaceId });
/** Native folder picker (Tauri dialog); returns null in browser/cancelled. */
export async function pickProjectFolder(): Promise<string | null> {
  if (!inTauri()) return null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, title: "Select project folder" });
  return typeof picked === "string" && picked ? picked : null;
}

export async function openExternal(url: string) {
  if (inTauri()) {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } else {
    window.open(url, "_blank");
  }
}
export const githubSaveToken = (token: string) => invoke("github_save_token", { token });
export const githubPushFix = (projectId: string, planId: string, ownerRepo: string, baseBranch: string) =>
  invoke<{ branch: string; pr_url: string }>("github_push_fix", { projectId, planId, ownerRepo, baseBranch });
export const checkAppUpdate = () =>
  invoke<{ available: boolean; version: string | null }>("check_app_update");

// --- History / services / bottleneck / Docker ---------------------------------
export const listHistory = (projectId?: string) =>
  invoke<{ id: string; kind: string; summary: string; created_at: string; project_name: string | null }[]>(
    "list_history", { projectId });
export const startService = (tool: string) =>
  invoke<string>("start_service", { tool });
export const sendBottleneckToPlan = (projectId: string, summary: string) =>
  invoke<string>("send_bottleneck_to_plan", { projectId, summary });
export const startTestContainer = (projectId: string, kind: string, version: string, hostPort: number) =>
  invoke<ContainerInfo>("start_test_container", { projectId, kind, version, hostPort });
export const stopTestContainer = (runtimeId: string) =>
  invoke("stop_test_container", { runtimeId });
export const dockerPing = () => invoke<string>("docker_ping");
export const dockerPauseContainer = (runtimeId: string) =>
  invoke("docker_pause_container", { runtimeId });
export const dockerResumeContainer = (runtimeId: string) =>
  invoke("docker_resume_container", { runtimeId });
export const dockerStartExisting = (runtimeId: string) =>
  invoke("docker_start_existing", { runtimeId });
export const dockerRemoveContainer = (runtimeId: string) =>
  invoke("docker_remove_container", { runtimeId });
export const dockerUpdateContainer = (runtimeId: string) =>
  invoke<string>("docker_update_container", { runtimeId });

// --- Right-side Agent panel ---------------------------------------------------
export const agentChat = (
  messages: { role: string; content: string }[],
  mode: "plan" | "build",
  attachments: { name: string; kind: string; text_excerpt?: string; data_url?: string }[],
  projectId?: string,
) => invoke<string>("agent_chat", { messages, mode, attachments, projectId });

// --- Custom skills / PIN change / GitHub import / CDP / seeding ------------------
export const getSkill = (slug: string) => invoke<Record<string, unknown>>("get_skill", { slug });
export const createCustomSkill = (v: { title: string; category: string; severity: string; llmPrompt: string; passCriteria: string; failCriteria: string }) =>
  invoke<string>("create_custom_skill", v);
export const saveSkillBody = (slug: string, fullText: string) =>
  invoke("save_skill_body", { slug, fullText });
export const setSkillEnabled = (slug: string, enabled: boolean) =>
  invoke("set_skill_enabled", { slug, enabled });
export const deleteCustomSkill = (slug: string) =>
  invoke("delete_custom_skill", { slug });
export const changePin = (oldPin: string, newPin: string) =>
  invoke("change_pin", { oldPin, newPin });
export const githubListRepos = () =>
  invoke<{ full_name: string; name: string; html_url: string; private: boolean }[]>("github_list_repos");
export const githubImportRepo = (workspaceId: string, fullName: string) =>
  invoke<string>("github_import_repo", { workspaceId, fullName });
export const runBrowserFlow = (projectId: string, targetUrl: string) =>
  invoke<Record<string, unknown>>("run_browser_flow", { projectId, targetUrl });
export const seedTestContainer = (projectId: string, runtimeId: string, kind: string, table: string, columnsCsv: string, rows: number) =>
  invoke<string>("seed_test_container", { projectId, runtimeId, kind, table, columnsCsv, rows });

export { inTauri };
export type { Finding };
