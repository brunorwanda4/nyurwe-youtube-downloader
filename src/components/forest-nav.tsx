"use client";

import { Download, History, Home, ListVideo, Settings, TreePine } from "lucide-react";
import { Badge } from "@/src/components/ui/badge";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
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
  const { open } = useSidebar();

  return (
    <Sidebar aria-label="Main navigation">
      <SidebarHeader>
        <button
          className="flex min-w-0 items-center gap-3 text-left text-foreground outline-none cursor-pointer"
          type="button"
          onClick={() => onSelect("home")}
          aria-label="Forest Download home"
        >
          <span className="grid size-10 shrink-0 place-items-center rounded-xl border border-border bg-[#c5d79f]/10 text-[#d8e3bf]">
            <TreePine size={22} strokeWidth={1.7} />
          </span>
          {open && (
            <span className="flex min-w-0 flex-col leading-tight max-md:hidden">
              <strong className="font-serif text-base font-semibold tracking-tight">Forest</strong>
              <small className="text-[11px] text-muted-foreground">Download</small>
            </span>
          )}
        </button>
        {open && <SidebarTrigger />}
      </SidebarHeader>

      {!open && (
        <div className="flex justify-center pb-2 max-md:hidden">
          <SidebarTrigger />
        </div>
      )}

      <SidebarContent>
        <SidebarGroup>
          <SidebarMenu>
            {NAV_ITEMS.map((item) => {
              const Icon = icons[item.id];
              return (
                <SidebarMenuItem key={item.id}>
                  <SidebarMenuButton
                    type="button"
                    isActive={activeView === item.id}
                    onClick={() => onSelect(item.id)}
                    title={!open ? item.label : undefined}
                  >
                    <span className="relative shrink-0">
                      <Icon size={18} strokeWidth={1.8} />
                      {!open && item.id === "downloads" && activeCount > 0 && (
                        <span
                          aria-label={`${activeCount} active downloads`}
                          className="absolute -top-1 -right-1 grid size-3.5 place-items-center rounded-full bg-primary text-[9px] font-bold text-primary-foreground"
                        >
                          {activeCount}
                        </span>
                      )}
                    </span>
                    {open && <span className="truncate max-md:hidden">{item.label}</span>}
                    {open && item.id === "downloads" && activeCount > 0 && (
                      <Badge
                        variant="secondary"
                        className="ml-auto h-5 border-primary/30 bg-primary/20 px-1.5 text-[10px] font-semibold text-primary max-md:hidden"
                      >
                        {activeCount}
                      </Badge>
                    )}
                    {open && item.id === "playlists" && playlistCount > 0 && (
                      <Badge
                        variant="secondary"
                        className="ml-auto h-5 border-white/10 bg-white/[0.06] px-1.5 text-[10px] font-medium text-muted-foreground max-md:hidden"
                      >
                        {playlistCount}
                      </Badge>
                    )}
                  </SidebarMenuButton>
                </SidebarMenuItem>
              );
            })}
          </SidebarMenu>
        </SidebarGroup>
      </SidebarContent>

      <SidebarFooter>
        <div className="flex items-center gap-2.5">
          <span className="size-2 shrink-0 rounded-full bg-[#9fc47b] shadow-[0_0_8px_rgba(159,196,123,0.6)]" />
          {open && (
            <span className="flex min-w-0 flex-col leading-tight">
              <strong className="text-[11px] font-semibold text-foreground">Private & local</strong>
              <small className="text-[10px] text-muted-foreground">Nothing is uploaded</small>
            </span>
          )}
        </div>
      </SidebarFooter>
    </Sidebar>
  );
}
