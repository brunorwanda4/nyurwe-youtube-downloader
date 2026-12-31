"use client";

import { FormEvent, useEffect, useMemo, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { AUDIO_FORMATS, AUDIO_QUALITIES, EMPTY_TOOLS, VIDEO_QUALITIES } from "@/src/lib/constants";
import {
  AudioFormat,
  AudioQuality,
  CustomPlaylistTrack,
  DownloadKind,
  EngineStatus,
  MediaInfo,
  PlaylistEntry,
  PlaylistMode,
  PlaylistRecord,
  Tools,
  VideoQuality,
  View,
} from "@/src/lib/types";
import {
  AppError,
  extractYoutubeIds,
  parseYoutubeError,
  validateYoutubeLink,
  youtubeLink,
} from "@/src/lib/youtube";
import { estimateDownload } from "@/src/lib/media-stats";
import { JobMeta, useJobs } from "@/src/hooks/use-jobs";

type PendingPlaylist = Omit<PlaylistRecord, "path" | "completedAt">;

function getFormatKey(mode: string, quality: string, audioFormat: string): string {
  return mode === "audio" ? `audio:${audioFormat}:${quality}` : `video:${quality}`;
}

function normalizeTrackKey(track: { id?: string; title: string }): string {
  if (track.id && track.id.trim()) return `id:${track.id.trim()}`;
  return `t:${track.title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim()}`;
}

function deduplicateTracks(
  existing: CustomPlaylistTrack[],
  incoming: CustomPlaylistTrack[],
): { merged: CustomPlaylistTrack[]; added: number; skippedDuplicates: number } {
  const seenIds = new Set<string>();
  const seenTitles = new Set<string>();
  for (const t of existing) {
    if (t.id) seenIds.add(t.id.trim());
    seenTitles.add(normalizeTrackKey({ title: t.title }));
  }

  const merged = [...existing];
  let added = 0;
  let skippedDuplicates = 0;

  for (const track of incoming) {
    const idKey = track.id?.trim() || "";
    const titleKey = normalizeTrackKey({ title: track.title });
    if ((idKey && seenIds.has(idKey)) || seenTitles.has(titleKey)) {
      skippedDuplicates += 1;
      continue;
    }
    if (idKey) seenIds.add(idKey);
    seenTitles.add(titleKey);
    merged.push(track);
    added += 1;
  }

  return { merged, added, skippedDuplicates };
}

function persistPlaylists(list: PlaylistRecord[]) {
  try {
    window.localStorage.setItem("ytgrab-playlists", JSON.stringify(list));
  } catch {
    // ignore storage quota errors
  }
}

export function useDownloader() {
  const [initializing, setInitializing] = useState(true);
  const [desktop, setDesktop] = useState(false);
  const [activeView, setActiveView] = useState<View>("home");
  const [url, setUrlState] = useState("");
  const [media, setMedia] = useState<MediaInfo | null>(null);
  const [inspecting, setInspecting] = useState(false);
  const [kind, setKind] = useState<DownloadKind>("video");
  const [playlistMode, setPlaylistMode] = useState<PlaylistMode>("video");
  const [videoQuality, setVideoQuality] = useState<VideoQuality>("best");
  const [audioFormat, setAudioFormat] = useState<AudioFormat>("mp3");
  const [audioQuality, setAudioQuality] = useState<AudioQuality>("best");
  const [folder, setFolder] = useState("");
  const [proxy, setProxy] = useState("");
  const [proxyDraft, setProxyDraftState] = useState("");
  const [proxySaving, setProxySaving] = useState(false);
  const [proxyNotice, setProxyNotice] = useState<{ kind: "saved" | "error"; text: string } | null>(
    null,
  );
  const [cookiesFile, setCookiesFile] = useState("");
  const [cookiesNotice, setCookiesNotice] = useState<{
    kind: "saved" | "error";
    text: string;
  } | null>(null);
  const [tools, setTools] = useState<Tools | null>(null);
  const [engineStats, setEngineStats] = useState<EngineStatus[]>([]);
  const [settingUp, setSettingUp] = useState(false);
  const [setupText, setSetupText] = useState("");
  const [error, setError] = useState<AppError | null>(null);
  const [inspectNonce, setInspectNonce] = useState(0);
  const [playlists, setPlaylists] = useState<PlaylistRecord[]>([]);
  const [selectedEntryIndices, setSelectedEntryIndices] = useState<number[]>([]);
  const inspectSequence = useRef(0);
  const inspectCache = useRef<Map<string, MediaInfo>>(new Map());
  // Playlist jobs waiting to be saved to the library once they finish.
  const pendingPlaylists = useRef<Map<string, PendingPlaylist>>(new Map());
  const queue = useJobs();

  useEffect(() => {
    const inDesktop = isTauri();
    setDesktop(inDesktop);
    let active = true;
    if (!inDesktop) {
      setInitializing(false);
      return () => {
        active = false;
      };
    }
    Promise.all([
      invoke<string>("default_folder").catch(() => ""),
      invoke<Tools>("check_tools").catch(() => EMPTY_TOOLS),
      invoke<string>("get_proxy").catch(() => ""),
      invoke<string>("get_cookies_file").catch(() => ""),
      invoke<EngineStatus[]>("get_engine_stats").catch(() => []),
    ]).then(([defaultFolder, installedTools, savedProxy, savedCookies, savedEngineStats]) => {
      if (!active) return;
      setFolder(defaultFolder);
      setTools(installedTools);
      setProxy(savedProxy);
      setProxyDraftState(savedProxy);
      setCookiesFile(savedCookies);
      setEngineStats(savedEngineStats);
      setInitializing(false);
    });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    try {
      const saved = window.localStorage.getItem("ytgrab-playlists");
      if (saved) setPlaylists(JSON.parse(saved) as PlaylistRecord[]);
    } catch {
      setPlaylists([]);
    }
  }, []);

  useEffect(() => {
    if (!desktop) return;
    const setupStop = listen<{ text: string }>("setup-progress", ({ payload }) =>
      setSetupText(payload.text),
    );
    const cookiesStop = listen<string>("youtube-cookies-updated", ({ payload }) => {
      if (!payload) return;
      setCookiesFile(payload);
      inspectCache.current.clear();
      setCookiesNotice({
        kind: "saved",
        text: "Signed in to YouTube! Cookies are active for all 4 download engines.",
      });
      setError(null);
      setInspectNonce((count) => count + 1);
    });
    const engineStop = listen<EngineStatus[]>("engine-stats-updated", ({ payload }) => {
      if (Array.isArray(payload)) setEngineStats(payload);
    });
    return () => {
      setupStop.then((stopListening) => stopListening());
      cookiesStop.then((stopListening) => stopListening());
      engineStop.then((stopListening) => stopListening());
    };
  }, [desktop]);

  // Save a playlist to the library when its download finishes.
  useEffect(() => {
    for (const job of queue.jobs) {
      const pending = pendingPlaylists.current.get(job.id);
      if (!pending) continue;
      if (job.status === "success") {
        pendingPlaylists.current.delete(job.id);
        const completed: PlaylistRecord = {
          ...pending,
          path: job.folder,
          completedAt: new Date().toISOString(),
        };
        setPlaylists((previous) => {
          const existing = previous.find(
            (item) => item.id === completed.id || (completed.path && item.path === completed.path),
          );
          const mergedRecord: PlaylistRecord = existing
            ? {
                ...existing,
                ...completed,
                tracks: existing.tracks?.length ? existing.tracks : completed.tracks,
              }
            : completed;
          const next = [
            mergedRecord,
            ...previous.filter(
              (item) =>
                item.id !== mergedRecord.id &&
                (!mergedRecord.path || item.path !== mergedRecord.path),
            ),
          ];
          persistPlaylists(next);
          return next;
        });
      } else if (job.status === "error" || job.status === "cancelled") {
        pendingPlaylists.current.delete(job.id);
      }
    }
  }, [queue.jobs]);

  useEffect(() => {
    const trimmed = url.trim();
    const validation = validateYoutubeLink(trimmed);
    if (!validation.valid) {
      setMedia(null);
      setInspecting(false);
      if (validation.reason === "incomplete") {
        setError(
          parseYoutubeError(
            "This YouTube link looks incomplete. Check that the full URL was copied.",
          ),
        );
      } else {
        setError(null);
      }
      return;
    }
    if (!desktop) {
      setMedia(null);
      setInspecting(false);
      return;
    }

    const cached = inspectCache.current.get(trimmed);
    if (cached) {
      setError(null);
      setInspecting(false);
      setMedia(cached);
      setKind(cached.isPlaylist ? "playlist" : "video");
      return;
    }

    const sequence = ++inspectSequence.current;
    setInspecting(true);
    setError(null);
    const timer = window.setTimeout(async () => {
      try {
        const result = await invoke<MediaInfo>("inspect_url", { url: trimmed });
        inspectCache.current.set(trimmed, result);
        if (sequence === inspectSequence.current) {
          setMedia(result);
          setKind(result.isPlaylist ? "playlist" : "video");
        }
      } catch (reason) {
        if (sequence === inspectSequence.current) {
          setMedia(null);
          setError(parseYoutubeError(reason));
        }
      } finally {
        if (sequence === inspectSequence.current) setInspecting(false);
      }
    }, 250);
    return () => window.clearTimeout(timer);
  }, [url, desktop, inspectNonce]);

  const selectedOption = useMemo(() => {
    if (kind === "audio") {
      const format = AUDIO_FORMATS.find((item) => item.id === audioFormat)!;
      const quality = AUDIO_QUALITIES.find((item) => item.id === audioQuality)!;
      return {
        label: `${format.title} · ${quality.label}`,
        size: audioFormat === "wav" ? "~122 MB" : "~18 MB",
      };
    }
    if (kind === "playlist" && playlistMode === "audio") {
      const format = AUDIO_FORMATS.find((item) => item.id === audioFormat)!;
      const quality = AUDIO_QUALITIES.find((item) => item.id === audioQuality)!;
      return { label: `${format.title} · ${quality.label}`, size: "Calculated at start" };
    }
    if (kind === "playlist") {
      const quality = VIDEO_QUALITIES.find((item) => item.id === videoQuality)!;
      return { label: `${quality.label} · MP4`, size: "Calculated at start" };
    }
    const quality = VIDEO_QUALITIES.find((item) => item.id === videoQuality)!;
    return { label: quality.label, size: quality.size };
  }, [kind, playlistMode, videoQuality, audioFormat, audioQuality]);

  const currentMode =
    kind === "audio" || (kind === "playlist" && playlistMode === "audio") ? "audio" : "video";
  const currentQuality = currentMode === "audio" ? audioQuality : videoQuality;
  const selectedFormatKey = getFormatKey(currentMode, currentQuality, audioFormat);

  const { downloadedVideoFormats, activeVideoFormats, downloadedListFormats, activeListFormats } =
    useMemo(() => {
      const doneVideos = new Set<string>();
      const queuedVideos = new Set<string>();
      const doneLists = new Set<string>();
      const queuedLists = new Set<string>();

      for (const job of queue.jobs) {
        const isQueued = job.status === "running" || job.status === "paused";
        const isDone = job.status === "success";
        if (!isQueued && !isDone) continue;

        const ids = extractYoutubeIds(job.args.url);
        const fmtKey = getFormatKey(job.args.mode, job.args.quality, job.args.audioFormat);

        if (job.kind === "playlist" || job.args.isPlaylist) {
          if (ids.listId) {
            const listKey = `${ids.listId}|${fmtKey}`;
            if (isQueued) queuedLists.add(listKey);
            else if (isDone) doneLists.add(listKey);
          }
          for (const item of job.items) {
            if (!item.id) continue;
            const itemKey = `${item.id}|${fmtKey}`;
            if (item.state === "done") doneVideos.add(itemKey);
            else if (item.state === "active" || item.state === "paused") queuedVideos.add(itemKey);
          }
        } else if (ids.videoId) {
          const videoKey = `${ids.videoId}|${fmtKey}`;
          if (isQueued) queuedVideos.add(videoKey);
          else if (isDone) doneVideos.add(videoKey);
        }
      }

      for (const record of queue.history) {
        const isQueued = record.status === "running" || record.status === "paused";
        const isDone = record.status === "success";
        if (!isQueued && !isDone) continue;

        const ids = extractYoutubeIds(record.url);
        const fmtKey = getFormatKey(
          record.args.mode,
          record.args.quality,
          record.args.audioFormat,
        );

        if (record.kind === "playlist" || record.args.isPlaylist) {
          if (ids.listId) {
            const listKey = `${ids.listId}|${fmtKey}`;
            if (isQueued) queuedLists.add(listKey);
            else if (isDone) doneLists.add(listKey);
          }
        } else if (ids.videoId) {
          const videoKey = `${ids.videoId}|${fmtKey}`;
          if (isQueued) queuedVideos.add(videoKey);
          else if (isDone) doneVideos.add(videoKey);
        }
      }

      return {
        downloadedVideoFormats: doneVideos,
        activeVideoFormats: queuedVideos,
        downloadedListFormats: doneLists,
        activeListFormats: queuedLists,
      };
    }, [queue.jobs, queue.history]);

  const { blockedEntryIds, savedEntryIds } = useMemo(() => {
    const blocked = new Set<string>();
    const saved = new Set<string>();
    const suffix = `|${selectedFormatKey}`;

    for (const key of activeVideoFormats) {
      if (key.endsWith(suffix)) blocked.add(key.slice(0, -suffix.length));
    }
    for (const key of downloadedVideoFormats) {
      if (key.endsWith(suffix)) saved.add(key.slice(0, -suffix.length));
    }
    return { blockedEntryIds: blocked, savedEntryIds: saved };
  }, [activeVideoFormats, downloadedVideoFormats, selectedFormatKey]);

  const duplicateStatus = useMemo<{
    isDuplicate: boolean;
    reason: "in_queue" | "already_downloaded" | null;
    message: string | null;
  }>(() => {
    if (!media) return { isDuplicate: false, reason: null, message: null };
    const ids = extractYoutubeIds(url);

    if (kind === "playlist") {
      if (ids.listId && activeListFormats.has(`${ids.listId}|${selectedFormatKey}`)) {
        return {
          isDuplicate: true,
          reason: "in_queue",
          message: `This playlist is already in your download queue (${selectedOption.label}).`,
        };
      }
      if (ids.listId && downloadedListFormats.has(`${ids.listId}|${selectedFormatKey}`)) {
        return {
          isDuplicate: true,
          reason: "already_downloaded",
          message: `You already downloaded this playlist in ${selectedOption.label}.`,
        };
      }
      if (media.entries?.length) {
        const notInQueue = media.entries.filter((entry) => !blockedEntryIds.has(entry.id));
        if (notInQueue.length === 0) {
          return {
            isDuplicate: true,
            reason: "in_queue",
            message: `All videos in this playlist are already in your download queue (${selectedOption.label}).`,
          };
        }
        const remaining = notInQueue.filter((entry) => !savedEntryIds.has(entry.id));
        if (remaining.length === 0) {
          return {
            isDuplicate: true,
            reason: "already_downloaded",
            message: `All videos in this playlist were already downloaded in ${selectedOption.label}.`,
          };
        }
      }
      return { isDuplicate: false, reason: null, message: null };
    }

    if (ids.videoId && activeVideoFormats.has(`${ids.videoId}|${selectedFormatKey}`)) {
      return {
        isDuplicate: true,
        reason: "in_queue",
        message: `This video is already in your download queue (${selectedOption.label}).`,
      };
    }
    if (ids.videoId && downloadedVideoFormats.has(`${ids.videoId}|${selectedFormatKey}`)) {
      return {
        isDuplicate: true,
        reason: "already_downloaded",
        message: `You already downloaded this video in ${selectedOption.label}.`,
      };
    }
    return { isDuplicate: false, reason: null, message: null };
  }, [
    media,
    url,
    kind,
    selectedFormatKey,
    selectedOption.label,
    activeListFormats,
    downloadedListFormats,
    activeVideoFormats,
    downloadedVideoFormats,
    blockedEntryIds,
    savedEntryIds,
  ]);

  useEffect(() => {
    if (media?.isPlaylist && media.entries?.length) {
      const freshIndices = media.entries
        .map((entry, index) =>
          blockedEntryIds.has(entry.id) || savedEntryIds.has(entry.id) ? -1 : index,
        )
        .filter((index) => index >= 0);

      if (freshIndices.length > 0) {
        setSelectedEntryIndices(freshIndices);
      } else {
        setSelectedEntryIndices(
          media.entries
            .map((entry, index) => (blockedEntryIds.has(entry.id) ? -1 : index))
            .filter((index) => index >= 0),
        );
      }
    } else {
      setSelectedEntryIndices([]);
    }
  }, [media, blockedEntryIds, savedEntryIds]);

  function toggleEntryIndex(index: number) {
    const entry = media?.entries?.[index];
    if (entry && blockedEntryIds.has(entry.id)) return;
    setSelectedEntryIndices((prev) =>
      prev.includes(index) ? prev.filter((item) => item !== index) : [...prev, index].sort((a, b) => a - b),
    );
  }

  function selectAllEntries() {
    if (!media?.entries?.length) return;
    setSelectedEntryIndices(
      media.entries
        .map((entry, index) => (blockedEntryIds.has(entry.id) ? -1 : index))
        .filter((index) => index >= 0),
    );
  }

  function clearAllEntries() {
    setSelectedEntryIndices([]);
  }

  function setUrl(value: string) {
    setUrlState(value.trimStart());
    if (!value) {
      setMedia(null);
      setError(null);
    }
  }

  function clearError() {
    setError(null);
  }

  function retryInspect() {
    const trimmed = url.trim();
    if (!trimmed) return;
    inspectCache.current.delete(trimmed);
    setError(null);
    setInspectNonce((count) => count + 1);
  }

  async function pasteUrl() {
    try {
      const value = await navigator.clipboard.readText();
      setUrl(value);
      if (!youtubeLink(value.trim())) {
        setError(parseYoutubeError("That clipboard item is not a YouTube link."));
      }
    } catch {
      setError(
        parseYoutubeError("Clipboard access was blocked. Paste the link into the field instead."),
      );
    }
  }

  function setProxyDraft(value: string) {
    setProxyDraftState(value);
    if (proxyNotice) setProxyNotice(null);
  }

  async function saveProxy(overrideValue?: string) {
    if (!desktop) return;
    const target = overrideValue ?? proxyDraft;
    setProxySaving(true);
    setProxyNotice(null);
    try {
      const saved = await invoke<string>("set_proxy", { proxy: target });
      setProxy(saved);
      setProxyDraftState(saved);
      inspectCache.current.clear();
      setProxyNotice({
        kind: "saved",
        text: saved ? "Proxy saved and active." : "Proxy cleared. Using direct connection.",
      });
    } catch (reason) {
      setProxyNotice({ kind: "error", text: String(reason) });
    } finally {
      setProxySaving(false);
    }
  }

  async function pickFolder() {
    if (!desktop) return;
    const picked = await open({ directory: true, defaultPath: folder || undefined });
    if (typeof picked === "string") setFolder(picked);
  }

  async function pickCookiesFile() {
    if (!desktop) return;
    setCookiesNotice(null);
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "Netscape Cookies", extensions: ["txt"] }],
    });
    if (typeof picked !== "string") return;
    try {
      const saved = await invoke<string>("set_cookies_file", { cookiesFile: picked });
      setCookiesFile(saved);
      inspectCache.current.clear();
      setCookiesNotice({
        kind: "saved",
        text: "YouTube cookies.txt loaded for all 4 download engines.",
      });
    } catch (reason) {
      setCookiesNotice({ kind: "error", text: String(reason) });
    }
  }

  async function clearCookiesFile() {
    if (!desktop) return;
    setCookiesNotice(null);
    try {
      await invoke<string>("set_cookies_file", { cookiesFile: "" });
      setCookiesFile("");
      inspectCache.current.clear();
      setCookiesNotice({ kind: "saved", text: "Cookies cleared." });
    } catch (reason) {
      setCookiesNotice({ kind: "error", text: String(reason) });
    }
  }

  async function signInToYoutube() {
    if (!desktop) return;
    setCookiesNotice(null);
    try {
      await invoke("open_youtube_login");
    } catch (reason) {
      setCookiesNotice({ kind: "error", text: String(reason) });
    }
  }

  async function setupTools() {
    setSettingUp(true);
    setSetupText("Preparing the download engine…");
    setError(null);
    try {
      const installed = await invoke<Tools>("setup_tools");
      setTools(installed);
      setSetupText("Download engine is ready.");
    } catch (reason) {
      setError(parseYoutubeError(reason));
      setSetupText("");
    } finally {
      setSettingUp(false);
    }
  }

  async function start(event?: FormEvent) {
    event?.preventDefault();
    setError(null);
    if (!url.trim() || !youtubeLink(url.trim())) {
      setError(parseYoutubeError("Paste a valid YouTube link to begin."));
      return;
    }
    if (!media) {
      setError(parseYoutubeError("Wait for the video details to finish loading."));
      return;
    }
    if (!desktop) {
      setError(parseYoutubeError("Downloads are available in the desktop app."));
      return;
    }
    if (!folder) {
      setError(parseYoutubeError("Choose where you want to save the file."));
      return;
    }

    if (duplicateStatus.reason === "in_queue") {
      setError(parseYoutubeError(duplicateStatus.message || "This video is already in your download queue."));
      return;
    }

    const isPlaylist = kind === "playlist";
    const mode = kind === "audio" || (isPlaylist && playlistMode === "audio") ? "audio" : "video";
    const quality = mode === "audio" ? audioQuality : videoQuality;
    const estimate = estimateDownload(
      media,
      kind,
      playlistMode,
      videoQuality,
      audioFormat,
      audioQuality,
    );
    const meta: JobMeta = {
      title: media.title,
      thumbnail: media.thumbnail,
      kind: kind as JobMeta["kind"],
      detail: selectedOption.label,
      duration: estimate.totalDuration,
      estimatedBytes: estimate.bytes,
    };

    const selectedSet = new Set(selectedEntryIndices);
    const chosenEntries =
      isPlaylist && media.entries?.length
        ? media.entries.filter(
            (entry, index) => selectedSet.has(index) && !blockedEntryIds.has(entry.id),
          )
        : media.entries;

    const jobId = await queue.add(meta, {
      url: url.trim(),
      mode,
      quality,
      audioFormat,
      folder,
      isPlaylist,
      playlistTitle: isPlaylist ? media.title : "",
      entries: isPlaylist ? chosenEntries : undefined,
    });

    if (isPlaylist) {
      const savedTracks: CustomPlaylistTrack[] | undefined = chosenEntries?.map((entry) => ({
        id: entry.id,
        url: entry.url,
        title: entry.title,
        channel: entry.channel,
        duration: entry.duration,
        thumbnail: entry.thumbnail,
      }));
      pendingPlaylists.current.set(jobId, {
        id: crypto.randomUUID(),
        title: media.title,
        detail: selectedOption.label,
        thumbnail: media.thumbnail,
        mode,
        audioFormat,
        quality,
        tracks: savedTracks,
      });
    }

    // Clear the link so the next one can be pasted while this one downloads.
    setUrl("");
  }

  async function resetEngineStats() {
    if (!desktop) return;
    const reset = await invoke<EngineStatus[]>("reset_engine_stats").catch(() => []);
    setEngineStats(reset);
  }

  function createCustomPlaylist(input: {
    title: string;
    mode: PlaylistMode;
    audioFormat: AudioFormat;
    quality: string;
    tracks?: CustomPlaylistTrack[];
  }): PlaylistRecord {
    const cleanTitle = input.title.trim() || "Untitled Playlist";
    const detail =
      input.mode === "audio"
        ? `${input.audioFormat.toUpperCase()} · ${input.quality === "best" ? "Best quality" : `${input.quality} kbps`}`
        : `${input.quality === "best" ? "Best available" : `${input.quality}p`} · MP4`;
    const tracks = input.tracks ?? [];
    const created: PlaylistRecord = {
      id: crypto.randomUUID(),
      title: cleanTitle,
      path: "",
      detail,
      thumbnail: tracks[0]?.thumbnail || "",
      completedAt: new Date().toISOString(),
      isCustom: true,
      mode: input.mode,
      audioFormat: input.audioFormat,
      quality: input.quality,
      tracks,
    };
    setPlaylists((previous) => {
      const next = [created, ...previous];
      persistPlaylists(next);
      return next;
    });
    return created;
  }

  function addTracksToPlaylist(
    playlistId: string,
    incoming: CustomPlaylistTrack[],
  ): { added: number; skippedDuplicates: number; total: number } {
    let summary = { added: 0, skippedDuplicates: 0, total: 0 };
    setPlaylists((previous) => {
      const next = previous.map((pl) => {
        if (pl.id !== playlistId) return pl;
        const { merged, added, skippedDuplicates } = deduplicateTracks(pl.tracks ?? [], incoming);
        summary = { added, skippedDuplicates, total: merged.length };
        return {
          ...pl,
          isCustom: true,
          tracks: merged,
          thumbnail: pl.thumbnail || merged[0]?.thumbnail || "",
        };
      });
      persistPlaylists(next);
      return next;
    });
    return summary;
  }

  async function addUrlToPlaylist(
    playlistId: string,
    rawUrl: string,
  ): Promise<{ added: number; skippedDuplicates: number; total: number; sourceTitle: string }> {
    const trimmed = rawUrl.trim();
    if (!trimmed || !youtubeLink(trimmed)) {
      throw new Error("Paste a valid YouTube song or playlist link.");
    }
    if (!desktop) {
      throw new Error("Inspecting YouTube links requires the desktop app.");
    }
    const info = await invoke<MediaInfo>("inspect_url", { url: trimmed });
    let incoming: CustomPlaylistTrack[] = [];
    if (info.isPlaylist && info.entries?.length) {
      incoming = info.entries.map((entry) => ({
        id: entry.id,
        url: entry.url,
        title: entry.title,
        channel: entry.channel,
        duration: entry.duration,
        thumbnail: entry.thumbnail,
      }));
    } else {
      const ids = extractYoutubeIds(trimmed);
      incoming = [
        {
          id: ids.videoId || trimmed,
          url: trimmed,
          title: info.title,
          channel: info.channel,
          duration: info.duration,
          thumbnail: info.thumbnail,
        },
      ];
    }
    const result = addTracksToPlaylist(playlistId, incoming);
    return { ...result, sourceTitle: info.title };
  }

  function removeTrackFromPlaylist(playlistId: string, trackId: string) {
    setPlaylists((previous) => {
      const next = previous.map((pl) => {
        if (pl.id !== playlistId) return pl;
        const remaining = (pl.tracks ?? []).filter((t) => t.id !== trackId);
        return { ...pl, tracks: remaining };
      });
      persistPlaylists(next);
      return next;
    });
  }

  function combinePlaylists(input: {
    sourceIds: string[];
    title: string;
    mode: PlaylistMode;
    audioFormat: AudioFormat;
    quality: string;
  }): { playlist: PlaylistRecord; total: number; skippedDuplicates: number } {
    const selected = playlists.filter((pl) => input.sourceIds.includes(pl.id));
    let combined: CustomPlaylistTrack[] = [];
    let totalSkipped = 0;
    for (const pl of selected) {
      const { merged, skippedDuplicates } = deduplicateTracks(combined, pl.tracks ?? []);
      combined = merged;
      totalSkipped += skippedDuplicates;
    }
    const playlist = createCustomPlaylist({
      title: input.title,
      mode: input.mode,
      audioFormat: input.audioFormat,
      quality: input.quality,
      tracks: combined,
    });
    return { playlist, total: combined.length, skippedDuplicates: totalSkipped };
  }

  async function downloadCustomPlaylist(
    playlist: PlaylistRecord,
    skipAlreadyDownloaded = true,
  ): Promise<{ queued: number; skipped: number }> {
    if (!desktop) {
      throw new Error("Downloads are available in the desktop app.");
    }
    if (!folder) {
      throw new Error("Choose a download folder in Settings first.");
    }
    const tracks = playlist.tracks ?? [];
    if (tracks.length === 0) {
      throw new Error("Add at least one song or playlist before downloading.");
    }

    // Collect IDs already downloaded or currently queued so we never re-download duplicates.
    const alreadyDoneOrActive = new Set<string>();
    if (skipAlreadyDownloaded) {
      for (const job of queue.jobs) {
        if (job.status === "running" || job.status === "paused" || job.status === "success") {
          for (const item of job.items) {
            if (item.state === "done" || item.state === "active" || item.state === "waiting") {
              if (item.id) alreadyDoneOrActive.add(item.id);
            }
          }
          const ids = extractYoutubeIds(job.args.url);
          if (ids.videoId) alreadyDoneOrActive.add(ids.videoId);
        }
      }
      for (const rec of queue.history) {
        if (rec.status === "success") {
          const ids = extractYoutubeIds(rec.url);
          if (ids.videoId) alreadyDoneOrActive.add(ids.videoId);
        }
      }
    }

    const toDownload = tracks.filter((t) => !skipAlreadyDownloaded || !alreadyDoneOrActive.has(t.id));
    const skipped = tracks.length - toDownload.length;
    if (toDownload.length === 0) {
      return { queued: 0, skipped };
    }

    const mode = playlist.mode ?? "audio";
    const fmt = playlist.audioFormat ?? "mp3";
    const qual = playlist.quality ?? "best";
    const entries: PlaylistEntry[] = toDownload.map((t, idx) => ({
      index: idx + 1,
      id: t.id,
      url: t.url,
      title: t.title,
      duration: t.duration,
      thumbnail: t.thumbnail,
      channel: t.channel,
    }));

    const totalDuration = entries.reduce((sum, e) => sum + (e.duration || 0), 0);
    const meta: JobMeta = {
      title: playlist.title,
      thumbnail: playlist.thumbnail || entries[0]?.thumbnail || "",
      kind: "playlist",
      detail: playlist.detail,
      duration: totalDuration,
      estimatedBytes: entries.length * (mode === "audio" ? 6 * 1024 * 1024 : 35 * 1024 * 1024),
    };

    const jobId = await queue.add(meta, {
      url: entries[0]?.url || "",
      mode,
      quality: qual,
      audioFormat: fmt,
      folder,
      isPlaylist: true,
      playlistTitle: playlist.title,
      entries,
    });

    pendingPlaylists.current.set(jobId, {
      id: playlist.id,
      title: playlist.title,
      detail: playlist.detail,
      thumbnail: meta.thumbnail,
      isCustom: true,
      mode,
      audioFormat: fmt,
      quality: qual,
      tracks: playlist.tracks,
    });

    return { queued: toDownload.length, skipped };
  }

  async function deletePlaylist(item: PlaylistRecord) {
    setError(null);
    try {
      if (desktop && item.path) {
        await invoke("delete_playlist", { playlistPath: item.path }).catch(() => {});
      }
      setPlaylists((previous) => {
        const next = previous.filter((playlist) => playlist.id !== item.id);
        persistPlaylists(next);
        return next;
      });
    } catch (reason) {
      setError(parseYoutubeError(reason));
      throw reason;
    }
  }

  const missingTools = desktop && tools !== null && (!tools.ytdlp || !tools.ffmpeg || !tools.deno);
  const emptyPlaylistSelection =
    kind === "playlist" && Boolean(media?.entries?.length) && selectedEntryIndices.length === 0;
  const canDownload =
    !settingUp &&
    !!media &&
    duplicateStatus.reason !== "in_queue" &&
    !emptyPlaylistSelection &&
    (!desktop || (tools !== null && !missingTools && folder !== ""));

  return {
    initializing,
    desktop,
    activeView,
    setActiveView,
    url,
    setUrl,
    pasteUrl,
    media,
    duplicateStatus,
    blockedEntryIds,
    savedEntryIds,
    selectedEntryIndices,
    toggleEntryIndex,
    selectAllEntries,
    clearAllEntries,
    inspecting,
    kind,
    setKind,
    playlistMode,
    setPlaylistMode,
    videoQuality,
    setVideoQuality,
    audioFormat,
    setAudioFormat,
    audioQuality,
    setAudioQuality,
    folder,
    pickFolder,
    proxy,
    proxyDraft,
    setProxyDraft,
    proxySaving,
    proxyNotice,
    saveProxy,
    cookiesFile,
    cookiesNotice,
    pickCookiesFile,
    clearCookiesFile,
    signInToYoutube,
    tools,
    engineStats,
    resetEngineStats,
    missingTools,
    settingUp,
    setupText,
    error,
    clearError,
    retryInspect,
    canDownload,
    selectedOption,
    playlists,
    createCustomPlaylist,
    addUrlToPlaylist,
    addTracksToPlaylist,
    removeTrackFromPlaylist,
    combinePlaylists,
    downloadCustomPlaylist,
    deletePlaylist,
    setupTools,
    start,
    jobs: queue.jobs,
    history: queue.history,
    concurrency: queue.concurrency,
    setConcurrency: queue.setConcurrency,
    activeCount: queue.activeCount,
    pauseJob: queue.pause,
    resumeJob: queue.resume,
    cancelJob: queue.cancel,
    removeJob: queue.remove,
    startItem: queue.startItem,
    pauseItem: queue.pauseItem,
    skipItem: queue.skipItem,
    retryFailedItems: queue.retryFailedItems,
    removeHistoryItem: queue.removeHistoryItem,
    clearHistory: queue.clearHistory,
    continueFromHistory: queue.continueFromHistory,
  };
}
