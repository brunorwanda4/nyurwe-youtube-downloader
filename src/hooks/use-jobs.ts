"use client";

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type JobStatus = "running" | "success" | "error" | "cancelled";
export type ItemState = "waiting" | "active" | "done" | "failed";

export type Job = {
  id: string;
  title: string;
  thumbnail: string;
  kind: "video" | "audio" | "playlist";
  detail: string;
  folder: string;
  status: JobStatus;
  itemPercent: number;
  current: string;
  message: string;
  entries: { index: number; title: string }[];
  currentIndex: number;
  total: number;
  errors: Record<number, string>;
};

export type JobMeta = Pick<Job, "title" | "thumbnail" | "kind" | "detail">;

export type StartArgs = {
  url: string;
  mode: string; // "audio" | "video"
  quality: string;
  audioFormat: string;
  folder: string;
  isPlaylist: boolean;
  playlistTitle: string;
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
};

export function itemState(job: Job, index: number): ItemState {
  if (job.errors[index]) return "failed";
  if (job.status === "success") return "done";
  if (index < job.currentIndex) return "done";
  if (index === job.currentIndex && job.status === "running") return "active";
  if (index === job.currentIndex) return "done";
  return "waiting";
}

export function jobPercent(job: Job): number {
  if (job.status === "success") return 100;
  const total = job.entries.length || job.total;
  if (job.kind === "playlist" && total > 0) {
    const finished = Math.max(job.currentIndex, 1) - 1;
    return Math.min(100, ((finished + job.itemPercent / 100) / total) * 100);
  }
  return job.itemPercent;
}

export function useJobs() {
  const [jobs, setJobs] = useState<Job[]>([]);

  const patch = useCallback((id: string, change: (job: Job) => Job) => {
    setJobs((previous) => previous.map((job) => (job.id === id ? change(job) : job)));
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    listen<ProgressPayload>("progress", ({ payload }) => {
      patch(payload.jobId, (job) => {
        switch (payload.kind) {
          case "percent":
            return { ...job, itemPercent: payload.percent ?? 0, current: payload.text };
          case "item":
            return {
              ...job,
              currentIndex: payload.index ?? job.currentIndex,
              total: payload.total ?? job.total,
              itemPercent: 0,
            };
          case "skipped": {
            const index = payload.failedIndex ?? job.currentIndex;
            return { ...job, errors: { ...job.errors, [index]: payload.text } };
          }
          case "done":
            return { ...job, status: "success", message: payload.text, itemPercent: 100 };
          case "error":
            return { ...job, status: "error", message: payload.text };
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

  const add = useCallback(
    async (meta: JobMeta, args: StartArgs) => {
      const id = crypto.randomUUID();
      setJobs((previous) => [
        {
          id,
          ...meta,
          folder: args.folder,
          status: "running",
          itemPercent: 0,
          current: "",
          message: "",
          entries: [],
          currentIndex: 0,
          total: 0,
          errors: {},
        },
        ...previous,
      ]);
      try {
        const destination = await invoke<string>("start_download", { jobId: id, ...args });
        patch(id, (job) => ({ ...job, folder: destination }));
        if (args.isPlaylist) {
          invoke<{ index: number; title: string }[]>("list_playlist", { url: args.url })
            .then((entries) =>
              patch(id, (job) => ({ ...job, entries, total: job.total || entries.length })),
            )
            .catch(() => {});
        }
      } catch (error) {
        patch(id, (job) => ({ ...job, status: "error", message: String(error) }));
      }
      return id;
    },
    [patch],
  );

  const cancel = useCallback((id: string) => {
    invoke("cancel_download", { jobId: id }).catch(() => {});
  }, []);

  const remove = useCallback((id: string) => {
    setJobs((previous) => previous.filter((job) => job.id !== id));
  }, []);

  const activeCount = jobs.filter((job) => job.status === "running").length;

  return { jobs, add, cancel, remove, activeCount };
}
