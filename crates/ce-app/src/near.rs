//! Finds what belongs to the game but lies outside the folder of the game files: people copy
//! things to other machines in more ways than one.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// How far down to look, and at how many files and folders at most.
const DEEP: usize = 4;
const MOST: usize = 5000;

/// Folders to look in, best first: around the game files, then around this program.
pub fn folders(data: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    let real = data.canonicalize().ok();
    let program = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_owned));
    let around = |p: PathBuf| [Some(p.clone()), p.parent().map(Path::to_owned), p.parent().and_then(Path::parent).map(Path::to_owned)];
    let given = std::path::absolute(data).ok();
    for folder in [given, real].into_iter().flatten().flat_map(around).flatten().chain(std::env::current_dir().ok()).chain(program) {
        // Not a whole disk.
        if folder.parent().is_some() && folder.is_dir() && !all.contains(&folder) {
            all.push(folder);
        }
    }
    all
}

/// Files under these folders that pass, the nearest first.
pub fn files(folders: &[PathBuf], pass: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for folder in folders {
        let (mut seen, mut open) = (0, VecDeque::from([(folder.clone(), 0)]));
        while let Some((dir, depth)) = open.pop_front() {
            let mut all: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
            all.sort_by_key(|e| e.file_name());
            for entry in all {
                seen += 1;
                let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
                if path.is_dir() {
                    // What was built, hidden or thrown away is not meant.
                    if depth + 1 < DEEP && !name.starts_with(['.', '_']) && name != "target" {
                        open.push_back((path, depth + 1));
                    }
                } else if pass(&name) && !found.contains(&path) {
                    found.push(path);
                }
            }
            if seen > MOST {
                break;
            }
        }
        if !found.is_empty() {
            break;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_are_found_wherever_they_were_put() {
        let top = std::env::temp_dir().join(format!("ce-near-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        let put = |at: &str| {
            let path = top.join(at);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
        };
        let find = |data: &str, name: &str| {
            let around: Vec<PathBuf> = folders(&top.join(data)).into_iter().filter(|f| f.starts_with(&top)).collect();
            files(&around, |n| n.eq_ignore_ascii_case(name)).first().map(|p| p.strip_prefix(&top).unwrap().to_string_lossy().replace('\\', "/"))
        };
        // Beside the game files, which are where they should be or one folder further down.
        put("a/Game/x.bin");
        put("a/Screens/2-blank/One.png");
        assert_eq!(find("a/Game", "one.png").as_deref(), Some("a/Screens/2-blank/One.png"));
        put("b/More/Game/x.bin");
        put("b/Screens/One.png");
        assert_eq!(find("b/More/Game", "One.png").as_deref(), Some("b/Screens/One.png"));
        // In with the game files.
        put("c/Game/One.png");
        assert_eq!(find("c/Game", "One.png").as_deref(), Some("c/Game/One.png"));
        // Thrown away, or not there.
        put("d/e/Game/x.bin");
        put("d/e/_to_delete/One.png");
        let only = |data: &str| files(&[top.join(data)], |n| n == "One.png");
        assert!(only("d").is_empty() && only("nowhere").is_empty());
        std::fs::remove_dir_all(&top).unwrap();
    }
}
