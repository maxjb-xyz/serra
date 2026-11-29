import type { ButtonHTMLAttributes, HTMLAttributes, ReactNode, SelectHTMLAttributes } from "react";
import { ChevronDown } from "lucide-react";

const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");
export { cx };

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
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; active?: boolean; tone?: "accent" | "danger" | "clip" }) {
  const on = { accent: "bg-accent/12 text-accent", danger: "bg-danger/12 text-danger", clip: "bg-clip/12 text-clip" }[tone];
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cx(
        "inline-flex size-7 shrink-0 items-center justify-center rounded-md transition-colors duration-100 ease-mech",
        active ? on : "text-muted hover:bg-surface-2 hover:text-text",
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
}: {
  value: T | null;
  options: readonly T[];
  onChange: (v: T) => void;
  label: string;
  size?: "sm" | "md";
  render?: (v: T) => ReactNode;
}) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex rounded-md border border-border/60 bg-bg/60 p-0.5">
      {options.map((o) => {
        const on = o === value;
        return (
          <button
            key={o}
            type="button"
            role="radio"
            aria-checked={on}
            onClick={() => onChange(o)}
            className={cx(
              "rounded-[5px] font-medium whitespace-nowrap transition-colors duration-100 ease-mech",
              size === "sm" ? "h-5 px-2 text-2xs" : "h-6 px-2.5 text-xs",
              on ? "bg-surface-2 text-accent shadow-[inset_0_0_0_1px_var(--color-border)]" : "text-muted hover:text-text",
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
          "h-7 w-full min-w-0 cursor-pointer appearance-none truncate rounded-md border bg-surface-2 pr-6 pl-2 text-2xs transition-colors duration-100 outline-none hover:border-muted/50 focus-visible:border-accent",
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
  return (
    <span className="inline-flex items-center gap-1.5" title={`${pct}%${charging ? " (charging)" : ""}`}>
      <span className="relative h-2 w-4 rounded-[2px] border border-muted/60 p-px">
        <span className={cx("block h-full rounded-[1px]", low ? "bg-danger" : "bg-text/80")} style={{ width: `${pct}%` }} />
        <span className="absolute top-1/2 -right-[3px] h-1 w-px -translate-y-1/2 bg-muted/60" />
      </span>
      <span className={cx("font-mono text-2xs tabular", low ? "text-danger" : "text-muted")}>{pct}%</span>
    </span>
  );
}
