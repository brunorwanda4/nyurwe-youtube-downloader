"use client";

import Image from "next/image";
import { FolderOpen, ListVideo, Trash2 } from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useState } from "react";
import { PlaylistRecord } from "@/src/lib/types";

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
  const [pendingDelete, setPendingDelete] = useState<PlaylistRecord | null>(null);
  const [deleting, setDeleting] = useState(false);

  async function confirmDelete() {
    if (!pendingDelete) return;
    setDeleting(true);
    try {
      await onDelete(pendingDelete);
      setPendingDelete(null);
    } finally {
      setDeleting(false);
    }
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

  return (
    <>
      <div className="playlist-library">
        {playlists.map((playlist) => (
          <article className="card glass-panel playlist-card" key={playlist.id}>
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
              <div className="card-actions">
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
