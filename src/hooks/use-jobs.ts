"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { estimateEntryBytes } from "@/src/lib/media-stats";
import { HistoryRecord, PlaylistEntry } from "@/src/lib/types";
import { AppError, formatYoutubeError, parseYoutubeError } from "@/src/lib/youtube";

export type JobStatus = "running" | "paused" | "success" | "error" | "cancelled";
export type ItemState = "waiting" | "active" | "paused" | "skipped" | "done" | "failed";

export type PlaylistItemJob = {
  index: number;
  id: string;
  url: string;
  title: string;
  duration: number;
  thumbnail: string;
  channel: string;
  viewCount?: number;
  state: ItemState;
  percent: number;
  statusText: string;
  downloadedBytes?: number;
  totalBytes?: number;
  estimatedBytes: number;
  speed?: number;
  eta?: number;
  error?: string;
  rawError?: string;
  engine?: string;
};

export type Job = {
  id: string;
  title: string;
  thumbnail: string;
  kind: "video" | "audio" | "playlist";
  detail: string;
  folder: string;
  duration: number;
  estimatedBytes: number;
  args: StartArgs;
  status: JobStatus;
  itemPercent: number;
  current: string;
  message: string;
  engine?: string;
  error?: AppError;
  items: PlaylistItemJob[];
  currentIndex: number;
  total: number;
  downloadedBytes?: number;
  totalBytes?: number;
  speed?: number;
  eta?: number;
  errors: Record<number, string>;
  managedByItems: boolean;
  startedAt: string;
  updatedAt: string;
};

export type JobMeta = Pick<Job, "title" | "thumbnail" | "kind" | "detail" | "duration" | "estimatedBytes">;

export type StartArgs = {
  url: string;
  mode: string; // "audio" | "video"
  quality: string;
  audioFormat: string;
  folder: string;
  isPlaylist: boolean;
  playlistTitle: string;
  entries?: PlaylistEntry[];
};

type ProgressPayload = {
  jobId: string;
  kind: string;
  text: string;
  percent?: number;
  index?: number;
  total?: number;
  failed?: string[];
  failedIndex?: number;
  downloadedBytes?: number;
  totalBytes?: number;
  speed?: number;
  eta?: number;
};

const DEFAULT_CONCURRENCY = 3;
const CONCURRENCY_STORAGE_KEY = "ytgrab-concurrency";
const JOBS_STORAGE_KEY = "ytgrab-jobs";
const HISTORY_STORAGE_KEY = "ytgrab-history";
const MAX_HISTORY_ITEMS = 200;

const ENGINE_PREFIX_RE = /^\[(Engine \d+\/\d+ · [^\]]+)\]\s*(.*)$/;

function parseEngineLine(raw: string): { engine?: string; message: string } | null {
  const match = raw.trim().match(ENGINE_PREFIX_RE);
  if (!match) return null;
  return { engine: match[1], message: match[2] || match[1] };
}

function parseSavedVia(raw: string): string | undefined {
  const match = raw.trim().match(/^Saved via (.+?)\.?$/);
  return match ? match[1] : undefined;
}

function serializeJobs(jobs: Job[]): string {
  const compact = jobs.slice(0, 50).map((job) => ({
    ...job,
    args: {
      ...job.args,
      entries: undefined,
    },
  }));
  return JSON.stringify(compact);
}

function normalizeRestoredJobs(raw: Job[]): Job[] {
  return raw.map((job) => {
    const wasRunning = job.status === "running";
    const items = (job.items ?? []).map((item) =>
      item.state === "active"
        ? {
            ...item,
            state: "paused" as ItemState,
            statusText: "Paused — click to continue",
            speed: undefined,
            eta: undefined,
          }
        : item,
    );
    return {
      ...job,
      status: wasRunning ? "paused" : job.status,
      message: wasRunning
        ? "Paused when app closed — click Resume to continue"
        : job.message,
      speed: undefined,
      eta: undefined,
      items,
      startedAt: job.startedAt || new Date().toISOString(),
      updatedAt: job.updatedAt || new Date().toISOString(),
    };
  });
}

function jobToHistoryRecord(job: Job): HistoryRecord {
  const itemCount = job.managedByItems ? job.items.length : job.total || 1;
  const completedCount = job.managedByItems
    ? job.items.filter((i) => i.state === "done").length
    : job.status === "success"
      ? itemCount
      : Math.max(0, job.currentIndex - 1);
  const sizeBytes =
    job.totalBytes ??
    job.downloadedBytes ??
    (job.estimatedBytes > 0 ? job.estimatedBytes : 0);

  return {
    id: job.id,
    title: job.title,
    thumbnail: job.thumbnail,
    kind: job.kind,
    detail: job.detail,
    folder: job.folder,
    url: job.args.url,
    duration: job.duration,
    sizeBytes,
    status: job.status,
    itemCount,
    completedCount,
    startedAt: job.startedAt,
    updatedAt: job.updatedAt,
    args: {
      url: job.args.url,
      mode: job.args.mode,
      quality: job.args.quality,
      audioFormat: job.args.audioFormat,
      folder: job.args.folder,
      isPlaylist: job.args.isPlaylist,
      playlistTitle: job.args.playlistTitle,
    },
  };
}

export function jobPercent(job: Job): number {
  if (job.status === "success") return 100;
  if (job.managedByItems && job.items.length > 0) {
    const sum = job.items.reduce((acc, item) => {
      if (item.state === "done" || item.state === "skipped" || item.state === "failed") {
        return acc + 100;
      }
      return acc + Math.max(0, Math.min(100, item.percent));
    }, 0);
    return Math.min(100, sum / job.items.length);
  }
  const total = job.items.length || job.total;
  if (job.kind === "playlist" && total > 0) {
    const finished = Math.max(job.currentIndex, 1) - 1;
    return Math.min(100, ((finished + job.itemPercent / 100) / total) * 100);
  }
  return job.itemPercent;
}

function buildItemJobs(entries: PlaylistEntry[], args: StartArgs): PlaylistItemJob[] {
  return entries.map((entry) => ({
    index: entry.index,
    id: entry.id,
    url: entry.url,
    title: entry.title,
    duration: entry.duration,
    thumbnail: entry.thumbnail,
    channel: entry.channel,
    viewCount: entry.viewCount,
    state: "waiting",
    percent: 0,
    statusText: "Queued",
    estimatedBytes: estimateEntryBytes(entry.duration, args.mode, args.quality, args.audioFormat),
  }));
}

function summarizePlaylistJob(job: Job): Job {
  if (!job.managedByItems || job.items.length === 0) return job;

  let doneCount = 0;
  let failedCount = 0;
  let skippedCount = 0;
  let activeCount = 0;
  let pausedCount = 0;
  let totalSpeed = 0;
  let totalDownloaded = 0;
  let remainingBytes = 0;

  for (const item of job.items) {
    if (item.state === "done") {
      doneCount += 1;
      totalDownloaded += item.totalBytes ?? item.downloadedBytes ?? item.estimatedBytes;
    } else if (item.state === "failed") {
      failedCount += 1;
    } else if (item.state === "skipped") {
      skippedCount += 1;
    } else if (item.state === "active") {
      activeCount += 1;
      if (item.speed) totalSpeed += item.speed;
      const itemTotal = item.totalBytes ?? item.estimatedBytes;
      const itemDown = item.downloadedBytes ?? (itemTotal * item.percent) / 100;
      totalDownloaded += itemDown;
      remainingBytes += Math.max(0, itemTotal - itemDown);
    } else if (item.state === "paused") {
      pausedCount += 1;
      const itemTotal = item.totalBytes ?? item.estimatedBytes;
      const itemDown = item.downloadedBytes ?? (itemTotal * item.percent) / 100;
      totalDownloaded += itemDown;
      remainingBytes += Math.max(0, itemTotal - itemDown);
    } else {
      remainingBytes += item.estimatedBytes;
    }
  }

  const finishedCount = doneCount + failedCount + skippedCount;
  const allFinished = finishedCount === job.items.length;
  const allFailed = failedCount === job.items.length;

  let status = job.status;
  let message = job.message;
  if (job.status === "running" && allFinished) {
    if (allFailed) {
      status = "error";
      message = "All videos in this playlist failed to download.";
    } else {
      status = "success";
      message =
        failedCount > 0 || skippedCount > 0
          ? `Finished · ${doneCount} saved${skippedCount ? `, ${skippedCount} skipped` : ""}${failedCount ? `, ${failedCount} failed` : ""}`
          : "Ready in your folder";
    }
  } else if (job.status === "running" && activeCount === 0 && pausedCount > 0 && finishedCount + pausedCount === job.items.length) {
    status = "paused";
    message = "Paused";
  }

  const eta = totalSpeed > 0 && remainingBytes > 0 ? Math.round(remainingBytes / totalSpeed) : undefined;

  return {
    ...job,
    status,
    message,
    speed: totalSpeed > 0 ? totalSpeed : undefined,
    downloadedBytes: totalDownloaded > 0 ? Math.round(totalDownloaded) : undefined,
    totalBytes: job.estimatedBytes > 0 ? job.estimatedBytes : undefined,
    eta,
  };
}

export function useJobs() {
  const [jobs, setJobs] = useState<Job[]>([]);
  const [history, setHistory] = useState<HistoryRecord[]>([]);
  const [concurrency, setConcurrencyState] = useState<number>(() => {
    if (typeof window === "undefined") return DEFAULT_CONCURRENCY;
    const saved = Number(window.localStorage.getItem(CONCURRENCY_STORAGE_KEY));
    return Number.isFinite(saved) && saved >= 1 && saved <= 6 ? saved : DEFAULT_CONCURRENCY;
  });

  const inFlightKeys = useRef<Set<string>>(new Set());
  const hydrated = useRef(false);
  const jobsRef = useRef<Job[]>([]);
  jobsRef.current = jobs;

  // Restore saved jobs and history on startup.
  useEffect(() => {
    try {
      const savedJobs = window.localStorage.getItem(JOBS_STORAGE_KEY);
      if (savedJobs) {
        const parsed = JSON.parse(savedJobs) as Job[];
        if (Array.isArray(parsed)) {
          setJobs(normalizeRestoredJobs(parsed));
        }
      }
    } catch {
      // Ignore corrupt storage
    }
    try {
      const savedHistory = window.localStorage.getItem(HISTORY_STORAGE_KEY);
      if (savedHistory) {
        const parsed = JSON.parse(savedHistory) as HistoryRecord[];
        if (Array.isArray(parsed)) {
          setHistory(
            parsed.map((item) =>
              item.status === "running" ? { ...item, status: "paused" } : item,
            ),
          );
        }
      }
    } catch {
      // Ignore corrupt storage
    }
    hydrated.current = true;
  }, []);

  // Persist jobs (debounced) and on window close so interrupted downloads can be resumed.
  useEffect(() => {
    if (!hydrated.current) return;
    const timer = window.setTimeout(() => {
      try {
        window.localStorage.setItem(JOBS_STORAGE_KEY, serializeJobs(jobs));
      } catch {
        // Ignore quota errors
      }
    }, 350);
    return () => window.clearTimeout(timer);
  }, [jobs]);

  useEffect(() => {
    const flush = () => {
      if (!hydrated.current) return;
      try {
        window.localStorage.setItem(JOBS_STORAGE_KEY, serializeJobs(jobsRef.current));
      } catch {
        // Ignore quota errors
      }
    };
    window.addEventListener("beforeunload", flush);
    return () => window.removeEventListener("beforeunload", flush);
  }, []);

  // Sync jobs into persistent history.
  useEffect(() => {
    if (!hydrated.current || jobs.length === 0) return;
    setHistory((previous) => {
      const byId = new Map(previous.map((item) => [item.id, item]));
      for (const job of jobs) {
        byId.set(job.id, jobToHistoryRecord(job));
      }
      const next = Array.from(byId.values())
        .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))
        .slice(0, MAX_HISTORY_ITEMS);
      try {
        window.localStorage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(next));
      } catch {
        // Ignore quota errors
      }
      return next;
    });
  }, [jobs]);

  const setConcurrency = useCallback((value: number) => {
    const clamped = Math.max(1, Math.min(6, Math.round(value)));
    setConcurrencyState(clamped);
    try {
      window.localStorage.setItem(CONCURRENCY_STORAGE_KEY, String(clamped));
    } catch {
      // Ignore storage errors
    }
  }, []);

  const patch = useCallback((id: string, change: (job: Job) => Job) => {
    const now = new Date().toISOString();
    setJobs((previous) =>
      previous.map((job) => (job.id === id ? { ...change(job), updatedAt: now } : job)),
    );
  }, []);

  const launchItem = useCallback(
    (job: Job, item: PlaylistItemJob) => {
      const subJobId = `${job.id}::${item.index}`;
      if (inFlightKeys.current.has(subJobId)) return;
      inFlightKeys.current.add(subJobId);

      patch(job.id, (current) =>
        summarizePlaylistJob({
          ...current,
          status: current.status === "paused" ? "running" : current.status,
          items: current.items.map((entry) =>
            entry.index === item.index
              ? {
                  ...entry,
                  state: "active",
                  statusText: "Starting…",
                  error: undefined,
                  rawError: undefined,
                  engine: "Engine 1/4 · yt-dlp",
                }
              : entry,
          ),
        }),
      );

      invoke<string>("start_download", {
        jobId: subJobId,
        url: item.url || job.args.url,
        mode: job.args.mode,
        quality: job.args.quality,
        audioFormat: job.args.audioFormat,
        folder: job.args.folder,
        isPlaylist: false,
        playlistTitle: job.args.playlistTitle,
        itemIndex: item.index,
      })
        .then((destination) => {
          patch(job.id, (current) => ({ ...current, folder: destination }));
        })
        .catch((error) => {
          inFlightKeys.current.delete(subJobId);
          const parsed = parseYoutubeError(error);
          patch(job.id, (current) =>
            summarizePlaylistJob({
              ...current,
              items: current.items.map((entry) =>
                entry.index === item.index
                  ? { ...entry, state: "failed", statusText: "Failed", error: parsed.message }
                  : entry,
              ),
            }),
          );
        });
    },
    [patch],
  );

  // Listen to Tauri progress events for both single jobs and per-item playlist sub-jobs.
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    listen<ProgressPayload>("progress", ({ payload }) => {
      const separatorIdx = payload.jobId.indexOf("::");
      if (separatorIdx !== -1) {
        const parentJobId = payload.jobId.slice(0, separatorIdx);
        const itemIndex = Number(payload.jobId.slice(separatorIdx + 2));

        if (payload.kind === "done" || payload.kind === "paused" || payload.kind === "cancelled" || payload.kind === "error") {
          inFlightKeys.current.delete(payload.jobId);
        }

        patch(parentJobId, (job) => {
          const updatedItems = job.items.map((item) => {
            if (item.index !== itemIndex) return item;
            switch (payload.kind) {
              case "line": {
                const parsedLine = parseEngineLine(payload.text);
                if (!parsedLine) return item;
                return {
                  ...item,
                  state: "active" as ItemState,
                  engine: parsedLine.engine,
                  statusText: parsedLine.message,
                };
              }
              case "percent":
                return {
                  ...item,
                  state: "active" as ItemState,
                  percent: payload.percent ?? item.percent,
                  statusText: payload.text || "Downloading…",
                  downloadedBytes: payload.downloadedBytes ?? item.downloadedBytes,
                  totalBytes: payload.totalBytes ?? item.totalBytes,
                  speed: payload.speed ?? item.speed,
                  eta: payload.eta ?? item.eta,
                };
              case "done": {
                const savedEngine = parseSavedVia(payload.text);
                return {
                  ...item,
                  state: "done" as ItemState,
                  percent: 100,
                  statusText: "Completed",
                  engine: savedEngine,
                  speed: undefined,
                  eta: 0,
                };
              }
              case "paused":
                return {
                  ...item,
                  state: (item.state === "skipped" ? "skipped" : "paused") as ItemState,
                  statusText: item.state === "skipped" ? "Skipped" : "Paused",
                  speed: undefined,
                  eta: undefined,
                };
              case "cancelled":
                return {
                  ...item,
                  state: "skipped" as ItemState,
                  statusText: "Skipped",
                  speed: undefined,
                  eta: undefined,
                };
              case "error":
                return {
                  ...item,
                  state: "failed" as ItemState,
                  statusText: "Failed",
                  error: formatYoutubeError(payload.text),
                  rawError: payload.text,
                  speed: undefined,
                  eta: undefined,
                };
              default:
                return item;
            }
          });
          return summarizePlaylistJob({ ...job, items: updatedItems });
        });
        return;
      }

      patch(payload.jobId, (job) => {
        switch (payload.kind) {
          case "line": {
            const parsedLine = parseEngineLine(payload.text);
            if (!parsedLine) return job;
            return {
              ...job,
              engine: parsedLine.engine,
              current: parsedLine.message,
            };
          }
          case "percent":
            return {
              ...job,
              itemPercent: payload.percent ?? 0,
              current: payload.text,
              downloadedBytes: payload.downloadedBytes ?? job.downloadedBytes,
              totalBytes: payload.totalBytes ?? job.totalBytes,
              speed: payload.speed ?? job.speed,
              eta: payload.eta ?? job.eta,
            };
          case "item":
            return {
              ...job,
              currentIndex: payload.index ?? job.currentIndex,
              total: payload.total ?? job.total,
              itemPercent: 0,
              downloadedBytes: undefined,
              totalBytes: undefined,
              eta: undefined,
            };
          case "skipped": {
            const index = payload.failedIndex ?? job.currentIndex;
            return { ...job, errors: { ...job.errors, [index]: formatYoutubeError(payload.text) } };
          }
          case "done":
            return {
              ...job,
              status: "success",
              message: payload.text,
              engine: parseSavedVia(payload.text),
              error: undefined,
              itemPercent: 100,
            };
          case "paused":
            return { ...job, status: "paused", message: payload.text };
          case "error": {
            const parsed = parseYoutubeError(payload.text);
            return { ...job, status: "error", message: parsed.message, error: parsed };
          }
          case "cancelled":
            return { ...job, status: "cancelled", message: payload.text };
          default:
            return job;
        }
      });
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [patch]);

  // Concurrent scheduler: fills available slots up to `concurrency` for running playlist jobs.
  useEffect(() => {
    for (const job of jobs) {
      if (job.status !== "running" || !job.managedByItems) continue;
      const activeCount = job.items.filter((item) => item.state === "active").length;
      const availableSlots = concurrency - activeCount;
      if (availableSlots <= 0) continue;

      const nextWaiting = job.items
        .filter((item) => item.state === "waiting" && !inFlightKeys.current.has(`${job.id}::${item.index}`))
        .slice(0, availableSlots);

      for (const item of nextWaiting) {
        launchItem(job, item);
      }
    }
  }, [jobs, concurrency, launchItem]);

  const add = useCallback(
    async (meta: JobMeta, args: StartArgs) => {
      const id = crypto.randomUUID();
      let entries = args.entries ?? [];

      if (args.isPlaylist && entries.length === 0) {
        try {
          entries = await invoke<PlaylistEntry[]>("list_playlist", { url: args.url });
        } catch {
          entries = [];
        }
      }

      const managedByItems = args.isPlaylist && entries.length > 0;
      const itemJobs = managedByItems ? buildItemJobs(entries, args) : [];
      const computedEstimatedBytes =
        meta.estimatedBytes > 0
          ? meta.estimatedBytes
          : itemJobs.reduce((sum, item) => sum + item.estimatedBytes, 0);

      const now = new Date().toISOString();
      setJobs((previous) => [
        {
          id,
          ...meta,
          estimatedBytes: computedEstimatedBytes,
          folder: args.folder,
          args,
          status: "running",
          itemPercent: 0,
          current: "",
          message: "",
          items: itemJobs,
          currentIndex: 0,
          total: entries.length,
          errors: {},
          managedByItems,
          startedAt: now,
          updatedAt: now,
        },
        ...previous,
      ]);

      if (!managedByItems) {
        try {
          const destination = await invoke<string>("start_download", { jobId: id, ...args });
          patch(id, (job) => ({ ...job, folder: destination }));
        } catch (error) {
          const parsed = parseYoutubeError(error);
          patch(id, (job) => ({ ...job, status: "error", message: parsed.message, error: parsed }));
        }
      }
      return id;
    },
    [patch],
  );

  const pause = useCallback(
    (id: string) => {
      const target = jobs.find((j) => j.id === id);
      if (!target) return;
      if (target.managedByItems) {
        patch(id, (job) => ({ ...job, status: "paused", message: "Paused" }));
        for (const item of target.items) {
          if (item.state === "active") {
            invoke("pause_download", { jobId: `${id}::${item.index}` }).catch(() => {});
          }
        }
      } else {
        invoke("pause_download", { jobId: id }).catch(() => {});
      }
    },
    [jobs, patch],
  );

  const resume = useCallback(
    async (job: Job) => {
      if (job.managedByItems) {
        patch(job.id, (current) => ({
          ...current,
          status: "running",
          message: "",
          error: undefined,
          items: current.items.map((item) =>
            item.state === "paused" || item.state === "failed"
              ? { ...item, state: "waiting", statusText: "Queued", error: undefined }
              : item,
          ),
        }));
        return;
      }

      patch(job.id, (current) => ({
        ...current,
        status: "running",
        current: "Resuming…",
        message: "",
        error: undefined,
      }));
      try {
        const destination = await invoke<string>("start_download", {
          jobId: job.id,
          ...job.args,
          startIndex: Math.max(job.currentIndex, 1),
        });
        patch(job.id, (current) => ({ ...current, folder: destination }));
      } catch (error) {
        const parsed = parseYoutubeError(error);
        patch(job.id, (current) => ({
          ...current,
          status: "error",
          message: parsed.message,
          error: parsed,
        }));
      }
    },
    [patch],
  );

  const cancel = useCallback(
    (id: string) => {
      const target = jobs.find((j) => j.id === id);
      if (!target) return;
      if (target.managedByItems) {
        patch(id, (job) => ({
          ...job,
          status: "cancelled",
          message: "Stopped. Completed files were kept.",
          items: job.items.map((item) =>
            item.state === "active" || item.state === "waiting" || item.state === "paused"
              ? { ...item, state: "skipped", statusText: "Stopped", speed: undefined, eta: undefined }
              : item,
          ),
        }));
        for (const item of target.items) {
          if (item.state === "active") {
            invoke("cancel_download", { jobId: `${id}::${item.index}` }).catch(() => {});
          }
        }
      } else {
        invoke("cancel_download", { jobId: id }).catch(() => {});
      }
    },
    [jobs, patch],
  );

  const remove = useCallback((id: string) => {
    setJobs((previous) => previous.filter((job) => job.id !== id));
  }, []);

  const startItem = useCallback(
    (jobId: string, itemIndex: number) => {
      const job = jobs.find((j) => j.id === jobId);
      if (!job) return;
      const item = job.items.find((i) => i.index === itemIndex);
      if (!item || item.state === "active" || item.state === "done") return;
      launchItem(job, item);
    },
    [jobs, launchItem],
  );

  const pauseItem = useCallback(
    (jobId: string, itemIndex: number) => {
      invoke("pause_download", { jobId: `${jobId}::${itemIndex}` }).catch(() => {});
    },
    [],
  );

  const skipItem = useCallback(
    (jobId: string, itemIndex: number) => {
      const subJobId = `${jobId}::${itemIndex}`;
      const job = jobs.find((j) => j.id === jobId);
      const item = job?.items.find((i) => i.index === itemIndex);
      if (item?.state === "active") {
        invoke("cancel_download", { jobId: subJobId }).catch(() => {});
      }
      patch(jobId, (current) =>
        summarizePlaylistJob({
          ...current,
          items: current.items.map((entry) =>
            entry.index === itemIndex
              ? { ...entry, state: "skipped", statusText: "Skipped", speed: undefined, eta: undefined }
              : entry,
          ),
        }),
      );
    },
    [jobs, patch],
  );

  const retryFailedItems = useCallback(
    (jobId: string) => {
      patch(jobId, (current) =>
        summarizePlaylistJob({
          ...current,
          status: "running",
          message: "",
          error: undefined,
          items: current.items.map((entry) =>
            entry.state === "failed"
              ? {
                  ...entry,
                  state: "waiting" as ItemState,
                  percent: 0,
                  statusText: "Queued",
                  error: undefined,
                  engine: undefined,
                  speed: undefined,
                  eta: undefined,
                }
              : entry,
          ),
        }),
      );
    },
    [patch],
  );

  const removeHistoryItem = useCallback((id: string) => {
    setHistory((previous) => {
      const next = previous.filter((item) => item.id !== id);
      try {
        window.localStorage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(next));
      } catch {
        // Ignore quota errors
      }
      return next;
    });
  }, []);

  const clearHistory = useCallback(() => {
    setHistory([]);
    try {
      window.localStorage.removeItem(HISTORY_STORAGE_KEY);
    } catch {
      // Ignore storage errors
    }
  }, []);

  const continueFromHistory = useCallback(
    async (record: HistoryRecord) => {
      const existing = jobsRef.current.find((job) => job.id === record.id);
      if (existing) {
        if (existing.status !== "running" && existing.status !== "success") {
          await resume(existing);
        }
        return existing.id;
      }
      return add(
        {
          title: record.title,
          thumbnail: record.thumbnail,
          kind: record.kind,
          detail: record.detail,
          duration: record.duration,
          estimatedBytes: record.sizeBytes,
        },
        record.args,
      );
    },
    [add, resume],
  );

  const activeCount = jobs.reduce((count, job) => {
    if (job.status !== "running") return count;
    if (job.managedByItems) {
      return count + Math.max(1, job.items.filter((i) => i.state === "active").length);
    }
    return count + 1;
  }, 0);

  return {
    jobs,
    history,
    concurrency,
    setConcurrency,
    add,
    pause,
    resume,
    cancel,
    remove,
    startItem,
    pauseItem,
    skipItem,
    retryFailedItems,
    removeHistoryItem,
    clearHistory,
    continueFromHistory,
    activeCount,
  };
}
