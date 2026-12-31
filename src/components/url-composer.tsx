"use client";

import { Clipboard, Link2, LoaderCircle, X } from "lucide-react";
import { ErrorCard } from "@/src/components/error-card";
import { Button } from "@/src/components/ui/button";
import { Input } from "@/src/components/ui/input";
import { AppError } from "@/src/lib/youtube";
import { cn } from "@/src/lib/utils";

type UrlComposerProps = {
  url: string;
  onUrlChange: (value: string) => void;
  onPaste: () => void;
  inspecting: boolean;
  error: AppError | null;
  onRetry?: () => void;
  onUpdateEngine?: () => void;
  onDismissError?: () => void;
  hasMedia: boolean;
};

export function UrlComposer({
  url,
  onUrlChange,
  onPaste,
  inspecting,
  error,
  onRetry,
  onUpdateEngine,
  onDismissError,
  hasMedia,
}: UrlComposerProps) {
  return (
    <section className="mb-2.5" aria-label="YouTube link">
      <div
        className={cn(
          "relative flex h-12 w-full items-center gap-2 overflow-hidden rounded-2xl border border-input bg-[#f6f2df]/10 pl-3.5 pr-1.5 shadow-[0_14px_40px_rgba(0,0,0,0.19),inset_0_1px_rgba(255,255,255,0.08)] backdrop-blur-xl transition-all focus-within:border-primary/65 focus-within:bg-[#f6f2df]/13 focus-within:shadow-[0_0_0_4px_rgba(213,189,115,0.1),0_16px_42px_rgba(0,0,0,0.2)]",
          error &&
            "border-destructive/60 focus-within:border-destructive/80 focus-within:shadow-[0_0_0_4px_rgba(212,127,114,0.14)]",
          hasMedia && !error && "border-border",
        )}
      >
        {inspecting ? (
          <LoaderCircle size={20} className="spin shrink-0 text-primary" />
        ) : (
          <Link2 size={20} className="shrink-0 text-[#d5dfbd]/80" />
        )}
        <Input
          type="url"
          inputMode="url"
          placeholder="Paste a YouTube link"
          value={url}
          onChange={(event) => onUrlChange(event.target.value)}
          aria-label="YouTube link"
          aria-invalid={Boolean(error)}
          className="h-full border-0 bg-transparent px-0 text-sm shadow-none outline-none focus-visible:outline-none focus-visible:ring-0"
        />
        {url && (
          <Button
            variant="ghost"
            size="icon-sm"
            type="button"
            onClick={() => onUrlChange("")}
            aria-label="Clear link"
            className="rounded-lg text-foreground/65 hover:bg-white/10 hover:text-foreground"
          >
            <X size={15} />
          </Button>
        )}
        <Button
          variant={hasMedia ? "ghost" : "secondary"}
          type="button"
          onClick={onPaste}
          className={cn(
            "h-9 rounded-xl px-3 transition-colors",
            hasMedia
              ? "border border-white/10 bg-white/[0.04] text-foreground/75 hover:bg-white/10 hover:text-foreground"
              : "border-white/15 bg-[#1f4230]/90 text-[#fff5d8] hover:bg-[#315440]",
          )}
        >
          <Clipboard size={15} />
          <span className="max-[580px]:hidden">{hasMedia ? "Paste new" : "Paste"}</span>
        </Button>
        {inspecting && (
          <span
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 bottom-0 h-[2px] overflow-hidden bg-white/5"
          >
            <span className="block h-full w-2/5 animate-[link-bar_1.2s_ease-in-out_infinite] rounded-full bg-gradient-to-r from-transparent via-primary to-transparent" />
          </span>
        )}
      </div>
      {!hasMedia && !inspecting && !error && (
        <p className="mt-2.5 px-1 text-xs text-muted-foreground">
          Supports YouTube videos, Shorts, and playlists.
        </p>
      )}
      {error && (
        <ErrorCard
          error={error}
          onRetry={onRetry}
          onUpdateEngine={onUpdateEngine}
          onDismiss={onDismissError}
          className="mt-3"
        />
      )}
    </section>
  );
}
