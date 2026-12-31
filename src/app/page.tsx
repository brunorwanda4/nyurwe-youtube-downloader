"use client";

import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  ChevronRight,
  Download,
  FolderOpen,
  Globe,
  KeyRound,
  Settings2,
} from "lucide-react";
import { ForestNav } from "@/src/components/forest-nav";
import { DownloadSelector } from "@/src/components/download-selector";
import { HistoryView } from "@/src/components/history-view";
import { MediaPreviewCard, MediaPreviewSkeleton } from "@/src/components/media-preview-card";
import { QueuePanel } from "@/src/components/queue-panel";
import { PlaylistLibrary } from "@/src/components/playlist-library";
import { StartupScreen } from "@/src/components/startup-screen";
import { UrlComposer } from "@/src/components/url-composer";
import { Button } from "@/src/components/ui/button";
import { Card } from "@/src/components/ui/card";
import { Input } from "@/src/components/ui/input";
import { SidebarInset, SidebarProvider } from "@/src/components/ui/sidebar";
import { useDownloader } from "@/src/hooks/use-downloader";
import { estimateDownload } from "@/src/lib/media-stats";

export default function Home() {
  const app = useDownloader();
  if (app.initializing) return <StartupScreen />;

  const queueProps = {
    jobs: app.jobs,
    desktop: app.desktop,
    concurrency: app.concurrency,
    onConcurrencyChange: app.setConcurrency,
    onPause: app.pauseJob,
    onResume: app.resumeJob,
    onCancel: app.cancelJob,
    onRemove: app.removeJob,
    onStartItem: app.startItem,
    onPauseItem: app.pauseItem,
    onSkipItem: app.skipItem,
    onRetryFailed: app.retryFailedItems,
    onOpenSettings: () => app.setActiveView("settings"),
    onSignInYoutube: app.signInToYoutube,
    setupNeeded: app.missingTools,
    onSetup: app.setupTools,
    settingUp: app.settingUp,
  };

  const showHomeQueue = app.jobs.length > 0 || app.missingTools;
  const focusedHome = app.activeView === "home" && !showHomeQueue;

  return (
    <main className="forest-shell" data-theme="forest-premium">
      <div className="desktop-frame">
        <SidebarProvider>
          <ForestNav
            activeView={app.activeView}
            onSelect={app.setActiveView}
            activeCount={app.activeCount}
            playlistCount={app.playlists.length}
          />
          <SidebarInset>
            <section className={`app-stage ${focusedHome ? "is-focused" : ""}`}>
          {app.activeView === "home" ? (
            <>
              <div className={`main-column ${!app.media ? "is-idle" : ""}`}>
                <header className={`hero-copy ${app.media ? "is-compact" : ""}`}>
                  <h1>What would you like to save?</h1>
                </header>

                <UrlComposer
                  url={app.url}
                  onUrlChange={app.setUrl}
                  onPaste={app.pasteUrl}
                  inspecting={app.inspecting}
                  error={app.error}
                  onRetry={app.retryInspect}
                  onUpdateEngine={() => {
                    app.setActiveView("settings");
                    if (app.desktop && !app.settingUp) app.setupTools();
                  }}
                  onDismissError={app.clearError}
                  hasMedia={Boolean(app.media)}
                />

                {app.inspecting && !app.media && <MediaPreviewSkeleton />}

                {app.media && (() => {
                  const estimate = estimateDownload(
                    app.media,
                    app.kind,
                    app.playlistMode,
                    app.videoQuality,
                    app.audioFormat,
                    app.audioQuality,
                  );
                  const isPlaylist = app.kind === "playlist";
                  const hasEntrySelection = isPlaylist && Boolean(app.media.entries?.length);
                  const itemCount = hasEntrySelection
                    ? app.selectedEntryIndices.length
                    : estimate.itemCount;
                  const ratio =
                    hasEntrySelection && estimate.itemCount > 0
                      ? itemCount / estimate.itemCount
                      : 1;
                  const scaledBytes = Math.round(estimate.bytes * ratio);
                  const scaledEta = Math.round(estimate.etaSeconds * ratio);

                  return (
                  <div className="linked-content reveal-step">
                    <MediaPreviewCard
                      media={app.media}
                      selectedIndices={app.selectedEntryIndices}
                      blockedEntryIds={app.blockedEntryIds}
                      savedEntryIds={app.savedEntryIds}
                      onToggleIndex={app.toggleEntryIndex}
                      onSelectAll={app.selectAllEntries}
                      onClearAll={app.clearAllEntries}
                    />

                    <Card className="border-white/12 bg-[#0d241a]/82 p-3.5 shadow-[0_20px_54px_rgba(0,0,0,0.28),inset_0_1px_rgba(255,255,255,0.06)]">
                      <DownloadSelector
                        kind={app.kind}
                        onKindChange={app.setKind}
                        playlistMode={app.playlistMode}
                        onPlaylistModeChange={app.setPlaylistMode}
                        videoQuality={app.videoQuality}
                        onVideoQualityChange={app.setVideoQuality}
                        audioFormat={app.audioFormat}
                        onAudioFormatChange={app.setAudioFormat}
                        audioQuality={app.audioQuality}
                        onAudioQualityChange={app.setAudioQuality}
                        availableHeights={app.media.availableHeights}
                        media={app.media}
                      />

                      <section className="mt-3 flex flex-col gap-2.5 border-t border-white/[0.08] pt-3">
                        {app.duplicateStatus.isDuplicate && (
                          <div
                            className={`flex items-center justify-between gap-2 rounded-xl border px-3 py-2 text-xs ${
                              app.duplicateStatus.reason === "in_queue"
                                ? "border-success/30 bg-success/10 text-success"
                                : "border-warning/40 bg-warning/12 text-[#f6dc9b]"
                            }`}
                            role="alert"
                          >
                            <span className="inline-flex items-center gap-2 font-medium">
                              {app.duplicateStatus.reason === "in_queue" ? (
                                <CheckCircle2 size={14} className="shrink-0" />
                              ) : (
                                <AlertTriangle size={14} className="shrink-0 text-warning" />
                              )}
                              {app.duplicateStatus.message}
                            </span>
                            <button
                              type="button"
                              onClick={() =>
                                app.setActiveView(
                                  app.duplicateStatus.reason === "in_queue"
                                    ? "downloads"
                                    : "history",
                                )
                              }
                              className="shrink-0 cursor-pointer font-semibold underline-offset-2 hover:underline"
                            >
                              {app.duplicateStatus.reason === "in_queue"
                                ? "View queue"
                                : "View history"}
                            </button>
                          </div>
                        )}
                        <button
                          className="group flex w-full cursor-pointer items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-xs transition-colors hover:bg-white/[0.05]"
                          type="button"
                          onClick={app.pickFolder}
                        >
                          <FolderOpen size={15} className="shrink-0 text-primary/85" />
                          <span className="shrink-0 text-muted-foreground">Save to</span>
                          <strong className="min-w-0 flex-1 truncate text-right font-medium text-foreground/95">
                            {app.folder || "Choose a folder"}
                          </strong>
                          <span className="inline-flex shrink-0 items-center gap-0.5 rounded-md border border-white/10 bg-white/[0.04] px-1.5 py-0.5 text-[10.5px] font-medium text-foreground/75 transition-colors group-hover:border-primary/40 group-hover:text-primary">
                            Change
                            <ChevronRight size={11} />
                          </span>
                        </button>
                        <Button
                          size="lg"
                          className="h-11 w-full justify-between border-white/25 bg-[#dbc275] text-sm font-semibold text-[#0e1d14] shadow-[0_12px_32px_rgba(40,32,12,0.34),inset_0_1px_0_rgba(255,255,255,0.4)] transition-all hover:bg-[#e3cb82] active:translate-y-[0.5px]"
                          type="button"
                          onClick={() => app.start()}
                          disabled={!app.canDownload}
                        >
                          <span className="inline-flex items-center gap-2">
                            <Download size={17} />
                            {app.duplicateStatus.reason === "in_queue"
                              ? "Already in queue"
                              : app.duplicateStatus.reason === "already_downloaded"
                                ? "Download anyway"
                                : isPlaylist
                                  ? `Download ${itemCount} ${itemCount === 1 ? "video" : "videos"}`
                                  : "Download"}
                          </span>
                          <span className="inline-flex items-center gap-2">
                            {scaledBytes > 0 && (
                              <span className="text-xs font-medium text-[#15281c]/80 tabular-nums">
                                {estimate.bytes === scaledBytes
                                  ? estimate.sizeLabel
                                  : `~${(scaledBytes / (1024 * 1024)).toFixed(0)} MB`}
                                {scaledEta > 0
                                  ? ` · ~${Math.max(1, Math.round(scaledEta / 60))}m`
                                  : ""}
                              </span>
                            )}
                            <ArrowRight size={17} />
                          </span>
                        </Button>
                      </section>
                    </Card>
                  </div>
                  );
                })()}
              </div>
              {showHomeQueue && (
                <div className="side-column">
                  <QueuePanel {...queueProps} />
                </div>
              )}
            </>
          ) : app.activeView === "downloads" ? (
            <section className="utility-page">
              <header>
                <span className="eyebrow">Your library</span>
                <h1>Downloads</h1>
                <p>Active downloads and completed work appear here.</p>
              </header>
              <div className="downloads-queue-view">
                <QueuePanel {...queueProps} expanded />
              </div>
            </section>
          ) : app.activeView === "history" ? (
            <section className="utility-page">
              <header>
                <span className="eyebrow">Activity log</span>
                <h1>History</h1>
                <p>Review past downloads or continue paused and stopped items anytime.</p>
              </header>
              <HistoryView
                history={app.history}
                desktop={app.desktop}
                onContinue={(record) => {
                  app.continueFromHistory(record);
                  app.setActiveView("downloads");
                }}
                onRemove={app.removeHistoryItem}
                onClear={app.clearHistory}
                onStartNew={() => app.setActiveView("home")}
              />
            </section>
          ) : app.activeView === "playlists" ? (
            <section className="utility-page">
              <header>
                <span className="eyebrow">Collections</span>
                <h1>Playlists</h1>
                <p>Each downloaded playlist stays organized in its own folder.</p>
              </header>
              <PlaylistLibrary
                playlists={app.playlists}
                desktop={app.desktop}
                onDelete={app.deletePlaylist}
                onStart={() => app.setActiveView("home")}
              />
            </section>
          ) : (
            <section className="utility-page">
              <header>
                <span className="eyebrow">Preferences</span>
                <h1>Settings</h1>
                <p>Keep the destination and download engine tuned to your workflow.</p>
              </header>
              <div className="glass-panel settings-panel">
                <div>
                  <span>
                    <FolderOpen size={20} />
                  </span>
                  <p>
                    <strong>Save location</strong>
                    <small>{app.folder || "Choose a folder"}</small>
                  </p>
                  <Button
                    variant="secondary"
                    size="sm"
                    type="button"
                    onClick={app.pickFolder}
                    disabled={!app.desktop}
                  >
                    Change
                  </Button>
                </div>
                <div>
                  <span>
                    <Settings2 size={20} />
                  </span>
                  <p>
                    <strong>Download engines</strong>
                    <small>
                      {app.missingTools
                        ? "Setup needed"
                        : "4 local engines ready: yt-dlp · YouTube.js · ytdl-core · Rust Native"}
                    </small>
                  </p>
                  <Button
                    variant="secondary"
                    size="sm"
                    type="button"
                    onClick={app.setupTools}
                    disabled={!app.desktop || app.settingUp}
                  >
                    {app.settingUp ? app.setupText || "Updating…" : "Update"}
                  </Button>
                </div>
                <div className="settings-proxy-row">
                  <span>
                    <KeyRound size={20} />
                  </span>
                  <p>
                    <strong>YouTube cookies (cookies.txt)</strong>
                    <small>
                      {app.cookiesFile
                        ? `Active: ${app.cookiesFile}`
                        : "Optional exported Netscape cookies.txt when YouTube asks for sign-in verification"}
                    </small>
                  </p>
                  <div className="flex flex-wrap items-center gap-2">
                    <Button
                      size="sm"
                      type="button"
                      onClick={app.signInToYoutube}
                      disabled={!app.desktop}
                    >
                      Sign in to YouTube
                    </Button>
                    <Button
                      variant="secondary"
                      size="sm"
                      type="button"
                      onClick={app.pickCookiesFile}
                      disabled={!app.desktop}
                    >
                      {app.cookiesFile ? "Change file" : "Choose file"}
                    </Button>
                    {app.cookiesFile && (
                      <Button
                        variant="ghost"
                        size="sm"
                        type="button"
                        onClick={app.clearCookiesFile}
                        disabled={!app.desktop}
                      >
                        Clear
                      </Button>
                    )}
                  </div>
                  {app.cookiesNotice && (
                    <small
                      className={`settings-proxy-notice ${
                        app.cookiesNotice.kind === "error" ? "is-error" : "is-saved"
                      }`}
                    >
                      {app.cookiesNotice.text}
                    </small>
                  )}
                </div>
                <div className="settings-proxy-row">
                  <span>
                    <Globe size={20} />
                  </span>
                  <p>
                    <strong>Network proxy</strong>
                    <small>
                      {app.proxy
                        ? `Active: ${app.proxy}`
                        : "Optional authorized HTTP or SOCKS proxy for restricted networks"}
                    </small>
                  </p>
                  <form
                    className="settings-proxy-form"
                    onSubmit={(event) => {
                      event.preventDefault();
                      app.saveProxy();
                    }}
                  >
                    <Input
                      type="text"
                      value={app.proxyDraft}
                      onChange={(event) => app.setProxyDraft(event.target.value)}
                      placeholder="http://proxy.company.local:8080 or socks5://127.0.0.1:1080"
                      disabled={!app.desktop || app.proxySaving}
                      className="h-9 text-xs"
                      aria-label="Network proxy URL"
                    />
                    <Button
                      variant="secondary"
                      size="sm"
                      type="submit"
                      disabled={!app.desktop || app.proxySaving || app.proxyDraft.trim() === app.proxy}
                    >
                      {app.proxySaving ? "Saving…" : "Save"}
                    </Button>
                    {(app.proxy || app.proxyDraft) && (
                      <Button
                        variant="ghost"
                        size="sm"
                        type="button"
                        onClick={() => app.saveProxy("")}
                        disabled={!app.desktop || app.proxySaving}
                      >
                        Clear
                      </Button>
                    )}
                  </form>
                  {app.proxyNotice && (
                    <small
                      className={`settings-proxy-notice ${
                        app.proxyNotice.kind === "error" ? "is-error" : "is-saved"
                      }`}
                    >
                      {app.proxyNotice.text}
                    </small>
                  )}
                </div>
              </div>
            </section>
          )}
            </section>
          </SidebarInset>
        </SidebarProvider>
      </div>
    </main>
  );
}
