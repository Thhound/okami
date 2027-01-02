use super::*;
impl TanaView {
    pub(super) fn refresh_pane(&mut self, pane_idx: usize, cx: &mut Context<Self>) {
        let show_hidden = self.config.show_hidden;
        let folders_first = self.config.folders_first;
        let extra_recent = self.extra_recent.clone();
        self.search_gen[pane_idx] = self.search_gen[pane_idx].wrapping_add(1);
        self.dir_size_gen[pane_idx] = self.dir_size_gen[pane_idx].wrapping_add(1);
        self.preview_gen = self.preview_gen.wrapping_add(1);
        self.cancel_search[pane_idx].store(true, std::sync::atomic::Ordering::Relaxed);
        self.cancel_search[pane_idx] = Arc::default();
        let stop = self.cancel_search[pane_idx].clone();
        let generation = self.search_gen[pane_idx];
        self.watches[pane_idx] = None;
        self.watch_problem[pane_idx] = None;
        self.loading_directory[pane_idx] = false;
        self.searching[pane_idx] = false;
        self.skipped[pane_idx] = 0;
        self.free_space[pane_idx] = None;
        let pane = &mut self.panes[pane_idx];
        pane.error_msg = None;
        match pane.location.clone() {
            PaneLocation::Dir(dir) => {
                let expanded = pane.expanded_dirs.clone();
                let sort = pane.sort_col;
                let desc = pane.sort_desc;
                let filter = pane.filter.clone();
                let local = !is_gvfs_path(&dir);
                let recursive = pane.filter_recursive && !filter.trim().is_empty() && local;

                self.loading_directory[pane_idx] = true;
                self.searching[pane_idx] = recursive;
                let sizes = if sort == SortColumn::Size {
                    self.dir_sizes.clone()
                } else {
                    HashMap::new()
                };
                if recursive || pane.rows.first().is_some_and(|r| r.parent_dir != dir) {
                    pane.rows.clear();
                    pane.clear_selection();
                }
                cx.spawn(async move |this, cx| {
                    if !filter.is_empty() {
                        cx.background_executor()
                            .timer(Duration::from_millis(85))
                            .await;
                    }
                    if stop.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    let (tx, rx) = std::sync::mpsc::channel::<Vec<VisibleRow>>();
                    let worker = cx.background_executor().spawn(async move {
                        let monitor = watch::Watch::new(&dir, expanded.iter());
                        let space = if local {
                            partition_free_space_for(&dir)
                        } else {
                            None
                        };
                        let mut skipped = 0;
                        let result = if recursive {
                            let (rows, errors) = search_recursive_dir(
                                &dir,
                                &filter,
                                show_hidden,
                                |batch| {
                                    let _ = tx.send(batch);
                                },
                                &stop,
                            );
                            skipped = errors;
                            Ok(rows)
                        } else {
                            build_tree_rows(
                                &dir,
                                &expanded,
                                show_hidden,
                                sort,
                                desc,
                                folders_first,
                                &filter,
                                &sizes,
                            )
                        };
                        (space, result, skipped, monitor)
                    });
                    if recursive {
                        loop {
                            cx.background_executor()
                                .timer(Duration::from_millis(55))
                                .await;
                            match rx.try_recv() {
                                Ok(batch) => {
                                    if !matches!(
                                        this.update(cx, |view, cx| {
                                            if view.search_gen[pane_idx] != generation {
                                                return false;
                                            }
                                            view.panes[pane_idx].rows.extend(batch);
                                            cx.notify();
                                            true
                                        }),
                                        Ok(true)
                                    ) {
                                        return;
                                    }
                                }
                                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                                Err(_) => {}
                            }
                        }
                    }
                    let (space, result, skipped, monitor) = worker.await;
                    let _ = this.update(cx, |view, cx| {
                        if view.search_gen[pane_idx] != generation {
                            return;
                        }
                        match monitor {
                            Ok(w) => {
                                view.watch_problem[pane_idx] = w.1;
                                view.watches[pane_idx] = Some(w);
                            }
                            Err(problem) => view.watch_problem[pane_idx] = Some(problem),
                        }
                        view.loading_directory[pane_idx] = false;
                        view.searching[pane_idx] = false;
                        view.skipped[pane_idx] = skipped;
                        view.free_space[pane_idx] = space;
                        let pane = &mut view.panes[pane_idx];
                        match result {
                            Ok(rows) => {
                                let cursor = pane
                                    .cursor_idx
                                    .and_then(|i| pane.rows.get(i))
                                    .map(|r| r.entry.path.clone());
                                pane.rows = rows;
                                let valid: HashSet<_> =
                                    pane.rows.iter().map(|r| &r.entry.path).collect();
                                pane.selected.retain(|p| valid.contains(p));
                                pane.cursor_idx = cursor
                                    .and_then(|path| {
                                        pane.rows.iter().position(|r| r.entry.path == path)
                                    })
                                    .or_else(|| {
                                        if recursive && !pane.rows.is_empty() {
                                            Some(0)
                                        } else {
                                            pane.cursor_idx.filter(|i| *i < pane.rows.len())
                                        }
                                    });
                                if let Some(target) = pane.reveal.take() {
                                    if let Some(i) = pane.rows.iter().position(|r| r.entry.path == target) {
                                        pane.clear_selection();
                                        pane.selected.insert(target);
                                        pane.cursor_idx = Some(i);
                                        pane.anchor_idx = Some(i);
                                        pane.scroll.scroll_to_item(i / view.grid_columns[pane_idx], ScrollStrategy::Nearest);
                                    }
                                }
                                if let InputMode::Rename {
                                    pane: target_pane,
                                    target,
                                    ..
                                } = &view.input_mode
                                {
                                    if *target_pane == pane_idx {
                                        if let Some(i) =
                                            pane.rows.iter().position(|r| r.entry.path == *target)
                                        {
                                            pane.cursor_idx = Some(i);
                                            pane.anchor_idx = Some(i);
                                            pane.scroll.scroll_to_item(i / view.grid_columns[pane_idx], ScrollStrategy::Nearest);
                                        }
                                    }
                                }
                                if local && !recursive {
                                    view.schedule_dir_sizes(pane_idx, cx);
                                }
                            }
                            Err(e) => {
                                okami_core::diagnostics::record(
                                    okami_core::diagnostics::Event::DirectoryRead,
                                    None,
                                );
                                pane.rows.clear();
                                pane.clear_selection();
                                pane.error_msg = Some(e);
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            PaneLocation::Trash => {
                let mut items = list_trash_entries();
                let q = pane.filter.trim().to_lowercase();
                if !q.is_empty() {
                    items.retain(|it| {
                        it.display_name.to_lowercase().contains(&q)
                            || it
                                .original_path
                                .to_string_lossy()
                                .to_lowercase()
                                .contains(&q)
                    });
                }
                pane.trash_rows = items;
                self.trash_items_count = trash_count();
            }
            PaneLocation::Recent => {
                let mut items = list_recent_entries(&extra_recent);
                let q = pane.filter.trim().to_lowercase();
                if !q.is_empty() {
                    items.retain(|it| {
                        it.name.to_lowercase().contains(&q)
                            || it.parent_display.to_lowercase().contains(&q)
                    });
                }
                pane.recent_rows = items;
            }
            PaneLocation::Devices => {}
        }
    }

    pub(super) fn schedule_dir_sizes(&mut self, pane_idx: usize, cx: &mut Context<Self>) {
        let missing: Vec<PathBuf> = self.panes[pane_idx]
            .rows
            .iter()
            .filter(|r| r.entry.is_dir && !self.dir_sizes.contains_key(&r.entry.path))
            .map(|r| r.entry.path.clone())
            .take(80)
            .collect();
        if missing.is_empty() {
            return;
        }
        self.dir_size_gen[pane_idx] = self.dir_size_gen[pane_idx].wrapping_add(1);
        let gen_id = self.dir_size_gen[pane_idx];

        cx.spawn(async move |this, cx| {
            for chunk in missing.chunks(4) {
                let batch = chunk.to_vec();
                let computed: Vec<(PathBuf, u64)> = cx
                    .background_executor()
                    .spawn(async move {
                        let mut out = Vec::new();
                        for p in batch {
                            if let Some(sz) = compute_dir_size_fast(&p, 30_000) {
                                out.push((p, sz));
                            }
                        }
                        out
                    })
                    .await;

                if computed.is_empty() {
                    continue;
                }
                let keep_going = this.update(cx, |view, cx| {
                    if view.dir_size_gen[pane_idx] != gen_id {
                        return false;
                    }
                    for (p, sz) in computed {
                        view.dir_sizes.insert(p, sz);
                    }
                    cx.notify();
                    true
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
            let _ = this.update(cx, |view, cx| {
                if view.dir_size_gen[pane_idx] == gen_id
                    && view.panes[pane_idx].sort_col == SortColumn::Size
                {
                    // One background re-sort, even when some sizes are unavailable.
                    let pane = &view.panes[pane_idx];
                    let PaneLocation::Dir(dir) = pane.location.clone() else {
                        return;
                    };
                    let expanded = pane.expanded_dirs.clone();
                    let desc = pane.sort_desc;
                    let query = pane.filter.clone();
                    let hidden = view.config.show_hidden;
                    let first = view.config.folders_first;
                    let sizes = view.dir_sizes.clone();
                    cx.spawn(async move |this, cx| {
                        let result = cx
                            .background_executor()
                            .spawn(async move {
                                build_tree_rows(
                                    &dir,
                                    &expanded,
                                    hidden,
                                    SortColumn::Size,
                                    desc,
                                    first,
                                    &query,
                                    &sizes,
                                )
                            })
                            .await;
                        if let Ok(rows) = result {
                            let _ = this.update(cx, |view, cx| {
                                if view.dir_size_gen[pane_idx] != gen_id {
                                    return;
                                }
                                let pane = &mut view.panes[pane_idx];
                                let path = pane
                                    .cursor_idx
                                    .and_then(|i| pane.rows.get(i))
                                    .map(|r| r.entry.path.clone());
                                pane.rows = rows;
                                pane.cursor_idx = path
                                    .and_then(|p| pane.rows.iter().position(|r| r.entry.path == p));
                                cx.notify();
                            });
                        }
                    })
                    .detach();
                }
            });
        })
        .detach();
    }

    pub(super) fn refresh_all_panes(&mut self, clear_dir_sizes: bool, cx: &mut Context<Self>) {
        if clear_dir_sizes {
            self.dir_sizes.clear();
        }
        self.refresh_pane(0, cx);
        if self.config.split_view {
            self.refresh_pane(1, cx);
        }
        self.trash_items_count = trash_count();
    }

    pub(super) fn navigate_pane(
        &mut self,
        pane_idx: usize,
        dest: PaneLocation,
        cx: &mut Context<Self>,
    ) {
        self.panes[pane_idx].zip_request = None;
        self.panes[pane_idx].reveal = None;
        self.panes[pane_idx].zip_view = None;
        self.hover_preview = None;
        if self.panes[pane_idx].location == dest {
            self.refresh_pane(pane_idx, cx);
            return;
        }
        let prev = self.panes[pane_idx].location.clone();
        self.panes[pane_idx].back_stack.push(prev);
        self.panes[pane_idx].forward_stack.clear();
        self.panes[pane_idx].location = dest;
        self.panes[pane_idx].expanded_dirs.clear();
        self.panes[pane_idx].filter.clear();
        self.panes[pane_idx].clear_selection();
        self.panes[pane_idx]
            .scroll
            .scroll_to_item(0, ScrollStrategy::Top);
        self.active_pane = pane_idx;
        self.context_menu = None;
        self.columns_menu_open = false;
        self.refresh_pane(pane_idx, cx);
    }

    pub(super) fn go_back(&mut self, pane_idx: usize, cx: &mut Context<Self>) {
        self.panes[pane_idx].zip_request = None;
        self.panes[pane_idx].reveal = None;
        if self.zip_up(pane_idx, cx) { return; }
        self.hover_preview = None;
        if let Some(prev) = self.panes[pane_idx].back_stack.pop() {
            let cur = self.panes[pane_idx].location.clone();
            self.panes[pane_idx].forward_stack.push(cur);
            self.panes[pane_idx].location = prev;
            self.panes[pane_idx].expanded_dirs.clear();
            self.panes[pane_idx].clear_selection();
            self.refresh_pane(pane_idx, cx);
        }
    }

    pub(super) fn go_forward(&mut self, pane_idx: usize, cx: &mut Context<Self>) {
        self.panes[pane_idx].zip_request = None;
        self.panes[pane_idx].reveal = None;
        if self.zip_up(pane_idx, cx) { return; }
        self.hover_preview = None;
        if let Some(next) = self.panes[pane_idx].forward_stack.pop() {
            let cur = self.panes[pane_idx].location.clone();
            self.panes[pane_idx].back_stack.push(cur);
            self.panes[pane_idx].location = next;
            self.panes[pane_idx].expanded_dirs.clear();
            self.panes[pane_idx].clear_selection();
            self.refresh_pane(pane_idx, cx);
        }
    }

    pub(super) fn go_up(&mut self, pane_idx: usize, cx: &mut Context<Self>) {
        self.panes[pane_idx].zip_request = None;
        self.panes[pane_idx].reveal = None;
        if self.zip_up(pane_idx, cx) { return; }
        let Some(cur) = self.panes[pane_idx].current_dir().cloned() else {
            return;
        };
        // Stop cleanly at GVFS SFTP mount root so "Up" doesn't escape into /run/user/1000/gvfs
        if let Some((_lbl, mount_root, sub)) =
            parse_gvfs_sftp_path(&cur, &self.config.ssh_bookmarks)
        {
            if sub.as_os_str().is_empty() {
                return;
            }
            if let Some(parent) = cur.parent() {
                let target = if parent.starts_with(&mount_root) {
                    parent.to_path_buf()
                } else {
                    mount_root
                };
                self.navigate_pane(pane_idx, PaneLocation::Dir(target), cx);
            }
            return;
        }
        if let Some(parent) = cur.parent() {
            let target = parent.to_path_buf();
            if target != cur {
                self.navigate_pane(pane_idx, PaneLocation::Dir(target), cx);
            }
        }
    }

    pub(super) fn toggle_expand_dir(
        &mut self,
        pane_idx: usize,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let pane = &mut self.panes[pane_idx];
        if pane.expanded_dirs.contains(&path) {
            pane.expanded_dirs
                .retain(|p| p != &path && !p.starts_with(&path));
        } else {
            pane.expanded_dirs.insert(path);
        }
        self.refresh_pane(pane_idx, cx);
    }
}
