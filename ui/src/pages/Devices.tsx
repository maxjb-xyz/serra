import { useSearchParams } from "react-router";
import { ConnectionDot, DEVICE_ICON } from "../components/DeviceRow";
import { Fader } from "../components/Fader";
import { Battery, Card, CardHeader, Field, PageHeader, Segmented, Toggle, cx } from "../components/ui";
import type { Device } from "../lib/types";
import { useStore } from "../state/store";

export function Devices() {
  const s = useStore();
  const [params, setParams] = useSearchParams();
  const sel = s.devices.find((d) => d.id === params.get("d")) ?? s.devices[0];

  return (
    <div className="mx-auto max-w-[1280px] space-y-4 p-5">
      <PageHeader title="Devices">
        <span className="text-2xs text-muted">Standalone profiles · scenes may apply them, or leave devices alone</span>
      </PageHeader>
      <div className="grid gap-4 md:grid-cols-[240px_minmax(0,1fr)]">
        <Card className="h-fit">
          <ul className="p-1.5">
            {s.devices.map((d) => {
              const Icon = DEVICE_ICON[d.kind];
              const on = d.id === sel?.id;
              return (
                <li key={d.id}>
                  <button
                    type="button"
                    onClick={() => setParams({ d: d.id })}
                    aria-current={on || undefined}
                    className={cx(
                      "flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-left transition-colors duration-100",
                      on ? "bg-surface-2" : "hover:bg-surface-2/50",
                    )}
                  >
                    <Icon className={cx("size-4", on ? "text-accent" : "text-muted")} />
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-xs font-medium">{d.name}</div>
                      <ConnectionDot d={d} />
                    </div>
                    <Battery pct={d.connection === "Disconnected" ? null : d.battery} />
                  </button>
                </li>
              );
            })}
          </ul>
        </Card>
        {sel && <DeviceDetail d={sel} />}
      </div>
    </div>
  );
}

function DeviceDetail({ d }: { d: Device }) {
  const s = useStore();
  const off = d.connection === "Disconnected";
  const up = (p: Partial<Device>) => s.updateDevice(d.id, p);
  return (
    <Card className={cx(off && "opacity-70")}>
      <CardHeader title={`${d.vendor} ${d.name}`} meta={`${d.kind} · ${d.protocol === "Via" ? "VIA" : d.protocol === "OpenRgb" ? "OpenRGB" : "HID"}`} actions={<ConnectionDot d={d} />} />
      {off && <div className="border-b border-border/60 bg-danger/[0.06] px-3.5 py-2 text-2xs text-danger">Disconnected. Settings are remembered and re-applied when it reconnects.</div>}
      <div className="space-y-1 px-3.5 py-2">
        <Field label="Battery" hint={d.battery === null ? "Not reported by this device" : d.charging ? "Charging" : undefined}>
          <Battery pct={d.battery} charging={d.charging} />
        </Field>
        {d.dpiStages && d.dpi !== undefined && (
          <>
            <Field label="DPI" hint="Active stage">
              <Segmented
                size="sm"
                label="DPI stage"
                value={String(d.dpi)}
                options={d.dpiStages.map(String)}
                render={(v) => <span className="font-mono">{v}</span>}
                onChange={(v) => up({ dpi: Number(v) })}
              />
            </Field>
            <div className="flex h-8 items-center gap-3">
              <span className="w-28 shrink-0 text-xs">Fine DPI</span>
              <Fader orientation="horizontal" thumb="dot" value={d.dpi} min={100} max={26000} step={50} onChange={(dpi) => up({ dpi })} disabled={off} label="DPI" valueText={(v) => `${v} DPI`} />
              <span className="w-16 text-right font-mono text-2xs text-text tabular">{d.dpi}</span>
            </div>
          </>
        )}
        {d.pollingHz !== undefined && (
          <Field label="Polling rate">
            <Segmented
              size="sm"
              label="Polling rate"
              value={String(d.pollingHz)}
              options={["125", "500", "1000", "4000", "8000"]}
              render={(v) => <span className="font-mono">{v}</span>}
              onChange={(v) => up({ pollingHz: Number(v) })}
            />
          </Field>
        )}
        {d.lighting && (
          <>
            <Field label="Lighting" hint="OpenRGB">
              <Toggle label="Lighting" checked={d.lighting.enabled} onChange={(enabled) => up({ lighting: { ...d.lighting!, enabled, effect: enabled && d.lighting!.effect === "Off" ? "Static" : d.lighting!.effect } })} />
            </Field>
            <Field label="Effect">
              <Segmented
                size="sm"
                label="Lighting effect"
                value={d.lighting.effect}
                options={["Static", "Breathing", "Wave", "Off"] as const}
                onChange={(effect) => up({ lighting: { ...d.lighting!, effect, enabled: effect !== "Off" } })}
              />
            </Field>
            <div className={cx("flex h-8 items-center gap-3", !d.lighting.enabled && "opacity-50")}>
              <span className="w-28 shrink-0 text-xs">Brightness</span>
              <Fader orientation="horizontal" thumb="dot" value={d.lighting.brightness} disabled={!d.lighting.enabled} onChange={(brightness) => up({ lighting: { ...d.lighting!, brightness } })} label="Brightness" />
              <span className="w-16 text-right font-mono text-2xs text-muted tabular">{Math.round(d.lighting.brightness * 100)}%</span>
            </div>
          </>
        )}
        <Field label="Macros & keybinds" hint={d.protocol === "Via" ? "Edited through VIA protocol" : "Coming in M4"}>
          <span className="text-2xs text-muted">—</span>
        </Field>
      </div>
    </Card>
  );
}
