"use client";

import { useEffect, useState } from "react";
import Image from "next/image";
import {
  AlertCircle,
  Check,
  Copy,
  KeyRound,
  LogIn,
  RotateCcw,
  Terminal,
  X,
} from "lucide-react";
import { Button } from "@/src/components/ui/button";

export type ErrorDialogTarget = {
  title: string;
  subtitle?: string;
  thumbnail?: string;
  summary: string;
  rawError: string;
  onRetry?: () => void;
};

type EngineAttempt = {
  engine: string;
  message: string;
};

function parseEngineAttempts(raw: string): EngineAttempt[] {
  const cleaned = raw.replace(/^(?:Download failed|yt-dlp failed):\s*/i, "").trim();
  if (!cleaned) return [];
  const segments = cleaned
    .split(/\s*\|\s*/)
    .map((s) => s.trim())
    .filter(Boolean);

  const engineRe = /^(yt-dlp|YouTube\.js|ytdl-core|Rust Native):\s*(.*)$/i;
  const parsed: EngineAttempt[] = [];
  for (const seg of segments) {
    const match = seg.match(engineRe);
    if (match) {
      parsed.push({ engine: match[1], message: match[2] || "Failed" });
    } else if (parsed.length > 0) {
      parsed[parsed.length - 1].message += ` | ${seg}`;
    } else {
      parsed.push({ engine: "Download engine", message: seg });
    }
  }
  return parsed;
}

export function ErrorDetailsDialog({
  target,
  onClose,
  onOpenSettings,
  onSignInYoutube,
}: {
  target: ErrorDialogTarget | null;
  onClose: () => void;
  onOpenSettings?: () => void;
  onSignInYoutube?: () => void;
}) {
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!target) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [target, onClose]);

  if (!target) return null;

  const attempts = parseEngineAttempts(target.rawError || target.summary);
  const lowerAll = `${target.summary} ${target.rawError}`
    .replace(/[\u2018\u2019\uFFFD]/g, "'")
    .toLowerCase();
  const needsAuth =
    lowerAll.includes("sign in") ||
    lowerAll.includes("not a bot") ||
    lowerAll.includes("cookies") ||
    lowerAll.includes("age-restricted") ||
    lowerAll.includes("no streaming data");

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(target?.rawError || target?.summary || "");
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // Ignore clipboard permission errors
    }
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      aria-labelledby="error-dialog-title"
      onClick={onClose}
    >
      <div
        className="flex max-h-[85vh] w-full max-w-xl flex-col overflow-hidden rounded-2xl border border-white/15 bg-[#0b1f16] shadow-[0_28px_80px_rgba(0,0,0,0.65)]"
        onClick={(event) => event.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-start justify-between gap-3 border-b border-white/[0.08] px-5 py-4">
          <div className="flex min-w-0 items-center gap-3">
            {target.thumbnail ? (
              <Image
                src={target.thumbnail}
                width={80}
                height={48}
                alt=""
                unoptimized
                className="h-11 w-18 shrink-0 rounded-lg object-cover"
              />
            ) : (
              <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-destructive/15 text-destructive">
                <AlertCircle size={18} />
              </span>
            )}
            <div className="min-w-0">
              <h2
                id="error-dialog-title"
                className="truncate text-sm font-semibold text-foreground"
              >
                {target.title}
              </h2>
              <p className="mt-0.5 truncate text-xs text-muted-foreground">
                {target.subtitle || "Download error details"}
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={onClose}
            aria-label="Close error dialog"
            className="cursor-pointer rounded-lg p-1.5 text-muted-foreground transition-colors hover:bg-white/10 hover:text-foreground"
          >
            <X size={16} />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4 [scrollbar-width:thin]">
          {/* Summary */}
          <div className="flex items-start gap-2.5 rounded-xl border border-destructive/30 bg-destructive/10 px-3.5 py-3 text-xs text-[#ffd5ce]">
            <AlertCircle size={15} className="mt-0.5 shrink-0 text-destructive" />
            <div className="min-w-0 flex-1 space-y-1">
              <p className="font-semibold text-foreground">Why this download failed</p>
              <p className="leading-relaxed text-foreground/85">{target.summary}</p>
            </div>
          </div>

          {/* Per-engine breakdown */}
          {attempts.length > 0 && (
            <div className="space-y-2">
              <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                <Terminal size={12} />
                <span>Engine attempts ({attempts.length})</span>
              </div>
              <div className="divide-y divide-white/[0.06] rounded-xl border border-white/[0.08] bg-black/25">
                {attempts.map((attempt, index) => (
                  <div key={`${attempt.engine}-${index}`} className="px-3.5 py-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-[#f5e3a6]">
                        <span className="grid size-4 place-items-center rounded bg-white/10 text-[10px] text-foreground/80">
                          {index + 1}
                        </span>
                        {attempt.engine}
                      </span>
                      <span className="rounded bg-destructive/15 px-1.5 py-0.5 text-[10px] font-medium text-destructive">
                        Failed
                      </span>
                    </div>
                    <p className="mt-1.5 break-words font-mono text-[11px] leading-relaxed text-foreground/80">
                      {attempt.message}
                    </p>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Actionable suggestion */}
          {needsAuth && (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-primary/25 bg-primary/[0.08] px-3.5 py-3 text-xs">
              <div className="min-w-0 flex-1 space-y-0.5">
                <p className="font-semibold text-[#fff1c3]">
                  Tip: YouTube asked for sign-in verification on this network
                </p>
                <p className="text-[11.5px] text-muted-foreground">
                  Sign in to your YouTube account directly in the app, or choose an exported{" "}
                  <code className="text-foreground/90">cookies.txt</code> file in Settings so all 4
                  engines can authenticate.
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                {onSignInYoutube && (
                  <Button
                    size="sm"
                    type="button"
                    onClick={() => {
                      onSignInYoutube();
                    }}
                  >
                    <LogIn size={13} />
                    Sign in to YouTube
                  </Button>
                )}
                {onOpenSettings && (
                  <Button
                    variant="secondary"
                    size="sm"
                    type="button"
                    onClick={() => {
                      onClose();
                      onOpenSettings();
                    }}
                  >
                    <KeyRound size={13} />
                    Open Settings
                  </Button>
                )}
              </div>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-white/[0.08] bg-black/20 px-5 py-3">
          <Button variant="ghost" size="sm" type="button" onClick={handleCopy}>
            {copied ? <Check size={14} className="text-success" /> : <Copy size={14} />}
            {copied ? "Copied!" : "Copy details"}
          </Button>
          <div className="flex items-center gap-2">
            {target.onRetry && (
              <Button
                size="sm"
                type="button"
                onClick={() => {
                  target.onRetry?.();
                  onClose();
                }}
              >
                <RotateCcw size={13} />
                Retry video
              </Button>
            )}
            <Button variant="secondary" size="sm" type="button" onClick={onClose}>
              Close
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
