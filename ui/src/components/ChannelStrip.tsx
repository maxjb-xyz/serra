import { Gamepad2, Headphones, MessageSquare, Mic, Music2, Plug, SlidersHorizontal, Volume2, VolumeX } from "lucide-react";
import type { ComponentType } from "react";
import { Meter } from "../canvas/Meter";
import { faderDb, pct } from "../lib/format";
import type { Channel } from "../lib/types";
import { useStore } from "../state/store";
import { Fader } from "./Fader";
import { IconButton, Select, cx } from "./ui";

export const CHANNEL_ICON: Record<Channel, ComponentType<{ className?: string }>> = {
  Game: Gamepad2,
  Chat: MessageSquare,
  Media: Music2,
  Mic: Mic,
  Aux: Plug,
};

const SCALE = [0, -6, -12, -24, -36, -48];

export function ChannelStrip({
  channel,
  variant = "compact",
  selected,
  onSelect,
}: {
  channel: Channel;
  variant?: "compact" | "full";
  selected?: boolean;
  onSelect?: () => void;
}) {
  const s = useStore();
  const st = s.channel(channel);
  const isMic = channel === "Mic";
  const options = s.endpoints.filter((e) => e.flow === (isMic ? "Capture" : "Render"));
  const current = s.endpoints.find((e) => e.id === st.endpoint);
  const missing = current && !current.present;
  const Icon = CHANNEL_ICON[channel];
  const full = variant === "full";
  const eqActive = st.eq.enabled && st.eq.bandsDb.some((b) => b !== 0);

  return (
    <div
      className={cx(
        "flex min-w-0 flex-col gap-2.5 px-3 py-3 transition-colors duration-100",
        full && "rounded-md border",
        full && (selected ? "border-accent/40 bg-surface-2/40" : "border-transparent"),
      )}
    >
      <div className="flex items-center gap-2">
        <Icon className={cx("size-3.5 shrink-0", st.muted ? "text-muted/60" : "text-muted")} />
        <span className={cx("text-sm font-medium", st.muted && "text-muted")}>{channel}</span>
        <span className={cx("ml-auto font-mono text-xs tabular", st.muted ? "text-muted/60" : "text-text")}>{pct(st.level)}</span>
      </div>

      <Select
        aria-label={`${channel} ${isMic ? "input" : "output"} device`}
        value={st.endpoint}
        tone={missing ? "danger" : undefined}
        onChange={(e) => s.setEndpoint(channel, e.target.value)}
      >
        {options.map((e) => (
          <option key={e.id} value={e.id}>
            {e.name}
            {!e.present ? " (missing — will rebind)" : ""}
          </option>
        ))}
      </Select>

      <div className={cx("flex items-stretch justify-center gap-1.5", full ? "h-64" : "h-44")}>
        {full && (
          <div className="relative w-5 font-mono text-[9px] text-muted/70 select-none" aria-hidden>
            {SCALE.map((db) => (
              <span
                key={db}
                className="absolute right-0 translate-y-1/2 leading-none tabular"
                // Matches the meter's -60..0 dB scale (minus the 5px clip lamp).
                style={{ bottom: `calc(${((db + 60) / 60) * 100}% - ${((db + 60) / 60) * 5}px)` }}
              >
                {db === 0 ? "0" : db}
              </span>
            ))}
          </div>
        )}
        <Meter channel={channel} stereo={!isMic} className={cx("h-full", isMic ? "w-[7px]" : "w-3")} aria-label={`${channel} meter`} />
        <Fader
          value={st.level}
          onChange={(v) => s.setLevel(channel, v)}
          resetValue={0.75}
          dimmed={st.muted}
          applyEpoch={s.ui.applyEpoch}
          label={`${channel} level`}
          valueText={(v) => `${pct(v)} percent, ${faderDb(v)} dB`}
        />
      </div>

      <div className="flex items-center gap-1">
        <IconButton
          label={st.muted ? `Unmute ${channel}` : `Mute ${channel}`}
          active={st.muted}
          tone="danger"
          aria-pressed={st.muted}
          onClick={() => s.toggleMute(channel)}
        >
          {st.muted ? (isMic ? <Mic className="size-3.5" /> : <VolumeX className="size-3.5" />) : <Volume2 className="size-3.5" />}
        </IconButton>
        {full && (
          <IconButton label={`Edit ${channel} EQ`} active={selected} onClick={onSelect} aria-pressed={selected}>
            <SlidersHorizontal className="size-3.5" />
          </IconButton>
        )}
        {!full && eqActive && <span className="rounded bg-surface-2 px-1 font-mono text-[10px] text-muted">EQ</span>}
        <span className={cx("ml-auto font-mono text-2xs tabular", st.muted ? "text-danger/80" : "text-muted")}>
          {st.muted ? "MUTED" : `${faderDb(st.level)} dB`}
        </span>
      </div>

      {full && !isMic && (
        <div className="flex items-center gap-2 border-t border-border/60 pt-2.5">
          <Headphones className="size-3 shrink-0 text-muted" aria-hidden />
          <Fader
            orientation="horizontal"
            thumb="dot"
            value={s.mixer.monitor.sends[channel]}
            onChange={(v) => s.setMonitor({ sends: { ...s.mixer.monitor.sends, [channel]: v } })}
            resetValue={1}
            label={`${channel} monitor send`}
            valueText={(v) => `${pct(v)} percent`}
          />
          <span className="w-6 text-right font-mono text-2xs text-muted tabular">{pct(s.mixer.monitor.sends[channel])}</span>
        </div>
      )}
      {full && isMic && (
        <div className="flex h-[33px] items-center gap-2 border-t border-border/60 pt-2.5 text-2xs text-muted">
          <Headphones className="size-3 shrink-0" aria-hidden />
          Sidetone off
        </div>
      )}
    </div>
  );
}
