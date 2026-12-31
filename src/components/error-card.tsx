"use client";

import { useState } from "react";
import {
  AlertTriangle,
  Check,
  ChevronDown,
  ClipboardX,
  Clock,
  Copy,
  HardDrive,
  Link2Off,
  Lock,
  RefreshCw,
  ShieldAlert,
  VideoOff,
  WifiOff,
  Wrench,
  X,
} from "lucide-react";
import { Button } from "@/src/components/ui/button";
import { AppError, ErrorCategory, parseYoutubeError } from "@/src/lib/youtube";
import { cn } from "@/src/lib/utils";

type ErrorCardProps = {
  error: AppError | string;
  onRetry?: () => void;
  onUpdateEngine?: () => void;
  onDismiss?: () => void;
  compact?: boolean;
  className?: string;
};

const CATEGORY_ICON: Record<ErrorCategory, typeof AlertTriangle> = {
  ssl: ShieldAlert,
  network: WifiOff,
  link: Link2Off,
  unavailable: VideoOff,
  restricted: Lock,
  rate_limit: Clock,
  engine: Wrench,
  storage: HardDrive,
  clipboard: ClipboardX,
  unknown: AlertTriangle,
};

const CATEGORY_LABEL: Record<ErrorCategory, string> = {
  ssl: "SSL / Proxy",
  network: "Network",
  link: "Link",
  unavailable: "Unavailable",
  restricted: "Restricted",
  rate_limit: "Rate limit",
  engine: "Engine",
  storage: "Storage",
  clipboard: "Clipboard",
  unknown: "Error",
};

export function ErrorCard({
  error,
  onRetry,
  onUpdateEngine,
  onDismiss,
  compact = false,
  className,
}: ErrorCardProps) {
  const [showDetails, setShowDetails] = useState(false);
  const [copied, setCopied] = useState(false);

  const parsed = typeof error === "string" ? parseYoutubeError(error) : error;
  const Icon = CATEGORY_ICON[parsed.category];
  const hasDetails = Boolean(parsed.details && parsed.details.trim() !== parsed.message.trim());
  const showRetry = Boolean(parsed.canRetry && onRetry);
  const showEngine = Boolean(parsed.suggestEngineUpdate && onUpdateEngine);
  const hasActions = showRetry || showEngine || hasDetails;

  async function copyDetails() {
    if (!parsed.details) return;
    try {
      await navigator.clipboard.writeText(parsed.details);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // Ignore clipboard write failure in restricted contexts.
    }
  }

  return (
    <div
      role="alert"
      className={cn(
        "relative overflow-hidden rounded-2xl border border-destructive/35 bg-gradient-to-br from-[#2a1715]/88 via-[#1b1514]/82 to-[#0f1c16]/85 text-[#f7e7e2] shadow-[0_14px_38px_rgba(0,0,0,0.28),inset_0_1px_rgba(255,215,208,0.09)] backdrop-blur-xl",
        compact ? "rounded-xl p-3" : "p-4",
        className,
      )}
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-y-0 left-0 w-[3px] bg-gradient-to-b from-destructive via-destructive/70 to-destructive/20"
      />

      <div className="flex items-start gap-3">
        <span
          className={cn(
            "grid shrink-0 place-items-center rounded-xl border border-destructive/30 bg-destructive/15 text-[#f0a599] shadow-[inset_0_1px_rgba(255,255,255,0.06)]",
            compact ? "size-7 rounded-lg" : "mt-0.5 size-9",
          )}
        >
          <Icon size={compact ? 14 : 18} />
        </span>

        <div className="min-w-0 flex-1">
          <div className="flex items-start justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <strong
                className={cn(
                  "font-semibold tracking-tight text-[#fff2ee]",
                  compact ? "text-xs" : "text-[13px]",
                )}
              >
                {parsed.title}
              </strong>
              {!compact && (
                <span className="rounded-full border border-destructive/30 bg-destructive/12 px-2 py-0.5 text-[10px] font-semibold tracking-wide text-[#f0b4aa] uppercase">
                  {CATEGORY_LABEL[parsed.category]}
                </span>
              )}
            </div>

            {onDismiss && (
              <button
                type="button"
                onClick={onDismiss}
                aria-label="Dismiss error"
                className="-mr-1 -mt-1 grid size-6 shrink-0 cursor-pointer place-items-center rounded-full text-[#f0c7bf]/60 transition-colors hover:bg-white/8 hover:text-[#fff2ee]"
              >
                <X size={14} />
              </button>
            )}
          </div>

          <p
            className={cn(
              "mt-1 leading-relaxed text-[#f2dad4]/90",
              compact ? "text-[11px]" : "text-xs",
            )}
          >
            {parsed.message}
          </p>

          {parsed.hint && !compact && (
            <p className="mt-1.5 text-[11px] leading-relaxed text-[#d9c8be]/75">{parsed.hint}</p>
          )}

          {hasActions && (
            <div className={cn("flex flex-wrap items-center gap-2", compact ? "mt-2" : "mt-3")}>
              {showRetry && (
                <Button
                  type="button"
                  size="sm"
                  variant="secondary"
                  onClick={onRetry}
                  className="h-7 rounded-lg border-destructive/30 bg-destructive/18 px-2.5 text-[11px] font-medium text-[#fff2ee] hover:bg-destructive/28"
                >
                  <RefreshCw size={12} />
                  Try again
                </Button>
              )}
              {showEngine && (
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  onClick={onUpdateEngine}
                  className="h-7 rounded-lg border border-white/10 bg-white/[0.04] px-2.5 text-[11px] text-[#f2eedf] hover:bg-white/[0.09]"
                >
                  <Wrench size={12} />
                  Update engine
                </Button>
              )}
              {hasDetails && (
                <button
                  type="button"
                  onClick={() => setShowDetails((open) => !open)}
                  className="ml-auto inline-flex cursor-pointer items-center gap-1 rounded-md px-1.5 py-1 text-[11px] font-medium text-[#e6c4bc]/70 transition-colors hover:bg-white/[0.05] hover:text-[#fff2ee]"
                >
                  <span>{showDetails ? "Hide details" : "Details"}</span>
                  <ChevronDown
                    size={12}
                    className={cn("transition-transform duration-200", showDetails && "rotate-180")}
                  />
                </button>
              )}
            </div>
          )}

          {hasDetails && showDetails && (
            <div className="mt-2.5 rounded-xl border border-white/10 bg-black/35 p-2.5">
              <div className="mb-1.5 flex items-center justify-between gap-2">
                <span className="text-[10px] font-semibold tracking-wider text-[#d9c8be]/60 uppercase">
                  Technical details
                </span>
                <button
                  type="button"
                  onClick={copyDetails}
                  className="inline-flex cursor-pointer items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-medium text-[#e6d5c8]/80 transition-colors hover:bg-white/10 hover:text-white"
                >
                  {copied ? <Check size={11} className="text-success" /> : <Copy size={11} />}
                  {copied ? "Copied" : "Copy"}
                </button>
              </div>
              <pre className="max-h-28 overflow-auto whitespace-pre-wrap break-all font-mono text-[10.5px] leading-relaxed text-[#e9d2cc]/80">
                {parsed.details}
              </pre>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
