import { Clapperboard, Cpu, Layers, LayoutGrid, Settings, SlidersVertical } from "lucide-react";
import type { ComponentType } from "react";
import { NavLink } from "react-router";
import { cx } from "./ui";

type Item = { to: string; label: string; icon: ComponentType<{ className?: string }>; secondary?: boolean };
const primary: Item[] = [
  { to: "/", label: "Home", icon: LayoutGrid },
  { to: "/sound", label: "Sound", icon: SlidersVertical },
  { to: "/clips", label: "Clips", icon: Clapperboard },
  { to: "/devices", label: "Devices", icon: Cpu },
];
const scenes: Item = { to: "/scenes", label: "Scenes", icon: Layers, secondary: true };
const settings: Item = { to: "/settings", label: "Settings", icon: Settings };

function NavItem({ item }: { item: Item }) {
  const Icon = item.icon;
  return (
    <NavLink
      to={item.to}
      end={item.to === "/"}
      className={({ isActive }) =>
        cx(
          "group relative flex w-full flex-col items-center gap-1 rounded-md py-2 transition-colors duration-100 ease-mech",
          isActive ? "text-text" : item.secondary ? "text-muted/70 hover:text-text" : "text-muted hover:text-text",
        )
      }
    >
      {({ isActive }) => (
        <>
          <span
            aria-hidden
            className={cx(
              "absolute top-2 bottom-2 -left-2 w-0.5 rounded-r bg-accent transition-opacity duration-100",
              isActive ? "opacity-100" : "opacity-0",
            )}
          />
          <span className={cx("flex size-8 items-center justify-center rounded-md transition-colors duration-100", isActive ? "bg-surface-2" : "group-hover:bg-surface-2/60")}>
            <Icon className={cx(item.secondary ? "size-[15px]" : "size-4", isActive && "text-accent")} />
          </span>
          <span className={cx("text-[10px] leading-none font-medium", item.secondary && "font-normal")}>{item.label}</span>
        </>
      )}
    </NavLink>
  );
}

export function Sidebar() {
  return (
    <nav aria-label="Main" className="flex w-[68px] shrink-0 flex-col items-center gap-1 border-r border-border/60 bg-surface px-2 py-2.5">
      {primary.map((i) => (
        <NavItem key={i.to} item={i} />
      ))}
      <div className="my-1.5 h-px w-8 bg-border/60" aria-hidden />
      <NavItem item={scenes} />
      <div className="flex-1" />
      <NavItem item={settings} />
    </nav>
  );
}
