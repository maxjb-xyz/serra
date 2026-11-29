import { ArrowUpRight } from "lucide-react";
import { Link } from "react-router";
import { DeviceRow } from "../components/DeviceRow";
import { LastClipStrip } from "../components/LastClipStrip";
import { Mixer } from "../components/Mixer";
import { GamePresetChip, GeneralPresetPicker, SceneBadge } from "../components/Presets";
import { Card, CardHeader } from "../components/ui";
import { useStore } from "../state/store";

/** Works with scenes off: mixer first, last clip, devices. Covers most sessions. */
export function Dashboard() {
  const s = useStore();
  const spatial = { Off: "Spatial off", WindowsSonic: "Windows Sonic", OpenHrtf: "Open HRTF" }[s.mixer.spatial];
  return (
    <div className="mx-auto max-w-[1280px] space-y-4 p-5">
      <div className="flex min-h-8 flex-wrap items-center gap-3">
        <h1 className="text-title-lg font-semibold tracking-tight">Dashboard</h1>
        <SceneBadge />
        <div className="ml-auto">
          <GamePresetChip />
        </div>
      </div>

      <Card>
        <CardHeader
          title="Mixer"
          meta={spatial}
          actions={
            <>
              <GeneralPresetPicker size="sm" />
              <Link
                to="/sound"
                className="ml-1 flex h-6 items-center gap-0.5 rounded-md px-1.5 text-2xs text-muted transition-colors duration-100 hover:bg-surface-2 hover:text-text"
              >
                EQ &amp; mic <ArrowUpRight className="size-3" />
              </Link>
            </>
          }
        />
        <Mixer />
      </Card>

      <div className="grid gap-4">
        <LastClipStrip />
        <DeviceRow />
      </div>
    </div>
  );
}
