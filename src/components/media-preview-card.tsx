"use client";

import Image from "next/image";
import { Calendar, Clapperboard, Clock3, Eye, ListVideo, Sparkles } from "lucide-react";
import { Badge } from "@/src/components/ui/badge";
import { Card } from "@/src/components/ui/card";
import { Skeleton } from "@/src/components/ui/skeleton";
import {
  formatDurationClock,
  formatDurationHuman,
  formatUploadDate,
  formatViewCount,
} from "@/src/lib/media-stats";
import { MediaInfo } from "@/src/lib/types";

export function MediaPreviewCard({ media }: { media: MediaInfo }) {
  const maxHeight =
    media.availableHeights.length > 0 ? Math.max(...media.availableHeights) : null;
  const views = formatViewCount(media.viewCount);
  const uploaded = formatUploadDate(media.uploadDate);
  const displayDuration = media.isPlaylist
    ? media.totalDuration || media.duration
    : media.duration;

  return (
    <Card className="mb-2.5 grid grid-cols-[136px_minmax(0,1fr)] gap-3.5 p-2.5 max-[580px]:grid-cols-[104px_minmax(0,1fr)]">
      <div className="relative h-20 overflow-hidden rounded-xl bg-black/25">
        {media.thumbnail ? (
          <Image
            src={media.thumbnail}
            width={272}
            height={160}
            alt="Video thumbnail"
            unoptimized
            className="h-full w-full object-cover"
          />
        ) : (
          <span className="grid h-full w-full place-items-center bg-[#d7e1c0]/10 text-[#c7d5aa]">
            {media.isPlaylist ? <ListVideo size={24} /> : <Clapperboard size={22} />}
          </span>
        )}
        {media.isPlaylist && media.videoCount > 0 && (
          <Badge
            variant="dark"
            className="absolute top-1.5 left-1.5 h-4.5 gap-1 border-primary/30 bg-[#0b1d15]/85 px-1.5 text-[10px] font-semibold text-[#f6e4a8]"
          >
            <ListVideo size={10} />
            {media.videoCount}
          </Badge>
        )}
        {displayDuration > 0 && (
          <Badge variant="dark" className="absolute right-1.5 bottom-1.5 h-4.5 gap-1 px-1.5 text-[10px]">
            <Clock3 size={10} />
            {media.isPlaylist
              ? formatDurationHuman(displayDuration)
              : formatDurationClock(displayDuration)}
          </Badge>
        )}
      </div>

      <div className="flex min-w-0 flex-col justify-center">
        <div className="flex items-center gap-2">
          <h2 className="truncate text-sm font-semibold leading-snug text-foreground">
            {media.title}
          </h2>
        </div>
        <p className="mt-0.5 truncate text-xs text-muted-foreground">{media.channel}</p>

        <div className="mt-2 flex flex-wrap items-center gap-1.5">
          {media.isPlaylist ? (
            <>
              <span className="inline-flex items-center gap-1 rounded-md border border-primary/30 bg-primary/12 px-2 py-0.5 text-[11px] font-medium text-[#f5e3a6]">
                <ListVideo size={11} />
                {media.videoCount} {media.videoCount === 1 ? "video" : "videos"}
              </span>
              {displayDuration > 0 && (
                <span className="inline-flex items-center gap-1 rounded-md border border-border/60 bg-white/[0.04] px-2 py-0.5 text-[11px] text-foreground/85">
                  <Clock3 size={11} className="opacity-70" />
                  {formatDurationHuman(displayDuration)} total
                </span>
              )}
            </>
          ) : (
            <>
              {maxHeight && (
                <span className="inline-flex items-center gap-1 rounded-md border border-primary/25 bg-primary/10 px-2 py-0.5 text-[11px] font-medium text-[#f5e3a6]">
                  <Sparkles size={10} />
                  Up to {maxHeight}p
                </span>
              )}
              {views && (
                <span className="inline-flex items-center gap-1 rounded-md border border-border/60 bg-white/[0.04] px-2 py-0.5 text-[11px] text-foreground/80">
                  <Eye size={11} className="opacity-70" />
                  {views}
                </span>
              )}
              {uploaded && (
                <span className="inline-flex items-center gap-1 rounded-md border border-border/60 bg-white/[0.04] px-2 py-0.5 text-[11px] text-foreground/80">
                  <Calendar size={11} className="opacity-70" />
                  {uploaded}
                </span>
              )}
            </>
          )}
        </div>
      </div>
    </Card>
  );
}

export function MediaPreviewSkeleton() {
  return (
    <Card
      className="reveal-step grid grid-cols-[136px_minmax(0,1fr)] gap-3.5 p-2.5 max-[580px]:grid-cols-[104px_minmax(0,1fr)]"
      aria-busy="true"
      aria-label="Loading video details"
    >
      <Skeleton className="h-20 w-full rounded-xl" />
      <div className="flex flex-col justify-center gap-2 pr-4">
        <Skeleton className="h-4 w-3/4 rounded-md" />
        <Skeleton className="h-3 w-1/3 rounded-md" />
        <div className="flex gap-1.5 pt-0.5">
          <Skeleton className="h-5 w-20 rounded-md" />
          <Skeleton className="h-5 w-24 rounded-md" />
        </div>
      </div>
    </Card>
  );
}
