"use client";

import Image from "next/image";
import {
  AlertCircle,
  Check,
  ChevronDown,
  Circle,
  CirclePlay,
  Download,
  FolderOpen,
  LoaderCircle,
  Pause,
  Play,
  X,
} from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ErrorCard } from "@/src/components/error-card";
import { Badge } from "@/src/components/ui/badge";
import { Button } from "@/src/components/ui/button";
import { Card } from "@/src/components/ui/card";
import { Progress } from "@/src/components/ui/progress";
import { Separator } from "@/src/components/ui/separator";
import { Job, itemState, jobPercent } from "@/src/hooks/use-jobs";
import { formatBytes, formatDurationHuman, formatSpeed } from "@/src/lib/media-stats";

type QueueItemProps = {
  job: Job;
  desktop: boolean;
  onPause: (id: string) => void;
  onResume: (job: Job) => void;
  onCancel: (id: string) => void;
  onRemove: (id: string) => void;
};

function QueueItem({ job, desktop, onPause, onResume, onCancel, onRemove }: QueueItemProps) {
  const active = job.status === "running";
  const paused = job.status === "paused";
  const percent = jobPercent(job);
  const isPlaylist = job.kind === "playlist";
  const total = job.entries.length || job.total;

  const rows = Array.from({ length: total }, (_, position) => ({
    index: position + 1,
    title: job.entries[position]?.title ?? `Video ${position + 1}`,
  }));
  let done = 0;
  let failed = 0;
  for (const row of rows) {
    const state = itemState(job, row.index);
    if (state === "done") done += 1;
    if (state === "failed") failed += 1;
  }
  const left = Math.max(0, total - done - failed);

  const label =
    job.status === "success"
      ? failed > 0
        ? `Finished · ${failed} skipped`
        : "Ready in your folder"
      : paused
        ? "Paused"
        : job.status === "error"
          ? "Failed"
          : job.status === "cancelled"
            ? job.message || "Cancelled"
            : isPlaylist && job.currentIndex > 0
              ? `Item ${job.currentIndex} of ${total || "?"}`
              : job.current || "Starting…";

  return (
    <article className="flex flex-col gap-2.5 border-b border-border/40 py-3.5 last:border-b-0">
      <div className="flex items-start gap-3">
        {job.thumbnail ? (
          <Image
            src={job.thumbnail}
            width={48}
            height={48}
            alt=""
            unoptimized
            className="size-12 shrink-0 rounded-xl object-cover"
          />
        ) : (
          <span className="grid size-12 shrink-0 place-items-center rounded-xl bg-[#d7e1c0]/10 text-[#c7d5aa]">
            <Download size={18} />
          </span>
        )}

        <div className="min-w-0 flex-1">
          <strong className="block truncate text-xs font-semibold text-foreground">
            {job.title}
          </strong>
          <span className="mt-0.5 block truncate text-[11px] text-muted-foreground">
            {job.kind === "audio" ? "Audio" : isPlaylist ? "Playlist" : "Video"} · {job.detail}
          </span>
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
                title="Pause"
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
          {job.status === "success" && (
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

      <div className="space-y-1">
        <Progress value={percent} className="h-1.5" />
        <div className="flex items-center justify-between gap-2 text-[11px] text-muted-foreground">
          <span className="truncate">{label}</span>
          <span className="shrink-0 tabular-nums">{Math.round(percent)}%</span>
        </div>
        {active && (job.downloadedBytes || job.speed || job.eta !== undefined) && (
          <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5 text-[10.5px] tabular-nums text-muted-foreground/85">
            <span>
              {job.downloadedBytes
                ? job.totalBytes
                  ? `${formatBytes(job.downloadedBytes)} / ${formatBytes(job.totalBytes)}`
                  : formatBytes(job.downloadedBytes)
                : ""}
            </span>
            <span className="flex items-center gap-2">
              {job.speed ? <span>{formatSpeed(job.speed)}</span> : null}
              {job.eta !== undefined && job.eta > 0 ? (
                <span className="text-primary/90">{formatDurationHuman(job.eta)} left</span>
              ) : null}
            </span>
          </div>
        )}
      </div>

      {job.status === "error" && (job.error || job.message) && (
        <ErrorCard
          error={job.error ?? job.message}
          compact
          onRetry={() => onResume(job)}
        />
      )}

      {isPlaylist && total > 0 && (
        <details className="group rounded-xl border border-border/40 bg-black/15 px-2.5 py-1.5">
          <summary className="flex cursor-pointer list-none items-center justify-between gap-2 select-none text-[11px] text-muted-foreground hover:text-foreground [&::-webkit-details-marker]:hidden">
            <span>
              {done} done · {failed > 0 ? `${failed} failed · ` : ""}
              {left} left
            </span>
            <ChevronDown
              size={13}
              className="shrink-0 transition-transform duration-200 group-open:rotate-180"
            />
          </summary>
          <ul className="mt-2 max-h-44 space-y-1.5 overflow-y-auto pr-1 text-[11px]">
            {rows.map((row) => {
              const state = itemState(job, row.index);
              return (
                <li key={row.index} className="flex items-start gap-2">
                  <span className="mt-0.5 shrink-0">
                    {state === "done" && <Check size={13} className="text-success" />}
                    {state === "active" && <LoaderCircle size={13} className="spin text-primary" />}
                    {state === "waiting" && <Circle size={13} className="opacity-35" />}
                    {state === "failed" && <AlertCircle size={13} className="text-error" />}
                  </span>
                  <span className={state === "waiting" ? "truncate opacity-60" : "truncate"}>
                    {row.index}. {row.title}
                    {state === "failed" && (
                      <span className="block truncate text-error">{job.errors[row.index]}</span>
                    )}
                  </span>
                </li>
              );
            })}
          </ul>
        </details>
      )}
    </article>
  );
}

type QueuePanelProps = {
  jobs: Job[];
  desktop: boolean;
  onPause: (id: string) => void;
  onResume: (job: Job) => void;
  onCancel: (id: string) => void;
  onRemove: (id: string) => void;
  setupNeeded: boolean;
  onSetup: () => void;
  settingUp: boolean;
};

export function QueuePanel(props: QueuePanelProps) {
  const activeCount = props.jobs.filter((job) => job.status === "running").length;
  const pausedCount = props.jobs.filter((job) => job.status === "paused").length;
  return (
    <Card className="flex min-h-[330px] flex-col p-5">
      <div className="flex items-center justify-between gap-3 pb-3.5">
        <div>
          <span className="eyebrow">In progress</span>
          <h2 className="mt-0.5 text-sm font-semibold text-foreground">Download queue</h2>
        </div>
        <Badge variant="secondary" className="text-[11px] font-medium text-[#cbd6b8]">
          {activeCount > 0 ? `${activeCount} active` : pausedCount > 0 ? `${pausedCount} paused` : "Quiet"}
        </Badge>
      </div>
      <Separator className="mb-1" />
      {props.setupNeeded && (
        <div className="engine-callout">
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
      {props.jobs.length > 0 ? (
        <div className="flex max-h-[60vh] flex-col gap-3 overflow-y-auto">
          {props.jobs.map((job) => (
            <QueueItem
              key={job.id}
              job={job}
              desktop={props.desktop}
              onPause={props.onPause}
              onResume={props.onResume}
              onCancel={props.onCancel}
              onRemove={props.onRemove}
            />
          ))}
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
    </Card>
  );
}
