"use client";

import Image from "next/image";
import {
  ArrowRight,
  Check,
  Clapperboard,
  Clipboard,
  Clock3,
  Download,
  FolderOpen,
  Link2,
  LoaderCircle,
  MapPin,
  RefreshCcw,
  Settings2,
  Sparkles,
} from "lucide-react";
import { ForestNav } from "@/src/components/forest-nav";
import { DownloadSelector } from "@/src/components/download-selector";
import { QueuePanel } from "@/src/components/queue-panel";
import { PlaylistLibrary } from "@/src/components/playlist-library";
import { StartupScreen } from "@/src/components/startup-screen";
import { useDownloader } from "@/src/hooks/use-downloader";

function durationLabel(seconds: number) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = seconds % 60;
  return [hours, minutes, rest]
    .filter((_, index) => index > 0 || hours > 0)
    .map((value) => String(value).padStart(2, "0"))
    .join(":");
}

export default function Home() {
  const app = useDownloader();
  if (app.initializing) return <StartupScreen />;

  const queueProps = {
    jobs: app.jobs,
    desktop: app.desktop,
    onCancel: app.cancelJob,
    onRemove: app.removeJob,
    setupNeeded: app.missingTools,
    onSetup: app.setupTools,
    settingUp: app.settingUp,
  };

  return (
    <main className="forest-shell" data-theme="forest-premium">
      <div className="forest-wallpaper" aria-hidden="true" />
      <div className="desktop-frame">
        <ForestNav activeView={app.activeView} onSelect={app.setActiveView} />
        <section className="app-stage">
          {app.activeView === "home" ? (
            <>
              <div className="main-column">
                <header className="hero-copy">
                  <h1>What would you like to save?</h1>
                </header>

                <section className="url-section" aria-label="YouTube link">
                  <div className={`input input-lg url-composer ${app.media ? "has-media" : ""}`}>
                    <Link2 size={21} />
                    <input
                      type="url"
                      inputMode="url"
                      placeholder="Paste a YouTube link"
                      value={app.url}
                      onChange={(event) => app.setUrl(event.target.value)}
                      aria-label="YouTube link"
                    />
                    <button className="btn paste-button" type="button" onClick={app.pasteUrl}>
                      <Clipboard size={17} />
                      Paste
                    </button>
                  </div>
                  {app.inspecting && (
                    <div className="link-feedback">
                      <LoaderCircle className="spin" size={15} />
                      Reading video details…
                    </div>
                  )}
                  {app.error && (
                    <div className="link-feedback error" role="alert">
                      {app.error}
                    </div>
                  )}
                </section>

                {app.media ? (
                  <div className="linked-content reveal-step">
                    <article className="glass-panel media-preview">
                      <div className="media-image">
                        {app.media.thumbnail ? (
                          <Image
                            src={app.media.thumbnail}
                            width={224}
                            height={126}
                            alt="Video thumbnail"
                            unoptimized
                          />
                        ) : (
                          <span className="media-image-empty">
                            <Clapperboard size={28} />
                          </span>
                        )}
                        <span className="badge duration-badge">
                          <Clock3 size={12} />
                          {durationLabel(app.media.duration)}
                        </span>
                      </div>
                      <div className="media-details">
                        <span className="eyebrow">Link ready</span>
                        <h2>{app.media.title}</h2>
                        <p>{app.media.channel}</p>
                        <div>
                          <span className="badge badge-soft">
                            <Check size={12} />
                            YouTube
                          </span>
                          {/*<button
                            className="btn btn-ghost btn-sm"
                            type="button"
                            onClick={() => app.setUrl("")}
                          >
                            <RefreshCcw size={14} />
                            Change link
                          </button>*/}
                        </div>
                      </div>
                    </article>

                    <div className="glass-panel selection-panel">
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
                      />
                      <section className="download-summary">
                        <div className="summary-heading">
                          <span className="step-number">{app.kind === "playlist" ? "4" : "3"}</span>
                          <div>
                            <h2>Ready when you are</h2>
                          </div>
                        </div>
                        <div className="summary-grid">
                          <div>
                            <span>Type</span>
                            <strong>{app.kind[0].toUpperCase() + app.kind.slice(1)}</strong>
                          </div>
                          <div>
                            <span>Quality & format</span>
                            <strong>{app.selectedOption.label}</strong>
                          </div>
                          <div>
                            <span>Estimated size</span>
                            <strong>{app.selectedOption.size}</strong>
                          </div>
                          <button
                            className="summary-location"
                            type="button"
                            onClick={app.pickFolder}
                          >
                            <MapPin size={16} />
                            <span>Save location</span>
                            <strong>{app.folder || "Choose a folder"}</strong>
                          </button>
                        </div>
                        <button
                          className="btn btn-primary btn-lg download-now"
                          type="button"
                          onClick={() => app.start()}
                          disabled={!app.canDownload}
                        >
                          <Download size={19} />
                          Download now
                          <ArrowRight size={18} />
                        </button>
                      </section>
                    </div>
                  </div>
                ) : (
                  <section className="glass-panel link-empty">
                    <span className="link-empty-icon">
                      <Link2 size={26} />
                    </span>
                    <h2>Your next download starts here</h2>
                    <p>
                      Paste a valid video or playlist link to reveal format and quality choices.
                    </p>
                  </section>
                )}
              </div>
              <div className="side-column">
                <QueuePanel {...queueProps} />
              </div>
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
                  <button
                    className="btn btn-sm"
                    type="button"
                    onClick={app.pickFolder}
                    disabled={!app.desktop}
                  >
                    Change
                  </button>
                </div>
                <div>
                  <span>
                    <Settings2 size={20} />
                  </span>
                  <p>
                    <strong>Download engine</strong>
                    <small>{app.missingTools ? "Setup needed" : "Ready and private"}</small>
                  </p>
                  <button
                    className="btn btn-sm"
                    type="button"
                    onClick={app.setupTools}
                    disabled={!app.desktop || app.settingUp}
                  >
                    {app.settingUp ? app.setupText || "Updating…" : "Update"}
                  </button>
                </div>
              </div>
            </section>
          )}
        </section>
      </div>
    </main>
  );
}
