#[path = "zip_ui.rs"]
mod zip_ui;
use zip_ui::{ArchiveDonePopup, ZipPaneState};
#[path = "navigation.rs"]
mod navigation;
#[path = "ui_menus.rs"]
mod ui_menus;
#[path = "ui_modals.rs"]
mod ui_modals;
#[path = "ui_views.rs"]
mod ui_views;

use crate::{batch_rename, config, devices, disk_tools, fs_ops, text_input, watch};

use std::collections::{HashMap, HashSet};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, ElementId, ExternalDragPayload, ExternalPaths, FileDragPaths,
    FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, NavigationDirection, ObjectFit, Pixels, Point, Render, ScrollHandle,
    ScrollStrategy, UniformListScrollHandle, Window, WindowBounds, WindowDecorations,
    WindowOptions, div, img, prelude::*, px, relative, size, uniform_list,
};
use gpui_platform::application;
use okami_theme::AppId;
use okami_ui::{app_brand_badge, ardia_card};

use config::{
    AppConfig, ColumnKind, SidebarFavorite, SshBookmark, default_sidebar_favorites,
    icon_for_favorite_path,
};
use devices::{
    DiskHardware, PartitionInfo, StorageSnapshot, eject_block_device, is_gvfs_path,
    RemoteKind, detect_remote_context, mount_block_device, mount_ssh_bookmark,
    parse_gvfs_sftp_path, scan_storage, storage_fingerprint, unmount_block_device,
    unmount_ssh_bookmark,
};
use disk_tools::{
    FormatFs, ToolReport, run_format_partition, run_fsck_check, run_fstrim, run_smart_health,
    run_smart_short_test, run_speed_benchmark,
};
use fs_ops::{
    ArchiveFormat, DesktopAppChoice, FileProperties, PartialError, QuickLookKind,
    QuickLookPreview, RecentEntry, SortColumn, TransferProgress, TrashEntry, UndoOp, UndoOutcome,
    VisibleRow,
    archive_stem, build_quick_look, build_tree_rows, clear_recent_xbel, cmd_exists, compress_paths,
    compute_dir_size_fast, compute_file_hashes, copy_paths_tracked, copy_text_to_clipboard,
    copy_uris_to_clipboard, create_empty_file, create_folder_immediate, create_symlink_for,
    delete_from_trash, delete_permanently, duplicate_paths, empty_trash, execute_undo_op,
    extract_archive, extract_deb_or_rpm, find_apps_for_file, format_eta, format_permissions,
    format_size, format_timestamp, inspect_file_properties, install_arch_pkg_in_terminal,
    is_arch_pkg, is_archive_file, is_deb_or_rpm, is_disk_image, is_executable_file,
    is_previewable_image, is_script_or_appimage, is_windows_exec, launch_desktop_app,
    list_recent_entries, list_trash_entries, mount_disk_image_loop, move_paths_tracked,
    move_to_trash_tracked, now_unix_secs, open_in_miru_annotate, open_ssh_in_terminal,
    open_terminal_in,
    open_with_default_app, partition_free_space_for, read_image_dimensions, rename_item,
    restore_from_trash, run_executable_direct, run_executable_in_terminal, run_with_wine,
    same_filesystem, search_recursive_dir, set_default_desktop_app, set_desktop_wallpaper,
    set_executable_bit, shorten_home, trash_count,
};
use batch_rename::{
    BatchRenameForm, BatchRenameMode, execute_batch_rename, is_same_dir_rename_batch,
    undo_batch_rename,
};
use crate::theme::Palette;

#[derive(Clone, Debug, PartialEq, Eq)]
enum PaneLocation {
    Dir(PathBuf),
    Devices,
    Trash,
    Recent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClipOp {
    Copy,
    Cut,
}

#[derive(Clone, Debug)]
struct FileClipboard {
    op: ClipOp,
    paths: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
struct DraggedFiles {
    paths: Vec<PathBuf>,
    label: String,
}

struct DragGhost {
    drag: DraggedFiles,
    palette: Palette,
}

impl Render for DragGhost {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let mods = window.modifiers();
        let (badge, accent_mode) = if mods.shift {
            ("↪ MOVER", true)
        } else if mods.control {
            ("󰆏 COPIAR", false)
        } else {
            ("↕ SOLTAR (Shift=Mover · Ctrl=Copiar)", false)
        };

        div()
            .px(px(10.0))
            .py(px(6.0))
            .bg(if accent_mode { p.accent } else { p.surface })
            .text_color(if accent_mode { p.accent_fg } else { p.text })
            .border_1()
            .border_color(p.border)
            .rounded(px(p.radius))
            .font_family(p.font_family)
            .text_size(okami_ui::typeface::text_px(11.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .shadow_md()
            .child(div().font_weight(FontWeight::BOLD).child(badge))
            .child(
                div()
                    .text_color(if accent_mode { p.accent_fg } else { p.text_muted })
                    .child(self.drag.label.clone()),
            )
    }
}

#[derive(Clone, Debug)]
struct DraggedColumn {
    col: ColumnKind,
}

struct ColumnDragGhost {
    label: &'static str,
    palette: Palette,
}

impl Render for ColumnDragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        div()
            .px(px(9.0))
            .py(px(4.0))
            .bg(p.accent)
            .text_color(p.accent_fg)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.radius))
            .font_family(p.font_family)
            .text_size(okami_ui::typeface::text_px(10.0))
            .font_weight(FontWeight::BOLD)
            .shadow_md()
            .child(format!("↔ {}", self.label))
    }
}

#[derive(Clone, Debug)]
struct UndoBanner {
    label: String,
    started_at: Instant,
    duration_ms: u64,
    gen_id: u64,
}

impl UndoBanner {
    fn remaining_ratio(&self) -> f32 {
        let elapsed = self.started_at.elapsed().as_millis() as f32;
        (1.0 - elapsed / self.duration_ms as f32).clamp(0.0, 1.0)
    }

    fn remaining_secs(&self) -> f32 {
        let rem_ms = self
            .duration_ms
            .saturating_sub(self.started_at.elapsed().as_millis() as u64);
        rem_ms as f32 / 1000.0
    }
}

#[derive(Clone, Debug)]
struct ImagePreview {
    path: PathBuf,
    name: String,
    size_bytes: u64,
    dims: Option<(u32, u32)>,
}

#[derive(Clone, Debug)]
struct StatusToast {
    text: String,
    is_error: bool,
    created_at: Instant,
}

#[derive(Clone, Debug)]
struct SshForm {
    name: String,
    user: String,
    host: String,
    port: String,
    remote_path: String,
    active_field: usize,
}

impl SshForm {
    fn new() -> Self {
        Self {
            name: String::new(),
            user: std::env::var("USER").unwrap_or_else(|_| "root".into()),
            host: String::new(),
            port: "22".into(),
            remote_path: "/".into(),
            active_field: 0,
        }
    }

    fn active_mut(&mut self) -> &mut String {
        match self.active_field {
            0 => &mut self.name,
            1 => &mut self.user,
            2 => &mut self.host,
            3 => &mut self.port,
            _ => &mut self.remote_path,
        }
    }
}

#[derive(Clone, Debug)]
struct FormatForm {
    part: PartitionInfo,
    fs_kind: FormatFs,
    label: String,
    confirm: String,
    active_field: usize, // 0 = label, 1 = confirm
}

impl FormatForm {
    fn new(part: PartitionInfo) -> Self {
        let fs_kind = match part.fstype.as_str() {
            "exfat" => FormatFs::Exfat,
            "ext4" => FormatFs::Ext4,
            "ntfs" => FormatFs::Ntfs,
            _ => FormatFs::Fat32,
        };
        let label = part.label.clone();
        Self {
            part,
            fs_kind,
            label,
            confirm: String::new(),
            active_field: 0,
        }
    }

    fn active_mut(&mut self) -> &mut String {
        if self.active_field == 0 {
            &mut self.label
        } else {
            &mut self.confirm
        }
    }

    fn is_confirmed(&self) -> bool {
        self.confirm.trim() == self.part.name
    }
}

#[derive(Clone, Debug)]
enum DeviceMenuTarget {
    Disk(DiskHardware),
    Partition(PartitionInfo),
}

#[derive(Clone, Debug)]
struct DeviceToolsMenu {
    position: Point<Pixels>,
    target: DeviceMenuTarget,
}

#[derive(Clone, Debug)]
enum InputMode {
    None,
    Filter,
    PathEdit(String),
    Rename {
        pane: usize,
        target: PathBuf,
        text: String,
        cursor_pos: usize,
        replace_on_first_char: bool,
        just_created_folder: bool,
    },
    NewFile {
        pane: usize,
        dir: PathBuf,
        text: String,
    },
    ConfirmDelete {
        pane: usize,
        paths: Vec<PathBuf>,
        trash_names: Vec<String>,
        empty_all_trash: bool,
        allow_trash_choice: bool,
    },
    RenameFavorite {
        idx: usize,
        text: String,
    },
    AddSsh(SshForm),
    FormatPartition(FormatForm),
    BatchRename(BatchRenameForm),
}

enum TransferBatchResult {
    Moved(Result<Vec<(PathBuf, PathBuf)>, PartialError<(PathBuf, PathBuf)>>),
    Copied(Result<Vec<PathBuf>, PartialError<PathBuf>>),
}

#[derive(Clone, Debug)]
struct ContextMenu {
    pane: usize,
    position: Point<Pixels>,
    target_path: Option<PathBuf>,
    target_is_dir: bool,
    target_is_expanded: bool,
}

#[derive(Clone, Debug)]
enum SidebarContextTarget {
    Home,
    Favorite(usize),
    Trash,
    Recent,
    Device(PartitionInfo),
    Ssh(usize),
}

#[derive(Clone, Debug)]
struct SidebarContextMenu {
    position: Point<Pixels>,
    target: SidebarContextTarget,
}

struct OpenWithModal {
    path: PathBuf,
    mime: String,
    apps: Vec<DesktopAppChoice>,
    scroll: ScrollHandle,
}

struct PaneGroup {
    tabs: Vec<PaneState>,
    active_tab: usize,
}

impl PaneGroup {
    fn new(start_dir: PathBuf) -> Self {
        Self {
            tabs: vec![PaneState::new(start_dir)],
            active_tab: 0,
        }
    }

    fn active(&self) -> &PaneState {
        &self.tabs[self.active_tab.min(self.tabs.len().saturating_sub(1))]
    }

    fn active_mut(&mut self) -> &mut PaneState {
        let idx = self.active_tab.min(self.tabs.len().saturating_sub(1));
        &mut self.tabs[idx]
    }
}

struct TabbedPanes {
    groups: [PaneGroup; 2],
}

impl TabbedPanes {
    fn new(first: PathBuf, second: PathBuf) -> Self {
        Self {
            groups: [PaneGroup::new(first), PaneGroup::new(second)],
        }
    }

    fn tabs(&self, pane_idx: usize) -> &[PaneState] {
        &self.groups[pane_idx].tabs
    }

    fn active_tab_idx(&self, pane_idx: usize) -> usize {
        self.groups[pane_idx].active_tab
    }

    fn open_tab(&mut self, pane_idx: usize, loc: PaneLocation) -> usize {
        let start_dir = match &loc {
            PaneLocation::Dir(p) => p.clone(),
            _ => PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())),
        };
        let mut st = PaneState::new(start_dir);
        st.location = loc;
        let g = &mut self.groups[pane_idx];
        g.tabs.push(st);
        g.active_tab = g.tabs.len() - 1;
        g.active_tab
    }

    fn close_tab(&mut self, pane_idx: usize, tab_idx: usize) -> bool {
        let g = &mut self.groups[pane_idx];
        if g.tabs.len() <= 1 || tab_idx >= g.tabs.len() {
            return false;
        }
        g.tabs.remove(tab_idx);
        if g.active_tab >= g.tabs.len() {
            g.active_tab = g.tabs.len() - 1;
        } else if tab_idx < g.active_tab {
            g.active_tab -= 1;
        }
        true
    }

    fn switch_tab(&mut self, pane_idx: usize, tab_idx: usize) -> bool {
        let g = &mut self.groups[pane_idx];
        if tab_idx < g.tabs.len() && tab_idx != g.active_tab {
            g.active_tab = tab_idx;
            return true;
        }
        false
    }

    fn step_tab(&mut self, pane_idx: usize, delta: isize) -> bool {
        let g = &mut self.groups[pane_idx];
        if g.tabs.len() <= 1 {
            return false;
        }
        let next = (g.active_tab as isize + delta).rem_euclid(g.tabs.len() as isize) as usize;
        g.active_tab = next;
        true
    }
}

impl std::ops::Index<usize> for TabbedPanes {
    type Output = PaneState;
    fn index(&self, idx: usize) -> &Self::Output {
        self.groups[idx].active()
    }
}

impl std::ops::IndexMut<usize> for TabbedPanes {
    fn index_mut(&mut self, idx: usize) -> &mut Self::Output {
        self.groups[idx].active_mut()
    }
}

struct PaneState {
    zip_view: Option<ZipPaneState>,
    zip_request: Option<Arc<()>>,
    reveal: Option<PathBuf>,
    location: PaneLocation,
    back_stack: Vec<PaneLocation>,
    forward_stack: Vec<PaneLocation>,
    expanded_dirs: HashSet<PathBuf>,
    rows: Vec<VisibleRow>,
    trash_rows: Vec<TrashEntry>,
    recent_rows: Vec<RecentEntry>,
    error_msg: Option<String>,
    selected: HashSet<PathBuf>,
    selected_trash: HashSet<String>,
    cursor_idx: Option<usize>,
    anchor_idx: Option<usize>,
    sort_col: SortColumn,
    sort_desc: bool,
    filter: String,
    filter_recursive: bool,
    scroll: UniformListScrollHandle,
    devices_scroll: ScrollHandle,
    selected_disk: Option<String>,
}

impl PaneState {
    fn new(start_dir: PathBuf) -> Self {
        Self {
            zip_view: None,
            zip_request: None,
            reveal: None,
            location: PaneLocation::Dir(start_dir),
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            expanded_dirs: HashSet::new(),
            rows: Vec::new(),
            trash_rows: Vec::new(),
            recent_rows: Vec::new(),
            error_msg: None,
            selected: HashSet::new(),
            selected_trash: HashSet::new(),
            cursor_idx: None,
            anchor_idx: None,
            sort_col: SortColumn::Name,
            sort_desc: false,
            filter: String::new(),
            filter_recursive: false,
            scroll: UniformListScrollHandle::new(),
            devices_scroll: ScrollHandle::new(),
            selected_disk: None,
        }
    }

    fn current_dir(&self) -> Option<&PathBuf> {
        match &self.location {
            PaneLocation::Dir(p) => Some(p),
            _ => None,
        }
    }

    fn item_count(&self) -> usize {
        match &self.location {
            PaneLocation::Dir(_) => self.rows.len(),
            PaneLocation::Trash => self.trash_rows.len(),
            PaneLocation::Recent => self.recent_rows.len(),
            PaneLocation::Devices => 0,
        }
    }

    fn clear_selection(&mut self) {
        self.selected.clear();
        self.selected_trash.clear();
        self.cursor_idx = None;
        self.anchor_idx = None;
    }

    fn selected_paths_ordered(&self) -> Vec<PathBuf> {
        match &self.location {
            PaneLocation::Dir(_) => self
                .rows
                .iter()
                .filter(|r| self.selected.contains(&r.entry.path))
                .map(|r| r.entry.path.clone())
                .collect(),
            PaneLocation::Recent => self
                .recent_rows
                .iter()
                .filter(|r| self.selected.contains(&r.path))
                .map(|r| r.path.clone())
                .collect(),
            _ => Vec::new(),
        }
    }

    fn paste_target_dir(&self) -> Option<PathBuf> {
        if self.zip_view.is_some() { return None; }
        let PaneLocation::Dir(root) = &self.location else {
            return None;
        };
        if let Some(idx) = self.cursor_idx {
            if let Some(row) = self.rows.get(idx) {
                if row.entry.is_dir && row.is_expanded {
                    return Some(row.entry.path.clone());
                }
                if row.depth > 0 {
                    return Some(row.parent_dir.clone());
                }
            }
        }
        Some(root.clone())
    }
}

struct TanaView {
    focus_handle: FocusHandle,
    palette: Palette,
    theme_sig: u64,
    config: AppConfig,
    home_dir: String,

    panes: TabbedPanes,
    active_pane: usize,

    storage: StorageSnapshot,
    last_storage_fp: String,
    storage_scan_gen: u64,
    trash_items_count: usize,
    extra_recent: Vec<(PathBuf, i64)>,

    dir_sizes: HashMap<PathBuf, u64>,
    dir_size_gen: [u64; 2],
    watches: [Option<watch::Watch>;2],
    watch_problem: [Option<watch::Problem>;2],
    loading_directory: [bool; 2],
    searching: [bool;2],
    skipped: [usize;2],
    search_gen: [u64; 2],
    preview_gen: u64,
    free_space: [Option<(u64, u64)>; 2],
    cancel_search: [Arc<std::sync::atomic::AtomicBool>; 2],
    hover_preview: Option<ImagePreview>,
    grid: bool,
    grid_columns: [usize;2],
    preview_mode: bool,
    preview_target: Option<PathBuf>,
    quick_look: Option<QuickLookPreview>,
    quick_look_scroll: ScrollHandle,
    properties_modal: Option<FileProperties>,
    open_with_modal: Option<OpenWithModal>,

    clipboard: Option<FileClipboard>,
    undo_stack: Vec<UndoOp>,
    undo_banner: Option<UndoBanner>,
    undo_banner_gen: u64,
    active_transfer: Option<Arc<TransferProgress>>,
    input_mode: InputMode,
    columns_menu_open: bool,
    context_menu: Option<ContextMenu>,
    sidebar_menu: Option<SidebarContextMenu>,
    device_tools_menu: Option<DeviceToolsMenu>,
    tool_report: Option<ToolReport>,
    report_scroll: ScrollHandle,
    batch_rename_scroll: ScrollHandle,
    archive_popup: Option<ArchiveDonePopup>,
    toast: Option<StatusToast>,

    split_drag: Option<(f32,f32)>,
    resizing_sidebar: bool,
    resizing_col: Option<(ColumnKind, f32, f32, f32)>,
    sidebar_scroll: ScrollHandle,
    busy_label: Option<String>,
}

impl TanaView {
    fn new(
        start_path: PathBuf,
        start_devices: bool,
        config: AppConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        cx.observe_window_activation(window, |view,window,cx|{
            if window.is_window_active() && view.active_transfer.is_none() && view.busy_label.is_none(){
                for idx in 0..=usize::from(view.config.split_view){
                    if view.watch_problem[idx].is_some() && !view.searching[idx]{view.refresh_pane(idx,cx);}
                }
            }
        }).detach();
        let theme_sig = Palette::current_signature();
        let palette = Palette::current();
        let home_dir = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let ssh_init = config.ssh_bookmarks.clone();

        // The launch path was resolved before the window opened.
        let second_start = start_path.clone();

        let mut view = Self {
            focus_handle,
            palette,
            theme_sig,
            config,
            home_dir,
            panes: TabbedPanes::new(start_path, second_start),
            active_pane: 0,
            storage: StorageSnapshot::default(),
            last_storage_fp: String::new(),
            storage_scan_gen: 0,
            trash_items_count: 0,
            extra_recent: Vec::new(),
            dir_sizes: HashMap::new(),
            dir_size_gen: [0, 0],
            watches: Default::default(),
            watch_problem: Default::default(),
            loading_directory: [false; 2],
            searching:[false;2],
            skipped:[0;2],
            search_gen: [0, 0],
            preview_gen: 0,
            free_space: [None; 2],
            cancel_search: Default::default(),
            hover_preview: None,
            grid: false,
            grid_columns: [1;2],
            preview_mode: false,
            preview_target: None,
            quick_look: None,
            quick_look_scroll: ScrollHandle::new(),
            properties_modal: None,
            open_with_modal: None,
            clipboard: None,
            undo_stack: Vec::new(),
            undo_banner: None,
            undo_banner_gen: 0,
            active_transfer: None,
            input_mode: InputMode::None,
            columns_menu_open: false,
            context_menu: None,
            sidebar_menu: None,
            device_tools_menu: None,
            tool_report: None,
            report_scroll: ScrollHandle::new(),
            batch_rename_scroll: ScrollHandle::new(),
            archive_popup: None,
            toast: None,
            split_drag: None,
            resizing_sidebar: false,
            resizing_col: None,
            sidebar_scroll: ScrollHandle::new(),
            busy_label: None,
        };

        if start_devices {
            view.panes[0].location = PaneLocation::Devices;
        }
        view.refresh_pane(0, cx);
        if view.config.split_view {
            view.refresh_pane(1, cx);
        }

        cx.spawn(async move |this,cx|{
            loop {
                cx.background_executor().timer(Duration::from_millis(350)).await;
                if this.update(cx,|view,cx|{
                    let sig = Palette::current_signature();
                    if sig != view.theme_sig {
                        view.theme_sig = sig;
                        view.palette = Palette::current();
                        cx.notify();
                    }
                    if crate::config::save_failed(){
                        view.set_toast("Falha ao salvar configurações do Tana",true);
                        cx.notify();
                    }
                    if view.active_transfer.is_some() || view.busy_label.is_some(){return;}
                    for idx in 0..=usize::from(view.config.split_view) {
                        if !view.searching[idx] && view.watches[idx].as_mut().is_some_and(watch::Watch::changed){
                            view.dir_sizes.clear();
                            view.refresh_pane(idx,cx);
                        } else if let Some(issue)=view.watches[idx].as_ref().and_then(|w| w.1) && view.watch_problem[idx]!=Some(issue){
                            view.watch_problem[idx]=Some(issue);
                            cx.notify();
                        }
                    }
                }).is_err(){break;}
            }
        }).detach();

        // Load storage & trash asynchronously immediately after first frame so window maps fast!
        cx.spawn(async move |this, cx| {
            let (st, fp, tc) = cx
                .background_executor()
                .spawn(async move {
                    (
                        scan_storage(&ssh_init),
                        storage_fingerprint(),
                        trash_count(),
                    )
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.storage = st;
                v.last_storage_fp = fp;
                v.trash_items_count = tc;
                cx.notify();
            });
        })
        .detach();

        // Low-overhead background watcher: only forks lsblk if partitions/mounts changed or Devices view is open!
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(3500))
                    .await;

                let state = match this.update(cx, |view, _| {
                    let on_devices = matches!(view.panes[0].location, PaneLocation::Devices)
                        || (view.config.split_view
                            && matches!(view.panes[1].location, PaneLocation::Devices));
                    (
                        view.config.ssh_bookmarks.clone(),
                        view.last_storage_fp.clone(),
                        view.storage_scan_gen,
                        on_devices,
                    )
                }) {
                    Ok(s) => s,
                    Err(_) => break,
                };
                let (ssh_list, prev_fp, scan_gen, on_devices) = state;

                let (maybe_storage, new_fp, next_trash) = cx
                    .background_executor()
                    .spawn(async move {
                        let fp = storage_fingerprint();
                        let need_scan = fp != prev_fp || on_devices;
                        let storage = if need_scan {
                            Some(scan_storage(&ssh_list))
                        } else {
                            None
                        };
                        (storage, fp, trash_count())
                    })
                    .await;

                if this
                    .update(cx, |view, cx| {
                        let mut changed = false;
                        if view.storage_scan_gen == scan_gen {
                            if let Some(st) = maybe_storage {
                                view.storage = st;
                                changed = true;
                            }
                            view.last_storage_fp = new_fp;
                        }
                        if view.trash_items_count != next_trash {
                            view.trash_items_count = next_trash;
                            changed = true;
                        }
                        if let Some(t) = &view.toast {
                            if t.created_at.elapsed() > Duration::from_secs(4) {
                                view.toast = None;
                                changed = true;
                            }
                        }
                        if changed {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        view
    }

    fn set_toast(&mut self, text: impl Into<String>, is_error: bool) {
        self.toast = Some(StatusToast {
            text: text.into(),
            is_error,
            created_at: Instant::now(),
        });
    }

    fn refresh_storage_async(&mut self, cx: &mut Context<Self>) {
        self.storage_scan_gen = self.storage_scan_gen.wrapping_add(1);
        let scan_gen = self.storage_scan_gen;
        let ssh = self.config.ssh_bookmarks.clone();
        cx.spawn(async move |this, cx| {
            let (st, fp) = cx
                .background_executor()
                .spawn(async move { (scan_storage(&ssh), storage_fingerprint()) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.storage_scan_gen == scan_gen {
                    view.storage = st;
                    view.last_storage_fp = fp;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn format_pretty_path(&self, path: &Path) -> String {
        if let Some((label, _root, sub)) =
            parse_gvfs_sftp_path(path, &self.config.ssh_bookmarks)
        {
            let s = sub.to_string_lossy();
            if s.is_empty() {
                format!("󰣀 {label}:/")
            } else {
                format!("󰣀 {label}:/{s}")
            }
        } else {
            shorten_home(path, &self.home_dir)
        }
    }

    fn open_row_at(&mut self, pane_idx: usize, idx: usize, cx: &mut Context<Self>) {
        self.hover_preview = None;
        match self.panes[pane_idx].location.clone() {
            PaneLocation::Dir(_) => {
                let Some(row) = self.panes[pane_idx].rows.get(idx).cloned() else {
                    return;
                };
                if row.entry.is_dir {
                    self.navigate_pane(pane_idx, PaneLocation::Dir(row.entry.path), cx);
                } else {
                    self.open_zip_or_file(pane_idx, row.entry.path, cx);
                }
            }
            PaneLocation::Recent => {
                let Some(row) = self.panes[pane_idx].recent_rows.get(idx).cloned() else {
                    return;
                };
                if row.is_dir {
                    self.navigate_pane(pane_idx, PaneLocation::Dir(row.path), cx);
                } else {
                    self.open_zip_or_file(pane_idx, row.path, cx);
                }
            }
            PaneLocation::Trash => {
                self.set_toast(
                    "Use 'Restaurar' para tirar o item da Lixeira antes de abrir",
                    false,
                );
            }
            PaneLocation::Devices => {}
        }
    }

    fn open_file_and_record(&mut self, path: &Path) {
        match open_with_default_app(path) {
            Ok(()) => {
                self.extra_recent.retain(|(p, _)| p != path);
                self.extra_recent.push((path.to_path_buf(), now_unix_secs()));
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.set_toast(format!("Abrindo {name}"), false);
            }
            Err(e) => self.set_toast(e, true),
        }
    }

    fn select_row(
        &mut self,
        pane_idx: usize,
        idx: usize,
        ctrl: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        self.active_pane = pane_idx;
        let pane = &mut self.panes[pane_idx];
        match &pane.location {
            PaneLocation::Dir(_) => {
                let Some(path) = pane.rows.get(idx).map(|r| r.entry.path.clone()) else {
                    return;
                };
                if shift {
                    let anchor = pane.anchor_idx.unwrap_or(idx);
                    let (lo, hi) = if anchor <= idx {
                        (anchor, idx)
                    } else {
                        (idx, anchor)
                    };
                    if !ctrl {
                        pane.selected.clear();
                    }
                    for i in lo..=hi {
                        if let Some(r) = pane.rows.get(i) {
                            pane.selected.insert(r.entry.path.clone());
                        }
                    }
                    pane.cursor_idx = Some(idx);
                } else if ctrl {
                    if !pane.selected.remove(&path) {
                        pane.selected.insert(path);
                    }
                    pane.cursor_idx = Some(idx);
                    pane.anchor_idx = Some(idx);
                } else {
                    pane.selected.clear();
                    pane.selected.insert(path);
                    pane.cursor_idx = Some(idx);
                    pane.anchor_idx = Some(idx);
                }
            }
            PaneLocation::Trash => {
                let Some(tname) = pane.trash_rows.get(idx).map(|r| r.trash_name.clone()) else {
                    return;
                };
                if shift {
                    let anchor = pane.anchor_idx.unwrap_or(idx);
                    let (lo, hi) = if anchor <= idx {
                        (anchor, idx)
                    } else {
                        (idx, anchor)
                    };
                    if !ctrl {
                        pane.selected_trash.clear();
                    }
                    for i in lo..=hi {
                        if let Some(r) = pane.trash_rows.get(i) {
                            pane.selected_trash.insert(r.trash_name.clone());
                        }
                    }
                    pane.cursor_idx = Some(idx);
                } else if ctrl {
                    if !pane.selected_trash.remove(&tname) {
                        pane.selected_trash.insert(tname);
                    }
                    pane.cursor_idx = Some(idx);
                    pane.anchor_idx = Some(idx);
                } else {
                    pane.selected_trash.clear();
                    pane.selected_trash.insert(tname);
                    pane.cursor_idx = Some(idx);
                    pane.anchor_idx = Some(idx);
                }
            }
            PaneLocation::Recent => {
                let Some(path) = pane.recent_rows.get(idx).map(|r| r.path.clone()) else {
                    return;
                };
                if ctrl {
                    if !pane.selected.remove(&path) {
                        pane.selected.insert(path);
                    }
                } else {
                    pane.selected.clear();
                    pane.selected.insert(path);
                }
                pane.cursor_idx = Some(idx);
                pane.anchor_idx = Some(idx);
            }
            PaneLocation::Devices => {}
        }
        self.sync_preview_for_active_pane(cx);
    }

    fn select_all(&mut self, pane_idx: usize) {
        let pane = &mut self.panes[pane_idx];
        match &pane.location {
            PaneLocation::Dir(_) => {
                pane.selected = pane.rows.iter().map(|r| r.entry.path.clone()).collect();
            }
            PaneLocation::Trash => {
                pane.selected_trash = pane.trash_rows.iter().map(|r| r.trash_name.clone()).collect();
            }
            PaneLocation::Recent => {
                pane.selected = pane.recent_rows.iter().map(|r| r.path.clone()).collect();
            }
            PaneLocation::Devices => {}
        }
    }

    fn copy_or_cut_selected(&mut self, pane_idx: usize, op: ClipOp) {
        let paths = self.panes[pane_idx].selected_paths_ordered();
        if paths.is_empty() {
            return;
        }
        let n = paths.len();
        copy_uris_to_clipboard(&paths);
        self.clipboard = Some(FileClipboard { op, paths });
        let verb = if op == ClipOp::Copy {
            if n == 1 { "1 item copiado" } else { "itens copiados" }
        } else if n == 1 {
            "1 item recortado"
        } else {
            "itens recortados"
        };
        if n == 1 {
            self.set_toast(verb, false);
        } else {
            self.set_toast(format!("{n} {verb}"), false);
        }
    }

    fn start_transfer_ticker(&mut self, prog: Arc<TransferProgress>, cx: &mut Context<Self>) {
        self.active_transfer = Some(prog.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let keep = this.update(cx, |view, cx| {
                    let active = view
                        .active_transfer
                        .as_ref()
                        .is_some_and(|cur| Arc::ptr_eq(cur, &prog));
                    if active {
                        cx.notify();
                    }
                    active
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn paste_into(&mut self, dest_dir: PathBuf, cx: &mut Context<Self>) {
        let Some(clip) = self.clipboard.clone() else {
            self.set_toast("Área de transferência vazia", false);
            return;
        };
        if clip.paths.is_empty() {
            return;
        }
        let op = clip.op;
        let paths = clip.paths;
        let dest_name = self.format_pretty_path(&dest_dir);
        let verb_title = if op == ClipOp::Copy { "Copiando" } else { "Movendo" };
        let prog = TransferProgress::new(
            format!("{verb_title} {} item(ns) → {dest_name}", paths.len()),
            true,
        );
        self.start_transfer_ticker(prog.clone(), cx);

        cx.spawn(async move |this, cx| {
            let p_bg = prog.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    if op == ClipOp::Copy {
                        TransferBatchResult::Copied(copy_paths_tracked(&paths, &dest_dir, &p_bg))
                    } else {
                        TransferBatchResult::Moved(move_paths_tracked(&paths, &dest_dir, &p_bg))
                    }
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view
                    .active_transfer
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &prog))
                {
                    view.active_transfer = None;
                }
                match res {
                    TransferBatchResult::Copied(Ok(created_paths)) => {
                        let n = created_paths.len();
                        if !created_paths.is_empty() {
                            view.push_undo(UndoOp::Created(created_paths));
                        }
                        let verb = if n == 1 { "copiado" } else { "copiados" };
                        let msg = format!("✓ {n} {verb} para {dest_name}");
                        view.set_toast(msg.clone(), false);
                        if n > 0 {
                            view.trigger_undo_banner(msg, cx);
                        }
                        view.refresh_all_panes(true, cx);
                    }
                    TransferBatchResult::Copied(Err(err)) => {
                        let n = err.completed.len();
                        if n > 0 {
                            view.push_undo(UndoOp::Created(err.completed));
                            view.set_toast(
                                format!("Cópia parcial ({n} concluído(s)): {}", err.message),
                                true,
                            );
                        } else {
                            view.set_toast(err.message, true);
                        }
                        view.refresh_all_panes(true, cx);
                    }
                    TransferBatchResult::Moved(Ok(moved_pairs)) => {
                        let n = moved_pairs.len();
                        view.clipboard = None;
                        if !moved_pairs.is_empty() {
                            view.push_undo(UndoOp::Move(moved_pairs));
                        }
                        let verb = if n == 1 { "movido" } else { "movidos" };
                        let msg = format!("✓ {n} {verb} para {dest_name}");
                        view.set_toast(msg.clone(), false);
                        if n > 0 {
                            view.trigger_undo_banner(msg, cx);
                        }
                        view.refresh_all_panes(true, cx);
                    }
                    TransferBatchResult::Moved(Err(err)) => {
                        let n = err.completed.len();
                        if n > 0 {
                            let moved_srcs: HashSet<PathBuf> =
                                err.completed.iter().map(|(s, _)| s.clone()).collect();
                            if let Some(clip) = view.clipboard.as_mut() {
                                if clip.op == ClipOp::Cut {
                                    clip.paths.retain(|p| !moved_srcs.contains(p));
                                    if clip.paths.is_empty() {
                                        view.clipboard = None;
                                    }
                                }
                            }
                            view.push_undo(UndoOp::Move(err.completed));
                            view.set_toast(
                                format!("Movimentação parcial ({n} concluído(s)): {}", err.message),
                                true,
                            );
                        } else {
                            view.set_toast(err.message, true);
                        }
                        view.refresh_all_panes(true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn perform_drop(
        &mut self,
        drag: &DraggedFiles,
        dest_dir: PathBuf,
        force_move: bool,
        force_copy: bool,
        cx: &mut Context<Self>,
    ) {
        self.hover_preview = None;
        if drag.paths.is_empty() {
            return;
        }
        let should_move = if force_move {
            true
        } else if force_copy {
            false
        } else {
            drag.paths
                .first()
                .is_some_and(|p| same_filesystem(p, &dest_dir))
        };

        let paths = drag.paths.clone();
        let dest_label = self.format_pretty_path(&dest_dir);
        let verb_title = if should_move { "Movendo" } else { "Copiando" };
        let prog = TransferProgress::new(
            format!("{verb_title} {} item(ns) → {dest_label}", paths.len()),
            true,
        );
        self.start_transfer_ticker(prog.clone(), cx);

        cx.spawn(async move |this, cx| {
            let p_bg = prog.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    if should_move {
                        TransferBatchResult::Moved(move_paths_tracked(&paths, &dest_dir, &p_bg))
                    } else {
                        TransferBatchResult::Copied(copy_paths_tracked(&paths, &dest_dir, &p_bg))
                    }
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view
                    .active_transfer
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &prog))
                {
                    view.active_transfer = None;
                }
                match res {
                    TransferBatchResult::Moved(Ok(moved_pairs)) => {
                        let n = moved_pairs.len();
                        if n > 0 {
                            view.push_undo(UndoOp::Move(moved_pairs));
                            let verb = if n == 1 { "movido" } else { "movidos" };
                            let msg = format!("✓ {n} {verb} → {dest_label}");
                            view.set_toast(msg.clone(), false);
                            view.trigger_undo_banner(msg, cx);
                            view.refresh_all_panes(true, cx);
                        }
                    }
                    TransferBatchResult::Moved(Err(err)) => {
                        let n = err.completed.len();
                        if n > 0 {
                            view.push_undo(UndoOp::Move(err.completed));
                            view.set_toast(
                                format!("Movimentação parcial ({n} concluído(s)): {}", err.message),
                                true,
                            );
                        } else {
                            view.set_toast(err.message, true);
                        }
                        view.refresh_all_panes(true, cx);
                    }
                    TransferBatchResult::Copied(Ok(created_paths)) => {
                        let n = created_paths.len();
                        if n > 0 {
                            view.push_undo(UndoOp::Created(created_paths));
                            let verb = if n == 1 { "copiado" } else { "copiados" };
                            let msg = format!("✓ {n} {verb} → {dest_label}");
                            view.set_toast(msg.clone(), false);
                            view.trigger_undo_banner(msg, cx);
                            view.refresh_all_panes(true, cx);
                        }
                    }
                    TransferBatchResult::Copied(Err(err)) => {
                        let n = err.completed.len();
                        if n > 0 {
                            view.push_undo(UndoOp::Created(err.completed));
                            view.set_toast(
                                format!("Cópia parcial ({n} concluído(s)): {}", err.message),
                                true,
                            );
                        } else {
                            view.set_toast(err.message, true);
                        }
                        view.refresh_all_panes(true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_extract_archive(
        &mut self,
        archive: PathBuf,
        dest_dir: PathBuf,
        into_subfolder: bool,
        cx: &mut Context<Self>,
    ) {
        let name = archive
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let prog = TransferProgress::new(format!("Extraindo {name}..."), true);
        prog.set_current(&name);
        self.start_transfer_ticker(prog.clone(), cx);

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { extract_archive(&archive, &dest_dir, into_subfolder) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view
                    .active_transfer
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &prog))
                {
                    view.active_transfer = None;
                }
                match res {
                    Ok(target) => {
                        view.archive_done(target, true, cx);
                        view.refresh_all_panes(true, cx);
                    }
                    Err(e) => view.set_toast(e, true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_compress_selected(
        &mut self,
        pane_idx: usize,
        paths: Vec<PathBuf>,
        dest_dir: PathBuf,
        format: ArchiveFormat,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let ext_lbl = match format {
            ArchiveFormat::Zip => ".zip",
            ArchiveFormat::TarZst => ".tar.zst",
        };
        let prog = TransferProgress::new(
            format!("Compactando {} item(ns) em {ext_lbl}...", paths.len()),
            true,
        );
        self.start_transfer_ticker(prog.clone(), cx);

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { compress_paths(&paths, &dest_dir, format) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view
                    .active_transfer
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &prog))
                {
                    view.active_transfer = None;
                }
                match res {
                    Ok(out) => {
                        view.refresh_all_panes(true, cx);
                        if view.panes[pane_idx].zip_view.is_none() {
                            view.panes[pane_idx].selected.clear();
                            view.panes[pane_idx].selected.insert(out.clone());
                        }
                        view.archive_done(out, false, cx);
                    }
                    Err(e) => view.set_toast(e, true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn launch_disk_smart(&mut self, disk_dev: String, model: String, short_test: bool, cx: &mut Context<Self>) {
        let label = if short_test {
            format!("Iniciando auto-teste SMART em {model}...")
        } else {
            format!("Lendo saúde SMART de {model}...")
        };
        let prog = TransferProgress::new(label, true);
        self.start_transfer_ticker(prog.clone(), cx);

        cx.spawn(async move |this, cx| {
            let report = cx
                .background_executor()
                .spawn(async move {
                    if short_test {
                        run_smart_short_test(&disk_dev, &model)
                    } else {
                        run_smart_health(&disk_dev, &model)
                    }
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view
                    .active_transfer
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &prog))
                {
                    view.active_transfer = None;
                }
                view.tool_report = Some(report);
                cx.notify();
            });
        })
        .detach();
    }

    fn launch_speed_bench(&mut self, part: PartitionInfo, cx: &mut Context<Self>) {
        let prog = TransferProgress::new(
            format!("Testando velocidade de {}...", part.display_name()),
            true,
        );
        self.start_transfer_ticker(prog.clone(), cx);

        cx.spawn(async move |this, cx| {
            let report = cx
                .background_executor()
                .spawn(async move { run_speed_benchmark(&part) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view
                    .active_transfer
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &prog))
                {
                    view.active_transfer = None;
                }
                view.tool_report = Some(report);
                cx.notify();
            });
        })
        .detach();
    }

    fn launch_fsck_check(&mut self, part: PartitionInfo, cx: &mut Context<Self>) {
        let home = PathBuf::from(&self.home_dir);
        if part.can_unmount() {
            if let Some(mp) = &part.mountpoint {
                for idx in 0..2 {
                    if let Some(cur) = self.panes[idx].current_dir() {
                        if cur.starts_with(mp) {
                            self.navigate_pane(idx, PaneLocation::Dir(home.clone()), cx);
                        }
                    }
                }
            }
        }
        let prog = TransferProgress::new(
            format!("Verificando integridade de {}...", part.display_name()),
            true,
        );
        self.start_transfer_ticker(prog.clone(), cx);

        let ssh = self.config.ssh_bookmarks.clone();
        cx.spawn(async move |this, cx| {
            let (report, st, fp) = cx
                .background_executor()
                .spawn(async move {
                    let report = run_fsck_check(&part);
                    let st = scan_storage(&ssh);
                    let fp = storage_fingerprint();
                    (report, st, fp)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view
                    .active_transfer
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &prog))
                {
                    view.active_transfer = None;
                }
                view.storage_scan_gen = view.storage_scan_gen.wrapping_add(1);
                view.storage = st;
                view.last_storage_fp = fp;
                view.tool_report = Some(report);
                cx.notify();
            });
        })
        .detach();
    }

    fn launch_fstrim(&mut self, mountpoint: PathBuf, label: String, cx: &mut Context<Self>) {
        let prog = TransferProgress::new(format!("Executando TRIM em {label}..."), true);
        self.start_transfer_ticker(prog.clone(), cx);

        cx.spawn(async move |this, cx| {
            let report = cx
                .background_executor()
                .spawn(async move { run_fstrim(&mountpoint, &label) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view
                    .active_transfer
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &prog))
                {
                    view.active_transfer = None;
                }
                view.tool_report = Some(report);
                cx.notify();
            });
        })
        .detach();
    }

    fn launch_format_partition(&mut self, form: FormatForm, cx: &mut Context<Self>) {
        if !form.is_confirmed() {
            self.set_toast(
                format!("Digite '{}' para confirmar a formatação", form.part.name),
                true,
            );
            return;
        }
        let home = PathBuf::from(&self.home_dir);
        if let Some(mp) = &form.part.mountpoint {
            for idx in 0..2 {
                if let Some(cur) = self.panes[idx].current_dir() {
                    if cur.starts_with(mp) {
                        self.navigate_pane(idx, PaneLocation::Dir(home.clone()), cx);
                    }
                }
            }
        }
        self.input_mode = InputMode::None;
        let prog = TransferProgress::new(
            format!(
                "Formatando {} como {}...",
                form.part.dev_path,
                form.fs_kind.label()
            ),
            true,
        );
        self.start_transfer_ticker(prog.clone(), cx);

        let ssh = self.config.ssh_bookmarks.clone();
        cx.spawn(async move |this, cx| {
            let (report, st, fp) = cx
                .background_executor()
                .spawn(async move {
                    let report = run_format_partition(&form.part, form.fs_kind, &form.label);
                    let st = scan_storage(&ssh);
                    let fp = storage_fingerprint();
                    (report, st, fp)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view
                    .active_transfer
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &prog))
                {
                    view.active_transfer = None;
                }
                view.storage_scan_gen = view.storage_scan_gen.wrapping_add(1);
                view.storage = st;
                view.last_storage_fp = fp;
                view.tool_report = Some(report);
                cx.notify();
            });
        })
        .detach();
    }

    fn push_undo(&mut self, op: UndoOp) {
        self.undo_stack.push(op);
        if self.undo_stack.len() > 25 {
            self.undo_stack.remove(0);
        }
    }

    fn trigger_undo_banner(&mut self, label: impl Into<String>, cx: &mut Context<Self>) {
        self.undo_banner_gen = self.undo_banner_gen.wrapping_add(1);
        let my_gen = self.undo_banner_gen;
        let duration_ms = 6000u64;
        self.undo_banner = Some(UndoBanner {
            label: label.into(),
            started_at: Instant::now(),
            duration_ms,
            gen_id: my_gen,
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let keep = this.update(cx, |view, cx| {
                    if let Some(b) = &view.undo_banner {
                        if b.gen_id != my_gen {
                            return false;
                        }
                        if b.started_at.elapsed().as_millis() as u64 >= b.duration_ms {
                            view.undo_banner = None;
                            cx.notify();
                            return false;
                        }
                        cx.notify();
                        return true;
                    }
                    false
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn perform_undo(&mut self, cx: &mut Context<Self>) {
        if self.busy_label.is_some() || self.active_transfer.is_some() {
            return;
        }
        self.undo_banner = None;
        let Some(op) = self.undo_stack.pop() else {
            self.set_toast("Nada para desfazer", false);
            return;
        };
        self.busy_label = Some("Desfazendo…".into());
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    match op {
                        UndoOp::Move(pairs) if is_same_dir_rename_batch(&pairs) => {
                            match undo_batch_rename(&pairs) {
                                Ok(undone) => UndoOutcome {
                                    undone,
                                    remaining: None,
                                    error: None,
                                },
                                Err(e) => UndoOutcome {
                                    undone: 0,
                                    remaining: Some(UndoOp::Move(pairs)),
                                    error: Some(e),
                                },
                            }
                        }
                        other => execute_undo_op(other),
                    }
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                if let Some(pending) = outcome.remaining {
                    view.push_undo(pending);
                }
                view.refresh_all_panes(true, cx);
                match outcome.error {
                    None => view.set_toast(format!("↩ Desfeito · {} item(ns)", outcome.undone), false),
                    Some(e) if outcome.undone > 0 => view.set_toast(
                        format!(
                            "↩ Desfeito parcialmente ({} concluído(s), pendentes mantidos) · {e}",
                            outcome.undone
                        ),
                        true,
                    ),
                    Some(e) => view.set_toast(format!("Não foi possível concluir · {e}"), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_hover_dimensions(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(85))
                .await;
            if !matches!(
                this.update(cx, |v, _| v
                    .hover_preview
                    .as_ref()
                    .is_some_and(|p| p.path == path)),
                Ok(true)
            ) {
                return;
            }
            let (path, dims) = cx
                .background_executor()
                .spawn(async move {
                    let dims = read_image_dimensions(&path);
                    (path, dims)
                })
                .await;
            let _ = this.update(cx, |v, cx| {
                if let Some(p) = v.hover_preview.as_mut().filter(|p| p.path == path) {
                    p.dims = dims;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn selected_preview_target(&self, pane_idx: usize) -> Option<PathBuf> {
        let pane = &self.panes[pane_idx];
        match &pane.location {
            PaneLocation::Dir(_) => pane
                .cursor_idx
                .and_then(|i| pane.rows.get(i))
                .map(|r| r.entry.path.clone())
                .or_else(|| pane.selected_paths_ordered().into_iter().next()),
            PaneLocation::Recent => pane
                .cursor_idx
                .and_then(|i| pane.recent_rows.get(i))
                .map(|r| r.path.clone())
                .or_else(|| pane.selected_paths_ordered().into_iter().next()),
            _ => None,
        }
    }

    fn toggle_preview_mode(&mut self, cx: &mut Context<Self>) {
        if self.preview_mode {
            self.preview_mode = false;
            self.preview_target = None;
            self.quick_look = None;
            self.preview_gen = self.preview_gen.wrapping_add(1);
            cx.notify();
            return;
        }
        self.preview_mode = true;
        self.preview_target = None;
        self.hover_preview = None;
        self.sync_preview_for_active_pane(cx);
        cx.notify();
    }

    fn sync_preview_for_active_pane(&mut self, cx: &mut Context<Self>) {
        if !self.preview_mode {
            return;
        }
        let target = self.selected_preview_target(self.active_pane);
        if target == self.preview_target && (target.is_none() || self.quick_look.is_some()) {
            return;
        }
        self.preview_target = target.clone();
        self.preview_gen = self.preview_gen.wrapping_add(1);
        let generation = self.preview_gen;
        let Some(path) = target else {
            self.quick_look = None;
            cx.notify();
            return;
        };
        self.hover_preview = None;
        self.quick_look_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        cx.spawn(async move |this, cx| {
            let ql = cx
                .background_executor()
                .spawn(async move { build_quick_look(&path) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.preview_gen != generation || !view.preview_mode {
                    return;
                }
                view.quick_look = ql;
                cx.notify();
            });
        })
        .detach();
    }

    fn perform_trash_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        self.hover_preview = None;
        self.busy_label = Some("Movendo para Lixeira...".into());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { move_to_trash_tracked(&paths) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                match res {
                    Ok(trashed_names) => {
                        let n = trashed_names.len();
                        if !trashed_names.is_empty() {
                            view.push_undo(UndoOp::Trash(trashed_names));
                        }
                        let lbl = if n == 1 {
                            "󰩺 1 item movido para Lixeira".to_string()
                        } else {
                            format!("󰩺 {n} itens movidos para Lixeira")
                        };
                        view.set_toast(lbl.clone(), false);
                        if n > 0 {
                            view.trigger_undo_banner(lbl, cx);
                        }
                        view.refresh_all_panes(true, cx);
                    }
                    Err(err) => {
                        let n = err.completed.len();
                        if n > 0 {
                            view.push_undo(UndoOp::Trash(err.completed));
                            view.set_toast(
                                format!("Lixeira parcial ({n} movido(s)): {}", err.message),
                                true,
                            );
                            view.refresh_all_panes(true, cx);
                        } else {
                            view.set_toast(err.message, true);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_split_view(&mut self, cx: &mut Context<Self>) {
        self.config.split_view = !self.config.split_view;
        okami_core::diagnostics::record(okami_core::diagnostics::Event::SplitView,None);
        self.split_drag = None;
        self.hover_preview = None;
        if self.config.split_view {
            if self.panes[1].back_stack.is_empty() {
                self.panes[1].location = self.panes[0].location.clone();
                self.refresh_pane(1, cx);
            }
        } else {
            self.active_pane = 0;
        }
        self.config.save();
        self.sync_preview_for_active_pane(cx);
        cx.notify();
    }

    fn toggle_hidden(&mut self, cx: &mut Context<Self>) {
        self.config.show_hidden = !self.config.show_hidden;
        self.config.save();
        self.refresh_all_panes(false, cx);
        self.set_toast(
            if self.config.show_hidden {
                "Arquivos ocultos visíveis"
            } else {
                "Arquivos ocultos escondidos"
            },
            false,
        );
    }

    fn click_device_card(&mut self, part: PartitionInfo, cx: &mut Context<Self>) {
        if let Some(mp) = part.mountpoint {
            self.navigate_pane(self.active_pane, PaneLocation::Dir(mp), cx);
            cx.notify();
            return;
        }
        let dev = part.dev_path.clone();
        let label = part.display_name();
        let pane_idx = self.active_pane;
        self.busy_label = Some(format!("Montando {label}..."));
        cx.notify();

        let ssh = self.config.ssh_bookmarks.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    mount_block_device(&dev).map(|mp| (mp, scan_storage(&ssh), storage_fingerprint()))
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                match res {
                    Ok((mp, st, fp)) => {
                        view.storage_scan_gen = view.storage_scan_gen.wrapping_add(1);
                        view.storage = st;
                        view.last_storage_fp = fp;
                        view.navigate_pane(pane_idx, PaneLocation::Dir(mp), cx);
                        view.set_toast(format!("✓ {label} montado"), false);
                    }
                    Err(e) => view.set_toast(format!("Falha ao montar {label}: {e}"), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn unmount_or_eject_device(&mut self, part: PartitionInfo, eject: bool, cx: &mut Context<Self>) {
        let dev = part.dev_path.clone();
        let parent = part.parent_disk.clone();
        let mp_opt = part.mountpoint.clone();
        let home = PathBuf::from(&self.home_dir);

        if let Some(mp) = &mp_opt {
            for idx in 0..2 {
                if let Some(cur) = self.panes[idx].current_dir() {
                    if cur.starts_with(mp) {
                        self.navigate_pane(idx, PaneLocation::Dir(home.clone()), cx);
                    }
                }
            }
        }

        self.busy_label = Some(if eject {
            "Ejetando dispositivo...".into()
        } else {
            "Desmontando...".into()
        });
        cx.notify();

        let ssh = self.config.ssh_bookmarks.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let r = if eject {
                        eject_block_device(&dev, &parent)
                    } else {
                        unmount_block_device(&dev)
                    };
                    r.map(|msg| (msg, scan_storage(&ssh), storage_fingerprint()))
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                match res {
                    Ok((msg, st, fp)) => {
                        view.storage_scan_gen = view.storage_scan_gen.wrapping_add(1);
                        view.storage = st;
                        view.last_storage_fp = fp;
                        view.set_toast(format!("✓ {msg}"), false);
                    }
                    Err(e) => view.set_toast(e, true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn connect_ssh_bookmark(&mut self, bm: SshBookmark, cx: &mut Context<Self>) {
        let pane_idx = self.active_pane;
        if let Some(mp) = self.storage.mounted_ssh.get(&bm.sftp_uri()).cloned() {
            self.navigate_pane(pane_idx, PaneLocation::Dir(mp), cx);
            cx.notify();
            return;
        }
        let name = bm.name.clone();
        self.busy_label = Some(format!("Conectando SSH {name}..."));
        cx.notify();

        let ssh = self.config.ssh_bookmarks.clone();
        cx.spawn(async move |this, cx| {
            let bm_clone = bm.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    mount_ssh_bookmark(&bm_clone)
                        .map(|mp| (mp, scan_storage(&ssh), storage_fingerprint()))
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                match res {
                    Ok((mp, st, fp)) => {
                        view.storage_scan_gen = view.storage_scan_gen.wrapping_add(1);
                        view.storage = st;
                        view.last_storage_fp = fp;
                        view.navigate_pane(pane_idx, PaneLocation::Dir(mp), cx);
                        view.set_toast(format!("✓ SSH {name} conectado"), false);
                    }
                    Err(e) => view.set_toast(format!("SSH {name}: {e}"), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn disconnect_ssh_bookmark(&mut self, bm: SshBookmark, cx: &mut Context<Self>) {
        let home = PathBuf::from(&self.home_dir);
        if let Some(mp) = self.storage.mounted_ssh.get(&bm.sftp_uri()).cloned() {
            for idx in 0..2 {
                if let Some(cur) = self.panes[idx].current_dir() {
                    if cur.starts_with(&mp) {
                        self.navigate_pane(idx, PaneLocation::Dir(home.clone()), cx);
                    }
                }
            }
        }
        let ssh = self.config.ssh_bookmarks.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    unmount_ssh_bookmark(&bm)
                        .map(|msg| (msg, scan_storage(&ssh), storage_fingerprint()))
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                match res {
                    Ok((msg, st, fp)) => {
                        view.storage_scan_gen = view.storage_scan_gen.wrapping_add(1);
                        view.storage = st;
                        view.last_storage_fp = fp;
                        view.set_toast(format!("✓ {msg}"), false);
                    }
                    Err(e) => view.set_toast(e, true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close_all_menus(&mut self) {
        self.context_menu = None;
        self.sidebar_menu = None;
        self.columns_menu_open = false;
        self.device_tools_menu = None;
    }

    fn open_new_tab(&mut self, pane_idx: usize, loc: PaneLocation, cx: &mut Context<Self>) {
        self.active_pane = pane_idx;
        self.close_all_menus();
        self.panes.open_tab(pane_idx, loc);
        self.refresh_pane(pane_idx, cx);
        cx.notify();
    }

    fn close_tab(&mut self, pane_idx: usize, tab_idx: usize, cx: &mut Context<Self>) {
        if self.panes.close_tab(pane_idx, tab_idx) {
            self.refresh_pane(pane_idx, cx);
            cx.notify();
        }
    }

    fn switch_tab(&mut self, pane_idx: usize, tab_idx: usize, cx: &mut Context<Self>) {
        self.active_pane = pane_idx;
        if self.panes.switch_tab(pane_idx, tab_idx) {
            self.refresh_pane(pane_idx, cx);
            self.sync_preview_for_active_pane(cx);
            cx.notify();
        }
    }

    fn step_tab(&mut self, pane_idx: usize, delta: isize, cx: &mut Context<Self>) {
        if self.panes.step_tab(pane_idx, delta) {
            self.refresh_pane(pane_idx, cx);
            self.sync_preview_for_active_pane(cx);
            cx.notify();
        }
    }

    fn pin_folder(&mut self, path: PathBuf) {
        // All callers pass a directory from the active pane or a directory row.
        if path == PathBuf::from(&self.home_dir) {
            self.set_toast("Home já é fixo no topo da barra lateral", false);
            return;
        }
        if self.config.sidebar_favorites.iter().any(|p| p.path == path) {
            self.set_toast("Pasta já está nos Favoritos", false);
            return;
        }
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let icon = icon_for_favorite_path(&path).to_string();
        self.config.sidebar_favorites.push(SidebarFavorite {
            name: name.clone(),
            path,
            icon,
        });
        self.config.save();
        self.set_toast(format!("󰐃 '{name}' adicionado aos Favoritos"), false);
    }

    fn run_duplicate_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        self.busy_label = Some("Duplicando...".into());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { duplicate_paths(&paths) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                match res {
                    Ok(created) => {
                        let n = created.len();
                        if !created.is_empty() {
                            view.push_undo(UndoOp::Created(created));
                        }
                        let msg = if n == 1 {
                            "󰆏 1 item duplicado".to_string()
                        } else {
                            format!("󰆏 {n} itens duplicados")
                        };
                        view.set_toast(msg.clone(), false);
                        view.trigger_undo_banner(msg, cx);
                        view.refresh_all_panes(true, cx);
                    }
                    Err(err) => {
                        let n = err.completed.len();
                        if n > 0 {
                            view.push_undo(UndoOp::Created(err.completed));
                            view.set_toast(
                                format!("Duplicação parcial ({n} concluído(s)): {}", err.message),
                                true,
                            );
                            view.refresh_all_panes(true, cx);
                        } else {
                            view.set_toast(err.message, true);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_create_symlink(&mut self, target: PathBuf, cx: &mut Context<Self>) {
        match create_symlink_for(&target) {
            Ok(created) => {
                let name = created
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.push_undo(UndoOp::Created(vec![created]));
                let msg = format!("↗ Link simbólico criado: {name}");
                self.set_toast(msg.clone(), false);
                self.trigger_undo_banner(msg, cx);
                self.refresh_all_panes(false, cx);
            }
            Err(e) => self.set_toast(e, true),
        }
    }

    fn run_extract_deb_rpm(&mut self, archive: PathBuf, dest_dir: PathBuf, cx: &mut Context<Self>) {
        let name = archive
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.busy_label = Some(format!("Extraindo {name}..."));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { extract_deb_or_rpm(&archive, &dest_dir) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                match res {
                    Ok(out_dir) => {
                        let dname = out_dir
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        view.push_undo(UndoOp::Created(vec![out_dir]));
                        let msg = format!("󰗄 Pacote extraído em {dname}/");
                        view.set_toast(msg.clone(), false);
                        view.trigger_undo_banner(msg, cx);
                        view.refresh_all_panes(true, cx);
                    }
                    Err(e) => view.set_toast(e, true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_mount_image(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.busy_label = Some("Montando imagem...".into());
        cx.notify();
        let ssh = self.config.ssh_bookmarks.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    mount_disk_image_loop(&path)
                        .map(|msg| (msg, scan_storage(&ssh), storage_fingerprint()))
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                match res {
                    Ok((msg, st, fp)) => {
                        view.storage_scan_gen = view.storage_scan_gen.wrapping_add(1);
                        view.storage = st;
                        view.last_storage_fp = fp;
                        view.set_toast(format!("󰗮 {msg}"), false);
                    }
                    Err(e) => view.set_toast(e, true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_with_modal_for(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.close_all_menus();
        self.hover_preview = None;
        self.busy_label = Some("Buscando aplicativos...".into());
        let p_bg = path.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (mime, apps) = cx
                .background_executor()
                .spawn(async move { find_apps_for_file(&p_bg) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                view.open_with_modal = Some(OpenWithModal {
                    path,
                    mime,
                    apps,
                    scroll: ScrollHandle::new(),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn open_properties_for(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.close_all_menus();
        self.hover_preview = None;
        cx.spawn(async move |this, cx| {
            let props = cx
                .background_executor()
                .spawn(async move { inspect_file_properties(&path) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if let Some(p) = props {
                    view.properties_modal = Some(p);
                } else {
                    view.set_toast("Não foi possível ler propriedades", true);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn compute_properties_hashes(&mut self, cx: &mut Context<Self>) {
        let Some(props) = self.properties_modal.as_mut() else {
            return;
        };
        if props.is_dir || props.hashing {
            return;
        }
        props.hashing = true;
        let path = props.path.clone();
        let path_bg = path.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (sha, md5) = cx
                .background_executor()
                .spawn(async move { compute_file_hashes(&path_bg) })
                .await;
            let _ = this.update(cx, |view, cx| {
                if let Some(p) = view.properties_modal.as_mut() {
                    if p.path == path {
                        p.sha256 = sha;
                        p.md5 = md5;
                        p.hashing = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn clear_recents_action(&mut self, cx: &mut Context<Self>) {
        self.extra_recent.clear();
        match clear_recent_xbel() {
            Ok(()) => {
                self.refresh_all_panes(false, cx);
                self.set_toast("✓ Histórico de recentes limpo", false);
            }
            Err(e) => self.set_toast(e, true),
        }
    }

    fn start_rename(&mut self, pane_idx: usize) {
        if self.panes[pane_idx].zip_view.is_some() {
            self.set_toast("ZIP somente leitura · extraia o conteúdo para editar", true);
            return;
        }
        let paths = self.panes[pane_idx].selected_paths_ordered();
        if paths.is_empty() {
            return;
        }
        if paths.len() > 1 {
            self.input_mode = InputMode::BatchRename(BatchRenameForm::new(pane_idx, paths));
            self.context_menu = None;
            return;
        }
        let target = paths[0].clone();
        let name = target
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let cursor_pos = text_input::char_len(&name);
        self.input_mode = InputMode::Rename {
            pane: pane_idx,
            target,
            text: name,
            cursor_pos,
            replace_on_first_char: false,
            just_created_folder: false,
        };
        self.context_menu = None;
    }

    /// Creates "Nova pasta" immediately on disk, selects/scrolls to it, and enters Rename mode!
    fn create_folder_and_rename(&mut self, pane_idx: usize, cx: &mut Context<Self>) {
        if self.panes[pane_idx].zip_view.is_some() {
            self.set_toast("ZIP somente leitura · extraia o conteúdo para editar", true);
            return;
        }
        let Some(dir) = self.panes[pane_idx].paste_target_dir() else {
            return;
        };
        self.context_menu = None;
        self.hover_preview = None;
        match create_folder_immediate(&dir) {
            Ok(created) => {
                self.refresh_all_panes(false, cx);
                let fname = created
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Nova pasta".into());
                self.panes[pane_idx].selected.clear();
                self.panes[pane_idx].selected.insert(created.clone());
                if let Some(idx) = self.panes[pane_idx]
                    .rows
                    .iter()
                    .position(|r| r.entry.path == created)
                {
                    self.panes[pane_idx].cursor_idx = Some(idx);
                    self.panes[pane_idx].anchor_idx = Some(idx);
                    self.panes[pane_idx]
                        .scroll
                        .scroll_to_item(idx/self.grid_columns[pane_idx], ScrollStrategy::Nearest);
                }
                let cursor_pos = text_input::char_len(&fname);
                self.input_mode = InputMode::Rename {
                    pane: pane_idx,
                    target: created,
                    text: fname,
                    cursor_pos,
                    replace_on_first_char: true,
                    just_created_folder: true,
                };
            }
            Err(e) => self.set_toast(e, true),
        }
    }

    fn start_new_file(&mut self, pane_idx: usize) {
        if self.panes[pane_idx].zip_view.is_some() {
            self.set_toast("ZIP somente leitura · extraia o conteúdo para editar", true);
            return;
        }
        let Some(dir) = self.panes[pane_idx].paste_target_dir() else {
            return;
        };
        self.input_mode = InputMode::NewFile {
            pane: pane_idx,
            dir,
            text: String::new(),
        };
        self.context_menu = None;
    }

    fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key_lower = ev.keystroke.key.to_ascii_lowercase();
        let key = key_lower.as_str();
        let mods = &ev.keystroke.modifiers;

        if !matches!(self.input_mode, InputMode::None) {
            self.handle_input_mode_key(ev, cx);
            cx.notify();
            return;
        }

        if key == "escape" {
            self.preview_gen = self.preview_gen.wrapping_add(1);
            self.hover_preview = None;
            if self.preview_mode
                || self.quick_look.is_some()
                || self.properties_modal.is_some()
                || self.open_with_modal.is_some()
                || self.tool_report.is_some()
                || self.device_tools_menu.is_some()
                || self.context_menu.is_some()
                || self.sidebar_menu.is_some()
                || self.columns_menu_open
            {
                self.preview_mode = false;
                self.preview_target = None;
                self.quick_look = None;
                self.properties_modal = None;
                self.open_with_modal = None;
                self.tool_report = None;
                self.close_all_menus();
            } else if !self.panes[self.active_pane].filter.is_empty() {
                self.panes[self.active_pane].filter.clear();
                self.panes[self.active_pane].filter_recursive = false;
                self.refresh_pane(self.active_pane, cx);
            } else if self.clipboard.as_ref().is_some_and(|c| c.op == ClipOp::Cut) {
                self.clipboard = None;
            } else {
                self.panes[self.active_pane].clear_selection();
            }
            cx.notify();
            return;
        }

        if self.properties_modal.is_some() || self.open_with_modal.is_some() {
            return;
        }

        if key == "space" && !mods.control && !mods.alt {
            self.toggle_preview_mode(cx);
            return;
        }

        self.close_all_menus();
        let pane_idx = self.active_pane;

        // Alt+Enter -> File/Folder Properties modal
        if mods.alt && (key == "enter" || key == "kp_enter") {
            if let Some(target) = self.panes[pane_idx].selected_paths_ordered().first().cloned() {
                self.open_properties_for(target, cx);
            }
            return;
        }

        // Yazi-style Tabs: Ctrl+T / `t` new tab, Ctrl+W close tab, `[`/`]` or Ctrl+Tab switch tabs, Alt+1..9 jump
        if (mods.control && key == "t") || (!mods.control && !mods.alt && !mods.shift && key == "t") {
            let loc = self.panes[pane_idx].location.clone();
            self.open_new_tab(pane_idx, loc, cx);
            return;
        }
        if mods.control && key == "w" {
            let cur_tab = self.panes.active_tab_idx(pane_idx);
            self.close_tab(pane_idx, cur_tab, cx);
            return;
        }
        if (!mods.control && !mods.alt && key == "[") || (mods.control && mods.shift && key == "tab") {
            self.step_tab(pane_idx, -1, cx);
            return;
        }
        if (!mods.control && !mods.alt && key == "]") || (mods.control && !mods.shift && key == "tab") {
            self.step_tab(pane_idx, 1, cx);
            return;
        }
        if mods.alt && !mods.control && key.len() == 1 {
            if let Some(d) = key.chars().next().and_then(|c| c.to_digit(10)) {
                if (1..=9).contains(&d) {
                    self.switch_tab(pane_idx, (d - 1) as usize, cx);
                    return;
                }
            }
        }

        if self.zip_key(pane_idx, key, mods.alt, mods.control, cx) {
            return;
        }
        if key == "f3" {
            self.toggle_split_view(cx);
            cx.notify();
            return;
        }
        if key == "f4" {
            if let Some(dir) = self.panes[pane_idx].paste_target_dir() {
                if let Err(e) = open_terminal_in(&dir) {
                    self.set_toast(e, true);
                }
            }
            cx.notify();
            return;
        }
        if key == "f5" || (mods.control && key == "r") {
            self.refresh_storage_async(cx);
            self.refresh_all_panes(true, cx);
            self.set_toast("Atualizado", false);
            cx.notify();
            return;
        }
        if key == "f2" {
            self.start_rename(pane_idx);
            cx.notify();
            return;
        }
        if key == "tab" && !mods.control && self.config.split_view {
            self.active_pane = 1 - self.active_pane;
            self.sync_preview_for_active_pane(cx);
            cx.notify();
            return;
        }
        if (mods.control && key == "h") || (mods.alt && key == ".") {
            self.toggle_hidden(cx);
            cx.notify();
            return;
        }
        if mods.control && mods.shift && key == "n" {
            self.create_folder_and_rename(pane_idx, cx);
            cx.notify();
            return;
        }
        if mods.control && !mods.shift && key == "n" {
            self.start_new_file(pane_idx);
            cx.notify();
            return;
        }
        if mods.control && key == "l" {
            let init = match &self.panes[pane_idx].location {
                PaneLocation::Dir(p) => p.to_string_lossy().into_owned(),
                _ => self.home_dir.clone(),
            };
            self.input_mode = InputMode::PathEdit(init);
            cx.notify();
            return;
        }
        if mods.control && mods.shift && key == "f" {
            self.panes[pane_idx].filter_recursive = true;
            self.input_mode = InputMode::Filter;
            self.refresh_pane(pane_idx, cx);
            cx.notify();
            return;
        }
        if (mods.control && key == "f") || (!mods.control && !mods.alt && key == "/") {
            self.input_mode = InputMode::Filter;
            cx.notify();
            return;
        }
        if mods.control && !mods.shift && key == "z" {
            self.perform_undo(cx);
            cx.notify();
            return;
        }
        if mods.control && key == "a" {
            self.select_all(pane_idx);
            cx.notify();
            return;
        }
        if mods.control && key == "c" {
            self.copy_or_cut_selected(pane_idx, ClipOp::Copy);
            cx.notify();
            return;
        }
        if mods.control && key == "x" {
            self.copy_or_cut_selected(pane_idx, ClipOp::Cut);
            cx.notify();
            return;
        }
        if mods.control && key == "v" {
            if let Some(dest) = self.panes[pane_idx].paste_target_dir() {
                self.paste_into(dest, cx);
            }
            return;
        }
        if mods.control && key == "q" {
            window.remove_window();
            cx.notify();
            return;
        }

        // Ctrl+D -> deleta direto (move para Lixeira na hora com pop-up de Desfazer!)
        if mods.control && !mods.alt && !mods.shift && key == "d" {
            match &self.panes[pane_idx].location {
                PaneLocation::Dir(_) => {
                    let paths = self.panes[pane_idx].selected_paths_ordered();
                    if !paths.is_empty() {
                        self.perform_trash_paths(paths, cx);
                    }
                }
                PaneLocation::Trash => {
                    let names: Vec<String> = self.panes[pane_idx]
                        .selected_trash
                        .iter()
                        .cloned()
                        .collect();
                    if !names.is_empty() {
                        self.execute_confirmed_delete(Vec::new(), names, false, cx);
                    }
                }
                _ => {}
            }
            return;
        }

        // D (sem Ctrl) ou Delete -> pergunta se quer deletar (Lixeira ou Permanente!)
        if (!mods.control && !mods.alt && key == "d") || key == "delete" {
            match &self.panes[pane_idx].location {
                PaneLocation::Dir(_) => {
                    let paths = self.panes[pane_idx].selected_paths_ordered();
                    if !paths.is_empty() {
                        let allow_trash = !(key == "delete" && mods.shift);
                        self.input_mode = InputMode::ConfirmDelete {
                            pane: pane_idx,
                            paths,
                            trash_names: Vec::new(),
                            empty_all_trash: false,
                            allow_trash_choice: allow_trash,
                        };
                    }
                }
                PaneLocation::Trash => {
                    let names: Vec<String> = self.panes[pane_idx]
                        .selected_trash
                        .iter()
                        .cloned()
                        .collect();
                    if !names.is_empty() {
                        self.input_mode = InputMode::ConfirmDelete {
                            pane: pane_idx,
                            paths: Vec::new(),
                            trash_names: names,
                            empty_all_trash: false,
                            allow_trash_choice: false,
                        };
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        if mods.alt && key == "left" {
            self.go_back(pane_idx, cx);
            cx.notify();
            return;
        }
        if mods.alt && key == "right" {
            self.go_forward(pane_idx, cx);
            cx.notify();
            return;
        }
        if (mods.alt && key == "up") || key == "backspace" {
            self.go_up(pane_idx, cx);
            cx.notify();
            return;
        }

        let count = self.panes[pane_idx].item_count();
        let stride=self.grid_columns[pane_idx];
        if self.grid && matches!(self.panes[pane_idx].location,PaneLocation::Dir(_)) && !mods.control && !mods.alt && count>0 && matches!(key,"left"|"right"|"h"|"l") {
            let next = match self.panes[pane_idx].cursor_idx {
                None => 0,
                Some(idx) if matches!(key, "left" | "h") => idx.saturating_sub(1),
                Some(idx) => (idx + 1).min(count - 1),
            };
            self.select_row(pane_idx,next,false,mods.shift,cx);
            self.panes[pane_idx].scroll.scroll_to_item(next/stride,ScrollStrategy::Nearest);
            cx.notify();
            return;
        }
        match key {
            "down" | "j" if count > 0 && !mods.control && !mods.alt => {
                let next = match self.panes[pane_idx].cursor_idx {
                    Some(i) => (i + stride).min(count - 1),
                    None => 0,
                };
                self.select_row(pane_idx, next, false, mods.shift, cx);
                self.panes[pane_idx]
                    .scroll
                    .scroll_to_item(next/stride, ScrollStrategy::Nearest);
                cx.notify();
            }
            "up" | "k" if count > 0 && !mods.control && !mods.alt => {
                let next = match self.panes[pane_idx].cursor_idx {
                    Some(i) => i.saturating_sub(stride),
                    None => 0,
                };
                self.select_row(pane_idx, next, false, mods.shift, cx);
                self.panes[pane_idx]
                    .scroll
                    .scroll_to_item(next/stride, ScrollStrategy::Nearest);
                cx.notify();
            }
            // Yazi + inline tree: 1st Right expands folder inline; 2nd Right on same expanded folder ENTERS it!
            "right" | "l" if !mods.control && !mods.alt => {
                if let PaneLocation::Dir(_) = self.panes[pane_idx].location {
                    if let Some(idx) = self.panes[pane_idx].cursor_idx {
                        if let Some(row) = self.panes[pane_idx].rows.get(idx).cloned() {
                            if row.entry.is_dir {
                                if !row.is_expanded {
                                    self.toggle_expand_dir(pane_idx, row.entry.path, cx);
                                } else {
                                    self.navigate_pane(
                                        pane_idx,
                                        PaneLocation::Dir(row.entry.path),
                                        cx,
                                    );
                                }
                            } else {
                                self.open_zip_or_file(pane_idx, row.entry.path, cx);
                            }
                            cx.notify();
                        }
                    }
                }
            }
            // Left / h: collapses expanded folder, or jumps up to parent folder / parent directory
            "left" | "h" if !mods.control && !mods.alt => {
                if let PaneLocation::Dir(_) = self.panes[pane_idx].location {
                    if let Some(idx) = self.panes[pane_idx].cursor_idx {
                        if let Some(row) = self.panes[pane_idx].rows.get(idx).cloned() {
                            if row.entry.is_dir && row.is_expanded {
                                self.toggle_expand_dir(pane_idx, row.entry.path, cx);
                            } else if row.depth > 0 {
                                if let Some(pidx) = self.panes[pane_idx]
                                    .rows
                                    .iter()
                                    .position(|r| r.entry.path == row.parent_dir)
                                {
                                    self.select_row(pane_idx, pidx, false, false, cx);
                                    self.panes[pane_idx]
                                        .scroll
                                        .scroll_to_item(pidx, ScrollStrategy::Nearest);
                                }
                            } else {
                                self.go_up(pane_idx, cx);
                            }
                            cx.notify();
                            return;
                        }
                    }
                    self.go_up(pane_idx, cx);
                    cx.notify();
                }
            }
            "enter" | "kp_enter" => {
                if let Some(idx) = self.panes[pane_idx].cursor_idx {
                    self.open_row_at(pane_idx, idx, cx);
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    fn handle_input_mode_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;
        let ch_opt = ev.keystroke.key_char.as_deref();

        if key == "escape" {
            if matches!(self.input_mode, InputMode::Filter) {
                self.panes[self.active_pane].filter.clear();
                self.refresh_pane(self.active_pane, cx);
            }
            self.input_mode = InputMode::None;
            return;
        }

        let mode = self.input_mode.clone();
        match mode {
            InputMode::Filter => {
                if key == "enter" {
                    self.input_mode = InputMode::None;
                } else if key == "backspace" {
                    self.panes[self.active_pane].filter.pop();
                    self.refresh_pane(self.active_pane, cx);
                } else if !mods.control && !mods.alt {
                    if let Some(ch) = ch_opt {
                        if !ch.chars().all(|c| c.is_control()) {
                            self.panes[self.active_pane].filter.push_str(ch);
                            self.refresh_pane(self.active_pane, cx);
                        }
                    }
                }
            }
            InputMode::PathEdit(mut buf) => {
                if key == "enter" {
                    let expanded = if buf == "~" {
                        self.home_dir.clone()
                    } else if let Some(rest) = buf.strip_prefix("~/") {
                        format!("{}/{rest}", self.home_dir)
                    } else {
                        buf.trim().to_string()
                    };
                    let pb = PathBuf::from(&expanded);
                    let pane = self.active_pane;
                    cx.spawn(async move |weak, cx| {
                        let (pb, valid) = cx.background_executor().spawn(async move {
                            let valid = pb.is_dir();
                            (pb, valid)
                        }).await;
                        let _ = weak.update(cx, |this, cx| {
                            if this.active_pane != pane || !matches!(&this.input_mode, InputMode::PathEdit(text) if text == &buf) {
                                return;
                            }
                            if valid {
                                this.navigate_pane(pane, PaneLocation::Dir(pb), cx);
                                this.input_mode = InputMode::None;
                            } else {
                                this.set_toast(format!("Pasta não encontrada: {expanded}"), true);
                            }
                            cx.notify();
                        });
                    }).detach();
                } else if key == "backspace" {
                    if mods.control {
                        buf.clear();
                    } else {
                        buf.pop();
                    }
                    self.input_mode = InputMode::PathEdit(buf);
                } else if !mods.control && !mods.alt {
                    if let Some(ch) = ch_opt {
                        if !ch.chars().all(|c| c.is_control()) {
                            buf.push_str(ch);
                            self.input_mode = InputMode::PathEdit(buf);
                        }
                    }
                }
            }
            InputMode::Rename {
                pane,
                target,
                mut text,
                mut cursor_pos,
                mut replace_on_first_char,
                just_created_folder,
            } => {
                if key == "enter" || key == "kp_enter" {
                    match rename_item(&target, &text) {
                        Ok(new_p) => {
                            let undo_msg = if just_created_folder {
                                self.push_undo(UndoOp::Created(vec![new_p.clone()]));
                                format!("✓ Pasta '{}' criada", text.trim())
                            } else {
                                if new_p != target {
                                    self.push_undo(UndoOp::Rename {
                                        from: target.clone(),
                                        to: new_p.clone(),
                                    });
                                }
                                format!("✓ Renomeado para '{}'", text.trim())
                            };
                            self.input_mode = InputMode::None;
                            self.refresh_all_panes(false, cx);
                            self.panes[pane].selected.clear();
                            self.panes[pane].selected.insert(new_p.clone());
                            if let Some(idx) = self.panes[pane]
                                .rows
                                .iter()
                                .position(|r| r.entry.path == new_p)
                            {
                                self.panes[pane].cursor_idx = Some(idx);
                                self.panes[pane]
                                    .scroll
                                    .scroll_to_item(idx/self.grid_columns[pane], ScrollStrategy::Nearest);
                            }
                            self.sync_preview_for_active_pane(cx);
                            self.set_toast(undo_msg.clone(), false);
                            self.trigger_undo_banner(undo_msg, cx);
                        }
                        Err(e) => self.set_toast(e, true),
                    }
                } else if key == "left" {
                    if mods.control {
                        text_input::move_word_left(&text, &mut cursor_pos);
                    } else {
                        text_input::move_left(&text, &mut cursor_pos);
                    }
                    replace_on_first_char = false;
                    self.input_mode = InputMode::Rename {
                        pane,
                        target,
                        text,
                        cursor_pos,
                        replace_on_first_char,
                        just_created_folder,
                    };
                } else if key == "right" {
                    if mods.control {
                        text_input::move_word_right(&text, &mut cursor_pos);
                    } else {
                        text_input::move_right(&text, &mut cursor_pos);
                    }
                    replace_on_first_char = false;
                    self.input_mode = InputMode::Rename {
                        pane,
                        target,
                        text,
                        cursor_pos,
                        replace_on_first_char,
                        just_created_folder,
                    };
                } else if key == "home" {
                    text_input::move_home(&mut cursor_pos);
                    replace_on_first_char = false;
                    self.input_mode = InputMode::Rename {
                        pane,
                        target,
                        text,
                        cursor_pos,
                        replace_on_first_char,
                        just_created_folder,
                    };
                } else if key == "end" {
                    text_input::move_end(&text, &mut cursor_pos);
                    replace_on_first_char = false;
                    self.input_mode = InputMode::Rename {
                        pane,
                        target,
                        text,
                        cursor_pos,
                        replace_on_first_char,
                        just_created_folder,
                    };
                } else if key == "backspace" {
                    text_input::backspace_at_cursor(
                        &mut text,
                        &mut cursor_pos,
                        replace_on_first_char || mods.control,
                    );
                    replace_on_first_char = false;
                    self.input_mode = InputMode::Rename {
                        pane,
                        target,
                        text,
                        cursor_pos,
                        replace_on_first_char,
                        just_created_folder,
                    };
                } else if key == "delete" {
                    if replace_on_first_char {
                        text.clear();
                        cursor_pos = 0;
                    } else {
                        text_input::delete_at_cursor(&mut text, &mut cursor_pos);
                    }
                    replace_on_first_char = false;
                    self.input_mode = InputMode::Rename {
                        pane,
                        target,
                        text,
                        cursor_pos,
                        replace_on_first_char,
                        just_created_folder,
                    };
                } else if !mods.control && !mods.alt {
                    if let Some(ch) = ch_opt {
                        if !ch.chars().all(|c| c.is_control()) {
                            if replace_on_first_char {
                                text.clear();
                                cursor_pos = 0;
                                replace_on_first_char = false;
                            }
                            text_input::insert_at_cursor(&mut text, &mut cursor_pos, ch);
                            self.input_mode = InputMode::Rename {
                                pane,
                                target,
                                text,
                                cursor_pos,
                                replace_on_first_char,
                                just_created_folder,
                            };
                        }
                    }
                }
            }
            InputMode::NewFile {
                pane,
                dir,
                mut text,
            } => {
                if key == "enter" {
                    match create_empty_file(&dir, &text) {
                        Ok(created) => {
                            self.input_mode = InputMode::None;
                            self.refresh_all_panes(false, cx);
                            self.panes[pane].selected.clear();
                            self.panes[pane].selected.insert(created);
                            self.set_toast(format!("✓ Arquivo '{}' criado", text.trim()), false);
                        }
                        Err(e) => self.set_toast(e, true),
                    }
                } else if key == "backspace" {
                    if mods.control {
                        text.clear();
                    } else {
                        text.pop();
                    }
                    self.input_mode = InputMode::NewFile { pane, dir, text };
                } else if !mods.control && !mods.alt {
                    if let Some(ch) = ch_opt {
                        if !ch.chars().all(|c| c.is_control()) {
                            text.push_str(ch);
                            self.input_mode = InputMode::NewFile { pane, dir, text };
                        }
                    }
                }
            }
            InputMode::ConfirmDelete {
                pane: _,
                paths,
                trash_names,
                empty_all_trash,
                allow_trash_choice,
            } => {
                if key == "enter" || key == "kp_enter" {
                    self.input_mode = InputMode::None;
                    if allow_trash_choice && !mods.shift && !empty_all_trash && trash_names.is_empty() {
                        self.perform_trash_paths(paths, cx);
                    } else {
                        self.execute_confirmed_delete(paths, trash_names, empty_all_trash, cx);
                    }
                }
            }
            InputMode::RenameFavorite { idx, mut text } => {
                if key == "enter" || key == "kp_enter" {
                    let trimmed = text.trim().to_string();
                    if !trimmed.is_empty() && idx < self.config.sidebar_favorites.len() {
                        self.config.sidebar_favorites[idx].name = trimmed.clone();
                        self.config.save();
                        self.set_toast(format!("✓ Atalho renomeado para '{trimmed}'"), false);
                    }
                    self.input_mode = InputMode::None;
                } else if key == "backspace" {
                    if mods.control {
                        text.clear();
                    } else {
                        text.pop();
                    }
                    self.input_mode = InputMode::RenameFavorite { idx, text };
                } else if !mods.control && !mods.alt {
                    if let Some(ch) = ch_opt {
                        if !ch.chars().all(|c| c.is_control()) {
                            text.push_str(ch);
                            self.input_mode = InputMode::RenameFavorite { idx, text };
                        }
                    }
                }
            }
            InputMode::AddSsh(mut form) => {
                if key == "tab" {
                    if mods.shift {
                        form.active_field = (form.active_field + 4) % 5;
                    } else {
                        form.active_field = (form.active_field + 1) % 5;
                    }
                    self.input_mode = InputMode::AddSsh(form);
                } else if key == "enter" {
                    self.save_ssh_form(form, cx);
                } else if key == "backspace" {
                    if mods.control {
                        form.active_mut().clear();
                    } else {
                        form.active_mut().pop();
                    }
                    self.input_mode = InputMode::AddSsh(form);
                } else if !mods.control && !mods.alt {
                    if let Some(ch) = ch_opt {
                        if !ch.chars().all(|c| c.is_control()) {
                            form.active_mut().push_str(ch);
                            self.input_mode = InputMode::AddSsh(form);
                        }
                    }
                }
            }
            InputMode::FormatPartition(mut form) => {
                if key == "tab" {
                    form.active_field = 1 - form.active_field;
                    self.input_mode = InputMode::FormatPartition(form);
                } else if key == "enter" {
                    if form.is_confirmed() {
                        self.launch_format_partition(form, cx);
                    } else {
                        self.set_toast(
                            format!("Digite '{}' no campo de confirmação", form.part.name),
                            true,
                        );
                    }
                } else if key == "backspace" {
                    if mods.control {
                        form.active_mut().clear();
                    } else {
                        form.active_mut().pop();
                    }
                    self.input_mode = InputMode::FormatPartition(form);
                } else if !mods.control && !mods.alt {
                    if let Some(ch) = ch_opt {
                        if !ch.chars().all(|c| c.is_control()) {
                            form.active_mut().push_str(ch);
                            self.input_mode = InputMode::FormatPartition(form);
                        }
                    }
                }
            }
            InputMode::BatchRename(mut form) => {
                if key == "tab" {
                    if mods.shift {
                        form.prev_field();
                    } else {
                        form.next_field();
                    }
                    self.input_mode = InputMode::BatchRename(form);
                } else if mods.control && key == "1" {
                    form.set_mode(BatchRenameMode::Replace);
                    self.input_mode = InputMode::BatchRename(form);
                } else if mods.control && key == "2" {
                    form.set_mode(BatchRenameMode::Numbering);
                    self.input_mode = InputMode::BatchRename(form);
                } else if key == "enter" || key == "kp_enter" {
                    self.apply_batch_rename(form, cx);
                } else if key == "left" {
                    if mods.control {
                        form.move_word_left();
                    } else {
                        form.move_left();
                    }
                    self.input_mode = InputMode::BatchRename(form);
                } else if key == "right" {
                    if mods.control {
                        form.move_word_right();
                    } else {
                        form.move_right();
                    }
                    self.input_mode = InputMode::BatchRename(form);
                } else if key == "home" {
                    form.move_home();
                    self.input_mode = InputMode::BatchRename(form);
                } else if key == "end" {
                    form.move_end();
                    self.input_mode = InputMode::BatchRename(form);
                } else if key == "backspace" {
                    form.pop_char(mods.control);
                    self.input_mode = InputMode::BatchRename(form);
                } else if key == "delete" {
                    form.delete_char();
                    self.input_mode = InputMode::BatchRename(form);
                } else if !mods.control && !mods.alt {
                    if let Some(ch) = ch_opt {
                        if !ch.chars().all(|c| c.is_control()) {
                            form.push_str(ch);
                            self.input_mode = InputMode::BatchRename(form);
                        }
                    }
                }
            }
            InputMode::None => {}
        }
    }

    fn execute_confirmed_delete(
        &mut self,
        paths: Vec<PathBuf>,
        trash_names: Vec<String>,
        empty_all_trash: bool,
        cx: &mut Context<Self>,
    ) {
        self.busy_label = Some("Excluindo...".into());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    if empty_all_trash {
                        empty_trash()
                    } else if !trash_names.is_empty() {
                        delete_from_trash(&trash_names)
                    } else {
                        delete_permanently(&paths)
                    }
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.busy_label = None;
                match res {
                    Ok(n) => {
                        view.set_toast(format!("✓ {n} item(ns) excluído(s) permanentemente"), false);
                        view.refresh_all_panes(true, cx);
                    }
                    Err(e) => view.set_toast(e, true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_ssh_form(&mut self, form: SshForm, cx: &mut Context<Self>) {
        let host = form.host.trim().to_string();
        if host.is_empty() {
            self.set_toast("Informe o Host / IP da conexão SSH", true);
            return;
        }
        let user = form.user.trim().to_string();
        let port = form.port.trim().parse::<u16>().unwrap_or(22);
        let name = if form.name.trim().is_empty() {
            host.clone()
        } else {
            form.name.trim().to_string()
        };
        let remote_path = if form.remote_path.trim().is_empty() {
            "/".into()
        } else if form.remote_path.trim().starts_with('/') {
            form.remote_path.trim().to_string()
        } else {
            format!("/{}", form.remote_path.trim())
        };

        self.config.ssh_bookmarks.push(SshBookmark {
            name: name.clone(),
            user,
            host,
            port,
            remote_path,
        });
        self.config.save();
        self.refresh_storage_async(cx);
        self.input_mode = InputMode::None;
        self.set_toast(format!("✓ Ligação SSH '{name}' fixada"), false);
    }

    // =========================================================================
    // TOP TOOLBAR
    // =========================================================================

    fn render_toolbar(&self, width:f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let pane_idx = self.active_pane;
        let pane = &self.panes[pane_idx];
        let can_back = !pane.back_stack.is_empty();
        let can_fwd = !pane.forward_stack.is_empty();
        let can_up = pane.current_dir().is_some_and(|d| {
            if let Some((_, _, sub)) = parse_gvfs_sftp_path(d, &self.config.ssh_bookmarks) {
                !sub.as_os_str().is_empty()
            } else {
                d.parent().is_some_and(|par| par != d.as_path())
            }
        });

        let nav_btn = |id: &'static str, icon: &'static str, enabled: bool| {
            div()
                .id(id)
                .w(px(26.0))
                .h(px(26.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(99.0))
                .border_1()
                .border_color(if enabled { p.border_subtle } else { p.surface })
                .bg(p.surface)
                .text_size(okami_ui::typeface::text_px(12.0))
                .text_color(if enabled { p.text } else { p.border_subtle })
                .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(p.hover)))
                .child(icon)
        };

        let path_bar = match &self.input_mode {
            InputMode::PathEdit(buf) => div()
                .id("path-edit-box")
                .flex_1()
                .h(px(28.0))
                .px(px(11.0))
                .bg(p.surface)
                .border_1()
                .border_color(p.accent)
                .rounded(px(99.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .text_size(okami_ui::typeface::text_px(11.5))
                .child(div().text_color(p.text_muted).child("󰉋"))
                .child(
                    div()
                        .flex_1()
                        .overflow_x_hidden()
                        .whitespace_nowrap()
                        .text_color(p.text)
                        .child(format!("{buf}▏")),
                )
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .text_color(p.text_muted)
                        .child("Enter · Esc"),
                )
                .into_any_element(),
            _ => self.render_breadcrumbs(pane_idx, width, cx).into_any_element(),
        };

        let filter_active = matches!(self.input_mode, InputMode::Filter);
        let filter_text = pane.filter.clone();

        div()
            .w_full()
            .h(px(40.0))
            .px(px(10.0))
            .bg(p.bg)
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(
                nav_btn("tb-back", "󰁍", can_back).on_click(cx.listener(|this, _, w, cx| {
                    this.focus_handle.focus(w, cx);
                    this.go_back(this.active_pane, cx);
                    cx.notify();
                })),
            )
            .child(
                nav_btn("tb-fwd", "󰁔", can_fwd).on_click(cx.listener(|this, _, w, cx| {
                    this.focus_handle.focus(w, cx);
                    this.go_forward(this.active_pane, cx);
                    cx.notify();
                })),
            )
            .child(
                nav_btn("tb-up", "󰁝", can_up).on_click(cx.listener(|this, _, w, cx| {
                    this.focus_handle.focus(w, cx);
                    this.go_up(this.active_pane, cx);
                    cx.notify();
                })),
            )
            .child(path_bar)
            .child(
                div()
                    .id("tb-filter")
                    .w(px(156.0))
                    .flex_shrink_0()
                    .h(px(28.0))
                    .px(px(10.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(if filter_active { p.accent } else { p.border_subtle })
                    .rounded(px(99.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .cursor_text()
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.focus_handle.focus(w, cx);
                        this.input_mode = InputMode::Filter;
                        this.close_all_menus();
                        cx.notify();
                    }))
                    .child(div().text_color(p.text_muted).child("󰍉"))
                    .child(
                        div()
                            .flex_1()
                            .overflow_x_hidden()
                            .whitespace_nowrap()
                            .text_color(if filter_text.is_empty() && !filter_active {
                                p.text_muted
                            } else {
                                p.text
                            })
                            .child(if filter_active {
                                format!("{filter_text}▏")
                            } else if filter_text.is_empty() {
                                if pane.filter_recursive {
                                    "Buscar subpastas".into()
                                } else {
                                    "Filtrar".into()
                                }
                            } else {
                                filter_text
                            }),
                    ),
            )
            .when(matches!(pane.location,PaneLocation::Dir(_)), |bar|bar.child(
                div().id("view-grid").cursor_pointer().px_2().h(px(28.)).flex().items_center().rounded_md()
                .text_size(px(12.)).bg(if self.grid {p.selected}else{p.surface}).hover(move |s|s.bg(p.hover))
                .child(if self.grid {"Lista"}else{"Grade"})
                .on_click(cx.listener(|v,_,w,cx|{
                    v.focus_handle.focus(w,cx);
                    v.grid=!v.grid;
                    v.hover_preview=None;
                    cx.notify();
                }))))
            .child(div().id("context-split").cursor_pointer().px_2().h(px(28.)).flex().items_center().rounded_md()
                .text_size(px(12.)).bg(if self.config.split_view{p.selected}else{p.surface}).hover(move|s|s.bg(p.hover))
                .child(if self.config.split_view{"Unir"}else{"Dividir"}).on_click(cx.listener(|v,_,_,cx|v.toggle_split_view(cx))))
            .child(
                div()
                    .id("tb-preview")
                    .h(px(28.0))
                    .px(px(10.0))
                    .flex_shrink_0()
                    .rounded(px(99.0))
                    .border_1()
                    .border_color(if self.preview_mode {
                        p.accent
                    } else {
                        p.border_subtle
                    })
                    .bg(if self.preview_mode {
                        p.accent
                    } else {
                        p.surface
                    })
                    .text_color(if self.preview_mode {
                        p.accent_fg
                    } else {
                        p.text
                    })
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(if self.preview_mode {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .hover(|s| {
                        if self.preview_mode {
                            s
                        } else {
                            s.bg(p.hover).border_color(p.border)
                        }
                    })
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.focus_handle.focus(w, cx);
                        this.close_all_menus();
                        this.toggle_preview_mode(cx);
                        cx.stop_propagation();
                    }))
                    .child(if self.preview_mode{"Ocultar inspetor"}else{"Inspetor"}),
            )
            .child(
                div()
                    .id("tb-gear")
                    .w(px(28.0))
                    .h(px(28.0))
                    .flex_shrink_0()
                    .rounded(px(99.0))
                    .border_1()
                    .border_color(if self.columns_menu_open {
                        p.accent
                    } else {
                        p.border_subtle
                    })
                    .bg(if self.columns_menu_open {
                        p.accent
                    } else {
                        p.surface
                    })
                    .text_color(if self.columns_menu_open {
                        p.accent_fg
                    } else {
                        p.text
                    })
                    .text_size(okami_ui::typeface::text_px(13.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| {
                        if self.columns_menu_open {
                            s
                        } else {
                            s.bg(p.hover).border_color(p.border)
                        }
                    })
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.focus_handle.focus(w, cx);
                        let next = !this.columns_menu_open;
                        this.close_all_menus();
                        this.columns_menu_open = next;
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child("󰒓"),
            )
    }

    fn render_breadcrumbs(&self, pane_idx: usize, width:f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let loc = self.panes[pane_idx].location.clone();

        let remote=matches!(&loc,PaneLocation::Dir(path) if is_gvfs_path(path));
        let mut bar = div()
            .id("breadcrumb-bar")
            .flex_1()
            .min_w(px(80.0))
            .h(px(28.0))
            .px(px(11.0))
            .bg(p.surface)
            .border_1()
            .border_color(if remote{p.warn}else{p.border_subtle})
            .rounded_md()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .overflow_x_hidden().when(remote,|d|d.child(div().text_color(p.warn).pr_2().text_size(px(11.)).child("Remoto")));

        let mut crumbs = div()
            .flex_1()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .overflow_x_hidden();

        match loc {
            PaneLocation::Devices => {
                crumbs = crumbs.child(
                    div()
                        .whitespace_nowrap()
                        .text_size(okami_ui::typeface::text_px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .child("󰋊 Dispositivos & Armazenamento"),
                );
            }
            PaneLocation::Trash => {
                crumbs = crumbs.child(
                    div()
                        .whitespace_nowrap()
                        .text_size(okami_ui::typeface::text_px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .child("󰩺 Lixeira"),
                );
            }
            PaneLocation::Recent => {
                crumbs = crumbs.child(
                    div()
                        .whitespace_nowrap()
                        .text_size(okami_ui::typeface::text_px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .child("󰋚 Arquivos Recentes"),
                );
            }
            PaneLocation::Dir(dir) => {
                let segments =
                    build_breadcrumb_segments(&dir, &self.home_dir, &self.config.ssh_bookmarks);
                let total = segments.len();
                // Keep the current folder visible alongside the filter and inspector controls.
                let limit=if width<680.{1}else if width<880.{2}else if width<1060.{3}else{5};
                let skip=total.saturating_sub(limit);
                if skip>0 {
                    let parent=segments[skip-1].1.clone();
                    crumbs=crumbs.child(div().id("crumb-parent").cursor_pointer().px_1().child("…").on_click(cx.listener(move |v,_,_,cx|v.navigate_pane(pane_idx,PaneLocation::Dir(parent.clone()),cx))));
                }
                for (i, (label, seg_path)) in segments.into_iter().enumerate().skip(skip) {
                    let is_last = i + 1 == total;
                    if i > 0 {
                        crumbs = crumbs.child(
                            div()
                                .text_size(okami_ui::typeface::text_px(10.0))
                                .text_color(p.text_muted)
                                .px(px(2.0))
                                .flex_shrink_0()
                                .child("›"),
                        );
                    }
                    let click_path = seg_path.clone();
                    let drop_path = seg_path;
                    crumbs = crumbs.child(
                        div()
                            .id(("crumb", i))
                            .px(px(6.0))
                            .py(px(2.0))
                            .min_w_0().truncate().when(!is_last,|d|d.max_w(px(86.)))
                            .rounded(px(99.0))
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(if is_last {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_last { p.text } else { p.text_muted })
                            .cursor_pointer()
                            .hover(|s| s.bg(p.hover).text_color(p.text))
                            .drag_over::<DraggedFiles>(move |s, _, _, _| {
                                s.bg(p.selected).border_1().border_color(p.accent)
                            })
                            .on_drop(cx.listener(move |this, drag: &DraggedFiles, window, cx| {
                                let mods = window.modifiers();
                                this.perform_drop(
                                    drag,
                                    drop_path.clone(),
                                    mods.shift,
                                    mods.control,
                                    cx,
                                );
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.navigate_pane(
                                    this.active_pane,
                                    PaneLocation::Dir(click_path.clone()),
                                    cx,
                                );
                                cx.notify();
                            }))
                            .child(label),
                    );
                }
            }
        }

        bar = bar.child(crumbs).child(
            div()
                .id("crumb-edit-btn")
                .px(px(5.0))
                .py(px(1.0))
                .flex_shrink_0()
                .text_size(okami_ui::typeface::text_px(10.5))
                .text_color(p.text_muted)
                .cursor_pointer()
                .hover(|s| s.text_color(p.text))
                .on_click(cx.listener(|this, _, _, cx| {
                    let init = match &this.panes[this.active_pane].location {
                        PaneLocation::Dir(d) => d.to_string_lossy().into_owned(),
                        _ => this.home_dir.clone(),
                    };
                    this.input_mode = InputMode::PathEdit(init);
                    cx.notify();
                }))
                .child("󰏫"),
        );

        bar
    }

    // =========================================================================
    // FIXED-WIDTH LEFT SIDEBAR
    // Order: PASTA PESSOAL -> ATIVIDADE -> DISPOSITIVOS (cards) -> REDE · SSH
    // =========================================================================

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let w = px(self.config.sidebar_width);
        let active_loc = self.panes[self.active_pane].location.clone();

        let brand_header = div()
            .w_full()
            .px(px(10.0))
            .pt(px(6.0))
            .pb(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(app_brand_badge(AppId::Tana, &p))
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(9.5))
                    .text_color(p.text_muted)
                    .child(AppId::Tana.role_pt()),
            );

        let mut scroll_col = div()
            .id("sidebar-scroll")
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.sidebar_scroll)
            .px(px(6.0))
            .pt(px(4.0))
            .pb(px(8.0))
            .flex()
            .flex_col()
            .gap(px(10.0));

        // --- SECTION 1: FAVORITOS (ONLY Home is fixed; every other shortcut is editable/reorderable/removable!) ---
        let home_pb = PathBuf::from(&self.home_dir);
        let home_active = matches!(&active_loc, PaneLocation::Dir(d) if d == &home_pb);
        let home_click = home_pb.clone();
        let home_mid = home_pb.clone();
        let home_drop = home_pb.clone();
        let home_ext_drop = home_pb.clone();

        let mut home_section = div().flex().flex_col().gap(px(2.0)).child(
            div()
                .px(px(6.0))
                .pb(px(3.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text_muted)
                        .child("FAVORITOS"),
                )
                .child(
                    div()
                        .id("sb-fav-add-cur")
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded(px(99.0))
                        .bg(p.surface)
                        .border_1()
                        .border_color(p.border_subtle)
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text)
                        .cursor_pointer()
                        .hover(|s| s.bg(p.accent).text_color(p.accent_fg))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.focus_handle.focus(w, cx);
                            if let Some(dir) = this.panes[this.active_pane].current_dir().cloned() {
                                this.pin_folder(dir);
                            } else {
                                this.set_toast("Abra uma pasta para fixar nos Favoritos", false);
                            }
                            cx.notify();
                        }))
                        .child("+"),
                ),
        );

        // Fixed Home row (cannot be deleted)
        home_section = home_section.child(
            div()
                .id("sb-home-fixed")
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(p.radius))
                .bg(if home_active { p.selected } else { p.rail })
                .border_l_2()
                .border_color(if home_active { p.accent } else { p.rail })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.hover))
                .drag_over::<DraggedFiles>(move |s, _, _, _| {
                    s.bg(p.selected).border_1().border_color(p.accent)
                })
                .drag_over::<ExternalPaths>(move |s, _, _, _| {
                    s.bg(p.selected).border_1().border_color(p.accent)
                })
                .on_drop(cx.listener(move |this, drag: &DraggedFiles, window, cx| {
                    let mods = window.modifiers();
                    this.perform_drop(drag, home_drop.clone(), mods.shift, mods.control, cx);
                }))
                .on_drop(cx.listener(move |this, ext: &ExternalPaths, window, cx| {
                    let mods = window.modifiers();
                    let drag = DraggedFiles {
                        paths: ext.paths().to_vec(),
                        label: String::new(),
                    };
                    this.perform_drop(&drag, home_ext_drop.clone(), mods.shift, mods.control, cx);
                }))
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_new_tab(this.active_pane, PaneLocation::Dir(home_mid.clone()), cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.close_all_menus();
                        this.hover_preview = None;
                        this.sidebar_menu = Some(SidebarContextMenu {
                            position: ev.position,
                            target: SidebarContextTarget::Home,
                        });
                        cx.notify();
                    }),
                )
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.focus_handle.focus(w, cx);
                    this.navigate_pane(
                        this.active_pane,
                        PaneLocation::Dir(home_click.clone()),
                        cx,
                    );
                    cx.notify();
                }))
                .child(div().text_size(okami_ui::typeface::text_px(12.0)).text_color(p.text).child("󰋜"))
                .child(
                    div()
                        .flex_1()
                        .overflow_x_hidden()
                        .whitespace_nowrap()
                        .text_size(okami_ui::typeface::text_px(11.5))
                        .font_weight(if home_active {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(p.text)
                        .child("Home"),
                ),
        );

        // User-customizable favorites (reorder, rename, remove via right-click!)
        for (i, fav) in self.config.sidebar_favorites.iter().enumerate() {
            let is_active = matches!(&active_loc, PaneLocation::Dir(d) if d == &fav.path);
            let click_p = fav.path.clone();
            let mid_p = fav.path.clone();
            let drop_p = fav.path.clone();
            let ext_drop_p = fav.path.clone();
            let fav_idx = i;
            home_section = home_section.child(
                div()
                    .id(("sb-fav", i))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(p.radius))
                    .bg(if is_active { p.selected } else { p.rail })
                    .border_l_2()
                    .border_color(if is_active { p.accent } else { p.rail })
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    .drag_over::<DraggedFiles>(move |s, _, _, _| {
                        s.bg(p.selected).border_1().border_color(p.accent)
                    })
                    .drag_over::<ExternalPaths>(move |s, _, _, _| {
                        s.bg(p.selected).border_1().border_color(p.accent)
                    })
                    .on_drop(cx.listener(move |this, drag: &DraggedFiles, window, cx| {
                        let mods = window.modifiers();
                        this.perform_drop(drag, drop_p.clone(), mods.shift, mods.control, cx);
                    }))
                    .on_drop(cx.listener(move |this, ext: &ExternalPaths, window, cx| {
                        let mods = window.modifiers();
                        let drag = DraggedFiles {
                            paths: ext.paths().to_vec(),
                            label: String::new(),
                        };
                        this.perform_drop(&drag, ext_drop_p.clone(), mods.shift, mods.control, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_new_tab(
                                this.active_pane,
                                PaneLocation::Dir(mid_p.clone()),
                                cx,
                            );
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.close_all_menus();
                            this.hover_preview = None;
                            this.sidebar_menu = Some(SidebarContextMenu {
                                position: ev.position,
                                target: SidebarContextTarget::Favorite(fav_idx),
                            });
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.focus_handle.focus(w, cx);
                        this.navigate_pane(
                            this.active_pane,
                            PaneLocation::Dir(click_p.clone()),
                            cx,
                        );
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(12.0))
                            .text_color(p.text)
                            .child(fav.icon.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .overflow_x_hidden()
                            .whitespace_nowrap()
                            .text_size(okami_ui::typeface::text_px(11.5))
                            .font_weight(if is_active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(p.text)
                            .child(fav.name.clone()),
                    ),
            );
        }
        scroll_col = scroll_col.child(home_section);

        // --- SECTION 2: ATIVIDADE (Lixeira & Recentes — com menu botão direito!) ---
        let recent_active = matches!(active_loc, PaneLocation::Recent);
        let trash_active = matches!(active_loc, PaneLocation::Trash);
        let quick_section = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .pt(px(6.0))
            .border_t_1()
            .border_color(p.border_subtle)
            .child(
                div()
                    .px(px(6.0))
                    .pb(px(3.0))
                    .text_size(okami_ui::typeface::text_px(9.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .child("ATIVIDADE"),
            )
            .child(
                div()
                    .id("sb-recent")
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(p.radius))
                    .bg(if recent_active { p.selected } else { p.rail })
                    .border_l_2()
                    .border_color(if recent_active { p.accent } else { p.rail })
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.close_all_menus();
                            this.hover_preview = None;
                            this.sidebar_menu = Some(SidebarContextMenu {
                                position: ev.position,
                                target: SidebarContextTarget::Recent,
                            });
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.focus_handle.focus(w, cx);
                        this.navigate_pane(this.active_pane, PaneLocation::Recent, cx);
                        cx.notify();
                    }))
                    .child(div().text_size(okami_ui::typeface::text_px(12.0)).text_color(p.text).child("󰋚"))
                    .child(
                        div()
                            .flex_1()
                            .text_size(okami_ui::typeface::text_px(11.5))
                            .font_weight(if recent_active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(p.text)
                            .child("Recentes"),
                    ),
            )
            .child(
                div()
                    .id("sb-trash")
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(p.radius))
                    .bg(if trash_active { p.selected } else { p.rail })
                    .border_l_2()
                    .border_color(if trash_active { p.accent } else { p.rail })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    .drag_over::<DraggedFiles>(move |s, _, _, _| {
                        s.bg(p.danger_bg).border_1().border_color(p.danger)
                    })
                    .drag_over::<ExternalPaths>(move |s, _, _, _| {
                        s.bg(p.danger_bg).border_1().border_color(p.danger)
                    })
                    .on_drop(cx.listener(|this, drag: &DraggedFiles, _, cx| {
                        this.perform_trash_paths(drag.paths.clone(), cx);
                    }))
                    .on_drop(cx.listener(|this, ext: &ExternalPaths, _, cx| {
                        this.perform_trash_paths(ext.paths().to_vec(), cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.close_all_menus();
                            this.hover_preview = None;
                            this.sidebar_menu = Some(SidebarContextMenu {
                                position: ev.position,
                                target: SidebarContextTarget::Trash,
                            });
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.focus_handle.focus(w, cx);
                        this.navigate_pane(this.active_pane, PaneLocation::Trash, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().text_size(okami_ui::typeface::text_px(12.0)).text_color(p.text).child("󰩺"))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .font_weight(if trash_active {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(p.text)
                                    .child("Lixeira"),
                            ),
                    )
                    .when(self.trash_items_count > 0, |d| {
                        d.child(
                            div()
                                .px(px(6.0))
                                .py(px(1.0))
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border_subtle)
                                .rounded(px(99.0))
                                .text_size(okami_ui::typeface::text_px(9.5))
                                .text_color(p.text_muted)
                                .child(self.trash_items_count.to_string()),
                        )
                    }),
            );
        scroll_col = scroll_col.child(quick_section);

        // --- SECTION 3: DISPOSITIVOS (abaixo de Atividade e acima de Rede!) ---
        let devices_active = matches!(active_loc, PaneLocation::Devices);
        let mut dev_section = div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .pt(px(6.0))
            .border_t_1()
            .border_color(p.border_subtle)
            .child(
                div()
                    .id("sb-devices-hdr")
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(px(p.radius))
                    .bg(if devices_active { p.accent } else { p.rail })
                    .text_color(if devices_active {
                        p.accent_fg
                    } else {
                        p.text_muted
                    })
                    .border_1()
                    .border_color(if devices_active { p.accent } else { p.rail })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| {
                        if devices_active {
                            s
                        } else {
                            s.bg(p.hover).text_color(p.text)
                        }
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.navigate_pane(this.active_pane, PaneLocation::Devices, cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .child("󰋊 DISPOSITIVOS"),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.0))
                            .child(format!("{} ›", self.storage.disks.len())),
                    ),
            );

        for (i, part) in self.storage.sidebar_cards.iter().enumerate() {
            dev_section =
                dev_section.child(self.render_sidebar_device_card(i, part, &active_loc, cx));
        }
        scroll_col = scroll_col.child(dev_section);

        // --- SECTION 4: REDE · SSH ---
        let mut net_section = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .pt(px(6.0))
            .border_t_1()
            .border_color(p.border_subtle)
            .child(
                div()
                    .px(px(6.0))
                    .pb(px(2.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child("󰣀 REDE · SSH"),
                    )
                    .child(
                        div()
                            .id("sb-ssh-add")
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(99.0))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .cursor_pointer()
                            .hover(|s| s.bg(p.accent).text_color(p.accent_fg))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.input_mode = InputMode::AddSsh(SshForm::new());
                                this.context_menu = None;
                                cx.notify();
                            }))
                            .child("+ SSH"),
                    ),
            );

        if self.config.ssh_bookmarks.is_empty() {
            net_section = net_section.child(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .text_color(p.text_muted)
                    .child("Clique em + SSH para fixar um servidor"),
            );
        } else {
            for (i, bm) in self.config.ssh_bookmarks.iter().enumerate() {
                let mounted_mp = self.storage.mounted_ssh.get(&bm.sftp_uri()).cloned();
                let is_mounted = mounted_mp.is_some();
                let is_active = mounted_mp.as_ref().is_some_and(
                    |mp| matches!(&active_loc, PaneLocation::Dir(d) if d.starts_with(mp)),
                );
                let bm_connect = bm.clone();
                let bm_unmount = bm.clone();
                let bm_term = bm.clone();
                let is_ts = bm.is_tailscale();
                let is_lan = bm.is_lan();
                let rm_idx = i;

                let mut row = div()
                    .id(("sb-ssh", i))
                    .px(px(8.)).py(px(7.)).bg(if is_active{p.selected}else{p.rail})
                    .border_l_2().border_color(if is_mounted{p.warn}else{p.border_subtle})
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.close_all_menus();
                            this.hover_preview = None;
                            this.sidebar_menu = Some(SidebarContextMenu {
                                position: ev.position,
                                target: SidebarContextTarget::Ssh(rm_idx),
                            });
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.focus_handle.focus(w, cx);
                        this.connect_ssh_bookmark(bm_connect.clone(), cx);
                    }));

                if let Some(mp) = mounted_mp {
                    let mp_ext = mp.clone();
                    row = row
                        .drag_over::<DraggedFiles>(move |s, _, _, _| {
                            s.bg(p.selected).border_1().border_color(p.accent)
                        })
                        .drag_over::<ExternalPaths>(move |s, _, _, _| {
                            s.bg(p.selected).border_1().border_color(p.accent)
                        })
                        .on_drop(cx.listener(move |this, drag: &DraggedFiles, window, cx| {
                            let mods = window.modifiers();
                            this.perform_drop(drag, mp.clone(), mods.shift, mods.control, cx);
                        }))
                        .on_drop(cx.listener(move |this, ext: &ExternalPaths, window, cx| {
                            let mods = window.modifiers();
                            let drag = DraggedFiles {
                                paths: ext.paths().to_vec(),
                                label: String::new(),
                            };
                            this.perform_drop(&drag, mp_ext.clone(), mods.shift, mods.control, cx);
                        }));
                }

                row = row
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(5.0))
                                    .overflow_x_hidden()
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(9.0))
                                            .text_color(if is_mounted { p.ok } else { p.text_muted })
                                            .child(if is_mounted { "SSH ●" } else { "SSH ○" }),
                                    )
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(11.0))
                                            .font_weight(FontWeight::BOLD)
                                            .whitespace_nowrap()
                                            .text_color(p.text)
                                            .child(bm.name.clone()),
                                    )
                                    .when(is_ts || is_lan, |d| {
                                        d.child(
                                            div()
                                                .px(px(4.0))
                                                .py(px(0.5))
                                                .rounded(px(p.radius))
                                                .border_1()
                                                .border_color(if is_ts {
                                                    p.ok
                                                } else {
                                                    p.border_subtle
                                                })
                                                .bg(p.surface)
                                                .text_size(okami_ui::typeface::text_px(8.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(if is_ts {
                                                    p.ok
                                                } else {
                                                    p.text_muted
                                                })
                                                .child(if is_ts { "TS" } else { "LAN" }),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .id(("sb-ssh-term", i))
                                            .px(px(3.0))
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .text_color(p.text_muted)
                                            .hover(|s| s.text_color(p.accent))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    match open_ssh_in_terminal(
                                                        &bm_term.user,
                                                        &bm_term.host,
                                                        bm_term.port,
                                                    ) {
                                                        Ok(()) => this.set_toast(
                                                            format!("Abrindo SSH em {}", bm_term.name),
                                                            false,
                                                        ),
                                                        Err(e) => this.set_toast(e, true),
                                                    }
                                                    cx.notify();
                                                }),
                                            )
                                            .child("󰆍"),
                                    )
                                    .when(is_mounted, |d| {
                                        d.child(
                                            div()
                                                .id(("sb-ssh-ej", i))
                                                .px(px(3.0))
                                                .text_size(okami_ui::typeface::text_px(10.0))
                                                .text_color(p.text_muted)
                                                .hover(|s| s.text_color(p.text))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.disconnect_ssh_bookmark(
                                                            bm_unmount.clone(),
                                                            cx,
                                                        );
                                                    }),
                                                )
                                                .child("󰜥"),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id(("sb-ssh-rm", i))
                                            .px(px(3.0))
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .text_color(p.text_muted)
                                            .hover(|s| s.text_color(p.danger))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    if rm_idx < this.config.ssh_bookmarks.len() {
                                                        this.config.ssh_bookmarks.remove(rm_idx);
                                                        this.config.save();
                                                        cx.notify();
                                                    }
                                                }),
                                            )
                                            .child("×"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .text_color(p.text_muted)
                            .overflow_x_hidden()
                            .whitespace_nowrap()
                            .child(bm.display_target()),
                    );

                net_section = net_section.child(row);
            }
        }
        scroll_col = scroll_col.child(net_section);

        div()
            .w(w)
            .min_w(w)
            .max_w(w)
            .flex_shrink_0()
            .h_full()
            .bg(p.rail)
            .flex()
            .flex_col()
            .child(brand_header)
            .child(scroll_col)
    }

    fn render_sidebar_device_card(
        &self,
        idx: usize,
        part: &PartitionInfo,
        active_loc: &PaneLocation,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let is_active = part
            .mountpoint
            .as_ref()
            .is_some_and(|mp| matches!(active_loc, PaneLocation::Dir(d) if d == mp));
        let ratio = part.usage_ratio();
        let can_unmount = part.can_unmount();

        let mut meta_parts = vec![part.bus_badge()];
        if !part.fstype.is_empty() {
            meta_parts.push(part.fstype.clone());
        }
        if let Some(t) = part.temp_c {
            meta_parts.push(format!("{:.0}°C", t));
        }
        let hw_line = meta_parts.join(" · ");

        // Show FREE / TOTAL capacity instead of percentage (user preference!)
        let space_line = if let Some(avail) = part.avail_bytes {
            format!(
                "{} livres / {}",
                format_size(avail),
                format_size(part.size_bytes)
            )
        } else if part.mountpoint.is_some() {
            format_size(part.size_bytes)
        } else {
            format!("{} · Desmontado", format_size(part.size_bytes))
        };

        let click_part = part.clone();
        let right_part = part.clone();
        let ej_part = part.clone();
        let drop_mp = part.mountpoint.clone();

        let mut card = div()
            .id(("sb-dev-card", idx))
            .w_full()
            .px(px(8.0))
            .py(px(6.0))
            .bg(if is_active { p.selected } else { p.surface })
            .border_1()
            .border_color(if is_active { p.accent } else { p.border_subtle })
            .rounded(px(p.radius))
            .flex()
            .flex_col()
            .gap(px(3.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.hover))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.close_all_menus();
                    this.hover_preview = None;
                    this.sidebar_menu = Some(SidebarContextMenu {
                        position: ev.position,
                        target: SidebarContextTarget::Device(right_part.clone()),
                    });
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                this.focus_handle.focus(w, cx);
                this.click_device_card(click_part.clone(), cx);
            }));

        if let Some(mp) = drop_mp {
            let mp_ext = mp.clone();
            card = card
                .drag_over::<DraggedFiles>(move |s, _, _, _| {
                    s.bg(p.selected).border_1().border_color(p.accent)
                })
                .drag_over::<ExternalPaths>(move |s, _, _, _| {
                    s.bg(p.selected).border_1().border_color(p.accent)
                })
                .on_drop(cx.listener(move |this, drag: &DraggedFiles, window, cx| {
                    let mods = window.modifiers();
                    this.perform_drop(drag, mp.clone(), mods.shift, mods.control, cx);
                }))
                .on_drop(cx.listener(move |this, ext: &ExternalPaths, window, cx| {
                    let mods = window.modifiers();
                    let drag = DraggedFiles {
                        paths: ext.paths().to_vec(),
                        label: String::new(),
                    };
                    this.perform_drop(&drag, mp_ext.clone(), mods.shift, mods.control, cx);
                }));
        }

        card = card
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .overflow_x_hidden()
                            .child(div().text_size(okami_ui::typeface::text_px(12.5)).text_color(p.text).child(part.icon()))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text)
                                    .overflow_x_hidden()
                                    .whitespace_nowrap()
                                    .child(part.display_name()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(2.0))
                            .child({
                                let gear_part = part.clone();
                                div()
                                    .id(("sb-dev-gear", idx))
                                    .px(px(4.0))
                                    .py(px(1.0))
                                    .rounded(px(p.radius))
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .text_color(p.text_muted)
                                    .hover(|s| s.bg(p.selected).text_color(p.text))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            this.context_menu = None;
                                            this.columns_menu_open = false;
                                            this.device_tools_menu = Some(DeviceToolsMenu {
                                                position: ev.position,
                                                target: DeviceMenuTarget::Partition(
                                                    gear_part.clone(),
                                                ),
                                            });
                                            cx.notify();
                                        }),
                                    )
                                    .child("󰒓")
                            })
                            .when(can_unmount, |d| {
                                let removable = ej_part.removable;
                                d.child(
                                    div()
                                        .id(("sb-dev-ej", idx))
                                        .px(px(4.0))
                                        .py(px(1.0))
                                        .rounded(px(p.radius))
                                        .text_size(okami_ui::typeface::text_px(10.0))
                                        .text_color(p.text_muted)
                                        .hover(|s| s.bg(p.selected).text_color(p.text))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.unmount_or_eject_device(
                                                    ej_part.clone(),
                                                    removable,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child("󰜥"),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(9.5))
                    .text_color(p.text_muted)
                    .overflow_x_hidden()
                    .whitespace_nowrap()
                    .child(hw_line),
            );

        if let Some(r) = ratio {
            let fill_color = if r >= 0.9 { p.danger } else { p.bar_fill };
            card = card.child(
                div()
                    .w_full()
                    .h(px(4.0))
                    .bg(p.bar_track)
                    .rounded(px(p.radius))
                    .overflow_hidden()
                    .child(div().h_full().w(relative(r)).bg(fill_color)),
            );
        }

        card.child(
            div()
                .text_size(okami_ui::typeface::text_px(9.5))
                .whitespace_nowrap()
                .overflow_x_hidden()
                .text_color(if part.mountpoint.is_some() {
                    p.text_muted
                } else {
                    p.warn
                })
                .child(space_line),
        )
    }

    // =========================================================================
    // PANE RENDERING
    // =========================================================================

    fn render_pane(&self, pane_idx: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let is_active = self.active_pane == pane_idx;
        let split = self.config.split_view;
        let pane = &self.panes[pane_idx];
        let remote_ctx = match &pane.location {
            PaneLocation::Dir(d) => detect_remote_context(d, &self.config.ssh_bookmarks),
            _ => None,
        };
        let remote_accent: Option<gpui::Rgba> = remote_ctx.as_ref().map(|ctx| match ctx.kind {
            RemoteKind::Ssh => p.warn,
            RemoteKind::Ftp => gpui::rgb(0x38bdf8),
        });

        let mut container = div()
            .id(("pane-box", pane_idx))
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(p.bg)
            .when_some(remote_accent, |d, col| d.border_2().border_color(col))
            .flex()
            .flex_col()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                if this.active_pane != pane_idx {
                    this.active_pane = pane_idx;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(move |this, _, _, cx| {
                    this.go_back(pane_idx, cx);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(move |this, _, _, cx| {
                    this.go_forward(pane_idx, cx);
                    cx.notify();
                }),
            );

        if split {
            container.style().flex_grow = Some(if pane_idx==0 {self.config.split_ratio} else {1.0-self.config.split_ratio});
        }
        if let (Some(ctx), Some(r_col)) = (&remote_ctx, remote_accent) {
            let proto = match ctx.kind {
                RemoteKind::Ssh => "SSH / SFTP",
                RemoteKind::Ftp => "FTP",
            };
            container = container.child(
                div()
                    .w_full()
                    .h(px(24.0))
                    .px(px(10.0))
                    .bg(okami_ui::with_alpha(r_col, 0.14))
                    .border_b_1()
                    .border_color(r_col)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(3.0))
                                    .bg(r_col)
                                    .text_color(p.accent_fg)
                                    .font_weight(FontWeight::BOLD)
                                    .child(proto),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text)
                                    .child(ctx.label.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_color(p.text_muted)
                            .child("Conexão remota — alterações afetam o servidor"),
                    ),
            );
        }
        if split {
            let title = match &pane.location {
                PaneLocation::Dir(d) => self.format_pretty_path(d),
                PaneLocation::Devices => "󰋊 Dispositivos".into(),
                PaneLocation::Trash => "󰩺 Lixeira".into(),
                PaneLocation::Recent => "󰋚 Recentes".into(),
            };
            container = container.child(
                div()
                    .w_full()
                    .h(px(26.0))
                    .px(px(10.0))
                    .bg(if is_active { p.accent } else { p.surface })
                    .text_color(if is_active { p.accent_fg } else { p.text_muted })
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .child(
                        div()
                            .flex_1()
                            .overflow_x_hidden()
                            .whitespace_nowrap()
                            .font_weight(if is_active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(format!(
                                "{} {}",
                                if pane_idx == 0 {
                                    "PAINEL 1 ·"
                                } else {
                                    "PAINEL 2 ·"
                                },
                                title
                            )),
                    )
                    .when(is_active, |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_size(okami_ui::typeface::text_px(9.5))
                                .child("ATIVO"),
                        )
                    }),
            );
        }

        // Yazi-style compact Tab Bar (appears seamlessly whenever pane has 2+ tabs)
        let tabs = self.panes.tabs(pane_idx);
        if tabs.len() > 1 {
            let active_ti = self.panes.active_tab_idx(pane_idx);
            let mut tab_bar = div()
                .w_full()
                .h(px(25.0))
                .px(px(6.0))
                .bg(p.surface)
                .border_b_1()
                .border_color(p.border_subtle)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(3.0))
                .overflow_x_hidden();

            for (ti, tpane) in tabs.iter().enumerate() {
                let t_active = ti == active_ti;
                let t_label = match &tpane.location {
                    PaneLocation::Dir(d) => d
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| self.format_pretty_path(d)),
                    PaneLocation::Devices => "Dispositivos".into(),
                    PaneLocation::Trash => "Lixeira".into(),
                    PaneLocation::Recent => "Recentes".into(),
                };
                tab_bar = tab_bar.child(
                    div()
                        .id(("pane-tab", pane_idx * 100 + ti))
                        .h(px(20.0))
                        .px(px(7.0))
                        .rounded(px(p.radius))
                        .bg(if t_active { p.accent } else { p.bg })
                        .text_color(if t_active { p.accent_fg } else { p.text_muted })
                        .border_1()
                        .border_color(if t_active { p.accent } else { p.border_subtle })
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .text_size(okami_ui::typeface::text_px(10.0))
                        .font_weight(if t_active {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .hover(|s| if t_active { s } else { s.bg(p.hover).text_color(p.text) })
                        .on_mouse_down(
                            MouseButton::Middle,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.close_tab(pane_idx, ti, cx);
                            }),
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.focus_handle.focus(w, cx);
                            this.switch_tab(pane_idx, ti, cx);
                            cx.stop_propagation();
                        }))
                        .child(format!("{} {}", ti + 1, t_label))
                        .child(
                            div()
                                .id(("pane-tab-x", pane_idx * 100 + ti))
                                .px(px(2.0))
                                .text_size(okami_ui::typeface::text_px(9.5))
                                .hover(|s| s.text_color(p.danger))
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.close_tab(pane_idx, ti, cx);
                                    cx.stop_propagation();
                                }))
                                .child("×"),
                        ),
                );
            }

            let cur_loc_clone = pane.location.clone();
            tab_bar = tab_bar.child(
                div()
                    .id(("pane-tab-add", pane_idx))
                    .h(px(20.0))
                    .px(px(6.0))
                    .rounded(px(p.radius))
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.border_subtle)
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .text_color(p.text_muted)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.hover).text_color(p.text))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.focus_handle.focus(w, cx);
                        this.open_new_tab(pane_idx, cur_loc_clone.clone(), cx);
                        cx.stop_propagation();
                    }))
                    .child("+"),
            );
            container = container.child(tab_bar);
        }

        if let Some(zip) = &pane.zip_view {
            return container.child(self.render_zip(pane_idx, zip, cx));
        }
        if let Some(banner) = self.render_inline_banner_for_pane(pane_idx, cx) {
            container = container.child(banner);
        }

        match &pane.location {
            PaneLocation::Dir(_) => container
                .when(!self.grid,|d|d.child(self.render_dir_header(pane_idx, cx)))
                .child(self.render_dir_list(pane_idx, cx)),
            PaneLocation::Devices => container.child(self.render_devices_overview(pane_idx, cx)),
            PaneLocation::Trash => container.child(self.render_trash_view(pane_idx, cx)),
            PaneLocation::Recent => container.child(self.render_recent_view(pane_idx, cx)),
        }
    }

    fn render_inline_banner_for_pane(
        &self,
        pane_idx: usize,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let p = self.palette;
        match &self.input_mode {
            InputMode::Rename {
                pane,
                text,
                cursor_pos,
                replace_on_first_char,
                just_created_folder,
                ..
            } if *pane == pane_idx => Some(
                div()
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(p.surface)
                    .border_b_1()
                    .border_color(p.accent)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(okami_ui::typeface::text_px(11.5))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(if *just_created_folder {
                                "󰉗 Nome da nova pasta:"
                            } else {
                                "Renomear:"
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .px(px(8.0))
                            .py(px(3.0))
                            .bg(p.bg)
                            .border_1()
                            .border_color(p.accent)
                            .rounded(px(p.radius))
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(
                                div()
                                    .px(px(if *replace_on_first_char { 3.0 } else { 0.0 }))
                                    .bg(if *replace_on_first_char {
                                        p.selected
                                    } else {
                                        p.bg
                                    })
                                    .text_color(p.text)
                                    .child(text_input::render_with_caret(text, *cursor_pos)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.text_muted)
                            .child("Digite o nome · Enter confirmar · Esc manter"),
                    )
                    .into_any_element(),
            ),
            InputMode::NewFile { pane, text, .. } if *pane == pane_idx => Some(
                div()
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(p.surface)
                    .border_b_1()
                    .border_color(p.accent)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(okami_ui::typeface::text_px(11.5))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child("󰈔 Novo Arquivo:"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .px(px(8.0))
                            .py(px(3.0))
                            .bg(p.bg)
                            .border_1()
                            .border_color(p.accent)
                            .rounded(px(p.radius))
                            .text_color(p.text)
                            .child(format!("{text}▏")),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.text_muted)
                            .child("Enter criar · Esc cancelar"),
                    )
                    .into_any_element(),
            ),
            InputMode::RenameFavorite { text, .. } if pane_idx == self.active_pane => Some(
                div()
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(p.surface)
                    .border_b_1()
                    .border_color(p.accent)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(okami_ui::typeface::text_px(11.5))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child("󰐃 Renomear favorito:"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .px(px(8.0))
                            .py(px(3.0))
                            .bg(p.bg)
                            .border_1()
                            .border_color(p.accent)
                            .rounded(px(p.radius))
                            .text_color(p.text)
                            .child(format!("{text}▏")),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.text_muted)
                            .child("Enter salvar · Esc cancelar"),
                    )
                    .into_any_element(),
            ),
            InputMode::ConfirmDelete {
                pane,
                paths,
                trash_names,
                empty_all_trash,
                allow_trash_choice,
            } if *pane == pane_idx => {
                let n = paths.len().max(trash_names.len());
                let msg = if *empty_all_trash {
                    format!(
                        "Esvaziar TODA a Lixeira permanentemente ({} itens)?",
                        self.trash_items_count
                    )
                } else if *allow_trash_choice {
                    format!("Deletar {n} item(ns)?")
                } else {
                    format!("Excluir {n} item(ns) PERMANENTEMENTE (sem lixeira)?")
                };
                let p_trash = paths.clone();
                let p_perm = paths.clone();
                let t_clone = trash_names.clone();
                let all_flag = *empty_all_trash;
                let trash_choice = *allow_trash_choice;
                Some(
                    div()
                        .w_full()
                        .px(px(10.0))
                        .py(px(7.0))
                        .bg(p.danger_bg)
                        .border_b_1()
                        .border_color(p.danger)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .text_size(okami_ui::typeface::text_px(11.0))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.danger)
                                .child(format!("⚠ {msg}")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(6.0))
                                .when(trash_choice, |d| {
                                    d.child(
                                        div()
                                            .id("confirm-del-trash")
                                            .px(px(10.0))
                                            .py(px(3.0))
                                            .bg(p.accent)
                                            .text_color(p.accent_fg)
                                            .rounded(px(p.radius))
                                            .font_weight(FontWeight::BOLD)
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.focus_handle.focus(w, cx);
                                                this.input_mode = InputMode::None;
                                                this.perform_trash_paths(p_trash.clone(), cx);
                                            }))
                                            .child("Lixeira (Enter)"),
                                    )
                                })
                                .child(
                                    div()
                                        .id("confirm-del-yes")
                                        .px(px(10.0))
                                        .py(px(3.0))
                                        .bg(p.danger)
                                        .text_color(p.accent_fg)
                                        .rounded(px(p.radius))
                                        .font_weight(FontWeight::BOLD)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.focus_handle.focus(w, cx);
                                            this.input_mode = InputMode::None;
                                            this.execute_confirmed_delete(
                                                p_perm.clone(),
                                                t_clone.clone(),
                                                all_flag,
                                                cx,
                                            );
                                        }))
                                        .child(if trash_choice {
                                            "Permanente (Shift+Enter)"
                                        } else {
                                            "Excluir (Enter)"
                                        }),
                                )
                                .child(
                                    div()
                                        .id("confirm-del-no")
                                        .px(px(10.0))
                                        .py(px(3.0))
                                        .bg(p.bg)
                                        .border_1()
                                        .border_color(p.border_subtle)
                                        .text_color(p.text)
                                        .rounded(px(p.radius))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, w, cx| {
                                            this.focus_handle.focus(w, cx);
                                            this.input_mode = InputMode::None;
                                            cx.notify();
                                        }))
                                        .child("Cancelar (Esc)"),
                                ),
                        )
                        .into_any_element(),
                )
            }
            _ => None,
        }
    }

    fn render_dir_header(&self, pane_idx: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let pane = &self.panes[pane_idx];
        let sort_col = pane.sort_col;
        let sort_desc = pane.sort_desc;

        let col_to_sort = |c: ColumnKind| -> SortColumn {
            match c {
                ColumnKind::Name => SortColumn::Name,
                ColumnKind::Size => SortColumn::Size,
                ColumnKind::Kind => SortColumn::Kind,
                ColumnKind::Modified => SortColumn::Modified,
                ColumnKind::Extension => SortColumn::Extension,
                ColumnKind::Created => SortColumn::Created,
                ColumnKind::Permissions => SortColumn::Permissions,
                ColumnKind::Owner => SortColumn::Owner,
            }
        };

        let mut row = div()
            .w_full()
            .h(px(26.0))
            .px(px(6.0))
            .bg(p.surface_alt)
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center();

        let visible_cols = self.config.visible_columns();
        let visible_total = visible_cols.len();
        for (vi, &col_kind) in visible_cols.iter().enumerate() {
            let scol = col_to_sort(col_kind);
            let active = sort_col == scol;
            let arrow = if active {
                if sort_desc { " ▼" } else { " ▲" }
            } else {
                ""
            };
            let label = col_kind.header_label();
            let ghost_p = p;
            let can_left = vi > 0;
            let can_right = vi + 1 < visible_total;
            let mut el = div()
                .id(("hdr-col", pane_idx * 32 + vi))
                .h_full()
                .px(px(6.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .whitespace_nowrap()
                .cursor_pointer()
                .text_size(okami_ui::typeface::text_px(10.0))
                .font_weight(if active {
                    FontWeight::BOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active { p.text } else { p.text_muted })
                .hover(|s| s.text_color(p.text).bg(p.hover))
                .on_drag(DraggedColumn { col: col_kind }, move |_, _, _, cx| {
                    cx.new(|_| ColumnDragGhost {
                        label,
                        palette: ghost_p,
                    })
                })
                .drag_over::<DraggedColumn>(move |s, _, _, _| {
                    s.bg(p.selected).border_l_2().border_color(p.accent)
                })
                .on_drop(cx.listener(move |this, dragged: &DraggedColumn, _, cx| {
                    cx.stop_propagation();
                    this.config.move_column(dragged.col, col_kind);
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.focus_handle.focus(w, cx);
                    let pn = &mut this.panes[pane_idx];
                    if pn.sort_col == scol {
                        pn.sort_desc = !pn.sort_desc;
                    } else {
                        pn.sort_col = scol;
                        pn.sort_desc = matches!(
                            scol,
                            SortColumn::Size | SortColumn::Modified | SortColumn::Created
                        );
                    }
                    this.refresh_pane(pane_idx, cx);
                    cx.notify();
                }));
            let cur_w = self.config.column_width(col_kind);
            if let Some(w) = cur_w {
                el = el.w(px(w)).flex_shrink_0();
            } else {
                el = el.flex_1().min_w(px(140.0));
            }
            if col_kind.align_right() {
                el = el.justify_end();
            }
            let _ = (can_left, can_right);
            let name_idx = visible_cols
                .iter()
                .position(|c| *c == ColumnKind::Name)
                .unwrap_or(0);
            let after_name = vi > name_idx;
            let is_resizing_this = self
                .resizing_col
                .is_some_and(|(rc, _, _, _)| rc == col_kind);
            let cell = el.child(div().overflow_x_hidden().child(format!("{label}{arrow}")));

            let make_handle = |w: f32, sign: f32| {
                div()
                    .id(("hdr-col-resize", pane_idx * 32 + vi))
                    .w(px(8.0))
                    .h_full()
                    .flex_shrink_0()
                    .cursor_col_resize()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if ev.click_count >= 2 {
                                this.resizing_col = None;
                                this.config.reset_column_width(col_kind);
                                this.config.save();
                            } else {
                                this.resizing_col =
                                    Some((col_kind, f32::from(ev.position.x), w, sign));
                            }
                            cx.notify();
                        }),
                    )
                    .on_mouse_up(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .w(px(if is_resizing_this { 2.0 } else { 1.0 }))
                            .h(px(14.0))
                            .rounded_full()
                            .bg(if is_resizing_this {
                                p.accent
                            } else {
                                p.border_subtle
                            }),
                    )
            };

            if let Some(w) = cur_w {
                if after_name {
                    row = row.child(make_handle(w, -1.0)).child(cell);
                } else {
                    row = row.child(cell).child(make_handle(w, 1.0));
                }
            } else {
                row = row.child(cell);
            }
        }

        row
    }

    fn render_dir_list(&self, pane_idx: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let pane = &self.panes[pane_idx];
        let count = pane.rows.len();

        let mut wrapper = div()
            .id(("pane-list-drop", pane_idx))
            .flex_1()
            .w_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .drag_over::<DraggedFiles>(move |s, _, _, _| s.bg(p.surface_alt))
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(p.surface_alt))
            .on_drop(cx.listener(move |this, drag: &DraggedFiles, window, cx| {
                if let Some(dest) = this.panes[pane_idx].current_dir().cloned() {
                    let mods = window.modifiers();
                    this.perform_drop(drag, dest, mods.shift, mods.control, cx);
                }
            }))
            .on_drop(cx.listener(move |this, ext: &ExternalPaths, window, cx| {
                if let Some(dest) = this.panes[pane_idx].current_dir().cloned() {
                    let mods = window.modifiers();
                    let drag = DraggedFiles {
                        paths: ext.paths().to_vec(),
                        label: String::new(),
                    };
                    this.perform_drop(&drag, dest, mods.shift, mods.control, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    this.active_pane = pane_idx;
                    this.close_all_menus();
                    this.hover_preview = None;
                    this.context_menu = Some(ContextMenu {
                        pane: pane_idx,
                        position: ev.position,
                        target_path: None,
                        target_is_dir: false,
                        target_is_expanded: false,
                    });
                    cx.notify();
                }),
            );

        if let Some(err) = &pane.error_msg {
            return wrapper.child(
                div()
                    .p(px(20.0))
                    .text_size(okami_ui::typeface::text_px(12.0))
                    .text_color(p.danger)
                    .child(err.clone()),
            );
        }

        if count == 0 {
            let empty_msg = if self.loading_directory[pane_idx] {
                "Carregando pasta…".to_string()
            } else if !pane.filter.is_empty() {
                format!("Nenhum item encontrado para '{}'", pane.filter)
            } else {
                "Pasta vazia — arraste arquivos aqui ou pressione Ctrl+Shift+N para criar uma pasta"
                    .into()
            };
            return wrapper.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(20.0))
                    .text_size(okami_ui::typeface::text_px(12.0))
                    .text_color(p.text_muted)
                    .child(empty_msg),
            );
        }

        let scroll_handle = pane.scroll.clone();
        let grid=self.grid;
        let stride=self.grid_columns[pane_idx];
        let list_id: ElementId = (if grid {"grid-ul"}else{"dir-ul"}, pane_idx).into();

        wrapper = wrapper.child(
            uniform_list(
                list_id,
                count.div_ceil(stride),
                cx.processor(move |this, range: Range<usize>, _window, cx| {
                    let p = this.palette;
                    let cols = this.config.columns.clone();
                    let cut_set: HashSet<PathBuf> = this
                        .clipboard
                        .as_ref()
                        .filter(|c| c.op == ClipOp::Cut)
                        .map(|c| c.paths.iter().cloned().collect())
                        .unwrap_or_default();
                    let selected_ordered = if this.panes[pane_idx].selected.is_empty() {
                        None
                    } else {
                        Some(this.panes[pane_idx].selected_paths_ordered())
                    };

                    let selected_dirs = std::sync::Arc::new(if selected_ordered.is_some() {
                        let pane = &this.panes[pane_idx];
                        pane.rows.iter().filter(|r| r.entry.is_dir && pane.selected.contains(&r.entry.path))
                            .map(|r| r.entry.path.clone()).collect::<std::collections::HashSet<_>>()
                    } else { Default::default() });
                    let mut items = Vec::with_capacity(range.len());
                    for line in range {
                        let mut strip=div().flex().flex_row().w_full();
                        for idx in line*stride..((line+1)*stride).min(count) {

                        let Some(row) = this.panes[pane_idx].rows.get(idx).cloned() else {
                            continue;
                        };
                        let entry = &row.entry;
                        let is_selected = this.panes[pane_idx].selected.contains(&entry.path);
                        let is_cursor = this.panes[pane_idx].cursor_idx == Some(idx)
                            && this.active_pane == pane_idx;
                        let is_cut = cut_set.contains(&entry.path);
                        let dir_cached_size = if entry.is_dir {
                            this.dir_sizes.get(&entry.path).copied()
                        } else {
                            None
                        };

                        let row_bg = if is_selected {
                            p.selected
                        } else {
                            p.bg
                        };

                        let drag_paths = if is_selected {
                            selected_ordered
                                .clone()
                                .unwrap_or_else(|| vec![entry.path.clone()])
                        } else {
                            vec![entry.path.clone()]
                        };
                        let drag_label = if drag_paths.len() == 1 {
                            entry.name.clone()
                        } else {
                            format!("{} itens", drag_paths.len())
                        };
                        let dirs = selected_dirs.clone();
                        let drag_payload = DraggedFiles {
                            paths: drag_paths,
                            label: drag_label,
                        };
                        let ghost_palette = p;

                        let row_path = entry.path.clone();
                        let row_is_dir = entry.is_dir;
                        let row_expanded = row.is_expanded;
                        let chevron_path = entry.path.clone();
                        let highlight_drop = row_is_dir || this.panes[pane_idx].filter_recursive;
                        let drop_dir = if row.entry.is_dir {
                            row.entry.path.clone()
                        } else {
                            row.parent_dir.clone()
                        };

                        let can_preview_img = !entry.is_dir
                            && is_previewable_image(&entry.path)
                            && !is_gvfs_path(&entry.path);
                        let hover_path = entry.path.clone();
                        let hover_name = entry.name.clone();
                        let hover_size = entry.size;

                        let indent_px = (row.depth as f32) * 18.0;

                        let mut name_cell = div()
                            .flex_1()
                            .min_w(px(140.0))
                            .h_full()
                            .px(px(6.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .overflow_x_hidden();

                        if row.depth > 0 {
                            let mut guides = div()
                                .w(px(indent_px))
                                .h_full()
                                .flex_shrink_0()
                                .flex()
                                .flex_row();
                            for _ in 0..row.depth {
                                guides = guides.child(
                                    div()
                                        .w(px(18.0))
                                        .h_full()
                                        .pl(px(8.0))
                                        .child(div().w(px(1.0)).h_full().bg(p.border_subtle)),
                                );
                            }
                            name_cell = name_cell.child(guides);
                        }

                        if row.entry.is_dir {
                            name_cell = name_cell.child(
                                div()
                                    .id(("chev", pane_idx * 1_000_000 + idx))
                                    .w(px(18.0))
                                    .h(px(20.0))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(p.radius))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(if row.is_expanded { p.text } else { p.text_muted })
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.hover).text_color(p.text))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.active_pane = pane_idx;
                                            this.toggle_expand_dir(
                                                pane_idx,
                                                chevron_path.clone(),
                                                cx,
                                            );
                                            cx.notify();
                                        }),
                                    )
                                    .child(if row.is_expanded { "▾" } else { "▸" }),
                            );
                        } else {
                            name_cell = name_cell.child(div().w(px(18.0)).flex_shrink_0());
                        }

                        let icon_color = if is_cut {
                            p.text_muted
                        } else if entry.is_dir {
                            p.text
                        } else {
                            p.text_muted
                        };

                        name_cell = name_cell
                            .child(
                                div()
                                    .w(px(18.0))
                                    .flex_shrink_0()
                                    .text_size(okami_ui::typeface::text_px(12.5))
                                    .text_color(icon_color)
                                    .child(if entry.is_dir {
                                        okami_ui::icons::glyph("folder",if row.is_expanded{"󰝰"}else{entry.icon})
                                    } else {
                                        let ext=entry.path.extension().and_then(|e|e.to_str()).unwrap_or("").to_lowercase();
                                        okami_ui::icons::glyph(&format!("ext.{ext}"),&okami_ui::icons::glyph("file",entry.icon))
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .overflow_x_hidden()
                                    .whitespace_nowrap()
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .font_weight(if entry.is_dir {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if is_cut || entry.is_hidden {
                                        p.text_muted
                                    } else {
                                        p.text
                                    })
                                    .child(if entry.is_symlink {
                                        format!("{} ↗", entry.name)
                                    } else {
                                        entry.name.clone()
                                    }),
                            );

                        if is_cut {
                            name_cell = name_cell.child(
                                div()
                                    .px(px(4.0))
                                    .py(px(1.0))
                                    .ml(px(4.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .text_size(okami_ui::typeface::text_px(8.5))
                                    .text_color(p.text_muted)
                                    .child("RECORTADO"),
                            );
                        }

                        let mut row_el = div()
                            .id(("file-row", pane_idx * 1_000_000 + idx))
                            .w_full()
                            .h(px(27.0))
                            .px(px(6.0))
                            .bg(row_bg)
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .when(is_cursor, |d| d.border_l_2().border_color(p.accent))
                            .flex()
                            .flex_row()
                            .items_center()
                            .cursor_pointer()
                            .hover(|s| if is_selected { s } else { s.bg(p.hover) })
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if can_preview_img && !this.preview_mode {
                                    if *hovered {
                                        if this
                                            .hover_preview
                                            .as_ref()
                                            .is_none_or(|hp| hp.path != hover_path)
                                        {
                                            this.load_hover_dimensions(hover_path.clone(), cx);
                                            let dims = None;
                                            this.hover_preview = Some(ImagePreview {
                                                path: hover_path.clone(),
                                                name: hover_name.clone(),
                                                size_bytes: hover_size,
                                                dims,
                                            });
                                            cx.notify();
                                        }
                                    } else if this
                                        .hover_preview
                                        .as_ref()
                                        .is_some_and(|hp| hp.path == hover_path)
                                    {
                                        this.hover_preview = None;
                                        cx.notify();
                                    }
                                } else if *hovered && this.hover_preview.is_some() {
                                    this.hover_preview = None;
                                    cx.notify();
                                }
                            }))
                            .on_drag(drag_payload, move |drag, _offset, _window, cx| {
                                cx.new(|_| DragGhost {
                                    drag: drag.clone(),
                                    palette: ghost_palette,
                                })
                            })
                            .external_drag_payload::<DraggedFiles>(move |drag, _window, _cx| {
                                Some(ExternalDragPayload::Files(FileDragPaths::new(
                                    drag.paths.iter().map(|p| (p.clone(), if drag.paths.len()==1 {row_is_dir} else {dirs.contains(p)})),
                                )))
                            })
                            .drag_over::<DraggedFiles>(move |s, _, _, _| {
                                if highlight_drop {
                                    s.bg(p.selected).border_1().border_color(p.accent)
                                } else {
                                    s
                                }
                            })
                            .drag_over::<ExternalPaths>(move |s, _, _, _| {
                                if highlight_drop {
                                    s.bg(p.selected).border_1().border_color(p.accent)
                                } else {
                                    s
                                }
                            })
                            .on_drop({
                                let drop_dir_int = drop_dir.clone();
                                cx.listener(move |this, drag: &DraggedFiles, window, cx| {
                                    cx.stop_propagation();
                                    let mods = window.modifiers();
                                    this.perform_drop(
                                        drag,
                                        drop_dir_int.clone(),
                                        mods.shift,
                                        mods.control,
                                        cx,
                                    );
                                })
                            })
                            .on_drop(cx.listener(move |this, ext: &ExternalPaths, window, cx| {
                                cx.stop_propagation();
                                let mods = window.modifiers();
                                let drag = DraggedFiles {
                                    paths: ext.paths().to_vec(),
                                    label: String::new(),
                                };
                                this.perform_drop(
                                    &drag,
                                    drop_dir.clone(),
                                    mods.shift,
                                    mods.control,
                                    cx,
                                );
                            }))
                            .on_mouse_down(
                                MouseButton::Middle,
                                cx.listener({
                                    let mid_p = row_path.clone();
                                    move |this, _, _, cx| {
                                        if row_is_dir {
                                            cx.stop_propagation();
                                            this.open_new_tab(
                                                pane_idx,
                                                PaneLocation::Dir(mid_p.clone()),
                                                cx,
                                            );
                                        }
                                    }
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, w, cx| {
                                    this.focus_handle.focus(w, cx);
                                    this.close_all_menus();
                                    this.select_row(
                                        pane_idx,
                                        idx,
                                        ev.modifiers.control,
                                        ev.modifiers.shift,
                                        cx,
                                    );
                                    if ev.click_count >= 2 {
                                        this.open_row_at(pane_idx, idx, cx);
                                    }
                                    cx.notify();
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.active_pane = pane_idx;
                                    this.close_all_menus();
                                    this.hover_preview = None;
                                    if !this.panes[pane_idx].selected.contains(&row_path) {
                                        this.select_row(pane_idx, idx, false, false, cx);
                                    }
                                    this.context_menu = Some(ContextMenu {
                                        pane: pane_idx,
                                        position: ev.position,
                                        target_path: Some(row_path.clone()),
                                        target_is_dir: row_is_dir,
                                        target_is_expanded: row_expanded,
                                    });
                                    cx.notify();
                                }),
                            );

                        if grid {
                            row_el=row_el.w(relative(1./stride as f32)).min_w(px(0.)).h(px(104.))
                                .flex_col().justify_center().gap_1().overflow_hidden().border_r_1()
                                .child(div().text_size(px(30.)).text_color(icon_color).child(entry.icon))
                                .child(div().max_w_full().truncate().text_size(px(12.)).text_color(if is_cut || entry.is_hidden {p.text_muted}else{p.text}).child(entry.name.clone()))
                                .child(div().text_size(px(10.)).text_color(p.text_muted).child(if entry.is_dir {"Pasta".to_owned()}else{format_size(entry.size)}));
                            strip=strip.child(row_el);
                            continue;
                        }
                        let mut name_cell_opt = Some(name_cell);
                        for &col_kind in &this.config.column_order {
                            if !cols.is_visible(col_kind) {
                                continue;
                            }
                            match col_kind {
                                ColumnKind::Name => {
                                    if let Some(nc) = name_cell_opt.take() {
                                        row_el = row_el.child(nc);
                                    }
                                }
                                ColumnKind::Size => {
                                    let sz_str = if entry.is_dir {
                                        let items_lbl = match entry.dir_items {
                                            Some(1001) => "1000+ itens".into(),
                                            Some(1) => "1 item".into(),
                                            Some(n) => format!("{n} itens"),
                                            None => "—".into(),
                                        };
                                        match dir_cached_size {
                                            Some(bytes) if bytes > 0 => {
                                                format!("{items_lbl} · {}", format_size(bytes))
                                            }
                                            _ => items_lbl,
                                        }
                                    } else {
                                        format_size(entry.size)
                                    };
                                    let col_w = this.config.column_width(ColumnKind::Size).unwrap_or(142.0);
                                    row_el = row_el.child(
                                        div()
                                            .w(px(col_w))
                                            .flex_shrink_0()
                                            .px(px(6.0))
                                            .flex()
                                            .justify_end()
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .text_color(p.text_muted)
                                            .child(sz_str),
                                    );
                                }
                                ColumnKind::Kind => {
                                    let col_w = this.config.column_width(ColumnKind::Kind).unwrap_or(124.0);
                                    row_el = row_el.child(
                                        div()
                                            .w(px(col_w))
                                            .flex_shrink_0()
                                            .px(px(6.0))
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .text_color(p.text_muted)
                                            .child(entry.kind_label.clone()),
                                    );
                                }
                                ColumnKind::Extension => {
                                    let col_w = this.config.column_width(ColumnKind::Extension).unwrap_or(64.0);
                                    row_el = row_el.child(
                                        div()
                                            .w(px(col_w))
                                            .flex_shrink_0()
                                            .px(px(6.0))
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .text_color(p.text_muted)
                                            .child(if entry.extension.is_empty() {
                                                "—".into()
                                            } else {
                                                entry.extension.clone()
                                            }),
                                    );
                                }
                                ColumnKind::Modified => {
                                    let col_w = this.config.column_width(ColumnKind::Modified).unwrap_or(128.0);
                                    row_el = row_el.child(
                                        div()
                                            .w(px(col_w))
                                            .flex_shrink_0()
                                            .px(px(6.0))
                                            .flex()
                                            .justify_end()
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .text_color(p.text_muted)
                                            .child(format_timestamp(entry.modified_secs)),
                                    );
                                }
                                ColumnKind::Created => {
                                    let col_w = this.config.column_width(ColumnKind::Created).unwrap_or(128.0);
                                    row_el = row_el.child(
                                        div()
                                            .w(px(col_w))
                                            .flex_shrink_0()
                                            .px(px(6.0))
                                            .flex()
                                            .justify_end()
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .text_color(p.text_muted)
                                            .child(
                                                entry
                                                    .created_secs
                                                    .map(format_timestamp)
                                                    .unwrap_or_else(|| "—".into()),
                                            ),
                                    );
                                }
                                ColumnKind::Permissions => {
                                    let col_w = this.config.column_width(ColumnKind::Permissions).unwrap_or(94.0);
                                    row_el = row_el.child(
                                        div()
                                            .w(px(col_w))
                                            .flex_shrink_0()
                                            .px(px(6.0))
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .text_color(p.text_muted)
                                            .child(format_permissions(
                                                entry.mode,
                                                entry.is_dir,
                                                entry.is_symlink,
                                            )),
                                    );
                                }
                                ColumnKind::Owner => {
                                    let col_w = this.config.column_width(ColumnKind::Owner).unwrap_or(96.0);
                                    row_el = row_el.child(
                                        div()
                                            .w(px(col_w))
                                            .flex_shrink_0()
                                            .px(px(6.0))
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .text_size(okami_ui::typeface::text_px(10.5))
                                            .text_color(p.text_muted)
                                            .child(entry.owner_str.clone()),
                                    );
                                }
                            }
                        }

                        strip=strip.child(row_el);
                        }
                        items.push(strip);
                    }
                    items
                }),
            )
            .track_scroll(&scroll_handle)
            .flex_1()
            .w_full(),
        );

        wrapper
    }

    // =========================================================================
    // FLOATING OVERLAYS (Image Hover Preview, Columns Popover, Context Menu, SSH Modal)
    // =========================================================================

    fn render_image_preview_popup(&self, preview: &ImagePreview) -> impl IntoElement {
        let p = self.palette;
        let meta_line = match preview.dims {
            Some((w, h)) => format!("{w} × {h} · {}", format_size(preview.size_bytes)),
            None => format_size(preview.size_bytes),
        };

        div()
            .id("img-hover-preview")
            .absolute()
            .bottom(px(40.0))
            .right(px(18.0))
            .w(px(286.0))
            .p(px(8.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.card_radius))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .w_full()
                    .h(px(200.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .rounded(px(p.radius))
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .child(
                        img(preview.path.clone())
                            .max_w(px(268.0))
                            .max_h(px(196.0))
                            .object_fit(ObjectFit::Contain),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .overflow_x_hidden()
                            .whitespace_nowrap()
                            .child(preview.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .text_color(p.text_muted)
                            .child(meta_line),
                    ),
            )
    }

    fn render_undo_banner(&self, banner: &UndoBanner, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let ratio = banner.remaining_ratio();
        let secs = banner.remaining_secs();

        div()
            .id("undo-timer-popup")
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .absolute()
            .bottom(px(40.0))
            .right(px(18.0))
            .w(px(350.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.card_radius))
            .shadow_lg()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_x_hidden()
                            .whitespace_nowrap()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text)
                            .child(banner.label.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("undo-popup-btn")
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(99.0))
                                    .bg(p.accent)
                                    .text_color(p.accent_fg)
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .font_weight(FontWeight::BOLD)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        cx.stop_propagation();
                                        this.focus_handle.focus(w, cx);
                                        this.perform_undo(cx);
                                        cx.notify();
                                    }))
                                    .child(format!("↩ Desfazer ({:.0}s)", secs.ceil())),
                            )
                            .child(
                                div()
                                    .id("undo-popup-close")
                                    .px(px(4.0))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(p.text_muted)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(p.text))
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        cx.stop_propagation();
                                        this.focus_handle.focus(w, cx);
                                        this.undo_banner = None;
                                        cx.notify();
                                    }))
                                    .child("✕"),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(3.0))
                    .bg(p.bar_track)
                    .child(div().h_full().w(relative(ratio)).bg(p.accent)),
            )
    }

    // =========================================================================
    // TRANSFER PROGRESS BAR + DEVICE TOOLS MENU + REPORT & FORMAT MODALS
    // =========================================================================

    fn render_transfer_bar(
        &self,
        prog: &Arc<TransferProgress>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let (title, current, bytes_done, bytes_total, files_done, files_total, indet, elapsed) =
            prog.snapshot();

        let ratio = if !indet && bytes_total > 0 {
            (bytes_done as f32 / bytes_total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let metrics = if !indet && bytes_total > 0 {
            let pct = (ratio * 100.0).round() as u32;
            let bps = bytes_done as f64 / elapsed;
            let eta = if bps > 100.0 && bytes_total > bytes_done {
                format!(" · ~{}", format_eta((bytes_total - bytes_done) as f64 / bps))
            } else {
                String::new()
            };
            let files_part = if files_total > 1 {
                format!(" ({files_done}/{files_total})")
            } else {
                String::new()
            };
            format!(
                "{} / {} · {}% · {}/s{}{}",
                format_size(bytes_done),
                format_size(bytes_total),
                pct,
                format_size(bps as u64),
                eta,
                files_part
            )
        } else {
            format!("Em andamento · {}", format_eta(elapsed))
        };

        let cancel_prog = prog.clone();
        div()
            .w_full()
            .px(px(10.0))
            .py(px(7.0))
            .bg(p.surface_alt)
            .border_t_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .overflow_x_hidden()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text)
                                    .whitespace_nowrap()
                                    .child(title),
                            )
                            .when(!current.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_color(p.text_muted)
                                        .overflow_x_hidden()
                                        .whitespace_nowrap()
                                        .child(format!("— {current}")),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .text_color(p.text)
                                    .whitespace_nowrap()
                                    .child(metrics),
                            )
                            .when(!indet, |d| {
                                d.child(
                                    div()
                                        .id("transfer-cancel")
                                        .px(px(7.0))
                                        .py(px(1.5))
                                        .bg(p.danger_bg)
                                        .border_1()
                                        .border_color(p.danger)
                                        .text_color(p.danger)
                                        .rounded(px(p.radius))
                                        .text_size(okami_ui::typeface::text_px(9.5))
                                        .font_weight(FontWeight::BOLD)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cancel_prog.cancel();
                                            this.set_toast("Cancelando transferência...", false);
                                            cx.notify();
                                        }))
                                        .child("Cancelar"),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(6.0))
                    .bg(p.bar_track)
                    .rounded(px(99.0))
                    .overflow_hidden()
                    .child(if indet {
                        let phase = ((elapsed * 0.7) % 1.0) as f32;
                        div()
                            .h_full()
                            .w(relative(0.32))
                            .ml(relative(phase * 0.68))
                            .bg(p.bar_fill)
                    } else {
                        div().h_full().w(relative(ratio)).bg(p.bar_fill)
                    }),
            )
    }

    fn render_preview_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        let header = div()
            .w_full()
            .h(px(34.0))
            .px(px(10.0))
            .bg(p.surface_alt)
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text)
                    .child("Inspetor"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .when_some(self.quick_look.as_ref().map(|q| q.path.clone()), |d, open_path| {
                        d.child(
                            div()
                                .id("preview-open-btn")
                                .cursor_pointer()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(p.radius))
                                .border_1()
                                .border_color(p.border_subtle)
                                .bg(p.surface)
                                .hover(|s| s.bg(p.hover).border_color(p.border))
                                .text_size(okami_ui::typeface::text_px(10.0))
                                .text_color(p.text)
                                .on_click(cx.listener(move |_, _, _, _| {
                                    let _ = open_with_default_app(&open_path);
                                }))
                                .child("Abrir"),
                        )
                    })
                    .child(
                        div()
                            .id("preview-close-btn")
                            .cursor_pointer()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(p.radius))
                            .border_1()
                            .border_color(p.border_subtle)
                            .bg(p.surface)
                            .hover(|s| s.bg(p.hover).border_color(p.border))
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.text_muted)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_preview_mode(cx);
                                window.focus(&this.focus_handle, cx);
                            }))
                            .child("✕"),
                    ),
            );

        let content = if let Some(ql) = self.quick_look.as_ref() {
            let body_el = match &ql.body {
                QuickLookKind::Image { dims } => {
                    let dim_lbl = dims
                        .map(|(w, h)| format!("{w} × {h} px"))
                        .unwrap_or_default();
                    div()
                        .flex_1()
                        .w_full()
                        .min_h(px(180.0))
                        .bg(p.surface_alt)
                        .border_1()
                        .border_color(p.border_subtle)
                        .rounded(px(p.radius))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(6.0))
                        .p(px(10.0))
                        .child(
                            img(ql.path.clone())
                                .max_w(px(300.0))
                                .max_h(px(320.0))
                                .object_fit(ObjectFit::Contain),
                        )
                        .when(!dim_lbl.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .text_color(p.text_muted)
                                    .child(dim_lbl),
                            )
                        })
                        .into_any_element()
                }
                QuickLookKind::Text {
                    content,
                    line_count,
                    truncated,
                } => div()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("ql-text-scroll")
                            .flex_1()
                            .w_full()
                            .p(px(10.0))
                            .bg(p.surface_alt)
                            .border_1()
                            .border_color(p.border_subtle)
                            .rounded(px(p.radius))
                            .overflow_y_scroll()
                            .track_scroll(&self.quick_look_scroll)
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(p.text)
                            .child(content.clone()),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.text_muted)
                            .child(if *truncated {
                                format!("Mostrando início ({line_count}+ linhas · truncado)")
                            } else {
                                format!("{line_count} linhas")
                            }),
                    )
                    .into_any_element(),
                QuickLookKind::Directory {
                    item_count,
                    size_bytes,
                    sample_items,
                } => {
                    let sz_lbl = size_bytes
                        .map(format_size)
                        .unwrap_or_else(|| "—".into());
                    let listing = if sample_items.is_empty() {
                        "(Pasta vazia)".to_string()
                    } else {
                        sample_items.join("\n")
                    };
                    div()
                        .flex_1()
                        .w_full()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .gap(px(10.0))
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .text_color(p.text_muted)
                                .child(format!("Itens: {item_count}"))
                                .child(format!("Tamanho: {sz_lbl}")),
                        )
                        .child(
                            div()
                                .id("ql-dir-scroll")
                                .flex_1()
                                .w_full()
                                .p(px(10.0))
                                .bg(p.surface_alt)
                                .border_1()
                                .border_color(p.border_subtle)
                                .rounded(px(p.radius))
                                .overflow_y_scroll()
                                .track_scroll(&self.quick_look_scroll)
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .text_color(p.text)
                                .child(listing),
                        )
                        .into_any_element()
                }
                QuickLookKind::Info { summary } => div()
                    .id("ql-info-scroll")
                    .flex_1()
                    .w_full()
                    .p(px(10.0))
                    .bg(p.surface_alt)
                    .border_1()
                    .border_color(p.border_subtle)
                    .rounded(px(p.radius))
                    .overflow_y_scroll()
                    .track_scroll(&self.quick_look_scroll)
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .text_color(p.text)
                    .child(summary.clone())
                    .into_any_element(),
            };

            div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(12.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text)
                                .child(ql.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(10.0))
                                .text_color(p.text_muted)
                                .child(format!(
                                    "{} · {} · {}",
                                    ql.kind_label, ql.size_str, ql.modified_str
                                )),
                        )
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(9.5))
                                .text_color(p.text_muted)
                                .child(format!("Permissões: {}", ql.perms_str)),
                        ),
                )
                .child(body_el)
                .into_any_element()
        } else {
            div()
                .flex_1()
                .w_full()
                .p(px(16.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(22.0))
                        .text_color(p.text_muted)
                        .child("󰈈"),
                )
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(11.0))
                        .text_color(p.text_muted)
                        .child("Selecione um item para visualizar a prévia"),
                )
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .text_color(p.text_muted)
                        .child("Espaço ou Esc para fechar"),
                )
                .into_any_element()
        };

        div()
            .id("preview-panel")
            .w(px(340.0))
            .h_full()
            .flex_shrink_0()
            .bg(p.bg)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .child(content)
    }

    // =========================================================================
    // BOTTOM STATUS BAR
    // =========================================================================

    fn render_statusbar(&self) -> impl IntoElement {
        let p = self.palette;
        let pane = &self.panes[self.active_pane];

        let left_info = if let Some(zip) = &pane.zip_view {
            format!("ZIP · {} item(ns)", zip.visible.len())
        } else { match &pane.location {
            PaneLocation::Dir(_) => {
                let total = pane.rows.len();
                let sel_paths = pane.selected_paths_ordered();
                if self.searching[self.active_pane] {format!("Buscando… · {total} encontrado(s)")}
                else if self.skipped[self.active_pane]>0 {format!("{total} resultado(s) · {} inacessível(is)",self.skipped[self.active_pane])}
                else if sel_paths.is_empty() {
                    format!("{total} item(ns)")
                } else {
                    let sel_bytes: u64 = pane
                        .rows
                        .iter()
                        .filter(|r| pane.selected.contains(&r.entry.path))
                        .map(|r| {
                            if r.entry.is_dir {
                                self.dir_sizes.get(&r.entry.path).copied().unwrap_or(0)
                            } else {
                                r.entry.size
                            }
                        })
                        .sum();
                    if sel_bytes > 0 {
                        format!(
                            "{total} itens · {} selecionado(s) ({})",
                            sel_paths.len(),
                            format_size(sel_bytes)
                        )
                    } else {
                        format!("{total} itens · {} selecionado(s)", sel_paths.len())
                    }
                }
            }
            PaneLocation::Devices => {
                format!("{} disco(s) físico(s) conectado(s)", self.storage.disks.len())
            }
            PaneLocation::Trash => format!("{} item(ns) na Lixeira", pane.trash_rows.len()),
            PaneLocation::Recent => format!("{} arquivo(s) recente(s)", pane.recent_rows.len()),
        }};

        let clip_badge = self.clipboard.as_ref().map(|c| {
            let icon = if c.op == ClipOp::Copy { "󰆏" } else { "󰆐" };
            let verb = if c.op == ClipOp::Copy {
                "copiado(s)"
            } else {
                "recortado(s)"
            };
            format!("{icon} {} {verb} (Ctrl+V)", c.paths.len())
        });

        let free_space_info = self.free_space[self.active_pane].map(|(avail, total)| {
            format!("{} livres / {}", format_size(avail), format_size(total))
        });

        div()
            .w_full()
            .h(px(26.0))
            .px(px(10.0))
            .bg(p.surface_alt)
            .border_t_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .text_size(okami_ui::typeface::text_px(10.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(div().text_color(p.text).child(left_info))
                    .when_some(self.watch_problem[self.active_pane],|d,issue|d.child(div().text_color(p.text).child(issue.label())))
                    .when_some(clip_badge, |d, b| {
                        d.child(
                            div()
                                .px(px(7.0))
                                .py(px(1.0))
                                .bg(p.bg)
                                .border_1()
                                .border_color(p.border_subtle)
                                .rounded(px(99.0))
                                .text_color(p.text)
                                .child(b),
                        )
                    })
                    .when_some(self.busy_label.clone(), |d, b| {
                        d.child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.warn)
                                .child(format!("󰔟 {b}")),
                        )
                    })
                    .when_some(self.toast.as_ref(), |d, t| {
                        d.child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if t.is_error { p.danger } else { p.ok })
                                .child(t.text.clone()),
                        )
                    }),
            )
            .when_some(free_space_info, |d, info| {
                d.child(
                    div()
                        .text_color(p.text_muted)
                        .whitespace_nowrap()
                        .child(info),
                )
            })
    }

}

impl Render for TanaView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sig = Palette::current_signature();
        if sig != self.theme_sig {
            self.theme_sig = sig;
            self.palette = Palette::current();
        }
        let p = self.palette;
        let split = self.config.split_view;

        let pane_width = (f32::from(window.viewport_size().width) - self.config.sidebar_width
            - 32.0 - if self.preview_mode {341.0} else {0.0}).max(1.0);
        for idx in 0..2 {
            let share=if !split {1.0} else if idx==0 {self.config.split_ratio}else{1.0-self.config.split_ratio};
            let columns=if self.grid && matches!(self.panes[idx].location,PaneLocation::Dir(_)) {
                grid_column_count(pane_width, share)
            } else {1};
            if self.grid_columns[idx]!=columns {
                self.grid_columns[idx]=columns;
                self.panes[idx].scroll.scroll_to_item(self.panes[idx].cursor_idx.unwrap_or(0)/columns,ScrollStrategy::Nearest);
            }
        }
        let mut root = div()
            .id("tana-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_modifiers_changed(cx.listener(|_, _, _, cx| {
                cx.notify();
            }))
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                if let Some((col, start_x, start_w, sign)) = this.resizing_col {
                    if ev.pressed_button == Some(MouseButton::Left) {
                        let visible = this.config.visible_columns();
                        let other_fixed: f32 = visible
                            .iter()
                            .filter(|&&c| c != col)
                            .filter_map(|&c| this.config.column_width(c))
                            .sum();
                        let avail = if this.config.split_view {
                            pane_width * 0.5
                        } else {
                            pane_width
                        };
                        let max_w = (avail - 160.0 - other_fixed).clamp(56.0, 520.0);
                        let dx = f32::from(ev.position.x) - start_x;
                        let next_w = apply_column_resize_delta(start_w, dx, sign, max_w);
                        this.config.set_column_width(col, next_w);
                    } else {
                        this.resizing_col = None;
                        this.config.save();
                    }
                    cx.notify();
                    return;
                }
                if let Some((start,ratio))=this.split_drag {
                    if ev.pressed_button==Some(MouseButton::Left) {
                        let min=(180.0/pane_width).min(0.45);
                        this.config.split_ratio=(ratio+(f32::from(ev.position.x)-start)/pane_width).clamp(min,1.0-min);
                    } else {this.split_drag=None;this.config.save();}
                    cx.notify();
                    return;
                }
                if this.resizing_sidebar {
                    if ev.pressed_button != Some(MouseButton::Left) {
                        this.resizing_sidebar = false;
                        this.config.save();
                        cx.notify();
                        return;
                    }
                    let next_w = (f32::from(ev.position.x) - 6.0).clamp(180.0, 420.0);
                    if (next_w - this.config.sidebar_width).abs() >= 1.0 {
                        this.config.sidebar_width = next_w;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _ev: &MouseUpEvent, _, cx| {
                if this.resizing_col.take().is_some() {
                    this.config.save();
                    cx.notify();
                }
                if this.split_drag.take().is_some() {this.config.save();}
                if this.resizing_sidebar {
                    this.resizing_sidebar = false;
                    this.config.save();
                    cx.notify();
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.context_menu.is_some()
                    || this.sidebar_menu.is_some()
                    || this.columns_menu_open
                    || this.device_tools_menu.is_some()
                {
                    this.close_all_menus();
                    cx.notify();
                }
            }))
            .relative()
            .w_full()
            .h_full()
            .p(px(6.0))
            .gap(px(6.0))
            .bg(p.rail)
            .text_color(p.text)
            .font_family(p.font_family)
            .flex()
            .flex_row()
            .overflow_hidden();

        let mut panes_area = div()
            .flex_1()
            .min_w(px(220.0))
            .w_full()
            .flex()
            .flex_row()
            .overflow_hidden()
            .child(self.render_pane(0, cx));

        if split {
            panes_area = panes_area
                .child(div().id("pane-divider").w(px(8.)).h_full().flex_shrink_0().cursor_col_resize()
                    .flex().items_center().justify_center().bg(p.rail).hover(move|s|s.bg(p.hover))
                    .child(div().w(px(2.)).h(px(42.)).rounded_full().bg(p.accent))
                    .on_mouse_down(MouseButton::Left,cx.listener(|v,e:&MouseDownEvent,_,cx|{
                        if e.click_count>=2 {v.config.split_ratio=0.5;v.split_drag=None;v.config.save();}
                        else {v.split_drag=Some((e.position.x.into(),v.config.split_ratio));}
                        cx.stop_propagation();cx.notify();
                    })))
                .child(self.render_pane(1, cx));
        }
        if self.preview_mode {
            panes_area = panes_area
                .child(div().w(px(1.0)).h_full().bg(p.border_subtle).flex_shrink_0())
                .child(self.render_preview_panel(cx));
        }

        let sidebar_shell = div()
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .child(self.render_sidebar(cx))
            .child(
                div()
                    .id("sidebar-resize-handle")
                    .w(px(4.0))
                    .flex_shrink_0()
                    .h_full()
                    .bg(p.rail)
                    .flex()
                    .justify_center()
                    .cursor_col_resize()
                    .hover(|s| s.bg(p.hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if ev.click_count >= 2 {
                                this.config.sidebar_width = 244.0;
                                this.config.save();
                                this.resizing_sidebar = false;
                            } else {
                                this.resizing_sidebar = true;
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(if self.resizing_sidebar { 2.0 } else { 1.0 }))
                            .h_full()
                            .bg(if self.resizing_sidebar {
                                p.accent
                            } else {
                                p.rail
                            }),
                    ),
            );

        let mut main_card = ardia_card(&p)
            .flex_1()
            .min_w(px(260.0))
            .h_full()
            .flex()
            .flex_col()
            .child(self.render_toolbar(f32::from(window.viewport_size().width)-self.config.sidebar_width,cx))
            .child(panes_area);

        if let Some(prog) = self.active_transfer.clone() {
            main_card = main_card.child(self.render_transfer_bar(&prog, cx));
        }
        main_card = main_card.child(self.render_statusbar());

        root = root.child(sidebar_shell).child(main_card);

        // Hover Image Preview Popup (bottom-right above statusbar so it never blocks clicking!)
        if let Some(preview) = self.hover_preview.as_ref().filter(|_| !self.preview_mode) {
            if self.context_menu.is_none()
                && self.sidebar_menu.is_none()
                && self.device_tools_menu.is_none()
                && self.tool_report.is_none()
                && self.undo_banner.is_none()
                && self.properties_modal.is_none()
                && self.open_with_modal.is_none()
                && matches!(self.input_mode, InputMode::None)
            {
                root = root.child(self.render_image_preview_popup(preview));
            }
        }
        if let Some(banner) = self.undo_banner.clone() {
            root = root.child(self.render_undo_banner(&banner, cx));
        }
        if self.columns_menu_open {
            root = root.child(self.render_columns_popover(cx));
        }
        if let Some(menu) = self.context_menu.clone() {
            root = root.child(self.render_context_menu(&menu, window, cx));
        }
        if let Some(smenu) = self.sidebar_menu.clone() {
            root = root.child(self.render_sidebar_context_menu(&smenu, window, cx));
        }
        if let Some(dmenu) = self.device_tools_menu.clone() {
            root = root.child(self.render_device_tools_menu(&dmenu, window, cx));
        }
        if let Some(ow) = self.open_with_modal.as_ref() {
            root = root.child(self.render_open_with_modal(ow, cx));
        }
        if let Some(props) = self.properties_modal.as_ref() {
            root = root.child(self.render_properties_modal(props, cx));
        }
        if let Some(report) = self.tool_report.clone() {
            root = root.child(self.render_tool_report_modal(&report, cx));
        }
        if let InputMode::AddSsh(form) = self.input_mode.clone() {
            root = root.child(self.render_add_ssh_modal(&form, cx));
        }
        if let InputMode::FormatPartition(form) = self.input_mode.clone() {
            root = root.child(self.render_format_modal(&form, cx));
        }
        if let InputMode::BatchRename(form) = self.input_mode.clone() {
            root = root.child(self.render_batch_rename_modal(&form, cx));
        }

        if let Some(popup) = &self.archive_popup {
            root = root.child(self.render_archive_done(popup, cx));
        }
        root
    }
}

fn build_breadcrumb_segments(
    dir: &Path,
    home: &str,
    ssh_bookmarks: &[SshBookmark],
) -> Vec<(String, PathBuf)> {
    let mut segs = Vec::new();

    // Pretty breadcrumbs for GVFS SFTP mounts: "󰣀 servidor › var › log"
    if let Some((label, mount_root, sub)) = parse_gvfs_sftp_path(dir, ssh_bookmarks) {
        segs.push((format!("󰣀 {label}"), mount_root.clone()));
        let mut acc = mount_root;
        for comp in sub.components() {
            let part = comp.as_os_str().to_string_lossy().into_owned();
            if part == "/" || part.is_empty() {
                continue;
            }
            acc = acc.join(&part);
            segs.push((part, acc.clone()));
        }
        return segs;
    }

    let home_pb = PathBuf::from(home);
    if dir == home_pb {
        segs.push(("~".into(), home_pb));
        return segs;
    }
    if let Ok(rel) = dir.strip_prefix(&home_pb) {
        segs.push(("~".into(), home_pb.clone()));
        let mut acc = home_pb;
        for comp in rel.components() {
            let part = comp.as_os_str().to_string_lossy().into_owned();
            acc = acc.join(&part);
            segs.push((part, acc.clone()));
        }
        return segs;
    }

    segs.push(("/".into(), PathBuf::from("/")));
    let mut acc = PathBuf::from("/");
    for comp in dir.components() {
        let part = comp.as_os_str().to_string_lossy().into_owned();
        if part == "/" {
            continue;
        }
        acc = acc.join(&part);
        segs.push((part, acc.clone()));
    }
    segs
}

fn extract_raw_arg(args: &[String]) -> Option<String> {
    let bin_name = args
        .first()
        .and_then(|s| Path::new(s).file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let rest = if bin_name == "okami" {
        match (args.get(1).map(String::as_str), args.get(2).map(String::as_str)) {
            (Some(sub), _) if sub.eq_ignore_ascii_case("tana") => &args[2..],
            (Some("--app"), Some(sub)) if sub.eq_ignore_ascii_case("tana") => &args[3..],
            _ => &args[1..],
        }
    } else {
        args.get(1..).unwrap_or(&[])
    };
    rest.first().cloned()
}

pub(crate) fn run() {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let args: Vec<String> = std::env::args().collect();
    let raw_arg = extract_raw_arg(&args);
    if raw_arg.as_deref()==Some("--file-manager-service"){
        if let Err(e)=crate::file_manager::serve(){eprintln!("{e}")}
        return;
    }
    let start_devices = raw_arg.as_deref() == Some("--devices");
    let arg_path = if start_devices {
        None
    } else {
        raw_arg.and_then(|raw| if raw.starts_with("file:"){crate::file_manager::local(&raw)}else{Some(PathBuf::from(raw))})
    };

    application().run(move |cx: &mut App| {
        cx.spawn(async move |cx| {
            let (start_dir,config)=cx.background_executor().spawn(async move {
                let start_dir = arg_path
                    .and_then(|p| {
                        let canonical = fs::canonicalize(&p).unwrap_or(p);
                        if canonical.is_dir() {
                            Some(canonical)
                        } else {
                            canonical.parent().map(|d| d.to_path_buf())
                        }
                    })
                    .unwrap_or_else(|| PathBuf::from(&home));

                let config = AppConfig::load();
                (start_dir,config)
            }).await;
            cx.update(move |cx| {
                cx.on_window_closed(|cx, _id| {
                    if cx.windows().is_empty() {
                        cx.quit();
                    }
                })
                .detach();

                let bounds = Bounds::centered(None, size(px(1160.0), px(720.0)), cx);
                let opts = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_decorations: Some(WindowDecorations::Client),
                    app_id: Some("tana".into()),
                    titlebar: None,
                    focus: true,
                    show: true,
                    ..Default::default()
                };

                cx.open_window(opts, move |window, cx| {
                    window.set_window_title("Tana — Arquivos");
                    cx.activate(true);
                    cx.new(|cx| {
                        let mut view=TanaView::new(start_dir, start_devices, config, window, cx);
                        if args.iter().any(|a| a == "--inspect") {
                            view.preview_mode = true;
                        }
                        if let Some(i)=args.iter().position(|a|a=="--select"){
                            view.panes[0].selected.extend(args[i+1..].iter().take_while(|a| !a.starts_with("--")).map(PathBuf::from));
                        }
                        view
                    })
                })
                .detach_and_log_err(cx);
            });
        }).detach();
    });
}

#[cfg(test)]
mod tests {
    use super::extract_raw_arg;

    fn vec_s(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn cli_arg_supports_symlink_and_multicall() {
        assert_eq!(extract_raw_arg(&vec_s(&["tana"])), None);
        assert_eq!(
            extract_raw_arg(&vec_s(&["/usr/local/bin/tana", "/tmp"])),
            Some("/tmp".into())
        );
        assert_eq!(
            extract_raw_arg(&vec_s(&["tana", "--devices"])),
            Some("--devices".into())
        );
        assert_eq!(extract_raw_arg(&vec_s(&["okami", "tana"])), None);
        assert_eq!(
            extract_raw_arg(&vec_s(&["/usr/bin/okami", "tana", "/var/log"])),
            Some("/var/log".into())
        );
        assert_eq!(
            extract_raw_arg(&vec_s(&["okami", "tana", "--devices"])),
            Some("--devices".into())
        );
        assert_eq!(
            extract_raw_arg(&vec_s(&["okami", "--app", "tana", "/home"])),
            Some("/home".into())
        );
    }
}


fn apply_column_resize_delta(start_w: f32, dx: f32, sign: f32, max_w: f32) -> f32 {
    (start_w + dx * sign).clamp(56.0, max_w.max(56.0))
}

#[test]
fn column_resize_follows_pointer_both_sides_of_name_and_clamps() {
    // Coluna à direita de Name (sign = -1): puxar borda esquerda para a esquerda (dx = -30) aumenta +30
    assert_eq!(apply_column_resize_delta(140.0, -30.0, -1.0, 400.0), 170.0);
    assert_eq!(apply_column_resize_delta(140.0, 30.0, -1.0, 400.0), 110.0);
    // Coluna à esquerda de Name (sign = +1): puxar borda direita para a direita (dx = +30) aumenta +30
    assert_eq!(apply_column_resize_delta(140.0, 30.0, 1.0, 400.0), 170.0);
    // Clamp mínimo e máximo pela largura disponível do painel
    assert_eq!(apply_column_resize_delta(80.0, 100.0, -1.0, 400.0), 56.0);
    assert_eq!(apply_column_resize_delta(200.0, -300.0, -1.0, 320.0), 320.0);
}

fn grid_column_count(available: f32, share: f32) -> usize {
    ((available * share / 140.).floor() as usize).max(1)
}

#[test]
fn grid_columns_follow_split_and_inspector() {
    assert_eq!(grid_column_count(1400., 1.), 10);
    assert_eq!(grid_column_count(1400., 0.5), 5);
    assert_eq!(grid_column_count(1400. - 341., 0.5), 3);
    assert_eq!(grid_column_count(90., 0.2), 1);
}
