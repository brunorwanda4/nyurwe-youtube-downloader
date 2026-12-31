"use client";

import { useEffect } from "react";
import { Download, History, Home, ListVideo, Settings } from "lucide-react";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
  SidebarTrigger,
  useSidebar,
} from "@/src/components/ui/sidebar";
import { NAV_ITEMS } from "@/src/lib/constants";
import { View } from "@/src/lib/types";

const icons = { home: Home, downloads: Download, history: History, playlists: ListVideo, settings: Settings };

export function ForestNav({
  activeView,
  onSelect,
  activeCount = 0,
  playlistCount = 0,
}: {
  activeView: View;
  onSelect: (view: View) => void;
  activeCount?: number;
  playlistCount?: number;
}) {
  const { state } = useSidebar();
  const collapsed = state === "collapsed";

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey || event.altKey) || event.shiftKey) return;
      const num = Number(event.key);
      if (num >= 1 && num <= NAV_ITEMS.length) {
        const target = NAV_ITEMS[num - 1];
        if (target) {
          event.preventDefault();
          onSelect(target.id);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onSelect]);

  return (
    <Sidebar collapsible="icon" aria-label="Main navigation" className="border-r border-white/[0.08] bg-[#061c13]/85 backdrop-blur-2xl">
      <SidebarHeader className="p-3">
        <div className="flex items-center justify-between gap-2 group-data-[collapsible=icon]:justify-center">
          <button
            className="flex min-w-0 cursor-pointer items-center gap-2.5 text-left text-foreground outline-none"
            type="button"
            onClick={() => onSelect("home")}
            aria-label="Forest Download home"
          >
            <span className="grid size-9 shrink-0 place-items-center overflow-hidden rounded-xl">
              <img
                src="/logo.png"
                alt="Forest Download logo"
                className="size-9 object-contain drop-shadow-[0_2px_8px_rgba(34,197,94,0.28)]"
              />
            </span>
            <span className="flex min-w-0 flex-col leading-tight group-data-[collapsible=icon]:hidden">
              <strong className="font-serif text-base font-semibold tracking-tight">Forest</strong>
              <small className="text-[11px] text-muted-foreground">Download</small>
            </span>
          </button>
          <SidebarTrigger
            title="Toggle sidebar (Ctrl+B)"
            className="text-muted-foreground hover:bg-white/10 hover:text-foreground group-data-[collapsible=icon]:hidden"
          />
        </div>
      </SidebarHeader>

      <SidebarContent>
        <SidebarGroup>
          <SidebarGroupLabel className="text-[10.5px] uppercase tracking-wider text-muted-foreground/70">
            Navigation
          </SidebarGroupLabel>
          <SidebarMenu>
            {NAV_ITEMS.map((item, index) => {
              const Icon = icons[item.id];
              const shortcut = `Ctrl+${index + 1}`;
              const isActive = activeView === item.id;
              const badgeValue =
                item.id === "downloads" && activeCount > 0
                  ? activeCount
                  : item.id === "playlists" && playlistCount > 0
                    ? playlistCount
                    : null;

              return (
                <SidebarMenuItem key={item.id}>
                  <SidebarMenuButton
                    type="button"
                    isActive={isActive}
                    onClick={() => onSelect(item.id)}
                    tooltip={`${item.label} (${shortcut})`}
                    className={
                      isActive
                        ? "bg-gradient-to-r from-[#c0bc83]/20 to-[#819e6a]/15 text-foreground shadow-[inset_3px_0_0_var(--color-primary)] hover:bg-[#c0bc83]/25"
                        : "text-foreground/75 hover:bg-white/[0.06] hover:text-foreground"
                    }
                  >
                    <Icon size={17} strokeWidth={1.8} />
                    <span>{item.label}</span>
                  </SidebarMenuButton>

                  {!collapsed && (
                    <SidebarMenuBadge className="gap-1.5">
                      {badgeValue !== null && (
                        <span
                          className={`rounded-full px-1.5 py-0.2 text-[10px] font-semibold tabular-nums ${
                            item.id === "downloads"
                              ? "border border-primary/35 bg-primary/20 text-primary"
                              : "border border-white/10 bg-white/[0.06] text-muted-foreground"
                          }`}
                        >
                          {badgeValue}
                        </span>
                      )}
                      <kbd className="rounded border border-white/10 bg-black/25 px-1 py-0.2 font-sans text-[9.5px] font-medium text-muted-foreground/80">
                        ^{index + 1}
                      </kbd>
                    </SidebarMenuBadge>
                  )}
                </SidebarMenuItem>
              );
            })}
          </SidebarMenu>
        </SidebarGroup>
      </SidebarContent>

      <SidebarFooter className="border-t border-white/[0.08] p-3">
        <div className="flex items-center justify-between gap-2 group-data-[collapsible=icon]:justify-center">
          <div className="flex min-w-0 items-center gap-2.5">
            <span className="size-2 shrink-0 rounded-full bg-[#9fc47b] shadow-[0_0_8px_rgba(159,196,123,0.6)]" />
            <span className="flex min-w-0 flex-col leading-tight group-data-[collapsible=icon]:hidden">
              <strong className="text-[11px] font-semibold text-foreground">Private & local</strong>
              <small className="text-[10px] text-muted-foreground">Ctrl+1–5 · Ctrl+B</small>
            </span>
          </div>
          {collapsed && (
            <SidebarTrigger
              title="Expand sidebar (Ctrl+B)"
              className="text-muted-foreground hover:bg-white/10 hover:text-foreground"
            />
          )}
        </div>
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}
