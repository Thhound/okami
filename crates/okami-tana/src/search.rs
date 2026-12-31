use super::*;

const SEARCH_PUBLISH_BATCH: usize = 256;

pub fn search_recursive_dir(
    root: &Path,
    query: &str,
    show_hidden: bool,
    mut publish: impl FnMut(Vec<VisibleRow>),
    stop: &AtomicBool,
) -> (Vec<VisibleRow>, usize) {
    let q = query.trim().to_lowercase();
    if q.is_empty() || !root.is_dir() {
        return (Vec::new(), 0);
    }
    let q_ascii = q.is_ascii();
    let mut results = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut skipped = 0usize;
    let mut sent = 0usize;
    let mut scanned = 0usize;
    let mut last = Instant::now();
    let mut seen = HashSet::new();

    while let Some(dir) = stack.pop() {
        if stop.load(AtomicOrdering::Relaxed) {
            break;
        }
        let Ok(meta) = fs::symlink_metadata(&dir) else {
            skipped += 1;
            continue;
        };
        if meta.is_symlink() && dir != root {
            continue;
        }
        if !seen.insert((meta.dev(), meta.ino())) {
            continue;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            skipped += 1;
            continue;
        };
        let is_root = dir == root;
        let rel_prefix = if is_root {
            None
        } else {
            dir.strip_prefix(root)
                .ok()
                .map(|r| r.to_string_lossy().into_owned())
        };
        let prefix_matches = rel_prefix
            .as_deref()
            .is_some_and(|pref| contains_ci(pref, &q, q_ascii));

        let mut subdirs = Vec::new();
        for item in rd {
            scanned += 1;
            if scanned & 63 == 0 && stop.load(AtomicOrdering::Relaxed) {
                return (Vec::new(), skipped);
            }
            let Ok(item) = item else {
                skipped += 1;
                continue;
            };
            let os_name = item.file_name();
            if !show_hidden && os_name.as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let Ok(kind) = item.file_type() else {
                skipped += 1;
                continue;
            };
            let is_dir = kind.is_dir();
            let fname = os_name.to_string_lossy();

            let matched = if prefix_matches || contains_ci(&fname, &q, q_ascii) {
                true
            } else if let Some(ref pref) = rel_prefix {
                // Only check cross-boundary match if query contains '/'
                q.contains('/') && {
                    let mut full = String::with_capacity(pref.len() + 1 + fname.len());
                    full.push_str(pref);
                    full.push('/');
                    full.push_str(&fname);
                    contains_ci(&full, &q, q_ascii)
                }
            } else {
                false
            };

            if matched || is_dir {
                let p = item.path();
                if matched {
                    if let Some(mut entry) = stat_entry(&p) {
                        if let Some(ref pref) = rel_prefix {
                            let mut rel = String::with_capacity(pref.len() + 1 + fname.len());
                            rel.push_str(pref);
                            rel.push('/');
                            rel.push_str(&fname);
                            entry.name = rel;
                        }
                        results.push(VisibleRow {
                            entry,
                            depth: 0,
                            is_expanded: false,
                            parent_dir: dir.clone(),
                        });
                    } else {
                        skipped += 1;
                    }
                    if results.len() - sent >= SEARCH_PUBLISH_BATCH
                        && last.elapsed() >= std::time::Duration::from_millis(100)
                    {
                        publish(results[sent..].to_vec());
                        sent = results.len();
                        last = Instant::now();
                    }
                }
                if is_dir {
                    subdirs.push(p);
                }
            }
        }
        for sd in subdirs.into_iter().rev() {
            stack.push(sd);
        }
    }
    if stop.load(AtomicOrdering::Relaxed) {
        return (Vec::new(), skipped);
    }
    results.sort_by(|a, b| {
        b.entry
            .is_dir
            .cmp(&a.entry.is_dir)
            .then_with(|| cmp_ci(&a.entry.name, &b.entry.name))
    });
    (results, skipped)
}
