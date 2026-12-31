import { AudioFormat, AudioQuality, DownloadKind, MediaInfo, PlaylistMode, VideoQuality } from "./types";

// Typical baseline download speed (20 Mbps = 2.5 MB/s) for pre-download time estimates.
const BASELINE_BYTES_PER_SEC = 2.5 * 1024 * 1024;

// Approximate bitrates (in kbps) when exact per-format byte sizes are not available (e.g. playlists).
const VIDEO_BITRATE_KBPS: Record<VideoQuality, number> = {
  best: 3600,
  "1080": 3500,
  "720": 1800,
  "480": 950,
  "360": 550,
  "240": 320,
};

const AUDIO_BITRATE_KBPS: Record<AudioQuality, number> = {
  best: 192,
  "320": 320,
  "256": 256,
  "192": 192,
  "128": 128,
};

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "—";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const decimals = value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(decimals)} ${units[unit]}`;
}

export function formatSpeed(bytesPerSec: number): string {
  if (!Number.isFinite(bytesPerSec) || bytesPerSec <= 0) return "";
  return `${formatBytes(bytesPerSec)}/s`;
}

export function formatDurationClock(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds || 0));
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const rest = safe % 60;
  return [hours, minutes, rest]
    .filter((_, index) => index > 0 || hours > 0)
    .map((value) => String(value).padStart(2, "0"))
    .join(":");
}

export function formatDurationHuman(seconds: number): string {
  const safe = Math.max(0, Math.round(seconds || 0));
  if (safe === 0) return "—";
  if (safe < 60) return `${safe}s`;
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const rest = safe % 60;
  if (hours > 0) {
    return minutes > 0 ? `${hours}h ${minutes}m` : `${hours}h`;
  }
  if (minutes >= 10 || rest === 0) return `${minutes}m`;
  return `${minutes}m ${rest}s`;
}

export function formatViewCount(views?: number): string | null {
  if (!views || views <= 0) return null;
  if (views >= 1_000_000_000) return `${(views / 1_000_000_000).toFixed(1)}B views`;
  if (views >= 1_000_000) return `${(views / 1_000_000).toFixed(1)}M views`;
  if (views >= 1_000) return `${(views / 1_000).toFixed(views >= 100_000 ? 0 : 1)}K views`;
  return `${views} views`;
}

export function formatUploadDate(raw?: string): string | null {
  if (!raw || raw.length !== 8) return null;
  const year = Number(raw.slice(0, 4));
  const month = Number(raw.slice(4, 6)) - 1;
  const day = Number(raw.slice(6, 8));
  const date = new Date(Date.UTC(year, month, day));
  if (Number.isNaN(date.getTime())) return null;
  return date.toLocaleDateString(undefined, { month: "short", year: "numeric", timeZone: "UTC" });
}

export function estimateVideoQualityBytes(
  media: MediaInfo,
  quality: VideoQuality,
  isPlaylist: boolean,
): { bytes: number; approximate: boolean } {
  if (!isPlaylist && media.formatSizes?.[quality]) {
    return { bytes: media.formatSizes[quality], approximate: false };
  }
  const duration = isPlaylist
    ? media.totalDuration || media.duration * Math.max(media.videoCount, 1)
    : media.duration;
  const effectiveDuration = duration > 0 ? duration : 240 * (isPlaylist ? Math.max(media.videoCount, 1) : 1);
  const kbps = VIDEO_BITRATE_KBPS[quality] ?? 1800;
  return { bytes: Math.round(kbps * 125 * effectiveDuration), approximate: true };
}

export function estimateAudioBytes(
  media: MediaInfo,
  format: AudioFormat,
  quality: AudioQuality,
  isPlaylist: boolean,
): { bytes: number; approximate: boolean } {
  const duration = isPlaylist
    ? media.totalDuration || media.duration * Math.max(media.videoCount, 1)
    : media.duration;
  const effectiveDuration = duration > 0 ? duration : 240 * (isPlaylist ? Math.max(media.videoCount, 1) : 1);

  if (format === "wav") {
    // 16-bit 44.1 kHz stereo PCM ≈ 1411 kbps
    return { bytes: Math.round(1411 * 125 * effectiveDuration), approximate: true };
  }
  if (!isPlaylist && quality === "best" && media.formatSizes?.audio) {
    return { bytes: media.formatSizes.audio, approximate: false };
  }
  const kbps = AUDIO_BITRATE_KBPS[quality] ?? 192;
  return { bytes: Math.round(kbps * 125 * effectiveDuration), approximate: true };
}

export type DownloadEstimate = {
  itemCount: number;
  totalDuration: number;
  bytes: number;
  approximate: boolean;
  sizeLabel: string;
  etaSeconds: number;
  etaLabel: string;
};

export function estimateDownload(
  media: MediaInfo,
  kind: DownloadKind,
  playlistMode: PlaylistMode,
  videoQuality: VideoQuality,
  audioFormat: AudioFormat,
  audioQuality: AudioQuality,
): DownloadEstimate {
  const isPlaylist = kind === "playlist";
  const isAudio = kind === "audio" || (isPlaylist && playlistMode === "audio");
  const itemCount = isPlaylist ? Math.max(media.videoCount || 1, 1) : 1;
  const totalDuration = isPlaylist ? media.totalDuration || media.duration : media.duration;

  const { bytes, approximate } = isAudio
    ? estimateAudioBytes(media, audioFormat, audioQuality, isPlaylist)
    : estimateVideoQualityBytes(media, videoQuality, isPlaylist);

  const etaSeconds = bytes > 0 ? Math.max(2, Math.round(bytes / BASELINE_BYTES_PER_SEC)) : 0;
  const prefix = approximate ? "~" : "";

  return {
    itemCount,
    totalDuration,
    bytes,
    approximate,
    sizeLabel: bytes > 0 ? `${prefix}${formatBytes(bytes)}` : "—",
    etaSeconds,
    etaLabel: etaSeconds > 0 ? `~${formatDurationHuman(etaSeconds)}` : "—",
  };
}

export function estimateEntryBytes(
  duration: number,
  mode: string,
  quality: string,
  audioFormat: string,
): number {
  const effectiveDuration = duration > 0 ? duration : 210;
  if (mode === "audio") {
    if (audioFormat === "wav") {
      return Math.round(1411 * 125 * effectiveDuration);
    }
    const kbps = AUDIO_BITRATE_KBPS[quality as AudioQuality] ?? 192;
    return Math.round(kbps * 125 * effectiveDuration);
  }
  const kbps = VIDEO_BITRATE_KBPS[quality as VideoQuality] ?? 1800;
  return Math.round(kbps * 125 * effectiveDuration);
}
