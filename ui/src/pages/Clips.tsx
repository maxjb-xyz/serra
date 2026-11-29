import { Pencil, Search, Trash2 } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useMemo, useState } from "react";
import { ClipThumb } from "../components/ClipThumb";
import { ClipActions } from "../components/LastClipStrip";
import { Button, Card, CardHeader, Field, IconButton, Kbd, PageHeader, Select, Toggle, cx } from "../components/ui";
import { bytes, timeAgo, timecode } from "../lib/format";
import type { Encoder } from "../lib/types";
import { useReduceMotion } from "../lib/useReduceMotion";
import { useStore } from "../state/store";
import { motionSpec } from "../theme/tokens";

const ENCODERS: Record<Encoder, string> = { Nvenc: "NVENC (NVIDIA)", Amf: "AMF (AMD)", Qsv: "Quick Sync (Intel)", Software: "Software (x264)" };

export function Clips() {
  const s = useStore();
  const reduce = useReduceMotion();
  const [q, setQ] = useState("");
  const [game, setGame] = useState("");
  const [scene, setScene] = useState("");
  const [editing, setEditing] = useState<string | null>(null);
  const b = s.buffer;

  const games = useMemo(() => [...new Set(s.clips.map((c) => c.game ?? "Desktop"))], [s.clips]);
  const scenes = useMemo(() => [...new Set(s.clips.map((c) => c.scene).filter((x): x is string => !!x))], [s.clips]);
  const shown = s.clips.filter(
    (c) =>
      (!q || c.title.toLowerCase().includes(q.toLowerCase())) &&
      (!game || (c.game ?? "Desktop") === game) &&
      (!scene || c.scene === scene),
  );

  return (
    <div className="mx-auto max-w-[1280px] space-y-4 p-5">
      <PageHeader title="Clips">
        <Button variant="clip" disabled={!b.armed} onClick={() => s.saveClip("Hotkey")}>
          Save last {b.lengthSecs}s <Kbd className="h-4 border-clip/30 bg-transparent px-1 text-[10px] text-clip/80">{b.hotkey}</Kbd>
        </Button>
      </PageHeader>

      <Card>
        <CardHeader title="Replay buffer" meta={b.armed ? `${b.filledSecs}s of ${b.lengthSecs}s held` : "Off"} />
        <div className="grid gap-x-8 px-3.5 py-2 md:grid-cols-2">
          <Field label="Buffer armed" hint="Keeps the last N seconds in memory">
            <Toggle tone="clip" label="Buffer armed" checked={b.armed} onChange={(armed) => s.setBuffer({ armed })} />
          </Field>
          <Field label="Length">
            <Select aria-label="Buffer length" className="w-28" value={b.lengthSecs} onChange={(e) => s.setBuffer({ lengthSecs: Number(e.target.value) })}>
              {[30, 60, 90, 120].map((n) => (
                <option key={n} value={n}>
                  {n} seconds
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Encoder" hint="GPU encoders first, software fallback">
            <Select aria-label="Encoder" className="w-40" value={b.encoder} onChange={(e) => s.setBuffer({ encoder: e.target.value as Encoder })}>
              {Object.entries(ENCODERS).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Hotkey" hint="Global; set in Settings">
            <Kbd>{b.hotkey}</Kbd>
          </Field>
          <Field label="Save to">
            <span className="max-w-64 truncate font-mono text-2xs text-muted">{b.savePath}</span>
          </Field>
        </div>
      </Card>

      <Card>
        <CardHeader
          title="Library"
          meta={`${shown.length} of ${s.clips.length}`}
          actions={
            <>
              <div className="relative">
                <Search className="pointer-events-none absolute top-1/2 left-2 size-3 -translate-y-1/2 text-muted" />
                <input
                  value={q}
                  onChange={(e) => setQ(e.target.value)}
                  placeholder="Search"
                  aria-label="Search clips"
                  className="h-7 w-40 rounded-md border border-border/60 bg-surface-2 pr-2 pl-6 text-2xs outline-none placeholder:text-muted focus-visible:border-accent"
                />
              </div>
              <Select aria-label="Filter by game" className="w-36" value={game} onChange={(e) => setGame(e.target.value)}>
                <option value="">All games</option>
                {games.map((g) => (
                  <option key={g}>{g}</option>
                ))}
              </Select>
              {scenes.length > 0 && (
                <Select aria-label="Filter by scene" className="w-32" value={scene} onChange={(e) => setScene(e.target.value)}>
                  <option value="">Any scene</option>
                  {scenes.map((g) => (
                    <option key={g}>{g}</option>
                  ))}
                </Select>
              )}
            </>
          }
        />
        <ul className="divide-y divide-border/60">
          <AnimatePresence initial={false}>
            {shown.map((c) => (
              <motion.li
                key={c.id}
                layout={!reduce}
                initial={reduce ? false : { opacity: 0, x: -14 }}
                animate={{ opacity: 1, x: 0 }}
                exit={{ opacity: 0 }}
                transition={motionSpec.apply}
                className="flex items-center gap-4 px-3.5 py-2.5"
              >
                <ClipThumb seed={c.thumbSeed} className="w-24 shrink-0" />
                <div className="min-w-0 flex-1">
                  {editing === c.id ? (
                    <input
                      autoFocus
                      defaultValue={c.title}
                      aria-label="Clip title"
                      onBlur={(e) => {
                        s.renameClip(c.id, e.target.value.trim() || c.title);
                        setEditing(null);
                      }}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") (e.target as HTMLInputElement).blur();
                        if (e.key === "Escape") setEditing(null);
                      }}
                      className="h-6 w-full max-w-sm rounded border border-accent/50 bg-surface-2 px-1.5 text-sm outline-none"
                    />
                  ) : (
                    <div className="flex items-center gap-2">
                      <span className={cx("truncate text-sm font-medium", c.id === s.ui.lastSavedClipId && "text-clip")}>{c.title}</span>
                      <IconButton label="Rename" className="size-5" onClick={() => setEditing(c.id)}>
                        <Pencil className="size-3" />
                      </IconButton>
                    </div>
                  )}
                  <div className="mt-0.5 flex flex-wrap gap-x-2 text-2xs text-muted">
                    <span className="font-mono text-text/80 tabular">{timecode(c.durationMs)}</span>
                    <span>{c.game ?? "Desktop"}</span>
                    {c.scene && <span>· {c.scene}</span>}
                    <span>· {timeAgo(c.createdAt)}</span>
                    <span>· {bytes(c.sizeBytes)}</span>
                    <span>· {c.trigger === "AudioPeak" ? "auto (audio peak)" : c.trigger.toLowerCase()}</span>
                  </div>
                </div>
                <ClipActions clip={c} />
                <IconButton label="Delete clip" onClick={() => s.deleteClip(c.id)} className="hover:text-danger">
                  <Trash2 className="size-3.5" />
                </IconButton>
              </motion.li>
            ))}
          </AnimatePresence>
          {shown.length === 0 && <li className="px-3.5 py-8 text-center text-xs text-muted">No clips match.</li>}
        </ul>
      </Card>
      <p className="text-2xs text-muted">Trimmer arrives with serra-capture (M3). Thumbnails are placeholders.</p>
    </div>
  );
}
