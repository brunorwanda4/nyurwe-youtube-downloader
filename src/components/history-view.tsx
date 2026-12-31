"use client";

import { useMemo, useState } from "react";
import Image from "next/image";
import {
  AlertCircle,
  CheckCircle2,
  Clock3,
  Download,
  Film,
  FolderOpen,
  HardDrive,
  History,
  ListVideo,
  Music2,
  PauseCircle,
  Play,
  RotateCcw,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Badge } from "@/src/components/ui/badge";
import { Button } from "@/src/components/ui/button";
import { Card } from "@/src/components/ui/card";
import { formatBytes, formatDurationClock, formatDurationHuman } from "@/src/lib/media-stats";
import { HistoryRecord } from "@/src/lib/types";

type HistoryFilter = "all" | "completed" | "incomplete" | "playlist" | "video" | "audio";

function formatTimestamp(iso: string): string {
  if (!iso) return "—";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";
  return date.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

function StatusBadge({ status }: { status: HistoryRecord["status"] }) {
  switch (status) {
    case "success":
      return (
        <Badge variant="secondary" className="gap-1 border-emerald-400/25 bg-emerald-500/15 text-emerald-200">
          <CheckCircle2 size={11} />
          Completed
        </Badge>
      );
    case "paused":
      return (
        <Badge variant="secondary" className="gap-1 border-amber-400/25 bg-amber-500/15 text-amber-200">
          <PauseCircle size={11} />
          Paused
        </Badge>
      );
    case "running":
      return (
        <Badge variant="secondary" className="gap-1 border-primary/30 bg-primary/15 text-primary">
          <Download size={11} />
          Downloading
        </Badge>
      );
    case "error":
      return (
        <Badge variant="secondary" className="gap-1 border-destructive/30 bg-destructive/15 text-red-200">
          <AlertCircle size={11} />
          Failed
        </Badge>
      );
    case "cancelled":
      return (
        <Badge variant="secondary" className="gap-1 border-border/50 bg-white/[0.06] text-muted-foreground">
          Stopped
        </Badge>
      );
  }
}

export function HistoryView({
  history,
  desktop,
  onContinue,
  onRemove,
  onClear,
  onStartNew,
}: {
  history: HistoryRecord[];
  desktop: boolean;
  onContinue: (record: HistoryRecord) => void;
  onRemove: (id: string) => void;
  onClear: () => void;
  onStartNew: () => void;
}) {
  const [filter, setFilter] = useState<HistoryFilter>("all");
  const [search, setSearch] = useState("");

  const filtered = useMemo(() => {
    const query = search.trim().toLowerCase();
    return history.filter((item) => {
      if (filter === "completed" && item.status !== "success") return false;
      if (
        filter === "incomplete" &&
        item.status !== "paused" &&
        item.status !== "cancelled" &&
        item.status !== "error"
      ) {
        return false;
      }
      if (filter === "playlist" && item.kind !== "playlist") return false;
      if (filter === "video" && item.kind !== "video") return false;
      if (filter === "audio" && item.kind !== "audio") return false;
      if (query && !item.title.toLowerCase().includes(query) && !item.detail.toLowerCase().includes(query)) {
        return false;
      }
      return true;
    });
  }, [history, filter, search]);

  if (history.length === 0) {
    return (
      <div className="glass-panel utility-empty">
        <History size={28} />
        <h2>No download history yet</h2>
        <p>Everything you download, pause, or complete will be recorded here so you can continue or revisit anytime.</p>
        <Button type="button" onClick={onStartNew}>
          Start with a link
        </Button>
      </div>
    );
  }

  return (
    <div className="flex w-full max-w-[980px] flex-col gap-4">
      <Card className="p-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-1.5">
            {(
              [
                ["all", `All (${history.length})`],
                ["completed", "Completed"],
                ["incomplete", "Paused / Stopped"],
                ["playlist", "Playlists"],
                ["video", "Videos"],
                ["audio", "Audio"],
              ] as [HistoryFilter, string][]
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                onClick={() => setFilter(key)}
                className={`rounded-xl px-2.5 py-1 text-xs font-medium transition-colors ${
                  filter === key
                    ? "bg-primary text-primary-foreground"
                    : "bg-white/[0.04] text-muted-foreground hover:bg-white/[0.08] hover:text-foreground"
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-2">
            <label className="relative flex items-center">
              <Search size={13} className="pointer-events-none absolute left-2.5 text-muted-foreground" />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search history…"
                className="h-8 w-48 rounded-xl border border-border/50 bg-black/25 pr-3 pl-8 text-xs text-foreground placeholder:text-muted-foreground/70 focus:border-primary/50 focus:outline-none max-sm:w-36"
              />
            </label>
            <Button
              variant="ghost"
              size="sm"
              type="button"
              onClick={onClear}
              className="text-xs text-muted-foreground hover:text-destructive"
              title="Clear all history"
            >
              <Trash2 size={13} />
              Clear
            </Button>
          </div>
        </div>
      </Card>

      <Card className="divide-y divide-border/40 p-2">
        {filtered.map((record) => {
          const canResume =
            record.status === "paused" ||
            record.status === "cancelled" ||
            record.status === "error";
          return (
            <article
              key={record.id}
              className="flex flex-wrap items-center gap-3.5 px-3 py-3 transition-colors hover:bg-white/[0.02]"
            >
              <div className="relative h-14 w-24 shrink-0 overflow-hidden rounded-xl bg-black/30">
                {record.thumbnail ? (
                  <Image
                    src={record.thumbnail}
                    width={192}
                    height={112}
                    alt=""
                    unoptimized
                    className="h-full w-full object-cover"
                  />
                ) : (
                  <span className="grid h-full w-full place-items-center text-muted-foreground">
                    {record.kind === "playlist" ? (
                      <ListVideo size={20} />
                    ) : record.kind === "audio" ? (
                      <Music2 size={20} />
                    ) : (
                      <Film size={20} />
                    )}
                  </span>
                )}
              </div>

              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                  <strong className="truncate text-sm font-semibold text-foreground">
                    {record.title}
                  </strong>
                  <StatusBadge status={record.status} />
                </div>

                <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11.5px] text-muted-foreground">
                  <span className="capitalize">
                    {record.kind} · {record.detail}
                  </span>
                  {record.kind === "playlist" && record.itemCount > 0 && (
                    <span className="tabular-nums">
                      {record.completedCount}/{record.itemCount} videos
                    </span>
                  )}
                  {record.duration > 0 && (
                    <span className="inline-flex items-center gap-1 tabular-nums">
                      <Clock3 size={11} className="opacity-70" />
                      {record.kind === "playlist"
                        ? formatDurationHuman(record.duration)
                        : formatDurationClock(record.duration)}
                    </span>
                  )}
                  {record.sizeBytes > 0 && (
                    <span className="inline-flex items-center gap-1 tabular-nums">
                      <HardDrive size={11} className="opacity-70" />
                      {formatBytes(record.sizeBytes)}
                    </span>
                  )}
                  <span>{formatTimestamp(record.updatedAt)}</span>
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-1.5">
                {canResume ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    type="button"
                    onClick={() => onContinue(record)}
                    className="gap-1.5 text-xs text-primary"
                  >
                    <Play size={13} />
                    Continue
                  </Button>
                ) : record.status === "success" ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    type="button"
                    onClick={() => onContinue(record)}
                    className="gap-1.5 text-xs text-muted-foreground hover:text-foreground"
                    title="Download again"
                  >
                    <RotateCcw size={13} />
                    Again
                  </Button>
                ) : null}

                {record.folder && (
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    type="button"
                    onClick={() => desktop && revealItemInDir(record.folder).catch(() => {})}
                    aria-label="Open folder"
                    title="Open folder"
                  >
                    <FolderOpen size={15} />
                  </Button>
                )}

                <Button
                  variant="ghost"
                  size="icon-sm"
                  type="button"
                  onClick={() => onRemove(record.id)}
                  aria-label="Remove from history"
                  title="Remove from history"
                  className="text-muted-foreground hover:text-destructive"
                >
                  <X size={14} />
                </Button>
              </div>
            </article>
          );
        })}

        {filtered.length === 0 && (
          <div className="py-10 text-center text-sm text-muted-foreground">
            No downloads match your filter.
          </div>
        )}
      </Card>
    </div>
  );
}
