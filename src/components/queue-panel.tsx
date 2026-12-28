"use client";

import Image from "next/image";
import {
  AlertCircle,
  Check,
  Circle,
  CirclePlay,
  Download,
  FolderOpen,
  LoaderCircle,
  X,
} from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Job, itemState, jobPercent } from "@/src/hooks/use-jobs";

type QueueItemProps = {
  job: Job;
  desktop: boolean;
  onCancel: (id: string) => void;
  onRemove: (id: string) => void;
};

function QueueItem({ job, desktop, onCancel, onRemove }: QueueItemProps) {
  const active = job.status === "running";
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
  const left = total - done - failed;

  const label =
    job.status === "success"
      ? failed > 0
        ? `Finished · ${failed} skipped`
        : "Ready in your folder"
      : job.status === "error" || job.status === "cancelled"
        ? job.message
        : isPlaylist && job.currentIndex > 0
          ? `Item ${job.currentIndex} of ${total || "?"}`
          : job.current || "Starting…";

  return (
    <article className="queue-item">
      {job.thumbnail ? (
        <Image
          src={job.thumbnail}
          width={76}
          height={76}
          alt=""
          unoptimized
          className="queue-thumb"
        />
      ) : (
        <span className="queue-thumb queue-thumb-empty">
          <Download size={21} />
        </span>
      )}

      <div className="queue-copy">
        <strong>{job.title}</strong>
        <span>
          {job.kind === "audio" ? "Audio" : isPlaylist ? "Playlist" : "Video"} · {job.detail}
        </span>
        <progress className="progress progress-primary queue-progress" value={percent} max="100" />
        <small>
          {Math.round(percent)}% · {label}
        </small>

        {isPlaylist && total > 0 && (
          <details className="mt-2" open={active}>
            <summary className="cursor-pointer text-xs opacity-80">
              {done} done · {failed} failed · {left} left
            </summary>
            <ul className="mt-2 max-h-56 space-y-1 overflow-y-auto pr-1 text-xs">
              {rows.map((row) => {
                const state = itemState(job, row.index);
                return (
                  <li key={row.index} className="flex items-start gap-2">
                    <span className="mt-0.5 shrink-0">
                      {state === "done" && <Check size={14} className="text-success" />}
                      {state === "active" && <LoaderCircle size={14} className="spin" />}
                      {state === "waiting" && <Circle size={14} className="opacity-40" />}
                      {state === "failed" && <AlertCircle size={14} className="text-error" />}
                    </span>
                    <span className={state === "waiting" ? "opacity-60" : ""}>
                      {row.index}. {row.title}
                      {state === "failed" && (
                        <span className="block text-error">{job.errors[row.index]}</span>
                      )}
                    </span>
                  </li>
                );
              })}
            </ul>
          </details>
        )}
      </div>

      <div className="queue-actions">
        {active && (
          <button
            className="btn btn-circle btn-ghost btn-sm queue-cancel"
            type="button"
            onClick={() => onCancel(job.id)}
            aria-label="Cancel download"
          >
            <X size={18} />
          </button>
        )}
        {job.status === "success" && (
          <button
            className="btn btn-circle btn-ghost btn-sm"
            type="button"
            onClick={() => desktop && revealItemInDir(job.folder).catch(() => {})}
            aria-label="Open folder"
          >
            <FolderOpen size={19} />
          </button>
        )}
        {!active && (
          <button
            className="btn btn-circle btn-ghost btn-sm"
            type="button"
            onClick={() => onRemove(job.id)}
            aria-label="Remove from list"
          >
            <X size={16} />
          </button>
        )}
      </div>
    </article>
  );
}

type QueuePanelProps = {
  jobs: Job[];
  desktop: boolean;
  onCancel: (id: string) => void;
  onRemove: (id: string) => void;
  setupNeeded: boolean;
  onSetup: () => void;
  settingUp: boolean;
};

export function QueuePanel(props: QueuePanelProps) {
  const activeCount = props.jobs.filter((job) => job.status === "running").length;
  return (
    <aside className="glass-panel queue-panel">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">In progress</span>
          <h2>Download queue</h2>
        </div>
        <span className="badge badge-soft">
          {activeCount > 0 ? `${activeCount} active` : "Quiet"}
        </span>
      </div>
      {props.setupNeeded && (
        <div className="engine-callout">
          <span>
            <strong>One-time setup</strong>
            <small>Install the private download engine.</small>
          </span>
          <button
            className="btn btn-sm"
            type="button"
            onClick={props.onSetup}
            disabled={props.settingUp}
          >
            {props.settingUp ? "Preparing…" : "Set up"}
          </button>
        </div>
      )}
      {props.jobs.length > 0 ? (
        <div className="flex max-h-[60vh] flex-col gap-3 overflow-y-auto">
          {props.jobs.map((job) => (
            <QueueItem
              key={job.id}
              job={job}
              desktop={props.desktop}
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
      <div className="queue-foot">
        <span>
          <i />
          Secure local processing
        </span>
        <small>No cloud uploads</small>
      </div>
    </aside>
  );
}
