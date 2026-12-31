//! Completion of a path that is being typed, as a shell does it on Tab.

use std::path::Path;

/// What Tab makes of a path typed so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// The text after Tab: as far as every match agrees.
    pub text: String,
    /// The names that match, sorted; folders end in `/`. One name means
    /// the path is complete up to there.
    pub matches: Vec<String>,
}

/// Completes the last part of `typed` with the names in its folder that
/// start with it. With `folders_only` files are left out. `None` when
/// nothing matches or the folder cannot be read.
pub fn complete(typed: &str, folders_only: bool) -> Option<Completion> {
    let (folder, start) = match typed.rfind('/') {
        Some(at) => typed.split_at(at.saturating_add(1)),
        None => ("", typed),
    };
    let listed = std::fs::read_dir(if folder.is_empty() {
        Path::new(".")
    } else {
        Path::new(folder)
    })
    .ok()?;
    let mut matches: Vec<String> = listed
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().to_str()?.to_string();
            // Follows links: a link to a folder is a folder to walk into.
            let is_folder = entry.path().is_dir();
            // Hidden names only when a dot was typed, as in a shell.
            let wanted = name.starts_with(start)
                && (start.starts_with('.') || !name.starts_with('.'))
                && (is_folder || !folders_only);
            wanted.then(|| if is_folder { format!("{name}/") } else { name })
        })
        .collect();
    matches.sort();
    let first = matches.first()?;
    // As far as all matches agree, cut at a character boundary.
    let mut common = first.len();
    for name in matches.iter().skip(1) {
        common = first
            .char_indices()
            .zip(name.chars())
            .find(|((_, a), b)| a != b)
            .map_or(common.min(name.len()), |((at, _), _)| common.min(at));
    }
    Some(Completion {
        text: format!("{folder}{}", first.get(..common).unwrap_or_default()),
        matches,
    })
}
