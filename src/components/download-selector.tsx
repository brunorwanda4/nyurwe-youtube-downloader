"use client";

import { ListVideo, Music2, Sparkles, Video } from "lucide-react";
import { Button } from "@/src/components/ui/button";
import { cn } from "@/src/lib/utils";
import {
  AUDIO_FORMATS,
  AUDIO_QUALITIES,
  DOWNLOAD_TYPES,
  VIDEO_QUALITIES,
} from "@/src/lib/constants";
import {
  AudioFormat,
  AudioQuality,
  DownloadKind,
  MediaInfo,
  PlaylistMode,
  VideoQuality,
} from "@/src/lib/types";
import { estimateVideoQualityBytes, formatBytes } from "@/src/lib/media-stats";

const typeIcons = { video: Video, audio: Music2, playlist: ListVideo };

export function DownloadSelector({
  kind,
  onKindChange,
  playlistMode,
  onPlaylistModeChange,
  videoQuality,
  onVideoQualityChange,
  audioFormat,
  onAudioFormatChange,
  audioQuality,
  onAudioQualityChange,
  availableHeights,
  media,
}: {
  kind: DownloadKind;
  onKindChange: (value: DownloadKind) => void;
  playlistMode: PlaylistMode;
  onPlaylistModeChange: (value: PlaylistMode) => void;
  videoQuality: VideoQuality;
  onVideoQualityChange: (value: VideoQuality) => void;
  audioFormat: AudioFormat;
  onAudioFormatChange: (value: AudioFormat) => void;
  audioQuality: AudioQuality;
  onAudioQualityChange: (value: AudioQuality) => void;
  availableHeights: number[];
  media: MediaInfo;
}) {
  const showVideo = kind === "video" || (kind === "playlist" && playlistMode === "video");
  const showAudio = kind === "audio" || (kind === "playlist" && playlistMode === "audio");

  return (
    <div className="flex flex-col gap-3">
      {/* Primary type selector */}
      <div
        className="grid grid-cols-3 gap-1 rounded-xl bg-black/25 p-1 ring-1 ring-white/[0.07]"
        role="group"
        aria-label="Download type"
      >
        {DOWNLOAD_TYPES.map((item) => {
          const Icon = typeIcons[item.id];
          const selected = kind === item.id;
          return (
            <Button
              key={item.id}
              variant={selected ? "secondary" : "ghost"}
              size="sm"
              type="button"
              aria-pressed={selected}
              onClick={() => onKindChange(item.id)}
              className={cn(
                "h-8.5 rounded-lg border border-transparent text-xs font-medium",
                selected
                  ? "border-primary/45 bg-primary/15 text-[#fff1c3] shadow-xs hover:bg-primary/20"
                  : "text-foreground/70 hover:bg-white/5 hover:text-foreground",
              )}
            >
              <Icon size={14} />
              {item.title}
            </Button>
          );
        })}
      </div>

      {/* Clear, labeled playlist output mode so it never looks like a duplicate tab bar */}
      {kind === "playlist" && (
        <div className="flex items-center justify-between gap-3 rounded-xl bg-white/[0.025] px-3 py-1.5 ring-1 ring-white/[0.06]">
          <span className="text-[11.5px] font-medium text-muted-foreground">
            Save playlist as
          </span>
          <div
            className="grid grid-cols-2 gap-1 rounded-lg bg-black/25 p-0.5"
            role="group"
            aria-label="Playlist output mode"
          >
            <Button
              variant={playlistMode === "video" ? "secondary" : "ghost"}
              size="sm"
              type="button"
              onClick={() => onPlaylistModeChange("video")}
              className={cn(
                "h-7 rounded-md border border-transparent px-3 text-xs",
                playlistMode === "video"
                  ? "border-primary/40 bg-primary/15 text-[#fff1c3] hover:bg-primary/20"
                  : "text-foreground/70 hover:text-foreground",
              )}
            >
              <Video size={13} /> Video
            </Button>
            <Button
              variant={playlistMode === "audio" ? "secondary" : "ghost"}
              size="sm"
              type="button"
              onClick={() => onPlaylistModeChange("audio")}
              className={cn(
                "h-7 rounded-md border border-transparent px-3 text-xs",
                playlistMode === "audio"
                  ? "border-primary/40 bg-primary/15 text-[#fff1c3] hover:bg-primary/20"
                  : "text-foreground/70 hover:text-foreground",
              )}
            >
              <Music2 size={13} /> Audio
            </Button>
          </div>
        </div>
      )}

      {showVideo && (
        <div className="grid grid-cols-3 gap-1.5 max-sm:grid-cols-2" aria-label="Video quality">
          {VIDEO_QUALITIES.map((option) => {
            const disabled =
              kind === "video" &&
              option.id !== "best" &&
              !availableHeights.includes(Number(option.id));
            const selected = videoQuality === option.id;
            const est = estimateVideoQualityBytes(media, option.id, kind === "playlist");
            const sizeText =
              !disabled && est.bytes > 0
                ? `${est.approximate ? "~" : ""}${formatBytes(est.bytes)}`
                : null;
            return (
              <Button
                key={option.id}
                variant={selected ? "outline" : "ghost"}
                size="sm"
                type="button"
                disabled={disabled}
                aria-pressed={selected}
                onClick={() => onVideoQualityChange(option.id)}
                className={cn(
                  "h-9 justify-between gap-1.5 rounded-xl border border-white/[0.08] bg-white/[0.025] px-2.5 text-xs font-medium",
                  selected &&
                    "border-primary/60 bg-primary/15 text-[#fff1c3] hover:bg-primary/20",
                )}
              >
                <span className="flex min-w-0 items-center gap-1.5 truncate">
                  {option.id === "best" && <Sparkles size={12} className="shrink-0 opacity-85" />}
                  <span className="truncate">
                    {option.id === "best" ? "Best (Auto)" : option.label}
                  </span>
                </span>
                {sizeText && (
                  <span
                    className={cn(
                      "shrink-0 text-[10px] tabular-nums",
                      selected ? "text-[#f5e3a6]/90" : "text-muted-foreground/80",
                    )}
                  >
                    {sizeText}
                  </span>
                )}
              </Button>
            );
          })}
        </div>
      )}

      {showAudio && (
        <div className="flex flex-col gap-2">
          <div className="grid grid-cols-4 gap-1.5 max-sm:grid-cols-2" aria-label="Audio format">
            {AUDIO_FORMATS.map((format) => {
              const selected = audioFormat === format.id;
              return (
                <Button
                  key={format.id}
                  variant={selected ? "outline" : "ghost"}
                  size="sm"
                  type="button"
                  aria-pressed={selected}
                  onClick={() => onAudioFormatChange(format.id)}
                  className={cn(
                    "h-8.5 rounded-xl border border-white/[0.08] bg-white/[0.025] text-xs font-semibold",
                    selected &&
                      "border-primary/60 bg-primary/15 text-[#fff1c3] hover:bg-primary/20",
                  )}
                >
                  {format.title}
                </Button>
              );
            })}
          </div>

          <div
            className="grid grid-cols-5 gap-1.5 max-sm:grid-cols-2"
            aria-label="Audio quality"
          >
            {AUDIO_QUALITIES.map((quality) => {
              const selected = audioQuality === quality.id;
              return (
                <Button
                  key={quality.id}
                  variant={selected ? "outline" : "ghost"}
                  size="sm"
                  type="button"
                  aria-pressed={selected}
                  onClick={() => onAudioQualityChange(quality.id)}
                  className={cn(
                    "h-8 rounded-xl border border-white/[0.08] bg-white/[0.025] px-2 text-[11.5px] font-medium",
                    selected &&
                      "border-primary/60 bg-primary/15 text-[#fff1c3] hover:bg-primary/20",
                  )}
                >
                  {quality.id === "best" && <Sparkles size={11} className="shrink-0" />}
                  <span className="truncate">
                    {quality.id === "best" ? "Best (Auto)" : quality.label}
                  </span>
                </Button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
