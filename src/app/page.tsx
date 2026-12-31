"use client";

import {
  ArrowRight,
  Clock3,
  Download,
  Film,
  FolderOpen,
  Globe,
  HardDrive,
  ListVideo,
  MapPin,
  Music2,
  Settings2,
  Timer,
} from "lucide-react";
import { ForestNav } from "@/src/components/forest-nav";
import { DownloadSelector } from "@/src/components/download-selector";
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
import { estimateDownload, formatDurationClock, formatDurationHuman } from "@/src/lib/media-stats";

export default function Home() {
  const app = useDownloader();
  if (app.initializing) return <StartupScreen />;

  const queueProps = {
    jobs: app.jobs,
    desktop: app.desktop,
    onPause: app.pauseJob,
    onResume: app.resumeJob,
    onCancel: app.cancelJob,
    onRemove: app.removeJob,
    setupNeeded: app.missingTools,
    onSetup: app.setupTools,
    settingUp: app.settingUp,
  };

  const showHomeQueue = app.jobs.length > 0 || app.missingTools;
  const focusedHome = app.activeView === "home" && !showHomeQueue;

  return (
    <main className="forest-shell" data-theme="forest-premium">
      <div className="forest-wallpaper" aria-hidden="true" />
      <div className="desktop-frame">
        <SidebarProvider>
          <ForestNav
            activeView={app.activeView}
            onSelect={app.setActiveView}
            activeCount={app.activeCount}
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
                  const isAudioOnly = app.kind === "audio";
                  const durationText =
                    estimate.totalDuration > 0
                      ? isPlaylist
                        ? formatDurationHuman(estimate.totalDuration)
                        : formatDurationClock(estimate.totalDuration)
                      : "—";

                  return (
                  <div className="linked-content reveal-step">
                    <MediaPreviewCard media={app.media} />

                    <Card className="p-3.5">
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

                      <div
                        className="mt-3 grid grid-cols-4 gap-1.5 rounded-xl border border-border/50 bg-black/20 p-2 max-sm:grid-cols-2"
                        aria-label="Download summary"
                      >
                        <div className="flex flex-col gap-0.5 rounded-lg bg-white/[0.025] px-2.5 py-1.5">
                          <span className="inline-flex items-center gap-1 text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                            {isPlaylist ? (
                              <ListVideo size={11} className="text-primary/80" />
                            ) : isAudioOnly ? (
                              <Music2 size={11} className="text-primary/80" />
                            ) : (
                              <Film size={11} className="text-primary/80" />
                            )}
                            {isPlaylist ? "Videos" : "Item"}
                          </span>
                          <strong className="truncate text-xs font-semibold tabular-nums text-foreground">
                            {isPlaylist
                              ? `${estimate.itemCount} ${estimate.itemCount === 1 ? "video" : "videos"}`
                              : isAudioOnly
                                ? "1 audio"
                                : "1 video"}
                          </strong>
                        </div>

                        <div className="flex flex-col gap-0.5 rounded-lg bg-white/[0.025] px-2.5 py-1.5">
                          <span className="inline-flex items-center gap-1 text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                            <Clock3 size={11} className="text-primary/80" />
                            Length
                          </span>
                          <strong className="truncate text-xs font-semibold tabular-nums text-foreground">
                            {durationText}
                          </strong>
                        </div>

                        <div className="flex flex-col gap-0.5 rounded-lg bg-white/[0.025] px-2.5 py-1.5">
                          <span className="inline-flex items-center gap-1 text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                            <HardDrive size={11} className="text-primary/80" />
                            Est. size
                          </span>
                          <strong className="truncate text-xs font-semibold tabular-nums text-foreground">
                            {estimate.sizeLabel}
                          </strong>
                        </div>

                        <div
                          className="flex flex-col gap-0.5 rounded-lg bg-white/[0.025] px-2.5 py-1.5"
                          title="Estimated at ~20 Mbps. Live speed and ETA are shown once the download starts."
                        >
                          <span className="inline-flex items-center gap-1 text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                            <Timer size={11} className="text-primary/80" />
                            Est. time
                          </span>
                          <strong className="truncate text-xs font-semibold tabular-nums text-foreground">
                            {estimate.etaLabel}
                          </strong>
                        </div>
                      </div>

                      <section className="mt-3 flex flex-col gap-2 border-t border-border/60 pt-3">
                        <button
                          className="summary-location"
                          type="button"
                          onClick={app.pickFolder}
                        >
                          <MapPin size={15} />
                          <span>Save to</span>
                          <strong>{app.folder || "Choose a folder"}</strong>
                        </button>
                        <Button
                          size="lg"
                          className="h-10.5 w-full justify-between text-sm font-semibold shadow-[0_11px_30px_rgba(61,48,21,0.24)]"
                          type="button"
                          onClick={() => app.start()}
                          disabled={!app.canDownload}
                        >
                          <span className="inline-flex items-center gap-2">
                            <Download size={17} />
                            {isPlaylist
                              ? `Download ${estimate.itemCount} ${estimate.itemCount === 1 ? "video" : "videos"}`
                              : "Download"}
                          </span>
                          <span className="inline-flex items-center gap-2">
                            {estimate.bytes > 0 && (
                              <span className="text-xs font-medium opacity-80 tabular-nums">
                                {estimate.sizeLabel}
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
                <QueuePanel {...queueProps} />
              </div>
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
                    <strong>Download engine</strong>
                    <small>{app.missingTools ? "Setup needed" : "Ready and private"}</small>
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
