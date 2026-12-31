use std::collections::HashSet;

use crate::models::PlaylistTrack;

fn normalize_title(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Merges `incoming` tracks into `existing`, skipping duplicates matched by video ID
/// or normalized title.
pub fn deduplicate_tracks(
    existing: &[PlaylistTrack],
    incoming: &[PlaylistTrack],
) -> (Vec<PlaylistTrack>, usize, usize) {
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_titles: HashSet<String> = HashSet::new();

    for t in existing {
        if !t.id.trim().is_empty() {
            seen_ids.insert(t.id.trim().to_string());
        }
        seen_titles.insert(normalize_title(&t.title));
    }

    let mut merged = existing.to_vec();
    let mut added = 0_usize;
    let mut skipped = 0_usize;

    for t in incoming {
        let id_key = t.id.trim();
        let title_key = normalize_title(&t.title);
        if (!id_key.is_empty() && seen_ids.contains(id_key)) || seen_titles.contains(&title_key) {
            skipped += 1;
            continue;
        }
        if !id_key.is_empty() {
            seen_ids.insert(id_key.to_string());
        }
        seen_titles.insert(title_key);
        merged.push(t.clone());
        added += 1;
    }

    (merged, added, skipped)
}
