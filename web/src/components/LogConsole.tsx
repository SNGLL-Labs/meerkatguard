"use client";
export default function LogConsole({ lines }: { lines: string[] }) {
  return (
    <pre className="h-64 overflow-auto rounded-md border border-white/10 bg-black/60 p-3 text-xs leading-relaxed text-emerald-200">
      {lines.length ? lines.join("\n") : "— no output yet —"}
    </pre>
  );
}
