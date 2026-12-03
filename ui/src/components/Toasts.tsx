import { useEffect, useState } from "react";
import { onNotice, type Notice } from "../lib/notify";

const LIFETIME_MS = 7000;

/** Errors from the backend, shown bottom-right in a terminal-ish style. Click to dismiss. */
export function Toasts() {
  const [notices, setNotices] = useState<Notice[]>([]);
  useEffect(
    () =>
      onNotice((notice) => {
        // Collapse repeats of the same message (a slider can fail on every tick).
        setNotices((list) => [...list.filter((item) => item.text !== notice.text), notice].slice(-4));
        window.setTimeout(() => setNotices((list) => list.filter((item) => item.id !== notice.id)), LIFETIME_MS);
      }),
    [],
  );
  if (!notices.length) return null;
  return (
    <div role="status" aria-live="polite" className="pointer-events-none absolute right-5 bottom-5 z-50 flex w-[380px] flex-col gap-2">
      {notices.map((notice) => (
        <button
          key={notice.id}
          type="button"
          onClick={() => setNotices((list) => list.filter((item) => item.id !== notice.id))}
          className={`pointer-events-auto rounded-lg border ${notice.kind === "error" ? "border-danger/40" : "border-accent-line"} bg-popover/95 px-3.5 py-2.5 text-left font-mono text-xs text-fg shadow-[0_16px_40px_rgba(0,0,0,.6)] backdrop-blur-md`}
        >
          {notice.kind === "error" ? <span className="text-danger">[!]</span> : <span className="text-accent">[ok]</span>} {notice.text}
        </button>
      ))}
    </div>
  );
}
