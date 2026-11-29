import { RotateCcw } from "lucide-react";
import { useMemo, useState } from "react";
import { Meter } from "../canvas/Meter";
import { Fader } from "../components/Fader";
import { Mixer } from "../components/Mixer";
import { GamePresetChip, GeneralPresetPicker, SceneBadge } from "../components/Presets";
import { Button, Card, CardHeader, Field, PageHeader, Segmented, Select, Toggle, cx } from "../components/ui";
import { hz, signedDb } from "../lib/format";
import type { Channel, NoiseSuppression, SpatialMode } from "../lib/types";
import { EQ_BANDS_HZ } from "../lib/types";
import { useApplyFade } from "../lib/useApplyFade";
import { useStore } from "../state/store";

export function Sound() {
  const [selected, setSelected] = useState<Channel>("Game");
  return (
    <div className="mx-auto max-w-[1280px] space-y-4 p-5">
      <PageHeader title="Sound">
        <SceneBadge />
        <GamePresetChip />
      </PageHeader>

      <Card>
        <CardHeader title="Channels" meta="Level · mute · output · monitor send" actions={<GeneralPresetPicker size="sm" />} />
        <Mixer variant="full" selected={selected} onSelect={setSelected} />
      </Card>

      <div className="grid gap-4 lg:grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)]">
        <EqPanel channel={selected} onChannel={setSelected} />
        <div className="space-y-4">
          <MicChainPanel />
          <SpatialMonitorPanel />
        </div>
      </div>

      <GamePresetsPanel />
    </div>
  );
}

// ───────────────────────────── EQ ─────────────────────────────

const EQ_W = 600;
const EQ_H = 132;
const DB_RANGE = 12;
const F_LO = 20;
const F_HI = 20000;
const xOf = (f: number) => (Math.log10(f / F_LO) / Math.log10(F_HI / F_LO)) * EQ_W;
const yOf = (db: number) => EQ_H / 2 - (db / DB_RANGE) * (EQ_H / 2 - 8);

/** Approximate graphic-EQ response: one Gaussian bump per band in log-frequency. */
function curvePath(bands: number[]): string {
  const pts: string[] = [];
  for (let i = 0; i <= 120; i++) {
    const f = F_LO * Math.pow(F_HI / F_LO, i / 120);
    let db = 0;
    bands.forEach((g, b) => {
      const d = Math.log2(f / (EQ_BANDS_HZ[b] ?? 1000));
      db += g * Math.exp(-(d * d) / (2 * 0.42 * 0.42));
    });
    db = Math.max(-DB_RANGE, Math.min(DB_RANGE, db));
    pts.push(`${xOf(f).toFixed(1)},${yOf(db).toFixed(1)}`);
  }
  return `M${pts.join(" L")}`;
}

function EqPanel({ channel, onChannel }: { channel: Channel; onChannel: (c: Channel) => void }) {
  const s = useStore();
  const st = s.channel(channel);
  const scope = useApplyFade<HTMLDivElement>(s.ui.applyEpoch, s.ui.applyTouchedSound);
  const path = useMemo(() => curvePath(st.eq.bandsDb), [st.eq.bandsDb]);
  const on = st.eq.enabled;

  return (
    <Card>
      <CardHeader
        title="Equalizer"
        actions={
          <>
            <Segmented size="sm" label="EQ channel" value={channel} options={["Game", "Chat", "Media", "Mic", "Aux"] as const} onChange={onChannel} />
            <Button size="sm" variant="ghost" onClick={() => s.resetEq(channel)} title="Flatten all bands">
              <RotateCcw className="size-3" /> Flat
            </Button>
            <Toggle label={`${channel} EQ enabled`} checked={on} onChange={(v) => s.setEqEnabled(channel, v)} />
          </>
        }
      />
      <div ref={scope} className={cx("space-y-3 p-3.5 transition-opacity duration-100", !on && "opacity-50")}>
        <svg viewBox={`0 0 ${EQ_W} ${EQ_H}`} className="h-[132px] w-full" preserveAspectRatio="none" aria-label={`${channel} EQ response`} role="img">
          {[12, 6, 0, -6, -12].map((db) => (
            <line key={db} x1={0} x2={EQ_W} y1={yOf(db)} y2={yOf(db)} className={db === 0 ? "stroke-border" : "stroke-border/50"} strokeWidth={1} vectorEffect="non-scaling-stroke" strokeDasharray={db === 0 ? undefined : "2 4"} />
          ))}
          {EQ_BANDS_HZ.map((f) => (
            <line key={f} x1={xOf(f)} x2={xOf(f)} y1={0} y2={EQ_H} className="stroke-border/40" strokeWidth={1} vectorEffect="non-scaling-stroke" />
          ))}
          <path d={`${path} L${EQ_W},${yOf(0)} L0,${yOf(0)} Z`} className="fill-accent/[0.07]" />
          <path d={path} className={on ? "fill-none stroke-accent" : "fill-none stroke-muted"} strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
          {EQ_BANDS_HZ.map((f, i) => (
            <circle key={f} cx={xOf(f)} cy={yOf(st.eq.bandsDb[i] ?? 0)} r={2.5} className={on ? "fill-bg stroke-accent" : "fill-bg stroke-muted"} strokeWidth={1} vectorEffect="non-scaling-stroke" />
          ))}
        </svg>
        <div className="grid grid-cols-10">
          {EQ_BANDS_HZ.map((f, i) => {
            const v = st.eq.bandsDb[i] ?? 0;
            return (
              <div key={f} className="flex flex-col items-center gap-1.5">
                <span className={cx("font-mono text-2xs tabular", v === 0 ? "text-muted" : "text-text")}>{signedDb(v)}</span>
                <div className="h-28">
                  <Fader
                    value={v}
                    min={-12}
                    max={12}
                    step={0.5}
                    bipolar
                    resetValue={0}
                    disabled={!on}
                    applyEpoch={s.ui.applyEpoch}
                    onChange={(db) => s.setEqBand(channel, i, db)}
                    label={`${channel} EQ ${hz(f)} Hz`}
                    valueText={(db) => `${signedDb(db)} dB`}
                  />
                </div>
                <span className="font-mono text-[10px] text-muted">{hz(f)}</span>
              </div>
            );
          })}
        </div>
      </div>
    </Card>
  );
}

// ───────────────────────────── Mic chain ─────────────────────────────

function MicChainPanel() {
  const s = useStore();
  const m = s.mixer.mic;
  const gatePos = ((m.gateThresholdDb + 60) / 60) * 100;
  return (
    <Card>
      <CardHeader title="Mic chain" meta="gain → gate → suppression → limiter" />
      <div className="space-y-1 p-3.5 pt-3">
        <div className="relative mb-2 h-2.5">
          <Meter channel="Mic" stereo={false} orientation="horizontal" segmented={false} className="h-full w-full" aria-label="Mic input meter" />
          {m.gateEnabled && (
            <span
              aria-hidden
              title={`Gate ${m.gateThresholdDb} dB`}
              className="absolute -top-1 -bottom-1 w-px bg-text/70"
              style={{ left: `${Math.max(0, Math.min(100, gatePos))}%` }}
            />
          )}
        </div>
        <SliderField label="Input gain" value={m.gainDb} min={-12} max={24} step={0.5} unit="dB" onChange={(gainDb) => s.setMic({ gainDb })} reset={0} />
        <Field label="Noise gate">
          <Toggle label="Noise gate" checked={m.gateEnabled} onChange={(gateEnabled) => s.setMic({ gateEnabled })} />
        </Field>
        <SliderField
          label="Gate threshold"
          value={m.gateThresholdDb}
          min={-80}
          max={0}
          step={1}
          unit="dB"
          disabled={!m.gateEnabled}
          onChange={(gateThresholdDb) => s.setMic({ gateThresholdDb })}
          reset={-48}
        />
        <Field label="Noise suppression" hint="Open models, runs locally">
          <Segmented<NoiseSuppression>
            size="sm"
            label="Noise suppression"
            value={m.noiseSuppression}
            options={["Off", "RNNoise", "DeepFilterNet"]}
            render={(v) => (v === "DeepFilterNet" ? "DeepFilter" : v)}
            onChange={(noiseSuppression) => s.setMic({ noiseSuppression })}
          />
        </Field>
        <Field label="Limiter">
          <Toggle label="Limiter" checked={m.limiterEnabled} onChange={(limiterEnabled) => s.setMic({ limiterEnabled })} />
        </Field>
        <SliderField
          label="Ceiling"
          value={m.limiterCeilingDb}
          min={-12}
          max={0}
          step={0.5}
          unit="dB"
          disabled={!m.limiterEnabled}
          onChange={(limiterCeilingDb) => s.setMic({ limiterCeilingDb })}
          reset={-1}
        />
      </div>
    </Card>
  );
}

function SliderField({
  label,
  value,
  min,
  max,
  step,
  unit,
  onChange,
  disabled,
  reset,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  unit: string;
  onChange: (v: number) => void;
  disabled?: boolean;
  reset?: number;
}) {
  return (
    <div className={cx("flex h-8 items-center gap-3", disabled && "opacity-50")}>
      <span className="w-28 shrink-0 text-xs">{label}</span>
      <Fader orientation="horizontal" thumb="dot" value={value} min={min} max={max} step={step} onChange={onChange} disabled={disabled} resetValue={reset} label={label} valueText={(v) => `${v} ${unit}`} />
      <span className="w-14 shrink-0 text-right font-mono text-2xs text-muted tabular">
        {signedDb(Number(value.toFixed(1)))} {unit}
      </span>
    </div>
  );
}

// ───────────────────────────── Spatial + monitor ─────────────────────────────

function SpatialMonitorPanel() {
  const s = useStore();
  const renders = s.endpoints.filter((e) => e.flow === "Render");
  return (
    <Card>
      <CardHeader title="Spatial & monitor" />
      <div className="space-y-1 px-3.5 py-2">
        <Field label="Spatial (Game)" hint="Windows Sonic or open HRTF (OpenAL Soft / SOFA)">
          <Segmented<SpatialMode>
            size="sm"
            label="Spatial mode"
            value={s.mixer.spatial}
            options={["Off", "WindowsSonic", "OpenHrtf"]}
            render={(v) => ({ Off: "Off", WindowsSonic: "Sonic", OpenHrtf: "HRTF" })[v]}
            onChange={s.setSpatial}
          />
        </Field>
        <Field label="Monitor output" hint="Headphone mix; sends per channel above">
          <Select aria-label="Monitor output" className="w-44" value={s.mixer.monitor.endpoint} onChange={(e) => s.setMonitor({ endpoint: e.target.value })}>
            {renders.map((e) => (
              <option key={e.id} value={e.id}>
                {e.name}
              </option>
            ))}
          </Select>
        </Field>
      </div>
    </Card>
  );
}

// ───────────────────────────── Per-game presets ─────────────────────────────

function GamePresetsPanel() {
  const s = useStore();
  const applied = s.mixer.appliedPreset?.kind === "Game" ? s.mixer.appliedPreset.presetId : null;
  const gameName = (id: string) => s.games.find((g) => g.id === id)?.name ?? id;
  return (
    <Card>
      <CardHeader title="Per-game presets" meta="Auto-apply on launch or pick by hand · plain JSON, forkable" />
      <ul className="grid divide-border/60 sm:grid-cols-2 xl:grid-cols-3">
        {s.gamePresets.map((p) => {
          const on = p.id === applied;
          return (
            <li key={p.id} className="flex items-start gap-3 border-b border-border/60 px-3.5 py-3">
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className={cx("truncate text-xs font-medium", on && "text-accent")}>{p.name}</span>
                  {p.source === "User" && <span className="rounded bg-surface-2 px-1 font-mono text-[10px] text-muted">FORK</span>}
                </div>
                <div className="text-2xs text-muted">{gameName(p.gameId)}</div>
                <div className="mt-1 line-clamp-2 text-2xs text-muted/80">{p.description}</div>
              </div>
              <Button size="sm" variant={on ? "accent" : "default"} onClick={() => s.applyGamePreset(p.id)}>
                {on ? "Applied" : "Apply"}
              </Button>
            </li>
          );
        })}
      </ul>
    </Card>
  );
}
