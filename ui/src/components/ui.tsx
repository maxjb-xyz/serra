import type { ButtonHTMLAttributes, CSSProperties, HTMLAttributes, ReactNode, SelectHTMLAttributes } from "react";
import { ChevronDown } from "lucide-react";

const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");
export { cx };

export function Panel({ title, action, children, className = "" }: { title?: ReactNode; action?: ReactNode; children: ReactNode; className?: string }) {
  return <section className={cx("panel", className)}>{title !== undefined && <div className="panel-head"><h2 className="m-0 text-sm font-medium">{title}</h2>{action}</div>}{children}</section>;
}

export function Card({ className, children, ...rest }: { className?: string; children: ReactNode } & HTMLAttributes<HTMLElement>) {
  return (
    <section className={cx("rounded-lg border border-border/60 bg-surface", className)} {...rest}>
      {children}
    </section>
  );
}

export function CardHeader({ title, meta, actions, className }: { title: ReactNode; meta?: ReactNode; actions?: ReactNode; className?: string }) {
  return (
    <header className={cx("flex h-10 items-center gap-3 border-b border-border/60 px-3.5", className)}>
      <h2 className="text-xs font-medium tracking-wide text-muted uppercase">{title}</h2>
      {meta && <div className="text-2xs text-muted">{meta}</div>}
      <div className="ml-auto flex items-center gap-1.5">{actions}</div>
    </header>
  );
}

export function PageHeader({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="flex min-h-9 flex-wrap items-center gap-3">
      <h1 className="text-title-lg font-semibold tracking-tight">{title}</h1>
      <div className="ml-auto flex flex-wrap items-center gap-2">{children}</div>
    </div>
  );
}

type BtnVariant = "default" | "ghost" | "accent" | "clip" | "danger";
export function Button({
  variant = "default",
  size = "md",
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: BtnVariant; size?: "sm" | "md" }) {
  const v: Record<BtnVariant, string> = {
    default: "border border-border/60 bg-surface-2 text-text hover:border-muted/50",
    ghost: "text-muted hover:bg-surface-2 hover:text-text",
    accent: "border border-accent/40 bg-accent/10 text-accent hover:bg-accent/15",
    clip: "border border-clip/40 bg-clip/10 text-clip hover:bg-clip/15",
    danger: "border border-danger/40 bg-danger/10 text-danger hover:bg-danger/15",
  };
  return (
    <button
      type="button"
      className={cx(
        "inline-flex shrink-0 items-center justify-center gap-1.5 rounded-md font-medium whitespace-nowrap transition-colors duration-100 ease-mech disabled:pointer-events-none disabled:opacity-40",
        size === "sm" ? "h-6 px-2 text-2xs" : "h-7 px-2.5 text-xs",
        v[variant],
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

export function IconButton({
  label,
  active,
  tone = "accent",
  className,
  children,
  bordered,
  danger,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; active?: boolean; tone?: "accent" | "danger" | "clip"; bordered?: boolean; danger?: boolean }) {
  const on = { accent: "bg-accent/12 text-accent", danger: "bg-danger/12 text-danger", clip: "bg-clip/12 text-clip" }[tone];
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cx(
        "inline-flex size-7 shrink-0 items-center justify-center rounded-md transition-colors duration-100 ease-mech",
        active ? on : "text-fg-muted hover:bg-white/6 hover:text-fg",
        bordered && "border border-white/8",
        danger && "border-danger/50 text-danger",
        "focus-visible:ring-2 focus-visible:ring-accent",
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

export function Toggle({
  checked,
  onChange,
  label,
  tone = "accent",
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  tone?: "accent" | "clip";
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cx(
        "relative inline-flex h-4 w-7 shrink-0 items-center rounded-full border transition-colors duration-100 ease-mech disabled:opacity-40",
        checked ? (tone === "clip" ? "border-clip/50 bg-clip/20" : "border-accent/50 bg-accent/20") : "border-border bg-surface-2",
      )}
    >
      <span
        className={cx(
          "absolute top-1/2 size-2.5 -translate-y-1/2 rounded-full transition-[left,background-color] duration-100 ease-mech",
          checked ? cx("left-[14px]", tone === "clip" ? "bg-clip" : "bg-accent") : "left-[2px] bg-muted",
        )}
      />
    </button>
  );
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
  size = "md",
  render,
  mono = false,
}: {
  value: T | null;
  options: readonly T[];
  onChange: (v: T) => void;
  label: string;
  size?: "sm" | "md";
  render?: (v: T) => ReactNode;
  mono?: boolean;
}) {
  return (
    <div role="group" aria-label={label} className="inline-flex rounded-[9px] border border-white/8 p-[3px]">
      {options.map((o) => {
        const on = o === value;
        return (
          <button
            key={o}
            type="button"
            aria-pressed={on}
            onClick={() => onChange(o)}
            className={cx(
              "rounded-[5px] font-medium whitespace-nowrap transition-colors duration-100 ease-mech",
              mono && "font-mono",
              size === "sm" ? "h-5 px-2 text-2xs" : "h-6 px-2.5 text-xs",
              on ? "bg-accent-soft text-fg" : "text-fg-muted hover:text-fg",
              "focus-visible:ring-2 focus-visible:ring-accent",
            )}
          >
            {render ? render(o) : o}
          </button>
        );
      })}
    </div>
  );
}

export function Select({ className, children, tone, ...rest }: SelectHTMLAttributes<HTMLSelectElement> & { tone?: "danger" }) {
  return (
    <div className={cx("relative min-w-0", className)}>
      <select
        className={cx(
          "h-7 w-full min-w-0 cursor-pointer appearance-none bg-none truncate rounded-md border bg-surface-2 pr-6 pl-2 text-2xs transition-colors duration-100 outline-none hover:border-muted/50 focus-visible:border-accent",
          tone === "danger" ? "border-danger/50 text-danger" : "border-border/60 text-text",
        )}
        {...rest}
      >
        {children}
      </select>
      <ChevronDown className="pointer-events-none absolute top-1/2 right-1.5 size-3 -translate-y-1/2 text-muted" />
    </div>
  );
}

export function Kbd({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <kbd
      className={cx(
        "inline-flex h-5 items-center rounded border border-border/60 bg-bg/60 px-1.5 font-mono text-2xs text-muted",
        className,
      )}
    >
      {children}
    </kbd>
  );
}

export function Dot({ tone, className }: { tone: "accent" | "clip" | "danger" | "muted"; className?: string }) {
  const t = { accent: "bg-accent", clip: "bg-clip", danger: "bg-danger", muted: "bg-muted/60" }[tone];
  return <span aria-hidden className={cx("inline-block size-1.5 shrink-0 rounded-full", t, className)} />;
}

export function Field({ label, hint, children }: { label: ReactNode; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex min-h-9 items-center gap-3 py-1">
      <div className="min-w-0 flex-1">
        <div className="text-xs text-text">{label}</div>
        {hint && <div className="text-2xs text-muted">{hint}</div>}
      </div>
      <div className="flex shrink-0 items-center gap-2">{children}</div>
    </div>
  );
}

export function Battery({ pct, charging }: { pct: number | null; charging?: boolean }) {
  if (pct === null) return <span className="font-mono text-2xs text-muted">—</span>;
  const low = pct <= 20;
  const filled = Math.ceil(pct / 25);
  return <span className={cx("font-mono text-xs", low ? "text-danger" : "text-fg-muted")} title={`${pct}%${charging ? " (charging)" : ""}`}>{"▮".repeat(filled)}{"▯".repeat(4 - filled)} {pct}%</span>;
}

export function Slider({ value, onChange, color, label, min = 0, max = 100 }: { value: number; onChange: (value: number) => void; color: string; label: string; min?: number; max?: number }) {
  const percent = ((value - min) / (max - min)) * 100;
  return <input type="range" min={min} max={max} value={value} aria-label={label} onChange={(event) => onChange(+event.target.value)} className="slider" style={{ "--c": color, "--p": `${percent}%` } as CSSProperties} />;
}

export function BlockMeter({ level, color, cells = 26 }: { level: number; color: string; cells?: number }) {
  const on = Math.round(Math.max(0, Math.min(1, level)) * cells);
  return <div aria-hidden="true" className="overflow-hidden whitespace-nowrap font-mono text-xs leading-none tracking-[-1px]"><span style={{ color, textShadow: `0 0 8px ${color}` }}>{"▮".repeat(on)}</span><span className="text-[#24252a]">{"▮".repeat(cells - on)}</span></div>;
}

/** An empty list, drawn as a small ASCII box so it fits Serra's look. */
export function EmptyState({ title, hint, art = DEFAULT_ART }: { title: string; hint: ReactNode; art?: string }) {
  return (
    <div className="flex flex-col items-center gap-3 px-6 py-10 text-center">
      <pre aria-hidden="true" className="m-0 font-mono text-[11px] leading-[1.15] text-accent/70">{art}</pre>
      <div className="font-medium">{title}</div>
      <div className="max-w-md text-xs text-fg-muted">{hint}</div>
    </div>
  );
}

const DEFAULT_ART = String.raw`.-----------.
|  . : . :  |
|  : (  ) . |
|  . : . :  |
'-----------'`;

export const CLIP_ART = String.raw`.---------------.
| [>]  --:--:-- |
|  . :: .  : .  |
'---------------'`;

export const DEVICE_ART = String.raw`   .-----.
  /  |  \
 |   o   |
 |       |
  '-----'`;
