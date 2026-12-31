"use client";

import { useState } from "react";
import Image from "next/image";
import { Check, ChevronDown, ChevronUp, Clapperboard, Clock3, Eye, ListVideo } from "lucide-react";
import { Card } from "@/src/components/ui/card";
import { Skeleton } from "@/src/components/ui/skeleton";
import {
  formatDurationClock,
  formatDurationHuman,
  formatViewCount,
} from "@/src/lib/media-stats";
import { MediaInfo } from "@/src/lib/types";
import { cn } from "@/src/lib/utils";

type MediaPreviewCardProps = {
  media: MediaInfo;
  selectedIndices?: number[];
  blockedEntryIds?: Set<string>;
  savedEntryIds?: Set<string>;
  onToggleIndex?: (index: number) => void;
  onSelectAll?: () => void;
  onClearAll?: () => void;
};

export function MediaPreviewCard({
  media,
  selectedIndices,
  blockedEntryIds,
  savedEntryIds,
  onToggleIndex,
  onSelectAll,
  onClearAll,
}: MediaPreviewCardProps) {
  const [expanded, setExpanded] = useState(false);
  const views = formatViewCount(media.viewCount);
  const displayDuration = media.isPlaylist
    ? media.totalDuration || media.duration
    : media.duration;
  const entries = media.entries ?? [];
  const hasEntries = media.isPlaylist && entries.length > 0 && Boolean(onToggleIndex);
  const selectedSet = new Set(selectedIndices ?? entries.map((_, idx) => idx));
  const selectedCount = hasEntries ? selectedSet.size : media.videoCount;

  return (
    <Card className="relative mb-3 overflow-hidden border-white/15 bg-[#0f2b1f]/88 p-2.5 shadow-[0_18px_46px_rgba(0,0,0,0.28),inset_0_1px_rgba(255,255,255,0.08)]">
      {media.thumbnail && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute -top-10 -left-10 size-44 rounded-full opacity-20 blur-3xl"
          style={{
            backgroundImage: `url(${media.thumbnail})`,
            backgroundSize: "cover",
            backgroundPosition: "center",
          }}
        />
      )}

      <div className="relative grid grid-cols-[116px_minmax(0,1fr)] items-center gap-3.5 max-[580px]:grid-cols-[88px_minmax(0,1fr)]">
        <div className="relative h-16 overflow-hidden rounded-xl border border-white/10 bg-black/30 shadow-sm">
          {media.thumbnail ? (
            <Image
              src={media.thumbnail}
              width={232}
              height={128}
              alt="Video thumbnail"
              unoptimized
              className="h-full w-full object-cover"
            />
          ) : (
            <span className="grid h-full w-full place-items-center bg-[#d7e1c0]/10 text-[#c7d5aa]">
              {media.isPlaylist ? <ListVideo size={22} /> : <Clapperboard size={20} />}
            </span>
          )}
        </div>

        <div className="flex min-w-0 flex-col justify-center">
          <div className="flex items-start justify-between gap-2">
            <h2 className="truncate text-[14.5px] font-semibold leading-snug text-foreground">
              {media.title}
            </h2>
            {hasEntries && (
              <button
                type="button"
                onClick={() => setExpanded((prev) => !prev)}
                className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-lg border border-white/10 bg-white/[0.05] px-2 py-1 text-[11px] font-medium text-[#f5e3a6] transition-colors hover:border-primary/40 hover:bg-primary/15"
              >
                <span>
                  Tracks ({selectedCount}/{entries.length})
                </span>
                {expanded ? <ChevronUp size={12} /> : <ChevronDown size={12} />}
              </button>
            )}
          </div>

          <div className="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-xs text-muted-foreground">
            <span className="truncate">{media.channel}</span>
            {media.isPlaylist && media.videoCount > 0 && (
              <span className="inline-flex items-center gap-1 font-medium text-[#f5e3a6]">
                <ListVideo size={12} />
                {media.videoCount} {media.videoCount === 1 ? "video" : "videos"}
              </span>
            )}
            {displayDuration > 0 && (
              <span className="inline-flex items-center gap-1 tabular-nums">
                <Clock3 size={11} className="opacity-70" />
                {media.isPlaylist
                  ? formatDurationHuman(displayDuration)
                  : formatDurationClock(displayDuration)}
              </span>
            )}
            {!media.isPlaylist && views && (
              <span className="inline-flex items-center gap-1 tabular-nums">
                <Eye size={11} className="opacity-70" />
                {views}
              </span>
            )}
          </div>
        </div>
      </div>

      {hasEntries && expanded && (
        <div className="relative mt-2.5 border-t border-white/[0.08] pt-2.5">
          <div className="mb-1.5 flex items-center justify-between px-1 text-[11px] text-muted-foreground">
            <span>
              {selectedCount} of {entries.length} selected
            </span>
            <div className="flex items-center gap-2">
              {onSelectAll && (
                <button
                  type="button"
                  onClick={onSelectAll}
                  className="cursor-pointer font-medium text-foreground/80 transition-colors hover:text-primary"
                >
                  Select all
                </button>
              )}
              {onClearAll && (
                <button
                  type="button"
                  onClick={onClearAll}
                  className="cursor-pointer font-medium text-foreground/60 transition-colors hover:text-foreground"
                >
                  Clear
                </button>
              )}
            </div>
          </div>

          <div className="max-h-44 space-y-1 overflow-y-auto pr-1 [scrollbar-width:thin]">
            {entries.map((entry, idx) => {
              const inQueue = blockedEntryIds?.has(entry.id) ?? false;
              const alreadySaved = !inQueue && (savedEntryIds?.has(entry.id) ?? false);
              const checked = !inQueue && selectedSet.has(idx);
              return (
                <button
                  key={`${entry.id}-${idx}`}
                  type="button"
                  disabled={inQueue}
                  onClick={() => onToggleIndex?.(idx)}
                  className={cn(
                    "flex w-full items-center gap-2.5 rounded-lg px-2 py-1.5 text-left text-xs transition-colors",
                    inQueue
                      ? "cursor-not-allowed opacity-50"
                      : checked
                        ? "cursor-pointer bg-white/[0.04] text-foreground hover:bg-white/[0.07]"
                        : "cursor-pointer text-muted-foreground/65 hover:bg-white/[0.03] hover:text-foreground/80",
                  )}
                >
                  <span
                    className={cn(
                      "grid size-4 shrink-0 place-items-center rounded border transition-colors",
                      inQueue
                        ? "border-success/50 bg-success/20 text-success"
                        : checked
                          ? "border-primary bg-primary text-primary-foreground"
                          : "border-white/20 bg-black/20",
                    )}
                  >
                    {(checked || inQueue) && <Check size={11} strokeWidth={3} />}
                  </span>
                  <span className="w-5 shrink-0 text-[10px] tabular-nums text-muted-foreground/70">
                    {idx + 1}.
                  </span>
                  <span className="min-w-0 flex-1 truncate font-medium">{entry.title}</span>
                  {inQueue && (
                    <span className="shrink-0 rounded bg-success/15 px-1.5 py-0.5 text-[10px] font-medium text-success">
                      In queue
                    </span>
                  )}
                  {alreadySaved && (
                    <span className="shrink-0 rounded bg-warning/15 px-1.5 py-0.5 text-[10px] font-medium text-[#f6dc9b]">
                      Saved
                    </span>
                  )}
                  {entry.duration > 0 && (
                    <span className="shrink-0 text-[10.5px] tabular-nums text-muted-foreground/80">
                      {formatDurationClock(entry.duration)}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </Card>
  );
}

export function MediaPreviewSkeleton() {
  return (
    <Card className="mb-2.5 grid grid-cols-[112px_minmax(0,1fr)] items-center gap-3 p-2 max-[580px]:grid-cols-[88px_minmax(0,1fr)]">
      <Skeleton className="h-16 w-full rounded-xl" />
      <div className="flex flex-col gap-2">
        <Skeleton className="h-4 w-3/4 rounded-md" />
        <Skeleton className="h-3 w-1/2 rounded-md" />
      </div>
    </Card>
  );
}
