import { Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { Button, Card, CardHeader, IconButton, PageHeader, Select, Toggle, cx } from "../components/ui";
import type { Pillar, Scene } from "../lib/types";
import { useStore } from "../state/store";

const PILLARS: Pillar[] = ["Sound", "Clips", "Devices"];

/** Scenes are opt-in. Everything else in Serra works with this page untouched. */
export function Scenes() {
  const s = useStore();
  const [name, setName] = useState("");
  const st = s.scenes;
  return (
    <div className="mx-auto max-w-[1280px] space-y-4 p-5">
      <PageHeader title="Scenes">
        <span className="text-2xs text-muted">Optional</span>
        <Toggle label="Enable scenes" checked={st.enabled} onChange={(v) => s.toggleScenes(v)} />
      </PageHeader>
      <p className="max-w-2xl text-xs text-muted">
        A scene is a named bundle that can override any subset of Sound, Clips and Devices — and leaves the rest alone. Scenes can switch
        automatically when a game is detected, or by hand. Serra is fully usable with scenes off.
      </p>

      <Card className={cx(!st.enabled && "opacity-60")}>
        <CardHeader title="Your scenes" meta={st.enabled ? "Enabled" : "Disabled — nothing here applies"} />
        <ul className="divide-y divide-border/60">
          {st.scenes.map((sc) => (
            <SceneRow key={sc.id} sc={sc} active={st.active === sc.id} />
          ))}
        </ul>
        <form
          className="flex items-center gap-2 border-t border-border/60 px-3.5 py-2.5"
          onSubmit={(e) => {
            e.preventDefault();
            if (name.trim()) s.createScene(name.trim());
            setName("");
          }}
        >
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="New scene name"
            aria-label="New scene name"
            className="h-7 w-56 rounded-md border border-border/60 bg-surface-2 px-2 text-xs outline-none placeholder:text-muted focus-visible:border-accent"
          />
          <Button type="submit" size="sm" disabled={!name.trim()}>
            <Plus className="size-3" /> Add scene
          </Button>
        </form>
      </Card>
    </div>
  );
}

function SceneRow({ sc, active }: { sc: Scene; active: boolean }) {
  const s = useStore();
  const toggle = (p: Pillar) =>
    s.updateScene(sc.id, { overrides: sc.overrides.includes(p) ? sc.overrides.filter((x) => x !== p) : [...sc.overrides, p] });
  return (
    <li className="flex flex-wrap items-center gap-x-5 gap-y-2 px-3.5 py-3">
      <label className="flex w-56 cursor-pointer items-center gap-2.5 whitespace-nowrap">
        <input type="radio" name="active-scene" checked={active} onChange={() => s.setActiveScene(sc.id)} className="accent-accent" />
        <span className={cx("text-sm font-medium", active && s.scenes.enabled && "text-accent")}>{sc.name}</span>
        {sc.builtin && <span className="font-mono text-[10px] text-muted">BUILT-IN</span>}
      </label>
      <div className="flex items-center gap-1" role="group" aria-label={`${sc.name} overrides`}>
        {PILLARS.map((p) => {
          const on = sc.overrides.includes(p);
          return (
            <button
              key={p}
              type="button"
              aria-pressed={on}
              onClick={() => toggle(p)}
              className={cx(
                "h-6 rounded-md border px-2 text-2xs transition-colors duration-100",
                on ? "border-accent/40 bg-accent/10 text-accent" : "border-border/60 text-muted hover:text-text",
              )}
            >
              {p}
            </button>
          );
        })}
      </div>
      <Select
        aria-label={`${sc.name} per-game preset`}
        className="w-48"
        value={sc.gamePresetId ?? ""}
        disabled={!sc.overrides.includes("Sound")}
        onChange={(e) => s.updateScene(sc.id, { gamePresetId: e.target.value || null })}
      >
        <option value="">Sound: current mix</option>
        {s.gamePresets.map((p) => (
          <option key={p.id} value={p.id}>
            Preset: {p.name} ({s.games.find((g) => g.id === p.gameId)?.name ?? p.gameId})
          </option>
        ))}
      </Select>
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1 text-2xs text-muted">
        Auto on:
        {s.games.map((g) => {
          const on = sc.autoGames.includes(g.id);
          return (
            <button
              key={g.id}
              type="button"
              aria-pressed={on}
              onClick={() => s.updateScene(sc.id, { autoGames: on ? sc.autoGames.filter((x) => x !== g.id) : [...sc.autoGames, g.id] })}
              className={cx("rounded px-1.5 py-0.5 transition-colors duration-100", on ? "bg-surface-2 text-text" : "hover:text-text")}
            >
              {g.name}
            </button>
          );
        })}
      </div>
      {!sc.builtin && (
        <IconButton label={`Delete ${sc.name}`} onClick={() => s.deleteScene(sc.id)} className="hover:text-danger">
          <Trash2 className="size-3.5" />
        </IconButton>
      )}
    </li>
  );
}
