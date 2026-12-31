"use client";
import { useRef, useState } from "react";
import { agentChat } from "@/lib/tauri";
import type { AgentAttachment } from "@/lib/types";

type Mode = "plan" | "build";

interface UiAttachment extends AgentAttachment {
  id: string;
  previewUrl?: string;
  size: number;
}

interface Msg {
  role: "user" | "assistant";
  content: string;
  attachments?: string[]; // display names
}

const TEXT_DOC = /\.(txt|md|json|csv|log|js|ts|tsx|jsx|py|rs|go|toml|yml|yaml|html|css)$/i;
const MAX_IMAGE_BYTES = 2 * 1024 * 1024;
const MAX_TEXT_CHARS = 60000;

async function fileToAttachment(file: File): Promise<UiAttachment | null> {
  const base = { id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`, name: file.name, size: file.size };
  if (file.type.startsWith("image/")) {
    if (file.size > MAX_IMAGE_BYTES) return { ...base, kind: "image" };
    const data_url = await file.text().then(() => readAsDataUrl(file));
    return { ...base, kind: "image", data_url, previewUrl: data_url };
  }
  if (file.type.startsWith("video/")) {
    return { ...base, kind: "video", previewUrl: URL.createObjectURL(file) };
  }
  if (TEXT_DOC.test(file.name) || file.type.startsWith("text/")) {
    const text = await file.text();
    return { ...base, kind: "document", text_excerpt: text.slice(0, MAX_TEXT_CHARS) };
  }
  return { ...base, kind: "document" };
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result));
    r.onerror = reject;
    r.readAsDataURL(file);
  });
}

export default function AgentPanel() {
  const [open, setOpen] = useState(false);
  const [mode, setMode] = useState<Mode>("plan");
  const [input, setInput] = useState("");
  const [messages, setMessages] = useState<Msg[]>([]);
  const [attachments, setAttachments] = useState<UiAttachment[]>([]);
  const [busy, setBusy] = useState(false);
  const fileRef = useRef<HTMLInputElement>(null);

  async function onFiles(files: FileList | null) {
    if (!files) return;
    const converted: UiAttachment[] = [];
    for (const f of Array.from(files).slice(0, 5)) {
      const a = await fileToAttachment(f);
      if (a) converted.push(a);
    }
    setAttachments((prev) => [...prev, ...converted].slice(0, 5));
  }

  async function send() {
    const text = input.trim();
    if ((!text && attachments.length === 0) || busy) return;
    const attPayload: AgentAttachment[] = attachments.map((a) => ({
      name: a.name, kind: a.kind, text_excerpt: a.text_excerpt, data_url: a.data_url,
    }));
    const userMsg: Msg = {
      role: "user",
      content: text || "(attachments)",
      attachments: attachments.map((a) => a.name),
    };
    const history = [...messages, userMsg].map((m) => ({ role: m.role, content: m.content }));
    setMessages((m) => [...m, userMsg]);
    setInput("");
    setAttachments([]);
    setBusy(true);
    try {
      const pid = new URLSearchParams(window.location.search).get("id") || undefined;
      const reply = await agentChat(history, mode, attPayload, pid);
      setMessages((m) => [...m, { role: "assistant", content: reply }]);
    } catch (e) {
      const err = e instanceof Error ? e.message : String(e);
      setMessages((m) => [...m, {
        role: "assistant",
        content: err.includes("__demo__") || err.includes("not implemented")
          ? "Browser mode (no Tauri backend): open the desktop app and configure a provider in Settings to chat with the agent."
          : `⚠️ ${err}`,
      }]);
    } finally {
      setBusy(false);
    }
  }

  if (!open) {
    return (
      <button
        onClick={() => setOpen(true)}
        className="fixed bottom-5 right-5 z-50 flex items-center gap-2 rounded-full bg-black px-4 py-2.5 font-semibold text-white shadow-lg hover:bg-neutral-800"
      >
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/logo.png" alt="" className="h-6 w-6" /> Agent
      </button>
    );
  }

  return (
    <aside className="fixed right-0 top-0 z-50 flex h-full w-[400px] max-w-[92vw] flex-col border-l border-slate-200 bg-white shadow-2xl">
      <div className="flex items-center gap-2 border-b border-slate-200 p-3">
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/logo.png" alt="MeerkatGuard" className="h-8 w-8" />
        <div className="flex-1">
          <div className="font-bold leading-tight">Meerkat Agent</div>
          <div className="flex gap-1 pt-1">
            {(["plan", "build"] as Mode[]).map((m) => (
              <button
                key={m}
                onClick={() => setMode(m)}
                className={`rounded-full px-3 py-1 text-xs font-semibold capitalize ${
                  mode === m ? "bg-black text-white" : "bg-slate-100 text-slate-600 hover:bg-slate-200"
                }`}
              >
                {m === "plan" ? "Plan" : "Build"}
              </button>
            ))}
          </div>
        </div>
        <button onClick={() => setOpen(false)} title="Close agent panel" className="rounded-md px-2 py-1 text-slate-500 hover:bg-slate-100">✕</button>
      </div>

      <p className="border-b border-slate-100 px-3 py-2 text-[11px] leading-snug text-slate-500">
        {mode === "plan"
          ? "Plan: read-only — inspects and proposes an Execution Plan. Nothing is modified from here."
          : "Build: proposes concrete changes as an Execution Plan; they apply only with your approval in the Project tab."}
      </p>

      <div className="flex-1 space-y-3 overflow-y-auto p-3">
        {messages.length === 0 && (
          <p className="text-sm text-slate-500">
            Talk to the MeerkatGuard agent. You can attach images (vision, if the model supports it),
            text documents (an excerpt is sent as untrusted data) and videos (referenced by name).
            Configure your provider in <strong>Settings</strong> if you haven&apos;t yet.
          </p>
        )}
        {messages.map((m, i) => (
          <div key={i} className={`max-w-[92%] rounded-xl px-3 py-2 text-sm ${
            m.role === "user" ? "ml-auto bg-black text-white" : "mr-auto bg-slate-100 text-slate-800"
          }`}>
            <div className="whitespace-pre-wrap">{m.content}</div>
            {m.attachments && m.attachments.length > 0 && (
              <div className="mt-1 flex flex-wrap gap-1">
                {m.attachments.map((n) => (
                  <span key={n} className="rounded bg-black/20 px-1.5 py-0.5 text-[10px]">📎 {n}</span>
                ))}
              </div>
            )}
          </div>
        ))}
        {busy && <p className="text-xs text-slate-400">Agent thinking…</p>}
      </div>

      {attachments.length > 0 && (
        <div className="flex flex-wrap gap-2 border-t border-slate-100 px-3 py-2">
          {attachments.map((a) => (
            <div key={a.id} className="flex items-center gap-1 rounded-md bg-slate-100 px-2 py-1 text-xs">
              {a.kind === "image" && a.previewUrl ? (
                // eslint-disable-next-line @next/next/no-img-element
                <img src={a.previewUrl} alt={a.name} className="h-6 w-6 rounded object-cover" />
              ) : (
                <span>{a.kind === "video" ? "🎬" : "📄"}</span>
              )}
              <span className="max-w-[140px] truncate">{a.name}</span>
              <button onClick={() => setAttachments((prev) => prev.filter((x) => x.id !== a.id))} className="text-slate-500 hover:text-red-600">✕</button>
            </div>
          ))}
        </div>
      )}

      <div className="flex items-end gap-2 border-t border-slate-200 p-3">
        <input
          ref={fileRef}
          type="file"
          multiple
          accept="image/*,video/*,.pdf,.txt,.md,.json,.csv,.log,.mp4,.mov,.webm"
          className="hidden"
          onChange={(e) => { onFiles(e.target.files); e.target.value = ""; }}
        />
        <button
          onClick={() => fileRef.current?.click()}
          title="Attach document, image or video"
          className="rounded-md border border-slate-200 px-2.5 py-2 text-slate-600 hover:bg-slate-100"
        >
          📎
        </button>
        <textarea
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); } }}
          rows={2}
          placeholder={mode === "plan" ? "Ask for a plan… (Enter to send)" : "Ask for concrete changes… (Enter to send)"}
          className="flex-1 resize-none rounded-md border border-slate-300 px-2 py-2 text-sm focus:border-[#FF6A00] focus:outline-none"
        />
        <button
          onClick={send}
          disabled={busy}
          className="rounded-md bg-accent px-3 py-2 font-semibold text-white hover:opacity-90 disabled:opacity-40"
        >
          Send
        </button>
      </div>
    </aside>
  );
}
