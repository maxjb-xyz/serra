import { NavLink } from "react-router";
import { Clapperboard, Layers, LayoutGrid, Mouse, Settings, SlidersVertical, type LucideIcon } from "lucide-react";

// Icon rail, 72px. Two groups (Overview, Modules) split by a hairline; Settings pinned bottom.
// Labels live in aria-label + title (tooltip). No logo, no version number here.

type Item = { to: string; label: string; Icon: LucideIcon };
const GROUPS: { label: string; items: Item[] }[] = [
  { label: "Overview", items: [
    { to: "/", label: "Home", Icon: LayoutGrid },
    { to: "/scenes", label: "Scenes", Icon: Layers },
  ]},
  { label: "Modules", items: [
    { to: "/sound", label: "Sound", Icon: SlidersVertical },
    { to: "/clips", label: "Clips", Icon: Clapperboard },
    { to: "/devices", label: "Devices", Icon: Mouse },
  ]},
];

function RailLink({ to, label, Icon }: Item) {
  return (
    <NavLink
      to={to} end={to === "/"} aria-label={label} title={label}
      className={({ isActive }) =>
        `grid size-11 place-items-center rounded-[11px] transition-colors ${
          isActive ? "bg-accent-soft text-accent shadow-[inset_0_0_0_1px_var(--accent-line),0_0_24px_var(--accent-soft)]"
                   : "text-fg-muted hover:bg-white/5 hover:text-white"}`}
    >
      <Icon size={19} strokeWidth={1.9} aria-hidden="true" />
    </NavLink>
  );
}
export function Sidebar() {
  return (
    <nav aria-label="Main" className="flex w-[72px] shrink-0 flex-col items-center gap-2.5 border-r border-white/7 bg-black/60 px-3 py-3.5 backdrop-blur-md">
      {GROUPS.map((g, i) => (
        <div key={g.label} role="group" aria-label={g.label}
          className={`flex w-full flex-col items-center gap-1 ${i ? "border-t border-white/7 pt-2.5" : ""}`}>
          {g.items.map((it) => <RailLink key={it.to} {...it} />)}
        </div>
      ))}
      <div className="flex-1" />
      <RailLink to="/settings" label="Settings" Icon={Settings} />
    </nav>
  );
}
