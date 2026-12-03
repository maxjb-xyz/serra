import { Outlet } from "react-router";
import type { ReactNode } from "react";
import { AsciiField } from "../canvas/AsciiField";
import { Sidebar } from "./Sidebar";
import { TitleBar } from "./TitleBar";
import { Toasts } from "./Toasts";

export function AppShell() {
  return (
    <div className="relative flex h-screen flex-col overflow-hidden bg-canvas text-sm text-fg">
      <AsciiField />
      <TitleBar />
      <div className="relative flex min-h-0 flex-1">
        <Sidebar />
        <main className="min-w-0 flex-1 overflow-y-auto">
          <div className="mx-auto flex max-w-[1440px] flex-col gap-5 px-10 pt-8 pb-10"><Outlet /></div>
        </main>
      </div>
      <Toasts />
    </div>
  );
}

export function PageTitle({ children, right }: { children: ReactNode; right?: ReactNode }) {
  return <div className="flex flex-wrap items-center justify-between gap-4"><h1 className="m-0 text-[28px] font-semibold tracking-[-.025em]">{children}</h1>{right}</div>;
}
