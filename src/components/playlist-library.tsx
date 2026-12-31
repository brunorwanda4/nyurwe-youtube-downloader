"use client";

import Image from "next/image";
import { ArrowLeft, Clock3, Film, FolderOpen, HardDrive, ListVideo, Play, Trash2 } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import { formatBytes } from "@/src/lib/media-stats";
import { PlaylistFile, PlaylistRecord } from "@/src/lib/types";

function formatDownloadedAt(modifiedMs?: number): string {
  if (!modifiedMs) return "—";
  return new Date(modifiedMs).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

export function PlaylistLibrary({
  playlists,
  desktop,
  onDelete,
  onStart,
}: {
  playlists: PlaylistRecord[];
  desktop: boolean;
  onDelete: (playlist: PlaylistRecord) => Promise<void>;
  onStart: () => void;
}) {
  const [selectedPlaylist, setSelectedPlaylist] = useState<PlaylistRecord | null>(null);
  const [files, setFiles] = useState<PlaylistFile[]>([]);
  const [loadingFiles, setLoadingFiles] = useState(false);
  const [filesError, setFilesError] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<PlaylistRecord | null>(null);
  const [deleting, setDeleting] = useState(false);

  useEffect(() => {
    if (!selectedPlaylist) return;
    if (!desktop) {
      setFiles([]);
      setFilesError("Open the desktop app to browse downloaded playlist files.");
      return;
    }
    let active = true;
    setLoadingFiles(true);
    setFilesError(null);
    invoke<PlaylistFile[]>("list_playlist_files", { playlistPath: selectedPlaylist.path })
      .then((result) => {
        if (!active) return;
        setFiles(result);
      })
      .catch((reason) => {
        if (!active) return;
        setFiles([]);
        setFilesError(String(reason));
      })
      .finally(() => {
        if (active) setLoadingFiles(false);
      });
    return () => {
      active = false;
    };
  }, [selectedPlaylist, desktop]);

  async function confirmDelete() {
    if (!pendingDelete) return;
    setDeleting(true);
    try {
      await onDelete(pendingDelete);
      if (selectedPlaylist?.id === pendingDelete.id) {
        setSelectedPlaylist(null);
      }
      setPendingDelete(null);
    } finally {
      setDeleting(false);
    }
  }

  function openFile(filePath: string) {
    if (!desktop) return;
    invoke("open_playlist_file", { filePath }).catch((reason) => {
      setFilesError(String(reason));
    });
  }

  if (playlists.length === 0) {
    return (
      <div className="glass-panel utility-empty">
        <FolderOpen size={28} />
        <h2>No saved playlists yet</h2>
        <p>Downloaded playlists will appear here in their own folders.</p>
        <button className="btn btn-primary" type="button" onClick={onStart}>
          Start with a link
        </button>
      </div>
    );
  }

  if (selectedPlaylist) {
    const totalSize = files.reduce((sum, file) => sum + file.size, 0);
    return (
      <>
        <div className="glass-panel playlist-detail-panel">
          <div className="playlist-detail-header">
            <button
              className="btn btn-ghost btn-sm"
              type="button"
              onClick={() => setSelectedPlaylist(null)}
            >
              <ArrowLeft size={15} /> Playlists
            </button>
            <div className="playlist-detail-meta">
              <h2>{selectedPlaylist.title}</h2>
              <p>
                {selectedPlaylist.detail}
                {files.length > 0 && ` · ${files.length} ${files.length === 1 ? "file" : "files"}`}
                {totalSize > 0 && ` · ${formatBytes(totalSize)}`}
              </p>
            </div>
            <div className="playlist-detail-actions">
              <button
                className="btn btn-sm"
                type="button"
                disabled={!desktop}
                onClick={() => revealItemInDir(selectedPlaylist.path).catch(() => {})}
              >
                <FolderOpen size={15} /> Open folder
              </button>
              <button
                className="btn btn-error btn-soft btn-sm"
                type="button"
                onClick={() => setPendingDelete(selectedPlaylist)}
              >
                <Trash2 size={15} /> Delete
              </button>
            </div>
          </div>

          {loadingFiles ? (
            <div className="playlist-files-state">Loading downloaded videos…</div>
          ) : filesError ? (
            <div className="playlist-files-state is-error">{filesError}</div>
          ) : files.length === 0 ? (
            <div className="playlist-files-state">No downloaded files found in this folder.</div>
          ) : (
            <ul className="playlist-file-list">
              {files.map((file) => (
                <li className="playlist-file-row" key={file.path}>
                  <span className="playlist-file-icon" aria-hidden="true">
                    <Film size={17} />
                  </span>
                  <div className="playlist-file-info">
                    <strong title={file.name}>{file.name}</strong>
                    <div className="playlist-file-stats">
                      <span>
                        <Clock3 size={12} /> {formatDownloadedAt(file.modifiedMs)}
                      </span>
                      <span>
                        <HardDrive size={12} /> {formatBytes(file.size)}
                      </span>
                    </div>
                  </div>
                  <div className="playlist-file-actions">
                    <button
                      className="btn btn-primary btn-sm"
                      type="button"
                      disabled={!desktop}
                      onClick={() => openFile(file.path)}
                    >
                      <Play size={14} /> Open
                    </button>
                    <button
                      className="btn btn-ghost btn-sm"
                      type="button"
                      disabled={!desktop}
                      title="Show in folder"
                      aria-label={`Show ${file.name} in folder`}
                      onClick={() => revealItemInDir(file.path).catch(() => {})}
                    >
                      <FolderOpen size={14} />
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>

        {pendingDelete && (
          <dialog className="modal modal-open" open onClose={() => setPendingDelete(null)}>
            <div className="modal-box playlist-delete-modal">
              <h3>Delete this playlist?</h3>
              <p>
                “{pendingDelete.title}” and every downloaded file in its folder will be permanently
                deleted.
              </p>
              <div className="modal-action">
                <form method="dialog">
                  <button
                    className="btn"
                    type="button"
                    disabled={deleting}
                    onClick={() => setPendingDelete(null)}
                  >
                    Cancel
                  </button>
                </form>
                <button
                  className="btn btn-error"
                  type="button"
                  disabled={deleting}
                  onClick={confirmDelete}
                >
                  {deleting ? "Deleting…" : "Delete playlist"}
                </button>
              </div>
            </div>
            <form method="dialog" className="modal-backdrop" onSubmit={() => setPendingDelete(null)}>
              <button type="submit">Close</button>
            </form>
          </dialog>
        )}
      </>
    );
  }

  return (
    <>
      <div className="playlist-library">
        {playlists.map((playlist) => (
          <article
            className="card glass-panel playlist-card is-clickable"
            key={playlist.id}
            onClick={() => setSelectedPlaylist(playlist)}
            role="button"
            tabIndex={0}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                setSelectedPlaylist(playlist);
              }
            }}
          >
            <figure>
              {playlist.thumbnail ? (
                <Image src={playlist.thumbnail} width={240} height={135} alt="" unoptimized />
              ) : (
                <span className="playlist-placeholder">
                  <ListVideo size={28} />
                </span>
              )}
            </figure>
            <div className="card-body">
              <h2 className="card-title">{playlist.title}</h2>
              <p>{playlist.detail}</p>
              <small>{new Date(playlist.completedAt).toLocaleDateString()}</small>
              <div className="card-actions" onClick={(event) => event.stopPropagation()}>
                <button
                  className="btn btn-sm"
                  type="button"
                  disabled={!desktop}
                  onClick={() => revealItemInDir(playlist.path).catch(() => {})}
                >
                  <FolderOpen size={15} /> Open folder
                </button>
                <button
                  className="btn btn-error btn-soft btn-sm"
                  type="button"
                  onClick={() => setPendingDelete(playlist)}
                >
                  <Trash2 size={15} /> Delete
                </button>
              </div>
            </div>
          </article>
        ))}
      </div>

      {pendingDelete && (
        <dialog className="modal modal-open" open onClose={() => setPendingDelete(null)}>
          <div className="modal-box playlist-delete-modal">
            <h3>Delete this playlist?</h3>
            <p>
              “{pendingDelete.title}” and every downloaded file in its folder will be permanently
              deleted.
            </p>
            <div className="modal-action">
              <form method="dialog">
                <button
                  className="btn"
                  type="button"
                  disabled={deleting}
                  onClick={() => setPendingDelete(null)}
                >
                  Cancel
                </button>
              </form>
              <button
                className="btn btn-error"
                type="button"
                disabled={deleting}
                onClick={confirmDelete}
              >
                {deleting ? "Deleting…" : "Delete playlist"}
              </button>
            </div>
          </div>
          <form method="dialog" className="modal-backdrop" onSubmit={() => setPendingDelete(null)}>
            <button type="submit">Close</button>
          </form>
        </dialog>
      )}
    </>
  );
}
