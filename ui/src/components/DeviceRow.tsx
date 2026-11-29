import { Headphones, Keyboard, Mouse, Speaker } from "lucide-react";
import type { ComponentType } from "react";
import { Link } from "react-router";
import type { Device, DeviceKind } from "../lib/types";
import { useApplyFade } from "../lib/useApplyFade";
import { useStore } from "../state/store";
import { Battery, Card, CardHeader, cx } from "./ui";

export const DEVICE_ICON: Record<DeviceKind, ComponentType<{ className?: string }>> = {
  Mouse,
  Keyboard,
  Headset: Headphones,
  Dac: Speaker,
};

export function ConnectionDot({ d }: { d: Device }) {
  const off = d.connection === "Disconnected";
  return (
    <span className="inline-flex items-center gap-1.5 text-2xs text-muted" title={d.connection}>
      <span className={cx("size-1.5 rounded-full", off ? "bg-danger" : "bg-accent")} aria-hidden />
      {off ? "Disconnected" : d.connection}
    </span>
  );
}

export function DeviceRow() {
  const s = useStore();
  const scope = useApplyFade<HTMLDivElement>(s.ui.applyEpoch, s.ui.applyTouchedDevices);
  return (
    <Card>
      <CardHeader
        title="Devices"
        meta={`${s.devices.filter((d) => d.connection !== "Disconnected").length} connected`}
        actions={
          <Link to="/devices" className="text-2xs text-muted hover:text-text">
            Manage
          </Link>
        }
      />
      <div ref={scope} className="grid grid-cols-3 divide-x divide-border/60">
        {s.devices.map((d) => {
          const Icon = DEVICE_ICON[d.kind];
          const off = d.connection === "Disconnected";
          return (
            <Link
              key={d.id}
              to={`/devices?d=${d.id}`}
              className={cx("flex min-w-0 items-center gap-3 px-3.5 py-3 transition-colors duration-100 hover:bg-surface-2/50", off && "opacity-60")}
            >
              <span className="flex size-8 shrink-0 items-center justify-center rounded-md border border-border/60 bg-surface-2">
                <Icon className="size-4 text-muted" />
              </span>
              <div className="min-w-0 flex-1">
                <div className="truncate text-xs font-medium">{d.name}</div>
                <ConnectionDot d={d} />
              </div>
              <div className="flex flex-col items-end gap-1">
                <Battery pct={off ? null : d.battery} charging={d.charging} />
                {d.dpi && !off && <span className="font-mono text-[10px] text-muted tabular">{d.dpi} DPI</span>}
              </div>
            </Link>
          );
        })}
      </div>
    </Card>
  );
}
