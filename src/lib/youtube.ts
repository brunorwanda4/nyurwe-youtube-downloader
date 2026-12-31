const ALLOWED_HOSTS = ["youtube.com", "m.youtube.com", "youtu.be", "music.youtube.com"];
const VIDEO_ID_RE = /^[A-Za-z0-9_-]{11}$/;

export type LinkValidation =
  | { valid: true }
  | { valid: false; reason: "empty" | "not_youtube" | "incomplete" };

export function validateYoutubeLink(value: string): LinkValidation {
  const trimmed = value.trim();
  if (!trimmed) return { valid: false, reason: "empty" };

  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return { valid: false, reason: "not_youtube" };
  }

  const host = parsed.hostname.replace(/^www\./, "");
  if (parsed.protocol !== "https:" || !ALLOWED_HOSTS.includes(host)) {
    return { valid: false, reason: "not_youtube" };
  }

  if (host === "youtu.be") {
    const id = parsed.pathname.split("/").filter(Boolean)[0] ?? "";
    return VIDEO_ID_RE.test(id) ? { valid: true } : { valid: false, reason: "incomplete" };
  }

  const v = parsed.searchParams.get("v");
  if (v !== null) {
    return VIDEO_ID_RE.test(v) ? { valid: true } : { valid: false, reason: "incomplete" };
  }

  const parts = parsed.pathname.split("/").filter(Boolean);
  if (parts[0] === "shorts" || parts[0] === "embed" || parts[0] === "live") {
    const id = parts[1] ?? "";
    return VIDEO_ID_RE.test(id) ? { valid: true } : { valid: false, reason: "incomplete" };
  }

  const list = parsed.searchParams.get("list");
  if (list !== null) {
    return list.length >= 6 ? { valid: true } : { valid: false, reason: "incomplete" };
  }

  return { valid: false, reason: "incomplete" };
}

export function youtubeLink(value: string) {
  return validateYoutubeLink(value).valid;
}

export function extractYoutubeIds(value: string): {
  videoId: string | null;
  listId: string | null;
} {
  const trimmed = value.trim();
  if (!trimmed) return { videoId: null, listId: null };
  try {
    const parsed = new URL(trimmed);
    const host = parsed.hostname.replace(/^www\./, "");
    if (!ALLOWED_HOSTS.includes(host)) return { videoId: null, listId: null };

    const listId = parsed.searchParams.get("list");
    let videoId: string | null = null;

    if (host === "youtu.be") {
      const id = parsed.pathname.split("/").filter(Boolean)[0] ?? "";
      if (VIDEO_ID_RE.test(id)) videoId = id;
    } else {
      const v = parsed.searchParams.get("v");
      if (v && VIDEO_ID_RE.test(v)) {
        videoId = v;
      } else {
        const parts = parsed.pathname.split("/").filter(Boolean);
        if (parts[0] === "shorts" || parts[0] === "embed" || parts[0] === "live") {
          const id = parts[1] ?? "";
          if (VIDEO_ID_RE.test(id)) videoId = id;
        }
      }
    }

    return { videoId, listId: listId && listId.length >= 6 ? listId : null };
  } catch {
    return { videoId: null, listId: null };
  }
}

export type ErrorCategory =
  | "ssl"
  | "network"
  | "link"
  | "unavailable"
  | "restricted"
  | "rate_limit"
  | "engine"
  | "storage"
  | "clipboard"
  | "unknown";

export type AppError = {
  category: ErrorCategory;
  title: string;
  message: string;
  hint?: string;
  details?: string;
  canRetry?: boolean;
  suggestEngineUpdate?: boolean;
};

function stripYtDlpNoise(raw: string): string {
  return raw
    .replace(/^(?:Download failed|yt-dlp failed):\s*/i, "")
    .replace(/^(?:ERROR|WARNING):\s*(?:\[[^\]]+\]\s*)?(?:[A-Za-z0-9_-]{6,40}:\s*)?/i, "")
    .replace(/\s*See\s+https?:\/\/github\.com\/yt-dlp\/yt-dlp\/wiki[\s\S]*$/i, "")
    .replace(
      /;?\s*please report this issue on https?:\/\/github\.com\/yt-dlp\/yt-dlp\/issues[\s\S]*$/i,
      "",
    )
    .replace(/\s*Confirm you are on the latest version using yt-dlp -U\s*$/i, "")
    .trim();
}

export function parseYoutubeError(raw: unknown): AppError {
  if (raw && typeof raw === "object" && "category" in raw && "title" in raw && "message" in raw) {
    return raw as AppError;
  }

  const text = String(raw ?? "")
    .replace(/^(?:Download failed|yt-dlp failed):\s*/i, "")
    .trim();

  if (!text) {
    return {
      category: "unknown",
      title: "Request failed",
      message: "Could not complete this YouTube request.",
      canRetry: true,
    };
  }

  const lower = text.replace(/[\u2018\u2019\uFFFD]/g, "'").toLowerCase();
  const details = text;

  if (
    lower.includes("certificate_verify_failed") ||
    lower.includes("certificateverifyerror") ||
    lower.includes("self-signed certificate") ||
    lower.includes("self signed certificate") ||
    lower.includes("unable to get local issuer certificate") ||
    (lower.includes("ssl:") && lower.includes("certificate"))
  ) {
    return {
      category: "ssl",
      title: "Secure connection blocked",
      message:
        "A network proxy, VPN, or antivirus on this device interrupted the SSL connection to YouTube.",
      hint: "Try again — YtGrab will retry with relaxed SSL, or check your VPN / antivirus HTTPS scanning.",
      details,
      canRetry: true,
    };
  }

  if (lower.includes("clipboard")) {
    return {
      category: "clipboard",
      title: "Clipboard unavailable",
      message: text,
      canRetry: false,
    };
  }

  if (
    lower.includes("truncated_id") ||
    lower.includes("incomplete youtube id") ||
    lower.includes("looks incomplete")
  ) {
    return {
      category: "link",
      title: "Incomplete YouTube link",
      message: "This YouTube link looks cut off. Check that the full URL was copied.",
      canRetry: false,
    };
  }

  if (
    lower.includes("unsupported url") ||
    lower.includes("not a youtube link") ||
    lower.includes("valid youtube link") ||
    lower.includes("only http and https links")
  ) {
    return {
      category: "link",
      title: "Unsupported link",
      message: "Paste a valid YouTube video, Short, or playlist URL.",
      canRetry: false,
    };
  }

  if (lower.includes("private video")) {
    return {
      category: "restricted",
      title: "Private video",
      message: "This video is set to private and cannot be downloaded.",
      canRetry: false,
    };
  }

  if (lower.includes("members-only") || lower.includes("join this channel")) {
    return {
      category: "restricted",
      title: "Members-only video",
      message: "This video is only available to channel members and cannot be downloaded.",
      canRetry: false,
    };
  }

  if (lower.includes("age-restricted") || lower.includes("confirm your age")) {
    return {
      category: "restricted",
      title: "Age-restricted video",
      message: "This video is age-restricted and requires YouTube sign-in.",
      canRetry: false,
    };
  }

  if (
    lower.includes("sign in") ||
    lower.includes("not a bot") ||
    lower.includes("cookies-from-browser")
  ) {
    return {
      category: "restricted",
      title: "YouTube sign-in verification required",
      message:
        "YouTube asked for sign-in verification on this network across all fallback engines.",
      hint: "Add an exported YouTube cookies.txt file in Settings → YouTube cookies, then click Retry failed.",
      details,
      canRetry: true,
      suggestEngineUpdate: false,
    };
  }

  if (lower.includes("copyright") || lower.includes("blocked it in your country")) {
    return {
      category: "unavailable",
      title: "Blocked in your region",
      message: "This video is restricted or unavailable in your country.",
      canRetry: false,
    };
  }

  if (
    lower.includes("video unavailable") ||
    lower.includes("this video is not available") ||
    lower.includes("playlist does not exist") ||
    lower.includes("404") ||
    lower.includes("http error 404")
  ) {
    return {
      category: "unavailable",
      title: "Video or playlist unavailable",
      message: "This item could not be found on YouTube — it may have been removed or made private.",
      canRetry: false,
    };
  }

  if (lower.includes("429") || lower.includes("too many requests")) {
    return {
      category: "rate_limit",
      title: "YouTube is rate-limiting",
      message: "Too many requests right now. Wait a moment and try again.",
      canRetry: true,
    };
  }

  if (
    lower.includes("proxyerror") ||
    lower.includes("unable to connect to proxy") ||
    lower.includes("cannot connect to proxy") ||
    lower.includes("proxy authentication") ||
    lower.includes("http error 407") ||
    lower.includes("socks")
  ) {
    return {
      category: "network",
      title: "Proxy connection failed",
      message: "YtGrab couldn't connect to YouTube through the configured proxy.",
      hint: "Check your Proxy URL in Settings, or clear it to connect directly.",
      details,
      canRetry: true,
    };
  }

  if (lower.includes("403") || lower.includes("forbidden")) {
    return {
      category: "engine",
      title: "Request blocked (403 Forbidden)",
      message: "YouTube or your network firewall rejected this request.",
      hint: "If YouTube is blocked on this network, switch networks or set an authorized Proxy URL in Settings. Otherwise, update the download engine.",
      details,
      canRetry: true,
      suggestEngineUpdate: true,
    };
  }

  if (lower.includes("unable to extract") || lower.includes("extractor")) {
    return {
      category: "engine",
      title: "YouTube blocked this request",
      message: "YouTube changed how this page is served or rejected the request.",
      hint: "Update the download engine in Settings to get the latest YouTube fixes.",
      details,
      canRetry: true,
      suggestEngineUpdate: true,
    };
  }

  if (
    lower.includes("set up the download engine") ||
    lower.includes("download engine is not set up") ||
    lower.includes("ffmpeg") ||
    lower.includes("ffprobe") ||
    lower.includes("postprocessing") ||
    lower.includes("youtube engine is not available")
  ) {
    return {
      category: "engine",
      title: "Download engine issue",
      message: "The local download tools need to be set up or refreshed before continuing.",
      hint: "Run Update in Settings to repair yt-dlp, FFmpeg, and the YouTube engine.",
      details,
      canRetry: true,
      suggestEngineUpdate: true,
    };
  }

  if (lower.includes("no space left") || lower.includes("disk full")) {
    return {
      category: "storage",
      title: "Not enough disk space",
      message: "Your save folder is out of free space. Free up space or choose another drive.",
      canRetry: false,
    };
  }

  if (lower.includes("permission denied") || lower.includes("access is denied")) {
    return {
      category: "storage",
      title: "Folder permission denied",
      message: "YtGrab couldn't write to the selected folder. Choose another save location.",
      canRetry: false,
    };
  }

  if (
    lower.includes("urlopen error") ||
    lower.includes("getaddrinfo") ||
    lower.includes("timed out") ||
    lower.includes("unable to download api page") ||
    lower.includes("unable to download webpage") ||
    lower.includes("network") ||
    lower.includes("connection")
  ) {
    return {
      category: "network",
      title: "Couldn't reach YouTube",
      message: "The connection to YouTube failed or timed out.",
      hint: "Check your internet connection, VPN, or firewall and try again.",
      details,
      canRetry: true,
    };
  }

  const cleaned = stripYtDlpNoise(text);
  if (!cleaned || /\b(exit code|stderr|os error \d+|traceback|caused by)\b/i.test(cleaned)) {
    return {
      category: "unknown",
      title: "Download engine error",
      message: "Something went wrong while talking to YouTube.",
      hint: "Try again, or update the download engine in Settings if this keeps happening.",
      details,
      canRetry: true,
      suggestEngineUpdate: true,
    };
  }

  return {
    category: "unknown",
    title: "Couldn't load this link",
    message: cleaned,
    details: cleaned !== text ? text : undefined,
    canRetry: true,
  };
}

export function formatYoutubeError(raw: unknown): string {
  return parseYoutubeError(raw).message;
}
