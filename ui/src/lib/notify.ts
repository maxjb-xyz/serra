/** A tiny app-wide bus for user-visible messages (errors from the backend, mostly). */

export interface Notice {
  id: number;
  text: string;
  kind: "error" | "info";
}

type Listener = (notice: Notice) => void;
const listeners = new Set<Listener>();
let next = 1;

export function notify(text: string, kind: Notice["kind"] = "error") {
  const notice = { id: next++, text, kind };
  listeners.forEach((listener) => listener(notice));
}

export function onNotice(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Exports a clip and says where it went. */
export async function exportClipAndTell(run: () => Promise<string>) {
  try {
    notify(`Exported to ${await run()}`, "info");
  } catch (error) {
    notify(errorText(error));
  }
}

/** Runs a fire-and-forget call, showing its error if it fails. */
export function attempt(run: () => Promise<unknown>) {
  run().catch((error) => notify(errorText(error)));
}

/** Turns whatever a failed call threw into one readable line. */
export function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  try {
    return JSON.stringify(error);
  } catch {
    return String(error);
  }
}
