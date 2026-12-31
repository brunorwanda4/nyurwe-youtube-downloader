export type DownloadKind = "video" | "audio" | "playlist";
export type PlaylistMode = "video" | "audio";
export type AudioFormat = "mp3" | "m4a" | "wav" | "opus";
export type AudioQuality = "best" | "320" | "256" | "192" | "128";
export type VideoQuality = "best" | "1080" | "720" | "480" | "360" | "240";
export type Status = "idle" | "running" | "paused" | "success" | "error" | "cancelled";
export type View = "home" | "downloads" | "history" | "playlists" | "settings";
export type Tools = { ytdlp: string | null; ffmpeg: string | null; deno: string | null };
export type Progress = {
  kind: "line" | "item" | "percent" | "done" | "cancelled" | "error";
  text: string;
  percent?: number;
  index?: number;
  total?: number;
};
export type PlaylistEntry = {
  index: number;
  id: string;
  url: string;
  title: string;
  duration: number;
  thumbnail: string;
  channel: string;
  viewCount?: number;
};

export type MediaInfo = {
  title: string;
  channel: string;
  duration: number;
  thumbnail: string;
  isPlaylist: boolean;
  availableHeights: number[];
  videoCount: number;
  totalDuration: number;
  viewCount?: number;
  uploadDate?: string;
  formatSizes: Record<string, number>;
  entries?: PlaylistEntry[];
};
export type EngineStatus = {
  id: string;
  name: string;
  rank: number;
  score: number;
  successes: number;
  failures: number;
  consecutiveFailures: number;
  avgSpeedBps: number;
  isPrimary: boolean;
};

export type CustomPlaylistTrack = {
  id: string;
  url: string;
  title: string;
  channel: string;
  duration: number;
  thumbnail: string;
};

export type PlaylistRecord = {
  id: string;
  title: string;
  path: string;
  detail: string;
  thumbnail: string;
  completedAt: string;
  isCustom?: boolean;
  mode?: PlaylistMode;
  audioFormat?: AudioFormat;
  quality?: string;
  tracks?: CustomPlaylistTrack[];
};

export type PlaylistFile = {
  name: string;
  path: string;
  size: number;
  modifiedMs?: number;
};

export type HistoryRecord = {
  id: string;
  title: string;
  thumbnail: string;
  kind: DownloadKind;
  detail: string;
  folder: string;
  url: string;
  duration: number;
  sizeBytes: number;
  status: "running" | "paused" | "success" | "error" | "cancelled";
  itemCount: number;
  completedCount: number;
  startedAt: string;
  updatedAt: string;
  args: {
    url: string;
    mode: string;
    quality: string;
    audioFormat: string;
    folder: string;
    isPlaylist: boolean;
    playlistTitle: string;
  };
};

// Kept for the compact legacy history card while the main flow uses the richer selectors above.
export type Format = { title: string; detail: string; mode: "audio" | "video"; quality: string };
