// Local multi-engine fallback runner executed by bundled deno.exe.
// Supports Engine 2 ("youtubejs" via npm:youtubei.js) and Engine 3 ("ytdl_core" via npm:@distube/ytdl-core),
// plus "precache" during tool setup.

const rawConfig = Deno.env.get("YTGRAB_ENGINE_CONFIG");
if (!rawConfig) {
  console.error("ERROR: Missing YTGRAB_ENGINE_CONFIG.");
  Deno.exit(1);
}

let config;
try {
  config = JSON.parse(rawConfig);
} catch (err) {
  console.error(`ERROR: Invalid engine config JSON: ${err?.message ?? err}`);
  Deno.exit(1);
}

if (config.engine === "precache") {
  await import("npm:youtubei.js");
  await import("npm:@distube/ytdl-core");
  console.log("Fallback JS engines cached.");
  Deno.exit(0);
}

function extractVideoId(rawUrl) {
  const parsed = new URL(rawUrl.trim());
  const host = parsed.hostname.replace(/^www\./, "");
  if (host === "youtu.be") {
    return parsed.pathname.split("/").filter(Boolean)[0] ?? null;
  }
  const v = parsed.searchParams.get("v");
  if (v) return v;
  const parts = parsed.pathname.split("/").filter(Boolean);
  if (parts[0] === "shorts" || parts[0] === "embed" || parts[0] === "live") {
    return parts[1] ?? null;
  }
  return null;
}

function sanitizeFilename(title) {
  let clean = String(title || "Untitled video")
    .replace(/[<>:"/\\|?*\x00-\x1F]/g, "_")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^[.\s]+|[.\s]+$/g, "");
  if (!clean) clean = "Untitled video";
  if (clean.length > 140) clean = clean.slice(0, 140).trim();
  if (/^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/i.test(clean)) {
    clean = `${clean}_video`;
  }
  return clean;
}

function loadNetscapeCookies(cookiesFilePath) {
  if (!cookiesFilePath) return { header: "", list: [] };
  try {
    const text = Deno.readTextFileSync(cookiesFilePath);
    const ytMap = new Map();
    const googleMap = new Map();
    const list = [];
    for (const rawLine of text.split(/\r?\n/)) {
      const line = rawLine.trim();
      if (!line || (line.startsWith("#") && !line.startsWith("#HttpOnly_"))) continue;
      const httpOnly = line.startsWith("#HttpOnly_");
      const normalized = httpOnly ? line.slice("#HttpOnly_".length) : line;
      const cols = normalized.split("\t");
      if (cols.length < 7) continue;
      const [domain, , path, secureStr, expStr, name, value] = cols;
      const bareDomain = domain.replace(/^\./, "").toLowerCase();
      const isYoutube = bareDomain === "youtube.com" || bareDomain.endsWith(".youtube.com");
      const isGoogle = bareDomain === "google.com" || bareDomain.endsWith(".google.com");
      if (!isYoutube && !isGoogle) continue;
      if (!name) continue;
      if (isYoutube) {
        ytMap.set(name, value);
      } else {
        googleMap.set(name, value);
      }
      list.push({
        domain,
        path: path || "/",
        secure: secureStr.toUpperCase() === "TRUE",
        httpOnly,
        expirationDate: Number(expStr) || undefined,
        name,
        value,
      });
    }
    const chosen = ytMap.size > 0 ? ytMap : googleMap;
    const pairs = Array.from(chosen.entries()).map(([k, v]) => `${k}=${v}`);
    return { header: pairs.join("; "), list };
  } catch {
    return { header: "", list: [] };
  }
}

function emitProgress(percent, title, downloaded, total, speed, eta) {
  const pct = Number.isFinite(percent) ? Math.max(0, Math.min(100, percent)).toFixed(1) : "0.0";
  const dl = downloaded > 0 ? Math.round(downloaded) : "NA";
  const tot = total > 0 ? Math.round(total) : "NA";
  const spd = speed > 0 ? speed.toFixed(1) : "NA";
  const rem = Number.isFinite(eta) && eta >= 0 ? Math.round(eta) : "NA";
  const safeTitle = String(title || "Downloading").replace(/@@/g, " ");
  console.log(`@@${pct}%@@${safeTitle}@@${dl}@@${tot}@@${spd}@@${rem}`);
}

async function streamToFile(readable, filePath, progressTracker) {
  const file = await Deno.open(filePath, { create: true, write: true, truncate: true });
  try {
    for await (const chunk of readable) {
      let offset = 0;
      while (offset < chunk.byteLength) {
        const written = await file.write(chunk.subarray(offset));
        offset += written;
      }
      progressTracker.addBytes(chunk.byteLength);
    }
  } finally {
    file.close();
  }
}

function createProgressTracker(title, initialTotalBytes) {
  let downloaded = 0;
  let total = initialTotalBytes > 0 ? initialTotalBytes : 0;
  const startedAt = Date.now();
  let lastEmit = 0;

  return {
    addTotal(extra) {
      if (extra > 0) total += extra;
    },
    addBytes(bytes) {
      downloaded += bytes;
      const now = Date.now();
      if (now - lastEmit < 220) return;
      lastEmit = now;
      const elapsedSec = Math.max(0.2, (now - startedAt) / 1000);
      const speed = downloaded / elapsedSec;
      const pct = total > 0 ? Math.min(96, (downloaded / total) * 96) : 50;
      const eta = total > downloaded && speed > 0 ? (total - downloaded) / speed : 0;
      emitProgress(pct, title, downloaded, total, speed, eta);
    },
    finish(finalBytes) {
      const tot = finalBytes || total || downloaded;
      emitProgress(100, title, tot, tot, 0, 0);
    },
  };
}

async function runFfmpeg(ffmpegPath, args) {
  const cmd = new Deno.Command(ffmpegPath, {
    args: ["-hide_banner", "-loglevel", "error", "-y", ...args],
    stdout: "piped",
    stderr: "piped",
  });
  const out = await cmd.output();
  if (!out.success) {
    const errText = new TextDecoder().decode(out.stderr).trim();
    throw new Error(`FFmpeg conversion failed: ${errText || `exit code ${out.code}`}`);
  }
}

function buildAudioFfmpegArgs(inputPath, outputPath, audioFormat, quality, title, author) {
  const metaArgs = [];
  if (title) metaArgs.push("-metadata", `title=${title}`);
  if (author) metaArgs.push("-metadata", `artist=${author}`);
  const bitrate = quality && quality !== "best" ? `${quality}k` : null;

  switch (audioFormat) {
    case "mp3":
      return [
        "-i",
        inputPath,
        "-vn",
        "-c:a",
        "libmp3lame",
        ...(bitrate ? ["-b:a", bitrate] : ["-q:a", "0"]),
        ...metaArgs,
        outputPath,
      ];
    case "m4a":
      return [
        "-i",
        inputPath,
        "-vn",
        "-c:a",
        "aac",
        "-b:a",
        bitrate || "256k",
        ...metaArgs,
        outputPath,
      ];
    case "wav":
      return ["-i", inputPath, "-vn", "-c:a", "pcm_s16le", ...metaArgs, outputPath];
    case "opus":
      return [
        "-i",
        inputPath,
        "-vn",
        "-c:a",
        "libopus",
        "-b:a",
        bitrate || "192k",
        ...metaArgs,
        outputPath,
      ];
    default:
      return ["-i", inputPath, "-vn", ...metaArgs, outputPath];
  }
}

function buildOutputPaths(destinationDir, itemIndex, title, mode, audioFormat, actualHeight) {
  const cleanTitle = sanitizeFilename(title);
  const prefix =
    typeof itemIndex === "number" && itemIndex > 0
      ? `${String(itemIndex).padStart(2, "0")} - `
      : "";
  const sep = destinationDir.includes("\\") ? "\\" : "/";
  const baseDir = destinationDir.replace(/[\\/]+$/, "");
  if (mode === "audio") {
    const ext = audioFormat || "mp3";
    return `${baseDir}${sep}${prefix}${cleanTitle}.${ext}`;
  }
  const heightTag = actualHeight ? ` [${actualHeight}p]` : "";
  return `${baseDir}${sep}${prefix}${cleanTitle}${heightTag}.mp4`;
}

async function safeRemove(path) {
  if (!path) return;
  try {
    await Deno.remove(path);
  } catch {
    // Best-effort temp cleanup
  }
}

async function runYoutubeJs(cfg, videoId, cookies) {
  const ytMod = await import("npm:youtubei.js");
  const { Innertube, Platform, ClientType } = ytMod;

  if (Platform?.shim) {
    Platform.shim.eval = async (data, env) => {
      const properties = [];
      if (env.n) properties.push(`n: exportedVars.nFunction(${JSON.stringify(env.n)})`);
      if (env.sig) properties.push(`sig: exportedVars.sigFunction(${JSON.stringify(env.sig)})`);
      const code = `${data.output}\nreturn { ${properties.join(", ")} };`;
      return new Function(code)();
    };
  }

  const clients = [
    ClientType?.ANDROID_VR ?? "ANDROID_VR",
    ClientType?.IOS ?? "iOS",
    ClientType?.TV_EMBEDDED ?? "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
    ClientType?.ANDROID ?? "ANDROID",
    ClientType?.TV ?? "TVHTML5",
    ClientType?.WEB ?? "WEB",
  ];
  let lastErr = null;

  for (const client of clients) {
    const tmpFiles = [];
    try {
      const yt = await Innertube.create({
        client_type: client,
        retrieve_player: true,
        generate_session_locally: true,
        ...(cookies.header ? { cookie: cookies.header } : {}),
      });
      const info = await yt.getBasicInfo(videoId);
      const title = info?.basic_info?.title || "YouTube Video";
      const author = info?.basic_info?.author || "";
      const streaming = info?.streaming_data;
      if (!streaming) {
        const statusReason = info?.playability_status?.reason || info?.playability_status?.status;
        throw new Error(
          statusReason
            ? `${statusReason} (${client})`
            : `No streaming data from YouTube.js (${client})`,
        );
      }

      if (cfg.mode === "audio") {
        const audioFormats = [
          ...(streaming.adaptive_formats || []).filter((f) => f.has_audio && !f.has_video),
          ...(streaming.formats || []).filter((f) => f.has_audio),
        ];
        audioFormats.sort((a, b) => (b.bitrate || 0) - (a.bitrate || 0));
        const chosen = audioFormats[0];
        const estBytes = Number(chosen?.content_length || 0);
        const tracker = createProgressTracker(title, estBytes);

        const stream = await yt.download(videoId, {
          type: chosen && !chosen.has_video ? "audio" : "video+audio",
          quality: "best",
          client,
        });

        const finalPath = buildOutputPaths(
          cfg.destinationDir,
          cfg.itemIndex,
          title,
          "audio",
          cfg.audioFormat,
          null,
        );
        const tmpAudio = `${finalPath}.ytjs.part`;
        tmpFiles.push(tmpAudio);

        await streamToFile(stream, tmpAudio, tracker);
        emitProgress(98, `Converting to ${cfg.audioFormat.toUpperCase()}…`, estBytes, estBytes, 0, 1);
        await runFfmpeg(
          cfg.ffmpegPath,
          buildAudioFfmpegArgs(tmpAudio, finalPath, cfg.audioFormat, cfg.quality, title, author),
        );
        await safeRemove(tmpAudio);
        const stat = await Deno.stat(finalPath);
        tracker.finish(stat.size);
        return;
      }

      // Video mode
      const maxHeight = cfg.quality === "best" ? Infinity : Number(cfg.quality) || 1080;
      const adaptiveVideos = (streaming.adaptive_formats || [])
        .filter((f) => f.has_video && !f.has_audio && (f.height || 0) <= maxHeight)
        .sort((a, b) => (b.height || 0) - (a.height || 0) || (b.bitrate || 0) - (a.bitrate || 0));
      const combinedVideos = (streaming.formats || [])
        .filter((f) => f.has_video && f.has_audio && (f.height || 0) <= maxHeight)
        .sort((a, b) => (b.height || 0) - (a.height || 0) || (b.bitrate || 0) - (a.bitrate || 0));
      const adaptiveAudios = (streaming.adaptive_formats || [])
        .filter((f) => f.has_audio && !f.has_video)
        .sort((a, b) => (b.bitrate || 0) - (a.bitrate || 0));

      if (adaptiveVideos.length > 0 && adaptiveAudios.length > 0) {
        const vFmt = adaptiveVideos[0];
        const aFmt = adaptiveAudios[0];
        const totalEst = Number(vFmt.content_length || 0) + Number(aFmt.content_length || 0);
        const tracker = createProgressTracker(title, totalEst);

        const finalPath = buildOutputPaths(
          cfg.destinationDir,
          cfg.itemIndex,
          title,
          "video",
          cfg.audioFormat,
          vFmt.height || null,
        );
        const tmpVideo = `${finalPath}.v.ytjs.part`;
        const tmpAudio = `${finalPath}.a.ytjs.part`;
        tmpFiles.push(tmpVideo, tmpAudio);

        const vUrl = await vFmt.decipher(yt.session.player);
        const aUrl = await aFmt.decipher(yt.session.player);
        const headers = {
          "User-Agent":
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
          ...(cookies.header ? { Cookie: cookies.header } : {}),
        };

        const vRes = await fetch(vUrl, { headers });
        if (!vRes.ok || !vRes.body) throw new Error(`Video stream HTTP ${vRes.status}`);
        await streamToFile(vRes.body, tmpVideo, tracker);

        const aRes = await fetch(aUrl, { headers });
        if (!aRes.ok || !aRes.body) throw new Error(`Audio stream HTTP ${aRes.status}`);
        await streamToFile(aRes.body, tmpAudio, tracker);

        emitProgress(98, "Merging video and audio…", totalEst, totalEst, 0, 1);
        await runFfmpeg(cfg.ffmpegPath, [
          "-i",
          tmpVideo,
          "-i",
          tmpAudio,
          "-c:v",
          "copy",
          "-c:a",
          "aac",
          "-movflags",
          "+faststart",
          finalPath,
        ]);
        await safeRemove(tmpVideo);
        await safeRemove(tmpAudio);
        const stat = await Deno.stat(finalPath);
        tracker.finish(stat.size);
        return;
      }

      if (combinedVideos.length > 0) {
        const cFmt = combinedVideos[0];
        const estBytes = Number(cFmt.content_length || 0);
        const tracker = createProgressTracker(title, estBytes);
        const finalPath = buildOutputPaths(
          cfg.destinationDir,
          cfg.itemIndex,
          title,
          "video",
          cfg.audioFormat,
          cFmt.height || null,
        );
        const tmpCombined = `${finalPath}.c.ytjs.part`;
        tmpFiles.push(tmpCombined);

        const stream = await yt.download(videoId, {
          type: "video+audio",
          quality: "best",
          client,
        });
        await streamToFile(stream, tmpCombined, tracker);
        await runFfmpeg(cfg.ffmpegPath, [
          "-i",
          tmpCombined,
          "-c",
          "copy",
          "-movflags",
          "+faststart",
          finalPath,
        ]);
        await safeRemove(tmpCombined);
        const stat = await Deno.stat(finalPath);
        tracker.finish(stat.size);
        return;
      }

      throw new Error(`No compatible video streams found on YouTube.js (${client})`);
    } catch (err) {
      lastErr = err;
      for (const f of tmpFiles) await safeRemove(f);
    }
  }

  throw lastErr || new Error("YouTube.js could not extract playable streams.");
}

async function nodeStreamToFile(nodeReadable, filePath, tracker) {
  const file = await Deno.open(filePath, { create: true, write: true, truncate: true });
  try {
    for await (const chunk of nodeReadable) {
      const bytes = chunk instanceof Uint8Array ? chunk : new Uint8Array(chunk);
      let offset = 0;
      while (offset < bytes.byteLength) {
        const written = await file.write(bytes.subarray(offset));
        offset += written;
      }
      tracker.addBytes(bytes.byteLength);
    }
  } finally {
    file.close();
  }
}

async function runYtdlCore(cfg, url, cookies) {
  const mod = await import("npm:@distube/ytdl-core");
  const YtdlClass = mod.Ytdl ?? mod.default?.Ytdl;
  if (!YtdlClass) {
    throw new Error("Could not initialize @distube/ytdl-core v5 Ytdl client.");
  }

  const ytdl = new YtdlClass();
  if (cookies.header && typeof ytdl.setCookie === "function") {
    ytdl.setCookie(cookies.header);
  }

  const info = await ytdl.getInfo(url);
  const title = info?.videoDetails?.title || "YouTube Video";
  const author = info?.videoDetails?.author?.name || "";
  const formats = info?.formats || [];
  if (!formats.length) {
    throw new Error("ytdl-core returned no media formats.");
  }

  const tmpFiles = [];
  try {
    if (cfg.mode === "audio") {
      const audioOnly = formats
        .filter((f) => f.hasAudio && !f.hasVideo)
        .sort((a, b) => (b.audioBitrate || 0) - (a.audioBitrate || 0));
      const fallbackAudio = formats
        .filter((f) => f.hasAudio)
        .sort((a, b) => (b.audioBitrate || 0) - (a.audioBitrate || 0));
      const chosen = audioOnly[0] || fallbackAudio[0];
      if (!chosen) throw new Error("No audio stream found by ytdl-core.");

      const estBytes = Number(chosen.contentLength || 0);
      const tracker = createProgressTracker(title, estBytes);
      const finalPath = buildOutputPaths(
        cfg.destinationDir,
        cfg.itemIndex,
        title,
        "audio",
        cfg.audioFormat,
        null,
      );
      const tmpAudio = `${finalPath}.ytdl.part`;
      tmpFiles.push(tmpAudio);

      const stream = ytdl.download(info, { format: chosen });
      await nodeStreamToFile(stream, tmpAudio, tracker);
      emitProgress(98, `Converting to ${cfg.audioFormat.toUpperCase()}…`, estBytes, estBytes, 0, 1);
      await runFfmpeg(
        cfg.ffmpegPath,
        buildAudioFfmpegArgs(tmpAudio, finalPath, cfg.audioFormat, cfg.quality, title, author),
      );
      await safeRemove(tmpAudio);
      const stat = await Deno.stat(finalPath);
      tracker.finish(stat.size);
      return;
    }

    const maxHeight = cfg.quality === "best" ? Infinity : Number(cfg.quality) || 1080;
    const videoOnly = formats
      .filter((f) => f.hasVideo && !f.hasAudio && (f.height || 0) <= maxHeight)
      .sort((a, b) => (b.height || 0) - (a.height || 0) || (b.bitrate || 0) - (a.bitrate || 0));
    const audioOnly = formats
      .filter((f) => f.hasAudio && !f.hasVideo)
      .sort((a, b) => (b.audioBitrate || 0) - (a.audioBitrate || 0));
    const combined = formats
      .filter((f) => f.hasVideo && f.hasAudio && (f.height || 0) <= maxHeight)
      .sort((a, b) => (b.height || 0) - (a.height || 0) || (b.bitrate || 0) - (a.bitrate || 0));

    if (videoOnly.length > 0 && audioOnly.length > 0) {
      const vFmt = videoOnly[0];
      const aFmt = audioOnly[0];
      const totalEst = Number(vFmt.contentLength || 0) + Number(aFmt.contentLength || 0);
      const tracker = createProgressTracker(title, totalEst);
      const finalPath = buildOutputPaths(
        cfg.destinationDir,
        cfg.itemIndex,
        title,
        "video",
        cfg.audioFormat,
        vFmt.height || null,
      );
      const tmpVideo = `${finalPath}.v.ytdl.part`;
      const tmpAudio = `${finalPath}.a.ytdl.part`;
      tmpFiles.push(tmpVideo, tmpAudio);

      await nodeStreamToFile(ytdl.download(info, { format: vFmt }), tmpVideo, tracker);
      await nodeStreamToFile(ytdl.download(info, { format: aFmt }), tmpAudio, tracker);

      emitProgress(98, "Merging video and audio…", totalEst, totalEst, 0, 1);
      await runFfmpeg(cfg.ffmpegPath, [
        "-i",
        tmpVideo,
        "-i",
        tmpAudio,
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-movflags",
        "+faststart",
        finalPath,
      ]);
      await safeRemove(tmpVideo);
      await safeRemove(tmpAudio);
      const stat = await Deno.stat(finalPath);
      tracker.finish(stat.size);
      return;
    }

    if (combined.length > 0) {
      const cFmt = combined[0];
      const estBytes = Number(cFmt.contentLength || 0);
      const tracker = createProgressTracker(title, estBytes);
      const finalPath = buildOutputPaths(
        cfg.destinationDir,
        cfg.itemIndex,
        title,
        "video",
        cfg.audioFormat,
        cFmt.height || null,
      );
      const tmpCombined = `${finalPath}.c.ytdl.part`;
      tmpFiles.push(tmpCombined);

      await nodeStreamToFile(ytdl.download(info, { format: cFmt }), tmpCombined, tracker);
      await runFfmpeg(cfg.ffmpegPath, [
        "-i",
        tmpCombined,
        "-c",
        "copy",
        "-movflags",
        "+faststart",
        finalPath,
      ]);
      await safeRemove(tmpCombined);
      const stat = await Deno.stat(finalPath);
      tracker.finish(stat.size);
      return;
    }

    throw new Error("No compatible video streams found by ytdl-core.");
  } catch (err) {
    for (const f of tmpFiles) await safeRemove(f);
    throw err;
  }
}

try {
  const videoId = extractVideoId(config.url);
  if (!videoId) {
    throw new Error("Could not extract a 11-character YouTube video ID for fallback engine.");
  }
  const cookies = loadNetscapeCookies(config.cookiesFile);
  if (config.engine === "youtubejs") {
    await runYoutubeJs(config, videoId, cookies);
  } else if (config.engine === "ytdl_core") {
    await runYtdlCore(config, config.url, cookies);
  } else {
    throw new Error(`Unknown fallback engine: ${config.engine}`);
  }
  Deno.exit(0);
} catch (err) {
  const msg = err?.message ? String(err.message) : String(err);
  console.error(`ERROR: ${msg.replace(/\r?\n/g, " ")}`);
  Deno.exit(1);
}
