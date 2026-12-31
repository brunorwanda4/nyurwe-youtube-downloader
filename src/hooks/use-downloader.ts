"use client";

import { FormEvent, useEffect, useMemo, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { AUDIO_FORMATS, AUDIO_QUALITIES, EMPTY_TOOLS, VIDEO_QUALITIES } from "@/src/lib/constants";
import {
  AudioFormat,
  AudioQuality,
  DownloadKind,
  MediaInfo,
  PlaylistMode,
  PlaylistRecord,
  Tools,
  VideoQuality,
  View,
} from "@/src/lib/types";
import { AppError, parseYoutubeError, validateYoutubeLink, youtubeLink } from "@/src/lib/youtube";
import { JobMeta, useJobs } from "@/src/hooks/use-jobs";

type PendingPlaylist = Omit<PlaylistRecord, "path" | "completedAt">;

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
  const [tools, setTools] = useState<Tools | null>(null);
  const [settingUp, setSettingUp] = useState(false);
  const [setupText, setSetupText] = useState("");
  const [error, setError] = useState<AppError | null>(null);
  const [inspectNonce, setInspectNonce] = useState(0);
  const [playlists, setPlaylists] = useState<PlaylistRecord[]>([]);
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
    ]).then(([defaultFolder, installedTools, savedProxy]) => {
      if (!active) return;
      setFolder(defaultFolder);
      setTools(installedTools);
      setProxy(savedProxy);
      setProxyDraftState(savedProxy);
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
    return () => {
      setupStop.then((stopListening) => stopListening());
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
          const next = [completed, ...previous.filter((item) => item.path !== completed.path)];
          window.localStorage.setItem("ytgrab-playlists", JSON.stringify(next));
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

    const isPlaylist = kind === "playlist";
    const mode = kind === "audio" || (isPlaylist && playlistMode === "audio") ? "audio" : "video";
    const quality = mode === "audio" ? audioQuality : videoQuality;
    const meta: JobMeta = {
      title: media.title,
      thumbnail: media.thumbnail,
      kind: kind as JobMeta["kind"],
      detail: selectedOption.label,
    };

    const jobId = await queue.add(meta, {
      url: url.trim(),
      mode,
      quality,
      audioFormat,
      folder,
      isPlaylist,
      playlistTitle: isPlaylist ? media.title : "",
    });

    if (isPlaylist) {
      pendingPlaylists.current.set(jobId, {
        id: crypto.randomUUID(),
        title: media.title,
        detail: selectedOption.label,
        thumbnail: media.thumbnail,
      });
    }

    // Clear the link so the next one can be pasted while this one downloads.
    setUrl("");
  }

  async function deletePlaylist(item: PlaylistRecord) {
    setError(null);
    try {
      if (desktop) await invoke("delete_playlist", { playlistPath: item.path });
      setPlaylists((previous) => {
        const next = previous.filter((playlist) => playlist.id !== item.id);
        window.localStorage.setItem("ytgrab-playlists", JSON.stringify(next));
        return next;
      });
    } catch (reason) {
      setError(parseYoutubeError(reason));
      throw reason;
    }
  }

  const missingTools = desktop && tools !== null && (!tools.ytdlp || !tools.ffmpeg || !tools.deno);
  const canDownload =
    !settingUp && !!media && (!desktop || (tools !== null && !missingTools && folder !== ""));

  return {
    initializing,
    desktop,
    activeView,
    setActiveView,
    url,
    setUrl,
    pasteUrl,
    media,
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
    tools,
    missingTools,
    settingUp,
    setupText,
    error,
    clearError,
    retryInspect,
    canDownload,
    selectedOption,
    playlists,
    deletePlaylist,
    setupTools,
    start,
    jobs: queue.jobs,
    activeCount: queue.activeCount,
    pauseJob: queue.pause,
    resumeJob: queue.resume,
    cancelJob: queue.cancel,
    removeJob: queue.remove,
  };
}
