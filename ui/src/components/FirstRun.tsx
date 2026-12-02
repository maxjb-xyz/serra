import { Check, Headphones, Keyboard, MonitorUp } from "lucide-react";
import { useState } from "react";
import { useStore } from "../state/store";
import { Button, Kbd, Select } from "./ui";

const LOCAL_FLAG = "serra.firstRunCompleted";

export function FirstRun() {
  const store = useStore();
  const outputs = store.endpoints.filter((endpoint) => endpoint.flow === "Render" && endpoint.present);
  const current = store.channel("Game").endpoint;
  const [output, setOutput] = useState(outputs.some((item) => item.id === current) ? current : outputs[0]?.id ?? "");
  const [capturing, setCapturing] = useState(false);
  const locallyCompleted = localStorage.getItem(LOCAL_FLAG) === "true";

  if (store.settings.firstRunCompleted || locallyCompleted) return null;

  const finish = () => {
    if (output) store.setEndpoint("Game", output);
    localStorage.setItem(LOCAL_FLAG, "true");
    store.setSettings({ firstRunCompleted: true });
  };

  return (
    <div className="fixed inset-0 z-[100] grid place-items-center bg-black/80 p-6 backdrop-blur-sm" role="dialog" aria-modal="true" aria-labelledby="first-run-title">
      <section className="w-full max-w-2xl overflow-hidden rounded-xl border border-white/10 bg-surface shadow-2xl">
        <header className="border-b border-white/8 px-7 py-6">
          <div className="mb-2 font-mono text-[10px] tracking-[.2em] text-accent uppercase">Welcome to Serra</div>
          <h1 id="first-run-title" className="text-2xl font-semibold tracking-tight">Three quick choices, then you’re in.</h1>
          <p className="mt-1 text-sm text-fg-muted">Set the essentials here. Scenes and per-game presets are optional whenever you want them.</p>
        </header>
        <div className="divide-y divide-white/8 px-7">
          <SetupRow icon={<Headphones size={18} />} title="Pick your headset" detail="Serra will route game audio to this output.">
            <Select aria-label="Headset output" value={output} onChange={(event) => setOutput(event.target.value)} className="w-56">
              {outputs.map((endpoint) => <option key={endpoint.id} value={endpoint.id}>{endpoint.name}</option>)}
            </Select>
          </SetupRow>
          <SetupRow icon={<MonitorUp size={18} />} title="Game capture" detail="Clips record your main monitor with your GPU's video encoder, so games keep their frame rate.">
            <span className="flex items-center gap-1.5 text-xs text-fg-muted"><Check size={14} className="text-accent" /> No permission needed yet</span>
          </SetupRow>
          <SetupRow icon={<Keyboard size={18} />} title="Set your clip hotkey" detail="Click, then press the shortcut you want to use in-game.">
            <button type="button" onClick={() => setCapturing(true)} onKeyDown={(event) => {
              if (!capturing) return;
              event.preventDefault();
              const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
              const value = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key].filter(Boolean).join("+");
              store.setBuffer({ hotkey: value });
              setCapturing(false);
            }} className="rounded-md focus-visible:ring-2 focus-visible:ring-accent">
              <Kbd>{capturing ? "Press keys…" : store.buffer.hotkey}</Kbd>
            </button>
          </SetupRow>
        </div>
        <footer className="flex items-center justify-between gap-4 border-t border-white/8 bg-black/15 px-7 py-5">
          <p className="text-xs text-fg-muted">You can change all of this later in Sound, Clips, or Settings.</p>
          <Button variant="accent" onClick={finish} disabled={!output}>Start using Serra</Button>
        </footer>
      </section>
    </div>
  );
}

function SetupRow({ icon, title, detail, children }: { icon: React.ReactNode; title: string; detail: string; children: React.ReactNode }) {
  return <div className="flex min-h-24 items-center gap-4 py-5"><span className="grid size-10 shrink-0 place-items-center rounded-lg bg-accent-soft text-accent">{icon}</span><div className="min-w-0 flex-1"><h2 className="font-medium">{title}</h2><p className="text-xs text-fg-muted">{detail}</p></div>{children}</div>;
}
