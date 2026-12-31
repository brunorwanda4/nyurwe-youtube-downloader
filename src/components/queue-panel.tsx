"use client";

import { useMemo, useState } from "react";
import Image from "next/image";
import {
  AlertCircle,
  Check,
  ChevronDown,
  Circle,
  CirclePlay,
  Clock3,
  Download,
  FolderOpen,
  HardDrive,
  Layers,
  LoaderCircle,
  LogIn,
  Pause,
  Play,
  RotateCcw,
  Search,
  SkipForward,
  Timer,
  X,
} from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ErrorCard } from "@/src/components/error-card";
import {
  ErrorDetailsDialog,
  ErrorDialogTarget,
} from "@/src/components/error-details-dialog";
import { Badge } from "@/src/components/ui/badge";
import { Button } from "@/src/components/ui/button";
import { Card } from "@/src/components/ui/card";
import { Progress } from "@/src/components/ui/progress";
import { Job, PlaylistItemJob, jobPercent } from "@/src/hooks/use-jobs";
import {
  formatBytes,
  formatDurationClock,
  formatDurationHuman,
  formatSpeed,
} from "@/src/lib/media-stats";

type ItemFilter = "all" | "active" | "waiting" | "done" | "skipped";

const JOB_STATUS_ORDER: Record<Job["status"], number> = {
  running: 0,
  paused: 1,
  error: 2,
  cancelled: 3,
  success: 4,
};

const ITEM_STATE_ORDER: Record<PlaylistItemJob["state"], number> = {
  active: 0,
  paused: 1,
  waiting: 2,
  failed: 3,
  skipped: 4,
  done: 5,
};

type QueueItemProps = {
  job: Job;
  desktop: boolean;
  expanded?: boolean;
  onPause: (id: string) => void;
  onResume: (job: Job) => void;
  onCancel: (id: string) => void;
  onRemove: (id: string) => void;
  onStartItem: (jobId: string, itemIndex: number) => void;
  onPauseItem: (jobId: string, itemIndex: number) => void;
  onSkipItem: (jobId: string, itemIndex: number) => void;
  onRetryFailed?: (jobId: string) => void;
  onSignInYoutube?: () => void;
  onInspectError: (target: ErrorDialogTarget) => void;
};

function PlaylistEntryRow({
  jobId,
  item,
  folder,
  desktop,
  onStartItem,
  onPauseItem,
  onSkipItem,
  onInspectError,
}: {
  jobId: string;
  item: PlaylistItemJob;
  folder: string;
  desktop: boolean;
  onStartItem: (jobId: string, itemIndex: number) => void;
  onPauseItem: (jobId: string, itemIndex: number) => void;
  onSkipItem: (jobId: string, itemIndex: number) => void;
  onInspectError: (target: ErrorDialogTarget) => void;
}) {
  const isActive = item.state === "active";
  const isDone = item.state === "done";
  const isPaused = item.state === "paused";
  const isSkipped = item.state === "skipped";
  const isFailed = item.state === "failed";
  const canClickToStart =
    item.state === "waiting" || isPaused || isSkipped || isFailed;

  const sizeLabel =
    isActive || isPaused
      ? item.downloadedBytes
        ? item.totalBytes
          ? `${formatBytes(item.downloadedBytes)} / ${formatBytes(item.totalBytes)}`
          : `${formatBytes(item.downloadedBytes)} / ~${formatBytes(item.estimatedBytes)}`
        : `~${formatBytes(item.estimatedBytes)}`
      : item.totalBytes
        ? formatBytes(item.totalBytes)
        : `~${formatBytes(item.estimatedBytes)}`;

  const handleRowClick = () => {
    if (canClickToStart) {
      onStartItem(jobId, item.index);
    } else if (isDone && desktop && folder) {
      revealItemInDir(folder).catch(() => {});
    }
  };

  return (
    <li
      onClick={handleRowClick}
      role={canClickToStart || isDone ? "button" : undefined}
      tabIndex={canClickToStart || isDone ? 0 : undefined}
      onKeyDown={(e) => {
        if ((e.key === "Enter" || e.key === " ") && (canClickToStart || isDone)) {
          e.preventDefault();
          handleRowClick();
        }
      }}
      title={
        canClickToStart
          ? "Click to download this video now"
          : isDone
            ? "Click to open folder"
            : undefined
      }
      className={`group/row flex items-center gap-3 border-b border-white/[0.06] px-1 py-2.5 transition-colors last:border-b-0 ${
        isActive
          ? "bg-primary/[0.06]"
          : isDone
            ? "cursor-pointer hover:bg-white/[0.03]"
            : isFailed
              ? "cursor-pointer bg-destructive/[0.04] hover:bg-destructive/[0.08]"
              : isSkipped
                ? "cursor-pointer opacity-55 hover:opacity-85"
                : "cursor-pointer hover:bg-white/[0.03]"
      }`}
    >
      {/* Thumbnail with status overlay */}
      <div className="relative h-9 w-16 shrink-0 overflow-hidden rounded-lg bg-black/35">
        {item.thumbnail ? (
          <Image
            src={item.thumbnail}
            width={128}
            height={72}
            alt=""
            unoptimized
            className="h-full w-full object-cover"
          />
        ) : (
          <span className="grid h-full w-full place-items-center text-muted-foreground">
            <CirclePlay size={14} />
          </span>
        )}
        <span className="absolute top-0.5 left-0.5 rounded bg-black/75 px-1 text-[9px] font-semibold tabular-nums text-white/90">
          {item.index}
        </span>
        {item.duration > 0 && (
          <span className="absolute right-0.5 bottom-0.5 rounded bg-black/80 px-1 text-[9px] tabular-nums text-white/90">
            {formatDurationClock(item.duration)}
          </span>
        )}
        {isActive && (
          <span className="absolute inset-0 grid place-items-center bg-black/45">
            <LoaderCircle size={15} className="spin text-primary" />
          </span>
        )}
        {isDone && (
          <span className="absolute inset-0 grid place-items-center bg-black/35">
            <Check size={15} className="text-success" />
          </span>
        )}
      </div>

      {/* Main metadata + progress */}
      <div className="min-w-0 flex-1">
        <div className="flex items-center justify-between gap-2">
          <p className="truncate text-xs font-medium text-foreground">{item.title}</p>
          {isActive && (
            <span className="shrink-0 text-[10.5px] font-semibold tabular-nums text-primary">
              {Math.round(item.percent)}%
            </span>
          )}
        </div>

        <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[10.5px] text-muted-foreground">
          {item.channel && <span className="max-w-[140px] truncate">{item.channel}</span>}
          {item.duration > 0 && (
            <span className="inline-flex items-center gap-0.5 tabular-nums">
              <Clock3 size={9.5} className="opacity-70" />
              {formatDurationClock(item.duration)}
            </span>
          )}
          <span className="inline-flex items-center gap-0.5 tabular-nums">
            <HardDrive size={9.5} className="opacity-70" />
            {sizeLabel}
          </span>
          {isActive && item.speed ? (
            <span className="tabular-nums text-foreground/85">{formatSpeed(item.speed)}</span>
          ) : null}
          {isActive && item.eta !== undefined && item.eta > 0 ? (
            <span className="inline-flex items-center gap-0.5 tabular-nums text-primary">
              <Timer size={9.5} />
              {formatDurationHuman(item.eta)} left
            </span>
          ) : null}
          {isActive && item.engine && (
            <span className="inline-flex items-center rounded-md border border-primary/30 bg-primary/15 px-1.5 py-0.2 text-[10px] font-medium text-primary">
              {item.engine}
            </span>
          )}
          {isDone && item.engine && (
            <span className="inline-flex items-center rounded-md bg-success/15 px-1.5 py-0.2 text-[10px] font-medium text-success">
              via {item.engine}
            </span>
          )}
          {isActive && item.statusText.startsWith("Retrying") && (
            <span className="truncate text-primary/90">{item.statusText}</span>
          )}
          {isPaused && <span className="text-amber-300/90">Paused · click to resume</span>}
          {isSkipped && <span className="text-muted-foreground">Skipped · click to retry</span>}
          {isFailed && (
            <button
              type="button"
              onClick={(event) => {
                event.stopPropagation();
                onInspectError({
                  title: item.title,
                  subtitle: item.channel ? `${item.channel} · Track #${item.index}` : `Track #${item.index}`,
                  thumbnail: item.thumbnail,
                  summary: item.error || "Failed to download this track.",
                  rawError: item.rawError || item.error || "Failed to download this track.",
                  onRetry: () => onStartItem(jobId, item.index),
                });
              }}
              className="inline-flex max-w-full cursor-pointer items-center gap-1 rounded-md bg-destructive/15 px-1.5 py-0.5 text-left text-error transition-colors hover:bg-destructive/25"
              title="Click to view full error details"
            >
              <AlertCircle size={10.5} className="shrink-0" />
              <span className="truncate">{item.error || "Failed"}</span>
              <span className="shrink-0 text-[9.5px] font-semibold underline opacity-85">
                Details
              </span>
            </button>
          )}
        </div>

        {(isActive || (isPaused && item.percent > 0)) && (
          <Progress value={item.percent} className="mt-1.5 h-1" />
        )}
      </div>

      {/* Per-item action buttons */}
      <div
        className="flex shrink-0 items-center gap-0.5"
        onClick={(e) => e.stopPropagation()}
      >
        {isActive && (
          <>
            <Button
              variant="ghost"
              size="icon-sm"
              type="button"
              onClick={() => onPauseItem(jobId, item.index)}
              aria-label="Pause this video"
              title="Pause this video"
            >
              <Pause size={13} />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              type="button"
              onClick={() => onSkipItem(jobId, item.index)}
              aria-label="Pass / skip this video"
              title="Pass / Skip this video and download next"
              className="text-amber-300/85 hover:bg-amber-400/15 hover:text-amber-200"
            >
              <SkipForward size={13} />
            </Button>
          </>
        )}
        {canClickToStart && (
          <>
            <Button
              variant="ghost"
              size="icon-sm"
              type="button"
              onClick={() => onStartItem(jobId, item.index)}
              aria-label="Download this video now"
              title="Download this video now"
              className="text-primary hover:bg-primary/15 hover:text-primary"
            >
              <Play size={13} />
            </Button>
            {item.state === "waiting" && (
              <Button
                variant="ghost"
                size="icon-sm"
                type="button"
                onClick={() => onSkipItem(jobId, item.index)}
                aria-label="Skip this video"
                title="Skip this video"
                className="opacity-60 hover:opacity-100"
              >
                <SkipForward size={13} />
              </Button>
            )}
          </>
        )}
        {isDone && (
          <Button
            variant="ghost"
            size="icon-sm"
            type="button"
            onClick={() => desktop && folder && revealItemInDir(folder).catch(() => {})}
            aria-label="Open folder"
            title="Open folder"
            className="text-success/85 hover:text-success"
          >
            <FolderOpen size={13} />
          </Button>
        )}
      </div>
    </li>
  );
}

function QueueItem({
  job,
  desktop,
  expanded,
  onPause,
  onResume,
  onCancel,
  onRemove,
  onStartItem,
  onPauseItem,
  onSkipItem,
  onRetryFailed,
  onSignInYoutube,
  onInspectError,
}: QueueItemProps) {
  const [filter, setFilter] = useState<ItemFilter>("all");
  const [search, setSearch] = useState("");
  const active = job.status === "running";
  const paused = job.status === "paused";
  const percent = jobPercent(job);
  const isPlaylist = job.kind === "playlist";
  const total = job.items.length || job.total;

  const counts = useMemo(() => {
    let activeCount = 0;
    let doneCount = 0;
    let failedCount = 0;
    let skippedCount = 0;
    let waitingCount = 0;
    for (const item of job.items) {
      if (item.state === "active") activeCount += 1;
      else if (item.state === "done") doneCount += 1;
      else if (item.state === "failed") failedCount += 1;
      else if (item.state === "skipped") skippedCount += 1;
      else waitingCount += 1;
    }
    return { activeCount, doneCount, failedCount, skippedCount, waitingCount };
  }, [job.items]);

  const hasAuthFailure = useMemo(() => {
    return job.items.some((item) => {
      if (item.state !== "failed") return false;
      const text = `${item.error ?? ""} ${item.rawError ?? ""}`.toLowerCase();
      return (
        text.includes("sign in") ||
        text.includes("not a bot") ||
        text.includes("cookies") ||
        text.includes("403")
      );
    });
  }, [job.items]);

  const filteredItems = useMemo(() => {
    const query = search.trim().toLowerCase();
    return job.items
      .filter((item) => {
        if (filter === "active" && item.state !== "active") return false;
        if (filter === "waiting" && item.state !== "waiting" && item.state !== "paused") return false;
        if (filter === "done" && item.state !== "done") return false;
        if (filter === "skipped" && item.state !== "skipped" && item.state !== "failed") return false;
        if (query && !item.title.toLowerCase().includes(query) && !item.channel.toLowerCase().includes(query)) {
          return false;
        }
        return true;
      })
      .sort((a, b) => {
        const diff = ITEM_STATE_ORDER[a.state] - ITEM_STATE_ORDER[b.state];
        return diff !== 0 ? diff : a.index - b.index;
      });
  }, [job.items, filter, search]);

  const label =
    job.status === "success"
      ? job.message || "Ready in your folder"
      : paused
        ? "Paused"
        : job.status === "error"
          ? "Failed"
          : job.status === "cancelled"
            ? job.message || "Cancelled"
            : isPlaylist && job.managedByItems
              ? `${counts.activeCount} downloading · ${counts.doneCount} of ${total} done`
              : isPlaylist && job.currentIndex > 0
                ? `Item ${job.currentIndex} of ${total || "?"}`
                : job.current || "Starting…";

  const displayTotalBytes = job.totalBytes ?? (job.estimatedBytes > 0 ? job.estimatedBytes : undefined);
  const etaFallback =
    active && job.eta === undefined && displayTotalBytes
      ? Math.max(2, Math.round((displayTotalBytes * (1 - percent / 100)) / (2.5 * 1024 * 1024)))
      : undefined;
  const effectiveEta = job.eta ?? etaFallback;

  return (
    <article className="flex flex-col gap-2.5 border-b border-border/40 py-3.5 last:border-b-0">
      <div className="flex items-start gap-3">
        {job.thumbnail ? (
          <Image
            src={job.thumbnail}
            width={56}
            height={56}
            alt=""
            unoptimized
            className="size-13 shrink-0 rounded-xl object-cover"
          />
        ) : (
          <span className="grid size-13 shrink-0 place-items-center rounded-xl bg-[#d7e1c0]/10 text-[#c7d5aa]">
            <Download size={18} />
          </span>
        )}

        <div className="min-w-0 flex-1">
          <strong className="block truncate text-sm font-semibold text-foreground">
            {job.title}
          </strong>
          <div className="mt-0.5 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[11px] text-muted-foreground">
            <span>
              {job.kind === "audio" ? "Audio" : isPlaylist ? "Playlist" : "Video"} · {job.detail}
            </span>
            {job.duration > 0 && (
              <span className="inline-flex items-center gap-1 tabular-nums">
                <Clock3 size={10.5} className="opacity-70" />
                {isPlaylist ? formatDurationHuman(job.duration) : formatDurationClock(job.duration)}
              </span>
            )}
            {displayTotalBytes && (
              <span className="inline-flex items-center gap-1 tabular-nums">
                <HardDrive size={10.5} className="opacity-70" />
                {job.downloadedBytes
                  ? `${formatBytes(job.downloadedBytes)} / ~${formatBytes(displayTotalBytes)}`
                  : `~${formatBytes(displayTotalBytes)}`}
              </span>
            )}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-0.5">
          {active && (
            <>
              <Button
                variant="ghost"
                size="icon-sm"
                type="button"
                onClick={() => onPause(job.id)}
                aria-label="Pause download"
                title="Pause all"
              >
                <Pause size={14} />
              </Button>
              <Button
                variant="ghost"
                size="icon-sm"
                type="button"
                onClick={() => onCancel(job.id)}
                aria-label="Cancel download"
                title="Cancel"
                className="text-destructive/80 hover:bg-destructive/15 hover:text-destructive"
              >
                <X size={15} />
              </Button>
            </>
          )}
          {paused && (
            <Button
              variant="ghost"
              size="icon-sm"
              type="button"
              onClick={() => onResume(job)}
              aria-label="Resume download"
              title="Resume"
              className="text-primary hover:bg-primary/15 hover:text-primary"
            >
              <Play size={14} />
            </Button>
          )}
          {(job.status === "success" || (isPlaylist && counts.doneCount > 0)) && (
            <Button
              variant="ghost"
              size="icon-sm"
              type="button"
              onClick={() => desktop && revealItemInDir(job.folder).catch(() => {})}
              aria-label="Open folder"
              title="Open folder"
            >
              <FolderOpen size={15} />
            </Button>
          )}
          {!active && (
            <Button
              variant="ghost"
              size="icon-sm"
              type="button"
              onClick={() => onRemove(job.id)}
              aria-label="Remove from list"
              title="Remove"
            >
              <X size={14} />
            </Button>
          )}
        </div>
      </div>

      <div className="space-y-1.5">
        {job.status !== "success" && <Progress value={percent} className="h-2" />}
        <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted-foreground">
          <span className="inline-flex min-w-0 items-center gap-2 truncate font-medium text-foreground/85">
            <span className="truncate">{label}</span>
            {!isPlaylist && job.engine && (
              <span className="shrink-0 rounded-md border border-primary/30 bg-primary/15 px-1.5 py-0.5 text-[10px] font-medium text-primary">
                {job.status === "success" ? `via ${job.engine}` : job.engine}
              </span>
            )}
          </span>
          <div className="flex items-center gap-2.5 tabular-nums">
            {active && job.speed ? <span>{formatSpeed(job.speed)}</span> : null}
            {active && effectiveEta !== undefined && effectiveEta > 0 ? (
              <span className="inline-flex items-center gap-1 text-primary">
                <Timer size={11} />
                {job.eta === undefined ? "~" : ""}
                {formatDurationHuman(effectiveEta)} left
              </span>
            ) : null}
            <span className="font-semibold text-foreground/90">{Math.round(percent)}%</span>
          </div>
        </div>
      </div>

      {job.status === "error" && (job.error || job.message) && (
        <ErrorCard
          error={job.error ?? job.message}
          compact
          onRetry={() => onResume(job)}
        />
      )}

      {isPlaylist && total > 0 && (
        <details open={expanded} className="group pt-1">
          <summary className="flex cursor-pointer list-none items-center justify-between gap-2 py-1.5 select-none text-[11.5px] text-muted-foreground hover:text-foreground [&::-webkit-details-marker]:hidden">
            <span className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
              <strong className="font-medium text-foreground/90">
                {total} tracks
              </strong>
              <span>· {counts.doneCount} done</span>
              {counts.activeCount > 0 && (
                <span className="text-primary">· {counts.activeCount} downloading</span>
              )}
              {counts.waitingCount > 0 && <span>· {counts.waitingCount} left</span>}
              {counts.failedCount > 0 && (
                <span className="text-error">· {counts.failedCount} failed</span>
              )}
            </span>
            <ChevronDown
              size={14}
              className="shrink-0 transition-transform duration-200 group-open:rotate-180"
            />
          </summary>

          <div className="mt-2 space-y-2 border-t border-white/[0.06] pt-2.5">
            {/* Filter pills + quick search */}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                {(
                  [
                    ["all", `All (${total})`],
                    ["active", `Downloading (${counts.activeCount})`],
                    ["waiting", `Queued (${counts.waitingCount})`],
                    ["done", `Done (${counts.doneCount})`],
                    ...(counts.skippedCount + counts.failedCount > 0
                      ? [
                          [
                            "skipped",
                            counts.failedCount > 0 && counts.skippedCount === 0
                              ? `Failed (${counts.failedCount})`
                              : counts.failedCount > 0
                                ? `Failed · Skipped (${counts.failedCount + counts.skippedCount})`
                                : `Skipped (${counts.skippedCount})`,
                          ],
                        ]
                      : []),
                  ] as [ItemFilter, string][]
                ).map(([key, text]) => (
                  <button
                    key={key}
                    type="button"
                    onClick={() => setFilter(key)}
                    className={`cursor-pointer rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors ${
                      filter === key
                        ? "bg-primary/20 text-primary"
                        : "bg-white/[0.04] text-muted-foreground hover:bg-white/[0.08] hover:text-foreground"
                    }`}
                  >
                    {text}
                  </button>
                ))}

                {counts.failedCount > 0 && onRetryFailed && (
                  <button
                    type="button"
                    onClick={() => onRetryFailed(job.id)}
                    className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-primary/40 bg-primary/15 px-2.5 py-1 text-[11px] font-semibold text-[#fff1c3] transition-colors hover:bg-primary/25"
                  >
                    <RotateCcw size={11.5} />
                    Retry failed ({counts.failedCount})
                  </button>
                )}

                {hasAuthFailure && onSignInYoutube && (
                  <button
                    type="button"
                    onClick={onSignInYoutube}
                    className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-warning/40 bg-warning/15 px-2.5 py-1 text-[11px] font-semibold text-[#f6dc9b] transition-colors hover:bg-warning/25"
                  >
                    <LogIn size={11.5} />
                    Sign in to YouTube
                  </button>
                )}
              </div>

              {total > 6 && (
                <label className="relative flex w-full items-center sm:w-72">
                  <Search size={14} className="pointer-events-none absolute left-3 text-muted-foreground" />
                  <input
                    type="text"
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    placeholder="Search videos in playlist…"
                    className="h-9 w-full rounded-xl border border-white/12 bg-black/30 pr-8 pl-9 text-xs text-foreground placeholder:text-muted-foreground/70 transition-colors focus:border-primary/60 focus:bg-black/40 focus:outline-none"
                  />
                  {search && (
                    <button
                      type="button"
                      onClick={() => setSearch("")}
                      aria-label="Clear search"
                      className="absolute right-2 rounded-md p-1 text-muted-foreground transition-colors hover:bg-white/10 hover:text-foreground"
                    >
                      <X size={13} />
                    </button>
                  )}
                </label>
              )}
            </div>

            <ul className="pr-1">
              {filteredItems.map((item) => (
                <PlaylistEntryRow
                  key={item.index}
                  jobId={job.id}
                  item={item}
                  folder={job.folder}
                  desktop={desktop}
                  onStartItem={onStartItem}
                  onPauseItem={onPauseItem}
                  onSkipItem={onSkipItem}
                  onInspectError={onInspectError}
                />
              ))}
              {filteredItems.length === 0 && (
                <li className="py-4 text-center text-xs text-muted-foreground">
                  No videos match this filter.
                </li>
              )}
            </ul>
          </div>
        </details>
      )}
    </article>
  );
}

type QueuePanelProps = {
  jobs: Job[];
  desktop: boolean;
  expanded?: boolean;
  concurrency: number;
  onConcurrencyChange: (value: number) => void;
  onPause: (id: string) => void;
  onResume: (job: Job) => void;
  onCancel: (id: string) => void;
  onRemove: (id: string) => void;
  onStartItem: (jobId: string, itemIndex: number) => void;
  onPauseItem: (jobId: string, itemIndex: number) => void;
  onSkipItem: (jobId: string, itemIndex: number) => void;
  onRetryFailed?: (jobId: string) => void;
  onOpenSettings?: () => void;
  onSignInYoutube?: () => void;
  setupNeeded: boolean;
  onSetup: () => void;
  settingUp: boolean;
};

export function QueuePanel(props: QueuePanelProps) {
  const [errorTarget, setErrorTarget] = useState<ErrorDialogTarget | null>(null);
  const [search, setSearch] = useState("");
  const activeCount = props.jobs.filter((job) => job.status === "running").length;
  const pausedCount = props.jobs.filter((job) => job.status === "paused").length;

  const visibleJobs = useMemo(() => {
    const query = props.expanded ? search.trim().toLowerCase() : "";
    const filtered = !query
      ? props.jobs
      : props.jobs.filter((job) => {
          if (job.title.toLowerCase().includes(query)) return true;
          if (job.detail.toLowerCase().includes(query)) return true;
          if (job.kind.toLowerCase().includes(query)) return true;
          if (
            job.items.some(
              (item) =>
                item.title.toLowerCase().includes(query) ||
                item.channel.toLowerCase().includes(query),
            )
          ) {
            return true;
          }
          return false;
        });

    return [...filtered].sort(
      (a, b) => JOB_STATUS_ORDER[a.status] - JOB_STATUS_ORDER[b.status],
    );
  }, [props.expanded, props.jobs, search]);

  return (
    <div className="flex min-h-[280px] flex-col">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/[0.08] pb-3">
        <div className="flex items-center gap-2.5">
          <h2 className="text-sm font-semibold text-foreground">Queue</h2>
          <Badge variant="secondary" className="text-[11px] font-medium text-[#cbd6b8]">
            {activeCount > 0 ? `${activeCount} active` : pausedCount > 0 ? `${pausedCount} paused` : "Idle"}
          </Badge>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {props.expanded && (
            <label className="relative flex items-center">
              <Search size={13} className="pointer-events-none absolute left-2.5 text-muted-foreground" />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search downloads…"
                aria-label="Search downloads"
                className="h-8 w-56 rounded-xl border border-white/12 bg-black/25 pr-7 pl-8 text-xs text-foreground placeholder:text-muted-foreground/70 transition-colors focus:border-primary/60 focus:bg-black/35 focus:outline-none max-sm:w-44"
              />
              {search && (
                <button
                  type="button"
                  onClick={() => setSearch("")}
                  aria-label="Clear search"
                  className="absolute right-1.5 cursor-pointer rounded-md p-1 text-muted-foreground transition-colors hover:bg-white/10 hover:text-foreground"
                >
                  <X size={12} />
                </button>
              )}
            </label>
          )}

          <div
            className="inline-flex items-center gap-1.5 rounded-lg bg-white/[0.04] px-2.5 py-1 text-[11px] text-muted-foreground"
            title="Number of playlist videos downloaded at the same time"
          >
            <Layers size={12} className="text-primary/80" />
            <span>Simultaneous:</span>
            <div className="flex items-center gap-0.5">
              {[1, 2, 3, 4, 5].map((n) => (
                <button
                  key={n}
                  type="button"
                  onClick={() => props.onConcurrencyChange(n)}
                  className={`size-5 cursor-pointer rounded text-[11px] font-semibold tabular-nums transition-colors ${
                    props.concurrency === n
                      ? "bg-primary text-primary-foreground"
                      : "text-muted-foreground hover:bg-white/10 hover:text-foreground"
                  }`}
                >
                  {n}
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>

      {props.setupNeeded && (
        <div className="engine-callout mt-3">
          <span>
            <strong>One-time setup</strong>
            <small>Install the private download engine.</small>
          </span>
          <Button
            variant="secondary"
            size="sm"
            type="button"
            onClick={props.onSetup}
            disabled={props.settingUp}
          >
            {props.settingUp ? "Preparing…" : "Set up"}
          </Button>
        </div>
      )}

      {visibleJobs.length > 0 ? (
        <div
          className={
            props.expanded
              ? "flex flex-col"
              : "flex max-h-[62vh] flex-col overflow-y-auto pr-1 [scrollbar-width:thin]"
          }
        >
          {visibleJobs.map((job) => (
            <QueueItem
              key={job.id}
              job={job}
              desktop={props.desktop}
              expanded={props.expanded}
              onPause={props.onPause}
              onResume={props.onResume}
              onCancel={props.onCancel}
              onRemove={props.onRemove}
              onStartItem={props.onStartItem}
              onPauseItem={props.onPauseItem}
              onSkipItem={props.onSkipItem}
              onRetryFailed={props.onRetryFailed}
              onSignInYoutube={props.onSignInYoutube}
              onInspectError={setErrorTarget}
            />
          ))}
        </div>
      ) : props.jobs.length > 0 && search.trim() ? (
        <div className="queue-empty">
          <span className="empty-rings">
            <Search size={20} />
          </span>
          <strong>No matching downloads</strong>
          <small>Nothing in your queue matches &ldquo;{search.trim()}&rdquo;.</small>
          <Button
            variant="ghost"
            size="sm"
            type="button"
            onClick={() => setSearch("")}
            className="mt-2 text-xs"
          >
            Clear search
          </Button>
        </div>
      ) : (
        <div className="queue-empty">
          <span className="empty-rings">
            <CirclePlay size={22} />
          </span>
          <strong>Your queue is peaceful</strong>
          <small>New downloads will appear here.</small>
        </div>
      )}

      <ErrorDetailsDialog
        target={errorTarget}
        onClose={() => setErrorTarget(null)}
        onOpenSettings={props.onOpenSettings}
        onSignInYoutube={props.onSignInYoutube}
      />
    </div>
  );
}
