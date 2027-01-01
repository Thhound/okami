use std::fs;
use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent,
    ObjectFit, Pixels, Point, Render, ScrollStrategy, UniformListScrollHandle, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, div, img,
    prelude::*, px, rgba, size, uniform_list,
};
use gpui_platform::application;
use okami_core::atomic::write_atomic_str;
use okami_core::celular::open_celular;
use okami_core::instance::{runtime_pid_file, stop_previous_for};
use okami_theme::AppId;
use okami_ui::{
    app_brand_badge,
};

use crate::apps::{
    AppCategory, AppEntry, ClipEntry, copy_text, decode_cliphist_image_to_tmp, eval_calculator,
    launch_app, list_cliphist, restore_cliphist_entry, scan_desktop_apps, score_app,
    spawn_detached,
};
use crate::config::{
    MadoConfig, RAIL_BUILTIN_CHO, RAIL_BUILTIN_CLIP, RAIL_BUILTIN_POWER, RAIL_BUILTIN_TANA,
};
use crate::theme::Palette;

const WIDE_W: f32 = 948.0;
const COMPACT_W: f32 = 520.0;
const APPS_H: f32 = 580.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MadoMode {
    Apps,
    Power,
    Clipboard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PowerAction {
    Lock,
    Suspend,
    Logout,
    Reboot,
    Shutdown,
}

impl PowerAction {
    const ALL: [PowerAction; 5] = [
        PowerAction::Lock,
        PowerAction::Suspend,
        PowerAction::Logout,
        PowerAction::Reboot,
        PowerAction::Shutdown,
    ];

    fn key_label(self) -> &'static str {
        match self {
            Self::Lock => "L",
            Self::Suspend => "S",
            Self::Logout => "E",
            Self::Reboot => "R",
            Self::Shutdown => "P",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Lock => "󰌾",
            Self::Suspend => "󰤄",
            Self::Logout => "󰍃",
            Self::Reboot => "󰜉",
            Self::Shutdown => "⏻",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Lock => "Bloquear",
            Self::Suspend => "Suspender",
            Self::Logout => "Sair",
            Self::Reboot => "Reiniciar",
            Self::Shutdown => "Desligar",
        }
    }

    fn needs_confirm(self) -> bool {
        matches!(self, Self::Logout | Self::Reboot | Self::Shutdown)
    }

    fn is_danger(self) -> bool {
        matches!(self, Self::Reboot | Self::Shutdown)
    }

    fn execute(self) {
        match self {
            Self::Lock => {
                let _ = spawn_detached("hyprlock", &[]);
            }
            Self::Suspend => {
                let _ = spawn_detached("systemctl", &["suspend"]);
            }
            Self::Logout => {
                std::thread::spawn(|| {
                    let _ = okami_core::wm::default_backend().exit_session();
                });
            }
            Self::Reboot => {
                let _ = spawn_detached("systemctl", &["reboot"]);
            }
            Self::Shutdown => {
                let _ = spawn_detached("systemctl", &["poweroff"]);
            }
        }
    }
}

#[derive(Clone, Debug)]
struct AppContextMenu {
    position: Point<Pixels>,
    app_id: String,
    app_name: String,
}

#[derive(Clone, Debug)]
struct DragApp {
    id: String,
    name: String,
    icon: &'static str,
}

struct DragAppPreview {
    drag: DragApp,
    palette: Palette,
}

impl Render for DragAppPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        div()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(p.radius))
            .bg(p.accent)
            .text_color(p.accent_fg)
            .border_1()
            .border_color(p.border)
            .shadow_md()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_size(okami_ui::typeface::text_px(11.0))
            .font_weight(FontWeight::BOLD)
            .child(self.drag.icon)
            .child(self.drag.name.clone())
    }
}

struct MadoView {
    labels:std::collections::BTreeMap<String,String>,
    edit_cat:Option<(AppCategory,String)>,
    tip:Option<(usize,String)>,
    focus_handle: FocusHandle,
    palette: Palette,
    mode: MadoMode,

    all_apps: Vec<AppEntry>,
    config: MadoConfig,
    filtered_indices: Vec<usize>,
    category_indices: Vec<usize>,
    active_category: AppCategory,

    search_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    query: String,
    is_compact: bool,
    filter: Option<AppCategory>,
    managing: bool,
    selected_idx: usize,
    all_scroll: UniformListScrollHandle,
    cat_scroll: UniformListScrollHandle,

    clip_entries: Vec<ClipEntry>,
    clip_filtered: Vec<usize>,
    clip_query: String,
    clip_selected: usize,
    clip_scroll: UniformListScrollHandle,
    clip_img_preview: Option<PathBuf>,

    power_armed: Option<PowerAction>,
    power_selected: usize,

    context_menu: Option<AppContextMenu>,
    rail_hint: Option<String>,
    toast: Option<(String, bool)>,
}

impl MadoView {
    fn new(mode: MadoMode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let palette = Palette::okami();
        let initial_apps = if mode == MadoMode::Apps {
            scan_desktop_apps(&std::collections::HashMap::new())
        } else {
            Vec::new()
        };
        let config = if mode == MadoMode::Apps {
            MadoConfig::load(&initial_apps)
        } else {
            MadoConfig::default()
        };
        let mut all_apps = initial_apps;
        for app in &mut all_apps {
            if let Some(category) = config.category_overrides.get(&app.id).and_then(|k| crate::apps::AppCategory::from_key(k)) {
                app.category = category;
            }
        }

        let clip_entries = if mode == MadoMode::Clipboard {
            list_cliphist()
        } else {
            Vec::new()
        };

        let mut view = Self {
            labels:fs::read(crate::config::config_path().with_file_name("categories.json")).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or_default(),
            edit_cat:None,tip:None,
            focus_handle,
            palette,
            mode,
            all_apps,
            config,
            filtered_indices: Vec::new(),
            category_indices: Vec::new(),
            active_category: AppCategory::Jogos,
            search_cancel: Default::default(),
            query: String::new(),
            is_compact: false,
            filter: None,
            managing: false,
            selected_idx: 0,
            all_scroll: UniformListScrollHandle::new(),
            cat_scroll: UniformListScrollHandle::new(),
            clip_entries,
            clip_filtered: Vec::new(),
            clip_query: String::new(),
            clip_selected: 0,
            clip_scroll: UniformListScrollHandle::new(),
            clip_img_preview: None,
            power_armed: None,
            power_selected: 0,
            context_menu: None,
            rail_hint: None,
            toast: None,
        };

        if mode == MadoMode::Apps {
            for cat in AppCategory::ALL {
                if view.all_apps.iter().any(|a| a.category == cat) {
                    view.active_category = cat;
                    break;
                }
            }
            view.rebuild_app_lists();
            view.is_compact=true;
        } else if mode == MadoMode::Clipboard {
            view.rebuild_clip_filter();
            view.update_clip_preview();
        }

        view
    }

    fn categories(&self)->Vec<AppCategory>{
        AppCategory::ALL.into_iter().chain(self.labels.keys().filter(|k|k.starts_with("custom-")).filter_map(|k|AppCategory::from_key(k))).collect()
    }
    fn cat_title(&self,c:AppCategory)->String{ self.labels.get(&c.storage()).cloned().unwrap_or_else(||c.label().into()) }
    fn search_files(&mut self, cx:&mut Context<Self>) {
        use std::sync::atomic::Ordering;
        self.search_cancel.store(true,Ordering::Relaxed);
        self.search_cancel=Default::default();
        let cancel=self.search_cancel.clone();
        let q=crate::apps::search_key(self.query.trim());
        if q.chars().count()<3 || q.starts_with('='){return}
        cx.spawn(async move |this,cx|{
            cx.background_executor().timer(std::time::Duration::from_millis(220)).await;
            let flag=cancel.clone();
            let files=cx.background_executor().spawn(async move {
                let mut dirs=vec![PathBuf::from("/")];
                if let Some(home)=std::env::var_os("HOME"){dirs.push(home.into());}
                let mut seen=std::collections::HashSet::new();
                let mut hits=Vec::new();
                while let Some(dir)=dirs.pop(){
                    if cancel.load(Ordering::Relaxed)||hits.len()>=150{break}
                    if !seen.insert(dir.clone()){continue}
                    let Ok(entries)=fs::read_dir(dir) else{continue};
                    for e in entries.flatten(){
                        if cancel.load(Ordering::Relaxed)||hits.len()>=150{break}
                        let path=e.path();
                        if matches!(path.to_str(),Some("/proc"|"/sys"|"/dev"|"/run")){continue}
                        let Ok(kind)=e.file_type() else{continue};
                        if kind.is_dir(){dirs.push(path.clone());}else if !kind.is_file(){continue}
                        if crate::apps::search_key(&e.file_name().to_string_lossy()).contains(&q) && path.to_str().is_some(){hits.push((path,kind.is_dir()));}
                    }
                }
                hits
            }).await;
            if flag.load(Ordering::Relaxed){return}
            let _=this.update(cx,|view,cx|{
                for (path,dir) in files{
                    let name=path.file_name().unwrap_or_default().to_string_lossy();
                    let full=path.display().to_string();
                    view.filtered_indices.push(view.all_apps.len());
                    let parent_txt = path
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "/".into());
                    view.all_apps.push(AppEntry{id:format!("path:{full}"),name:format!("{name}  ·  {parent_txt}"),generic:String::new(),comment:String::new(),exec:String::new(),working_dir:None,terminal:false,category:AppCategory::Sistema,icon:if dir{"DIR"}else{"ARQ"},keywords:String::new()});
                }
                cx.notify();
            });
        }).detach();
    }

    fn rebuild_app_lists(&mut self) {
        self.all_apps.retain(|a|!a.id.starts_with("path:"));
        let q = self.query.trim();
        let mut scored: Vec<(i32, usize)> = Vec::new();
        for (i, app) in self.all_apps.iter().enumerate() {
            if q.is_empty() && self.filter.is_some_and(|c|app.category!=c){continue;}
            let usage = self.config.usage_counts.get(&app.id).copied().unwrap_or(0);
            if let Some(sc) = score_app(app, q, usage) {
                scored.push((sc, i));
            }
        }
        if q.is_empty() {
            scored.sort_by(|a, b| {
                self.all_apps[a.1]
                    .name
                    .to_lowercase()
                    .cmp(&self.all_apps[b.1].name.to_lowercase())
            });
        } else {
            scored.sort_by(|a, b| {
                b.0.cmp(&a.0).then_with(|| {
                    self.all_apps[a.1]
                        .name
                        .to_lowercase()
                        .cmp(&self.all_apps[b.1].name.to_lowercase())
                })
            });
        }
        self.filtered_indices = scored.into_iter().map(|(_, i)| i).collect();
        if self.selected_idx >= self.filtered_indices.len() {
            self.selected_idx = 0;
        }

        self.category_indices = self
            .all_apps
            .iter()
            .enumerate()
            .filter(|(_, a)| a.category == self.active_category)
            .map(|(i, _)| i)
            .collect();
    }

    fn rebuild_clip_filter(&mut self) {
        let q = crate::apps::search_key(self.clip_query.trim());
        self.clip_filtered = self
            .clip_entries
            .iter()
            .enumerate()
            .filter(|(_, e)| q.is_empty() || crate::apps::search_key(&e.preview).contains(&q))
            .map(|(i, _)| i)
            .collect();
        if self.clip_selected >= self.clip_filtered.len() {
            self.clip_selected = 0;
        }
    }

    fn update_clip_preview(&mut self) {
        self.clip_img_preview = self
            .clip_filtered
            .get(self.clip_selected)
            .and_then(|&idx| self.clip_entries.get(idx))
            .filter(|e| e.is_image)
            .and_then(|e| decode_cliphist_image_to_tmp(&e.id, &e.raw_line));
    }

    fn sync_apps_window_width(&mut self, window: &mut Window) {
        if self.mode != MadoMode::Apps {
            return;
        }
        let want_compact = !self.managing;
        if want_compact == self.is_compact {
            return;
        }
        self.is_compact = want_compact;
        let target_w = if want_compact { COMPACT_W } else { WIDE_W };
        window.resize(size(px(target_w), px(APPS_H)));
        self.resize_moldura(target_w);
    }

    fn resize_moldura(&self,target_w:f32){
        let pid = std::process::id();
        let w_int = target_w as u32;
        let h_int = APPS_H as u32;
        let lua = format!(
            "hl.dispatch(hl.dsp.window.resize({{ exact = true, x = {w_int}, y = {h_int}, window = \"pid:{pid}\" }}))"
        );
        std::thread::spawn(move || {
            let _ = okami_core::wm::default_backend().eval_config(&lua);
        });
    }

    fn launch_by_id(&mut self, app_id: &str, window: &mut Window) {
        if let Some(path)=app_id.strip_prefix("path:"){
            match std::process::Command::new("xdg-open").arg(path).spawn(){
                Ok(_)=>window.remove_window(),Err(e)=>self.toast=Some((e.to_string(),true))
            }
            return;
        }
        if let Some(app) = self.all_apps.iter().find(|a| a.id == app_id).cloned() {
            self.config.record_launch(&app.id);
            let launched=launch_app(&app);
            okami_core::diagnostics::record(okami_core::diagnostics::Event::Launch,launched.is_err().then_some(-1));
            match launched {
                Ok(()) => window.remove_window(),
                Err(e) => self.toast = Some((e, true)),
            }
        }
    }

    fn launch_favorite_slot(&mut self, slot_1_to_9: usize, window: &mut Window) {
        if let Some(id) = self.config.favorites.get(slot_1_to_9 - 1).cloned() {
            self.launch_by_id(&id, window);
        }
    }

    fn trigger_power_action(&mut self, action: PowerAction, window: &mut Window) {
        if action.needs_confirm() && self.power_armed != Some(action) {
            self.power_armed = Some(action);
            return;
        }
        action.execute();
        window.remove_window();
    }

    fn open_codex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let command = r#"if hyprctl clients | grep -Fq 'class: com.t3tools.T3Code'; then
    hyprctl eval "hl.dispatch(hl.dsp.focus({ window = 'class:com[.]t3tools[.]T3Code' }))" && exit 0
fi
exec gtk-launch com.t3tools.T3Code"#;
        match spawn_detached("/bin/sh", &["-c", command]) {
            Ok(()) => window.remove_window(),
            Err(_) => self.rail_hint = Some("Erro ao abrir o T3 Code".into()),
        }
        cx.notify();
    }

    fn open_celular_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match open_celular() {
            Ok(()) => window.remove_window(),
            Err(e) => self.toast = Some((e, true)),
        }
        cx.notify();
    }

    fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;
        let ch_opt = ev.keystroke.key_char.as_deref();

        if let Some((cat,name))=&mut self.edit_cat{
            match key{
                "escape"=>self.edit_cat=None,
                "backspace"=>erase(name, mods.control, false),
                "u" if mods.control => name.clear(),
                "enter" if !name.trim().is_empty()=>{
                    let cat=if *cat==AppCategory::Custom(0){AppCategory::Custom((1..).find(|n|!self.labels.contains_key(&format!("custom-{n}"))).unwrap())}else{*cat};let title=name.trim().to_owned();
                    self.labels.insert(cat.storage(),title);
                    if let Err(e)=write_atomic_str(&crate::config::config_path().with_file_name("categories.json"),&serde_json::to_string_pretty(&self.labels).unwrap()){self.toast=Some((e.to_string(),true));}
                    self.edit_cat=None;self.active_category=cat;self.rebuild_app_lists();
                },
                _=>if let Some(ch)=ch_opt{if name.chars().count()<24{name.push_str(ch)}}
            }
            cx.notify();return;
        }
        if self.mode == MadoMode::Power {
            self.handle_power_key(key, window);
            cx.notify();
            return;
        }
        if self.mode == MadoMode::Clipboard {
            self.handle_clipboard_key(key, mods, ch_opt, window);
            cx.notify();
            return;
        }

        if key == "t" && mods.control && !mods.alt && !mods.shift {
            self.open_codex(window, cx);
            return;
        }
        if key == "p" && mods.control && !mods.alt && !mods.shift {
            self.open_celular_shortcut(window, cx);
            return;
        }

        if key == "escape" {
            if self.context_menu.is_some() {
                self.context_menu = None;
            } else if !self.query.is_empty() {
                self.query.clear();
                self.rebuild_app_lists(); self.search_files(cx);
                self.sync_apps_window_width(window);
            } else {
                window.remove_window();
            }
            cx.notify();
            return;
        }

        self.context_menu = None;

        if key == "down" {
            if !self.filtered_indices.is_empty() {
                self.selected_idx = (self.selected_idx + 1).min(self.filtered_indices.len() - 1);
                self.all_scroll
                    .scroll_to_item(self.selected_idx, ScrollStrategy::Nearest);
            }
            cx.notify();
            return;
        }
        if key == "up" {
            self.selected_idx = self.selected_idx.saturating_sub(1);
            self.all_scroll
                .scroll_to_item(self.selected_idx, ScrollStrategy::Nearest);
            cx.notify();
            return;
        }
        if key == "enter" {
            if let Some(calc) = eval_calculator(&self.query) {
                copy_text(&calc);
                window.remove_window();
                return;
            }
            if let Some(&idx) = self.filtered_indices.get(self.selected_idx) {
                let id = self.all_apps[idx].id.clone();
                self.launch_by_id(&id, window);
            }
            cx.notify();
            return;
        }
        if key == "backspace" || (mods.control && key == "u") {
            erase(&mut self.query, mods.control, key == "u");
            self.selected_idx = 0;
            self.rebuild_app_lists(); self.search_files(cx);
            self.sync_apps_window_width(window);
            cx.notify();
            return;
        }

        // 1..9 instant favorite launch when search bar is empty
        if self.query.is_empty() && !mods.control && !mods.alt {
            if let Some(ch) = ch_opt {
                if ch.len() == 1 {
                    let b = ch.as_bytes()[0];
                    if (b'1'..=b'9').contains(&b) {
                        let slot = (b - b'0') as usize;
                        self.launch_favorite_slot(slot, window);
                        cx.notify();
                        return;
                    }
                }
            }
        }

        // Any other printable char jumps straight to Search & shrinks to Column 1
        if !mods.control && !mods.alt {
            if let Some(ch) = ch_opt {
                if !ch.chars().all(|c| c.is_control()) {
                    self.query.push_str(ch);
                    self.selected_idx = 0;
                    self.rebuild_app_lists(); self.search_files(cx);
                    self.sync_apps_window_width(window);
                    cx.notify();
                }
            }
        }
    }

    fn handle_power_key(&mut self, key: &str, window: &mut Window) {
        if key == "escape" {
            if self.power_armed.is_some() {
                self.power_armed = None;
            } else {
                window.remove_window();
            }
            return;
        }
        match key {
            "l" => self.trigger_power_action(PowerAction::Lock, window),
            "s" => self.trigger_power_action(PowerAction::Suspend, window),
            "e" => self.trigger_power_action(PowerAction::Logout, window),
            "r" => self.trigger_power_action(PowerAction::Reboot, window),
            "p" => self.trigger_power_action(PowerAction::Shutdown, window),
            "left" => {
                self.power_armed = None;
                self.power_selected = self.power_selected.saturating_sub(1);
            }
            "right" => {
                self.power_armed = None;
                self.power_selected = (self.power_selected + 1).min(PowerAction::ALL.len() - 1);
            }
            "enter" => {
                let act = self
                    .power_armed
                    .unwrap_or(PowerAction::ALL[self.power_selected]);
                self.trigger_power_action(act, window);
            }
            _ => {}
        }
    }

    fn handle_clipboard_key(
        &mut self,
        key: &str,
        mods: &gpui::Modifiers,
        ch_opt: Option<&str>,
        window: &mut Window,
    ) {
        if key == "escape" {
            if !self.clip_query.is_empty() {
                self.clip_query.clear();
                self.rebuild_clip_filter();
                self.update_clip_preview();
            } else {
                window.remove_window();
            }
            return;
        }
        if key == "down" && !self.clip_filtered.is_empty() {
            self.clip_selected = (self.clip_selected + 1).min(self.clip_filtered.len() - 1);
            self.clip_scroll
                .scroll_to_item(self.clip_selected, ScrollStrategy::Nearest);
            self.update_clip_preview();
            return;
        }
        if key == "up" {
            self.clip_selected = self.clip_selected.saturating_sub(1);
            self.clip_scroll
                .scroll_to_item(self.clip_selected, ScrollStrategy::Nearest);
            self.update_clip_preview();
            return;
        }
        if key == "enter" {
            if let Some(&idx) = self.clip_filtered.get(self.clip_selected) {
                if let Some(entry) = self.clip_entries.get(idx) {
                    if restore_cliphist_entry(&entry.raw_line).is_ok() {
                        window.remove_window();
                    }
                }
            }
            return;
        }
        if key == "backspace" || (mods.control && key == "u") {
            erase(&mut self.clip_query, mods.control, key == "u");
            self.clip_selected = 0;
            self.rebuild_clip_filter();
            self.update_clip_preview();
            return;
        }
        if !mods.control && !mods.alt {
            if let Some(ch) = ch_opt {
                if !ch.chars().all(|c| c.is_control()) {
                    self.clip_query.push_str(ch);
                    self.clip_selected = 0;
                    self.rebuild_clip_filter();
                    self.update_clip_preview();
                }
            }
        }
    }

    // =========================================================================
    // ARDIA LEFT RAIL: [mado] badge + myaku + T3 Code + Celular + Quiet Sidebar Favorites
    // =========================================================================

    fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let btn_r = p.radius.clamp(6.0, 10.0);

        let top_btn = |id: &'static str,
                       icon: &'static str,
                       hint: &'static str,
                       border_col: gpui::Rgba,
                       on_click: Box<dyn Fn(&mut MadoView, &mut Window, &mut Context<MadoView>)>| {
            let hint_s = hint.to_string();
            div()
                .id(id)
                .w(px(36.0))
                .h(px(34.0))
                .rounded(px(btn_r))
                .bg(p.bg)
                .border_1()
                .border_color(border_col)
                .text_color(p.text)
                .flex()
                .items_center()
                .justify_center()
                .text_size(okami_ui::typeface::text_px(14.5))
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover).border_color(p.accent))
                .on_hover(cx.listener(move |this, hov: &bool, _, cx| {
                    if *hov {
                        this.rail_hint = Some(hint_s.clone());
                    } else if this.rail_hint.as_deref() == Some(hint_s.as_str()) {
                        this.rail_hint = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.context_menu = None;
                    on_click(this, window, cx);
                    cx.notify();
                }))
                .child(icon)
        };

        let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
        let myaku_bin = format!("{home}/.local/bin/myaku");
        let cho_bin = format!("{home}/.local/bin/cho");
        let tana_bin = format!("{home}/.local/bin/tana");
        let mado_bin = format!("{home}/.local/bin/mado");

        // Quiet sidebar favorites capsule ("favoritos da barra lateral — quietinhos")
        // Aceita soltar (Drag & Drop) qualquer app arrastado!
        let mut quiet_capsule = div()
            .id("mado-rail-drop")
            .w(px(38.0))
            .py(px(4.0))
            .rounded(px(btn_r))
            .bg(p.surface)
            .border_1()
            .border_color(p.border_subtle)
            .drag_over::<DragApp>(move |s, _, _, _| s.border_color(p.accent).bg(p.selected))
            .on_drop(cx.listener(|this, drag: &DragApp, _, cx| {
                match this.config.pin_rail_favorite(&drag.id) {
                    Ok(true) => {
                        this.toast = Some((format!("✓ {} fixado na barra lateral", drag.name), false));
                    }
                    Ok(false) => {
                        this.toast = Some((format!("{} já está na barra lateral", drag.name), false));
                    }
                    Err(e) => this.toast = Some((e, true)),
                }
                cx.notify();
            }))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(3.0));

        for (idx, item) in self.config.rail_favorites.iter().enumerate() {
            match item.as_str() {
                RAIL_BUILTIN_CHO => {
                    let bin = cho_bin.clone();
                    let hint = "Configurações (cho) · Favorito lateral".to_string();
                    let hint_cmp = hint.clone();
                    quiet_capsule = quiet_capsule.child(
                        div()
                            .id(("rail-fav", idx))
                            .w(px(30.0))
                            .h(px(30.0))
                            .rounded(px(btn_r - 2.0))
                            .text_color(p.text_muted)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(okami_ui::typeface::text_px(13.5))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover).text_color(p.text))
                            .on_hover(cx.listener(move |this, hov: &bool, _, cx| {
                                if *hov {
                                    this.tip=Some((idx,hint.clone()));
                                } else if this.tip.as_ref().is_some_and(|(_,name)|*name==hint_cmp) {
                                    this.tip=None;
                                }
                                cx.notify();
                            }))
                            .on_click(cx.listener(move |_, _, window, _| {
                                let _ = spawn_detached(&bin, &[]);
                                window.remove_window();
                            }))
                            .child("󰒓"),
                    );
                }
                RAIL_BUILTIN_TANA => {
                    let bin = tana_bin.clone();
                    let hint = "Arquivos (tana) · Favorito lateral".to_string();
                    let hint_cmp = hint.clone();
                    quiet_capsule = quiet_capsule.child(
                        div()
                            .id(("rail-fav", idx))
                            .w(px(30.0))
                            .h(px(30.0))
                            .rounded(px(btn_r - 2.0))
                            .text_color(p.text_muted)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(okami_ui::typeface::text_px(13.5))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover).text_color(p.text))
                            .on_hover(cx.listener(move |this, hov: &bool, _, cx| {
                                if *hov {
                                    this.tip=Some((idx,hint.clone()));
                                } else if this.tip.as_ref().is_some_and(|(_,name)|*name==hint_cmp) {
                                    this.tip=None;
                                }
                                cx.notify();
                            }))
                            .on_click(cx.listener(move |_, _, window, _| {
                                let _ = spawn_detached(&bin, &[]);
                                window.remove_window();
                            }))
                            .child("󰉋"),
                    );
                }
                RAIL_BUILTIN_CLIP => {
                    let bin = mado_bin.clone();
                    let hint = "Clipboard (Super+C) · Favorito lateral".to_string();
                    let hint_cmp = hint.clone();
                    quiet_capsule = quiet_capsule.child(
                        div()
                            .id(("rail-fav", idx))
                            .w(px(30.0))
                            .h(px(30.0))
                            .rounded(px(btn_r - 2.0))
                            .text_color(p.text_muted)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(okami_ui::typeface::text_px(13.5))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover).text_color(p.text))
                            .on_hover(cx.listener(move |this, hov: &bool, _, cx| {
                                if *hov {
                                    this.tip=Some((idx,hint.clone()));
                                } else if this.tip.as_ref().is_some_and(|(_,name)|*name==hint_cmp) {
                                    this.tip=None;
                                }
                                cx.notify();
                            }))
                            .on_click(cx.listener(move |_, _, window, _| {
                                let _ = spawn_detached(&bin, &["--clipboard"]);
                                window.remove_window();
                            }))
                            .child("󰅍"),
                    );
                }
                RAIL_BUILTIN_POWER => {
                    let bin = mado_bin.clone();
                    let hint = "Energia / Desligar (Super+Esc)".to_string();
                    let hint_cmp = hint.clone();
                    quiet_capsule = quiet_capsule.child(
                        div()
                            .id(("rail-fav", idx))
                            .w(px(30.0))
                            .h(px(30.0))
                            .rounded(px(btn_r - 2.0))
                            .text_color(p.text_muted)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(okami_ui::typeface::text_px(13.5))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.hover).text_color(p.danger))
                            .on_hover(cx.listener(move |this, hov: &bool, _, cx| {
                                if *hov {
                                    this.tip=Some((idx,hint.clone()));
                                } else if this.tip.as_ref().is_some_and(|(_,name)|*name==hint_cmp) {
                                    this.tip=None;
                                }
                                cx.notify();
                            }))
                            .on_click(cx.listener(move |_, _, window, _| {
                                let _ = spawn_detached(&bin, &["--power"]);
                                window.remove_window();
                            }))
                            .child("⏻"),
                    );
                }
                app_id => {
                    if let Some(app) = self.all_apps.iter().find(|a| a.id == app_id) {
                        let id_click = app.id.clone();
                        let id_ctx = app.id.clone();
                        let name_ctx = app.name.clone();
                        let hint = app.name.clone();
                        let hint_cmp = hint.clone();
                        quiet_capsule = quiet_capsule.child(
                            div()
                                .id(("rail-fav", idx))
                                .w(px(30.0))
                                .h(px(30.0))
                                .rounded(px(btn_r - 2.0))
                                .text_color(p.text)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(okami_ui::typeface::text_px(13.5))
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover).text_color(p.accent))
                                .on_hover(cx.listener(move |this, hov: &bool, _, cx| {
                                    if *hov {
                                        this.tip=Some((idx,hint.clone()));
                                    } else if this.tip.as_ref().is_some_and(|(_,name)|*name==hint_cmp) {
                                        this.tip=None;
                                    }
                                    cx.notify();
                                }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.launch_by_id(&id_click, window);
                                        cx.notify();
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.context_menu = Some(AppContextMenu {
                                            position: ev.position,
                                            app_id: id_ctx.clone(),
                                            app_name: name_ctx.clone(),
                                        });
                                        cx.notify();
                                    }),
                                )
                                .child(app.name.chars().next().unwrap_or_default().to_string()),
                        );
                    }
                }
            }
        }

        div()
            .w(px(62.0))
            .min_w(px(62.0))
            .max_w(px(62.0))
            .flex_shrink_0()
            .h_full()
            .py(px(10.0))
            .px(px(6.0))
            .bg(rgba(0x00000000))
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))


                    // 1. Monitor de Recursos (myaku)
                    .child(top_btn(
                        "rail-myaku",
                        "󰍛",
                        "Monitor de Recursos (myaku)",
                        p.ok,
                        Box::new(move |_, window, _| {
                            let _ = spawn_detached(&myaku_bin, &[]);
                            window.remove_window();
                        }),
                    ))
                    // 2. T3 Code / Codex (Ctrl+T)
                    .child(top_btn(
                        "rail-codex",
                        "",
                        "Codex · T3 Code (Ctrl+T)",
                        p.accent,
                        Box::new(|this, window, cx| this.open_codex(window, cx)),
                    ))
                    // 3. Celular (logo abaixo do T3 Code · Ctrl+P)
                    .child(top_btn(
                        "rail-celular",
                        "󰄜",
                        "Celular · USB / Tailscale (Ctrl+P)",
                        p.border,
                        Box::new(|this, window, cx| this.open_celular_shortcut(window, cx)),
                    )),
            )
            // Favoritos quietinhos na parte inferior da barra lateral
            .child(quiet_capsule)
    }

    // =========================================================================
    // ARDIA 4-COLUMN APPS DASHBOARD (floating card over calm rail)
    // =========================================================================

    fn render_apps_mode(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let compact = self.is_compact;

        let mut header=div().flex().items_center().gap_1().px_3().pt_2().flex_shrink_0()
            .child(div().font_weight(FontWeight::BOLD).text_size(px(17.)).child("Mado"));
        for (i,id) in self.config.favorites.iter().take(7).enumerate(){
            if let Some(app)=self.all_apps.iter().find(|a|&a.id==id){
                let id=app.id.clone();let name=app.name.clone();
                header=header.child(div().id(("moldura-pin",i)).cursor_pointer().size(px(30.)).flex().items_center().justify_center().rounded_md().bg(p.surface)
                .hover(move|s|s.bg(p.selected)).child(app.icon)
                .on_hover(cx.listener(move|v,over:&bool,_,cx|{v.rail_hint=over.then(||name.clone());cx.notify();}))
                .on_click(cx.listener(move|v,_,w,_|v.launch_by_id(&id,w))));
            }
        }
        header=header.child(div().flex_1()).child(div().id("manage-mado").cursor_pointer().text_size(px(12.)).text_color(p.text_muted).hover(move|s|s.text_color(p.accent))
        .child(if compact{"Organizar"}else{"Voltar"})
        .on_click(cx.listener(|v,_,w,cx|{v.managing=!v.managing;v.filter=None;v.selected_idx=0;v.rebuild_app_lists();v.sync_apps_window_width(w);cx.notify();})));
        let mut index=div().id("mado-index").max_h(px(108.)).overflow_y_scroll().flex_shrink_0().flex().flex_wrap().px_2().border_y_1().border_color(p.border_subtle);
        for (i,cat) in std::iter::once(None).chain(self.categories().into_iter().map(Some)).enumerate(){
            let active=self.filter==cat;
            index=index.child(div().id(("mado-category",i)).cursor_pointer().px_2().py_1().text_size(px(12.)).border_b_2()
                .border_color(if active{p.accent}else{p.bg}).text_color(if active{p.text}else{p.text_muted}).hover(move|s|s.text_color(p.accent))
                .child(cat.map(|c|self.cat_title(c)).unwrap_or_else(||"Todos".into()))
                .on_click(cx.listener(move|v,_,_,cx|{v.filter=cat;v.selected_idx=0;v.rebuild_app_lists();v.all_scroll.scroll_to_item(0,ScrollStrategy::Top);cx.notify();})));
        }
        let main_area = {
            let search_row = div()
                .w_full()
                .pt(px(12.0))
                .pb(px(8.0))
                .px(px(14.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .when(compact,|d|d.flex_1()).when(!compact,|d|d.w(px(260.)))
                        .h(px(30.0))
                        .px(px(10.0))
                        .rounded(px(p.radius))
                        .bg(p.surface)
                        .border_1()
                        .border_color(if !self.query.is_empty() {
                            p.accent
                        } else {
                            p.border_subtle
                        })
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(okami_ui::typeface::text_px(11.5))
                        .child(div().text_color(p.text_muted).child("󰍉"))
                        .child(
                            div()
                                .flex_1()
                                .overflow_x_hidden()
                                .whitespace_nowrap()
                                .text_color(if self.query.is_empty() {
                                    p.text_muted
                                } else {
                                    p.text
                                })
                                .child(if self.query.is_empty() {
                                    "Pesquisar apps ou =calc".into()
                                } else {
                                    format!("{}▏", self.query)
                                }),
                        )
                        .when(!self.query.is_empty(), |d| {
                            d.child(
                                div()
                                    .id("search-clear")
                                    .px(px(2.0))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(p.text_muted)
                                    .cursor_pointer()
                                    .hover(move |s| s.text_color(p.text))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.query.clear();
                                        this.rebuild_app_lists();
                                        this.sync_apps_window_width(window);
                                        cx.notify();
                                    }))
                                    .child("×"),
                            )
                        }),
                )
                .when(!compact, |d| {
                    let note = self
                        .toast
                        .as_ref()
                        .map(|(m, err)| (m.clone(), *err))
                        .or_else(|| self.rail_hint.clone().map(|h| (h, false)));
                    d.when_some(note, |d, (msg, is_err)| {
                        d.child(
                            div()
                                .px(px(9.0))
                                .py(px(3.0))
                                .rounded(px(99.0))
                                .bg(p.surface)
                                .border_1()
                                .border_color(if is_err { p.danger } else { p.border_subtle })
                                .text_size(okami_ui::typeface::text_px(10.0))
                                .text_color(if is_err { p.danger } else { p.text_muted })
                                .child(msg),
                        )
                    })
                });

            let vdiv = || {
                div()
                    .w(px(1.0))
                    .my(px(10.0))
                    .bg(p.border_subtle)
                    .flex_shrink_0()
            };

            let mut cols_row = div()
                .flex_1()
                .w_full()
                .pb(px(10.0))
                .overflow_hidden()
                .flex()
                .flex_row()
                .child(self.render_col_all(compact, cx));

            if !compact {
                cols_row = cols_row
                    .child(vdiv())
                    .child(self.render_col_favorites(cx))
                    .child(vdiv())
                    .child(self.render_col_categories(cx))
                    .child(vdiv())
                    .child(self.render_col_category_apps(cx));
            }

            div()
                .flex_1()
                .h_full()
                .py(px(6.0))
                .pr(px(6.0))
                .flex()
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .bg(p.bg)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(header)
                        .child(search_row)
                        .when(compact && self.query.is_empty(),|d|d.child(index))
                        .child(cols_row)
                        .child(div().flex_shrink_0().flex().items_center().justify_between().border_t_1().border_color(p.border_subtle).px_3().py_2().text_size(px(12.)).text_color(p.text_muted)
                        .child(self.toast.as_ref().map(|t|t.0.clone()).or_else(||self.rail_hint.clone()).unwrap_or_else(||format!("{} itens",self.filtered_indices.len())))
                        .child("↑ ↓ Navegar   ↵ Abrir   Esc Fechar")),
                )
                .into_any_element()
        };

        let mut root = div()
            .flex_1()
            .w_full()
            .h_full()
            .bg(rgba(0x00000000))
            .flex()
            .flex_row()
            .overflow_hidden()
            .child(self.render_rail(cx))
            .child(main_area);

        if let Some(menu) = self.context_menu.clone() {
            root = root.child(self.render_app_context_menu(&menu, window, cx));
        }

        root
    }

    fn render_col_all(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let calc_res = eval_calculator(&self.query);
        let count = self.filtered_indices.len();
        let scroll = self.all_scroll.clone();

        let mut col = div()
            .when(compact,|d|d.flex_1().min_w_0()).when(!compact,|d|d.w(px(246.)))
            .flex_shrink_0()
            .h_full()
            .px(px(6.0))
            .flex()
            .flex_col()
            .overflow_hidden()
            .when(!compact,|d|d.child(div().px_2().py_1().text_size(px(11.)).text_color(p.text_muted).child("Todos")));

        if let Some(ans) = calc_res {
            let ans_copy = ans.clone();
            col = col.child(
                div()
                    .id("calc-result-card")
                    .mx(px(8.0))
                    .mb(px(8.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .bg(p.accent)
                    .text_color(p.accent_fg)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, window, _| {
                        copy_text(&ans_copy);
                        window.remove_window();
                    }))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(15.0))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("= {ans}")),
                    )
                    .child(div().text_size(okami_ui::typeface::text_px(9.0)).child("Enter")),
            );
        }

        if count == 0 {
            return col.child(
                div()
                    .flex_1()
                    .px(px(8.0))
                    .pt(px(6.0))
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .text_color(p.text_muted)
                    .child(if self.query.starts_with('=') {
                        "ex: = 1920/2"
                    } else {
                        "Nenhum resultado · arquivos a partir de 3 letras"
                    }),
            );
        }

        col.child(
            uniform_list(
                "mado-all-list",
                count,
                cx.processor(|this, range: Range<usize>, _window, cx| {
                    let p = this.palette;

                    let mut rows = Vec::with_capacity(range.len());
                    for vis_idx in range {
                        let Some(&app_idx) = this.filtered_indices.get(vis_idx) else {
                            continue;
                        };
                        let app = &this.all_apps[app_idx];
                        let is_sel = vis_idx == this.selected_idx;
                        let id_click = app.id.clone();
                        let id_ctx = app.id.clone();
                        let name_ctx = app.name.clone();
                        let drag_payload = DragApp {
                            id: app.id.clone(),
                            name: app.name.clone(),
                            icon: app.icon,
                        };

                        rows.push(
                            div()
                                .id(("all-app", vis_idx))
                                .w_full()
                                .h(px(28.0))
                                .px(px(8.0))
                                .rounded(px(6.0))
                                .bg(if is_sel { p.selected.into() } else { rgba(0x00000000) })
                                .when(is_sel, |d| d.border_l_2().border_color(p.accent))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .cursor_pointer()
                                .hover(move |s| if is_sel { s } else { s.bg(p.hover) })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.launch_by_id(&id_click, window);
                                    cx.notify();
                                }))
                                .when(!app.id.starts_with("path:"),|d|d.on_drag(drag_payload, move |drag, _, _, cx| {
                                    cx.new(|_| DragAppPreview {
                                        drag: drag.clone(),
                                        palette: p,
                                    })
                                })
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.context_menu = Some(AppContextMenu {
                                            position: ev.position,
                                            app_id: id_ctx.clone(),
                                            app_name: name_ctx.clone(),
                                        });
                                        cx.notify();
                                    }),
                                ))
                                .child(div().w(px(28.)).text_size(px(14.)).text_color(if is_sel{p.accent}else{p.text_muted}).child(app.icon)).child(
                                    div()
                                        .flex_1()
                                        .overflow_x_hidden()
                                        .whitespace_nowrap()
                                        .text_size(okami_ui::typeface::text_px(11.5))
                                        .font_weight(if is_sel {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(p.text)
                                        .child(app.name.clone()),
                                ),
                        );
                    }
                    rows
                }),
            )
            .track_scroll(&scroll)
            .flex_1()
            .w_full(),
        )
    }

    fn render_col_favorites(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        let mut list = div()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.0));

        for slot in 1..=9usize {
            let slot_idx = slot - 1;
            let fav_app = self
                .config
                .favorites
                .get(slot_idx)
                .and_then(|id| self.all_apps.iter().find(|a| &a.id == id));

            if let Some(app) = fav_app {
                let id_click = app.id.clone();
                let id_ctx = app.id.clone();
                let name_ctx = app.name.clone();
                let drag_payload = DragApp {
                    id: app.id.clone(),
                    name: app.name.clone(),
                    icon: app.icon,
                };
                list = list.child(
                    div()
                        .id(("fav-slot", slot))
                        .w_full()
                        .h(px(34.0))
                        .px(px(8.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(rgba(0x00000000))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(9.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.hover))
                        .drag_over::<DragApp>(move |s, _, _, _| {
                            s.bg(p.selected).border_color(p.accent)
                        })
                        .on_drop(cx.listener(move |this, drag: &DragApp, _, cx| {
                            match this.config.drop_favorite_at(&drag.id, slot_idx) {
                                Ok(pos) => {
                                    this.toast = Some((format!("✓ {} no favorito #{pos}", drag.name), false));
                                }
                                Err(e) => this.toast = Some((e, true)),
                            }
                            cx.notify();
                        }))
                        .on_drag(drag_payload, move |drag, _, _, cx| {
                            cx.new(|_| DragAppPreview {
                                drag: drag.clone(),
                                palette: p,
                            })
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.launch_by_id(&id_click, window);
                            cx.notify();
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.context_menu = Some(AppContextMenu {
                                    position: ev.position,
                                    app_id: id_ctx.clone(),
                                    app_name: name_ctx.clone(),
                                });
                                cx.notify();
                            }),
                        )
                        .child(
                            div()
                                .w(px(14.0))
                                .flex_shrink_0()
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.text_muted)
                                .child(slot.to_string()),
                        )
                        .child(
                            div()
                                .w(px(15.0))
                                .flex_shrink_0()
                                .text_size(okami_ui::typeface::text_px(12.5))
                                .text_color(p.text)
                                .child(""),
                        )
                        .child(
                            div()
                                .flex_1()
                                .overflow_x_hidden()
                                .whitespace_nowrap()
                                .text_size(okami_ui::typeface::text_px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text)
                                .child(app.name.clone()),
                        ),
                );
            } else {
                list = list.child(
                    div()
                        .id(("fav-empty-slot", slot))
                        .w_full()
                        .h(px(34.0))
                        .px(px(8.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(rgba(0x00000000))
                        .drag_over::<DragApp>(move |s, _, _, _| {
                            s.bg(p.selected).border_color(p.accent)
                        })
                        .on_drop(cx.listener(move |this, drag: &DragApp, _, cx| {
                            match this.config.drop_favorite_at(&drag.id, slot_idx) {
                                Ok(pos) => {
                                    this.toast = Some((format!("✓ {} no favorito #{pos}", drag.name), false));
                                }
                                Err(e) => this.toast = Some((e, true)),
                            }
                            cx.notify();
                        }))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(9.0))
                        .child(
                            div()
                                .w(px(14.0))
                                .text_size(okami_ui::typeface::text_px(10.0))
                                .text_color(p.border_subtle)
                                .child(slot.to_string()),
                        )
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(10.0))
                                .text_color(p.border_subtle)
                                .child("arraste aqui"),
                        ),
                );
            }
        }

        div()
            .w(px(228.0))
            .flex_shrink_0()
            .h_full()
            .px(px(8.0))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .px(px(8.0))
                    .pt(px(4.0))
                    .pb(px(8.0))
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .child("favoritos"),
            )
            .child(list)
    }

    fn render_col_categories(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        let mut list = div().id("categories-scroll").min_h_0().overflow_y_scroll()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(3.0));

        for (i, cat) in self.categories().iter().enumerate() {
            let active = self.active_category == *cat;
            let c_val = *cat;

            list = list.child(
                div()
                    .id(("cat-btn", i)).flex_shrink_0()
                    .on_mouse_down(MouseButton::Right,cx.listener(move|this,_,_,cx|{
                        this.edit_cat=Some((c_val,this.cat_title(c_val)));cx.notify();
                    }))
                    .on_drop(cx.listener(move|this,drag:&DragApp,_,cx|{
                        this.config.set_category_override(&drag.id,&c_val.storage());
                        if let Some(a)=this.all_apps.iter_mut().find(|a|a.id==drag.id){a.category=c_val;}
                        this.active_category=c_val;this.rebuild_app_lists();cx.notify();
                    }))
                    .w_full()
                    .h(px(34.0))
                    .px(px(10.0))
                    .rounded(px(15.)).bg(rgba(0))

                    .border_color(if active { p.accent } else { p.bg })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| if active { s } else { s.bg(p.hover) })
                    .on_hover(cx.listener(move |this, hov: &bool, _, cx| {
                        if *hov && this.active_category != c_val {
                            this.active_category = c_val;
                            this.rebuild_app_lists();
                            this.cat_scroll.scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_category = c_val;
                        this.rebuild_app_lists();
                        this.cat_scroll.scroll_to_item(0, ScrollStrategy::Top);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(12.5))
                                    .text_color(if active { p.text } else { p.text_muted })
                                    .child(if active{"●"}else{" "}),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .font_weight(if active {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(p.text)
                                    .child(self.cat_title(*cat)),
                            ),
                    )
                    .when(active, |d| {
                        d.child(div().text_size(okami_ui::typeface::text_px(10.0)).text_color(p.text_muted).child(self.category_indices.len().to_string()))
                    }),
            );
        }

        div()
            .w(px(164.0))
            .flex_shrink_0()
            .h_full()
            .px(px(6.0))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .px(px(10.0))
                    .pt(px(4.0))
                    .pb(px(8.0))
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .id("new-category").cursor_pointer().child("categorias     ＋")
                    .on_mouse_down(MouseButton::Right,cx.listener(|this,_,_,cx|{this.edit_cat=Some((AppCategory::Custom(0),String::new()));cx.notify();}))
                    .on_click(cx.listener(|this,_,_,cx|{this.edit_cat=Some((AppCategory::Custom(0),String::new()));cx.notify();})),
            )
            .child(list)
    }

    fn render_col_category_apps(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let cat = self.active_category;
        let count = self.category_indices.len();
        let scroll = self.cat_scroll.clone();

        let header = div()
            .px(px(8.0))
            .pt(px(4.0))
            .pb(px(8.0))
            .text_size(okami_ui::typeface::text_px(10.0))
            .font_weight(FontWeight::BOLD)
            .text_color(p.text_muted)
            .child(self.cat_title(cat).to_lowercase());

        let body = if count == 0 {
            div()
                .flex_1()
                .px(px(8.0))
                .pt(px(6.0))
                .text_size(okami_ui::typeface::text_px(11.0))
                .text_color(p.text_muted)
                .child("vazio")
                .into_any_element()
        } else {
            uniform_list(
                "mado-cat-list",
                count,
                cx.processor(|this, range: Range<usize>, _window, cx| {
                    let p = this.palette;
                    let mut rows = Vec::with_capacity(range.len());
                    for vis_idx in range {
                        let Some(&app_idx) = this.category_indices.get(vis_idx) else {
                            continue;
                        };
                        let app = &this.all_apps[app_idx];
                        let id_click = app.id.clone();
                        let id_ctx = app.id.clone();
                        let name_ctx = app.name.clone();
                        let drag_payload = DragApp {
                            id: app.id.clone(),
                            name: app.name.clone(),
                            icon: app.icon,
                        };

                        rows.push(
                            div()
                                .id(("cat-app", vis_idx))
                                .w_full()
                                .h(px(28.0))
                                .px(px(8.0))
                                .rounded(px(6.0))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.launch_by_id(&id_click, window);
                                    cx.notify();
                                }))
                                .on_drag(drag_payload, move |drag, _, _, cx| {
                                    cx.new(|_| DragAppPreview {
                                        drag: drag.clone(),
                                        palette: p,
                                    })
                                })
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.context_menu = Some(AppContextMenu {
                                            position: ev.position,
                                            app_id: id_ctx.clone(),
                                            app_name: name_ctx.clone(),
                                        });
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .w(px(15.0))
                                        .flex_shrink_0()
                                        .text_size(okami_ui::typeface::text_px(12.0))
                                        .text_color(p.text_muted)
                                        .child(""),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .overflow_x_hidden()
                                        .whitespace_nowrap()
                                        .text_size(okami_ui::typeface::text_px(11.5))
                                        .text_color(p.text)
                                        .child(app.name.clone()),
                                ),
                        );
                    }
                    rows
                }),
            )
            .track_scroll(&scroll)
            .flex_1()
            .w_full()
            .into_any_element()
        };

        div()
            .flex_1()
            .min_w(px(180.0))
            .h_full()
            .px(px(6.0))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .child(body)
    }

    // =========================================================================
    // APP CONTEXT MENU
    // =========================================================================

    fn render_app_context_menu(
        &self,
        menu: &AppContextMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let win_sz = window.viewport_size();
        let menu_w = 220.0;
        let menu_h = 305.0;
        let x = f32::from(menu.position.x).min((f32::from(win_sz.width) - menu_w - 8.0).max(8.0));
        let y = f32::from(menu.position.y).min((f32::from(win_sz.height) - menu_h - 8.0).max(8.0));

        let fav_pos = self.config.favorites.iter().position(|f| f == &menu.app_id);
        let in_rail = self.config.is_rail_favorite(&menu.app_id);
        let id1 = menu.app_id.clone();
        let id2 = menu.app_id.clone();
        let id_rail = menu.app_id.clone();
        let id3 = menu.app_id.clone();
        let id4 = menu.app_id.clone();

        let row_btn = |id: &'static str,
                       label: String,
                       action: Box<dyn Fn(&mut MadoView, &mut Window, &mut Context<MadoView>)>| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .text_size(okami_ui::typeface::text_px(11.0))
                .text_color(p.text)
                .hover(move |s| s.bg(p.hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.context_menu = None;
                        action(this, window, cx);
                        cx.notify();
                    }),
                )
                .child(label)
        };

        let mut box_el = div()
            .id("mado-ctx")
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(menu_w + 18.0))
            .p(px(5.0))
            .rounded(px(p.radius))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .shadow_lg()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(10.0))
                    .pb(px(4.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .text_size(okami_ui::typeface::text_px(9.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .overflow_x_hidden()
                    .whitespace_nowrap()
                    .child(menu.app_name.clone()),
            )
            .child(row_btn(
                "ctx-open",
                "Abrir".into(),
                Box::new(move |this, window, _| this.launch_by_id(&id1, window)),
            ))
            .child(row_btn(
                "ctx-fav",
                if let Some(pos) = fav_pos {
                    format!("Remover dos favoritos (#{})", pos + 1)
                } else {
                    "Fixar nos favoritos (1–9)".into()
                },
                Box::new(move |this, _, _| match this.config.toggle_favorite(&id2) {
                    Ok(true) => this.toast = Some(("Adicionado aos favoritos 1–9".into(), false)),
                    Ok(false) => this.toast = Some(("Removido dos favoritos 1–9".into(), false)),
                    Err(e) => this.toast = Some((e, true)),
                }),
            ))
            .child(row_btn(
                "ctx-rail-fav",
                if in_rail {
                    "Remover da barra lateral".into()
                } else {
                    "Fixar na barra lateral".into()
                },
                Box::new(move |this, _, _| match this.config.toggle_rail_favorite(&id_rail) {
                    Ok(true) => this.toast = Some(("Fixado na barra lateral".into(), false)),
                    Ok(false) => this.toast = Some(("Removido da barra lateral".into(), false)),
                    Err(e) => this.toast = Some((e, true)),
                }),
            ));

        if let Some(pos) = fav_pos {
            if pos > 0 {
                box_el = box_el.child(row_btn(
                    "ctx-fav-up",
                    format!("↑ Subir para {}", pos),
                    Box::new(move |this, _, _| this.config.move_favorite(&id3, -1)),
                ));
            }
            if pos + 1 < self.config.favorites.len() {
                box_el = box_el.child(row_btn(
                    "ctx-fav-dn",
                    format!("↓ Descer para {}", pos + 2),
                    Box::new(move |this, _, _| this.config.move_favorite(&id4, 1)),
                ));
            }
        }

        box_el = box_el
            .child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle))
            .child(
                div()
                    .px(px(10.0))
                    .py(px(2.0))
                    .text_size(okami_ui::typeface::text_px(9.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .child("categoria"),
            );

        for (i, cat) in self.categories().iter().enumerate() {
            let cid = menu.app_id.clone();
            let cval = *cat;
            box_el = box_el.child(
                div()
                    .id(("ctx-cat", i))
                    .px(px(10.0))
                    .py(px(4.0))
                    .cursor_pointer()
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .text_color(p.text)
                    .hover(|s| s.bg(p.hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.context_menu = None;
                            this.config.set_category_override(&cid, &cval.storage());
                            if let Some(a) = this.all_apps.iter_mut().find(|x| x.id == cid) {
                                a.category = cval;
                            }
                            this.active_category = cval;
                            this.rebuild_app_lists();
                            cx.notify();
                        }),
                    )
                    .child(self.cat_title(*cat)),
            );
        }

        box_el
    }

    // =========================================================================
    // MODE 2: POWER / SESSION MENU (Super + Escape)
    // =========================================================================

    fn render_power_mode(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;

        let mut cards = div()
            .w_full()
            .flex()
            .flex_row()
            .gap(px(8.0))
            .items_center()
            .justify_center();

        for (i, act) in PowerAction::ALL.iter().enumerate() {
            let armed = self.power_armed == Some(*act);
            let selected = self.power_selected == i;
            let a = *act;

            cards = cards.child(
                div()
                    .id(("pwr-btn", i))
                    .flex_1()
                    .h(px(110.0))
                    .p(px(10.0))
                    .bg(if armed {
                        if act.is_danger() { p.danger } else { p.accent }
                    } else if selected {
                        p.selected
                    } else {
                        p.surface
                    })
                    .text_color(if armed {
                        p.accent_fg
                    } else if act.is_danger() {
                        p.danger
                    } else {
                        p.text
                    })
                    .border_1()
                    .border_color(if armed || selected {
                        if act.is_danger() { p.danger } else { p.accent }
                    } else {
                        p.border_subtle
                    })
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| if armed { s } else { s.bg(p.hover).border_color(p.border) })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.power_selected = i;
                        this.trigger_power_action(a, window);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .bg(p.bg)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(act.key_label()),
                    )
                    .child(div().text_size(okami_ui::typeface::text_px(24.0)).child(act.icon()))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .child(if armed { "Confirmar?" } else { act.label() }),
                    ),
            );
        }

        let footer_msg = if let Some(armed) = self.power_armed {
            format!(
                "⚠ Pressione [{}] novamente ou Enter para {} · Esc cancelar",
                armed.key_label(),
                armed.label().to_uppercase()
            )
        } else {
            "L Bloquear · S Suspender · E Sair · R Reiniciar · P Desligar · Esc Cancelar".into()
        };

        div()
            .flex_1()
            .w_full()
            .h_full()
            .p(px(8.0))
            .bg(p.rail)
            .flex()
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .h_full()
                    .p(px(14.0))
                    .rounded(px(p.card_radius))
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .pb(px(8.0))
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(app_brand_badge(AppId::Mado, &p.raw))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_muted)
                                    .child("⏻ SESSÃO & ENERGIA"),
                            ),
                    )
                    .child(cards)
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(if self.power_armed.is_some() {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if self.power_armed.is_some() {
                                p.danger
                            } else {
                                p.text_muted
                            })
                            .child(footer_msg),
                    ),
            )
    }

    // =========================================================================
    // MODE 3: CLIPBOARD HISTORY (Super + C)
    // =========================================================================

    fn render_clipboard_mode(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let count = self.clip_filtered.len();
        let scroll = self.clip_scroll.clone();

        let header = div()
            .h(px(46.0))
            .px(px(12.0))
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(app_brand_badge(AppId::Mado, &p.raw))
            .child(
                div()
                    .flex_1()
                    .h(px(29.0))
                    .px(px(10.0))
                    .rounded(px(p.radius))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(okami_ui::typeface::text_px(11.5))
                    .child(div().text_color(p.text_muted).child("󰅌"))
                    .child(
                        div()
                            .flex_1()
                            .overflow_x_hidden()
                            .whitespace_nowrap()
                            .text_color(if self.clip_query.is_empty() {
                                p.text_muted
                            } else {
                                p.text
                            })
                            .child(if self.clip_query.is_empty() {
                                "Filtrar histórico de clipboard...".into()
                            } else {
                                format!("{}▏", self.clip_query)
                            }),
                    ),
            );

        let list_body = if count == 0 {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(okami_ui::typeface::text_px(11.5))
                .text_color(p.text_muted)
                .child("Histórico vazio")
                .into_any_element()
        } else {
            uniform_list(
                "mado-clip-list",
                count,
                cx.processor(|this, range: Range<usize>, _window, cx| {
                    let p = this.palette;
                    let mut items = Vec::with_capacity(range.len());
                    for vis_idx in range {
                        let Some(&idx) = this.clip_filtered.get(vis_idx) else {
                            continue;
                        };
                        let entry = &this.clip_entries[idx];
                        let is_sel = vis_idx == this.clip_selected;
                        let raw = entry.raw_line.clone();

                        items.push(
                            div()
                                .id(("clip-row", vis_idx))
                                .w_full()
                                .h(px(29.0))
                                .px(px(12.0))
                                .bg(if is_sel { p.selected } else { p.bg })
                                .when(is_sel, |d| d.border_l_2().border_color(p.accent))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(|s| if is_sel { s } else { s.bg(p.hover) })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.clip_selected = vis_idx;
                                        if restore_cliphist_entry(&raw).is_ok() {
                                            window.remove_window();
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .overflow_x_hidden()
                                        .whitespace_nowrap()
                                        .text_size(okami_ui::typeface::text_px(11.0))
                                        .font_weight(if is_sel {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(p.text)
                                        .child(entry.preview.clone()),
                                ),
                        );
                    }
                    items
                }),
            )
            .track_scroll(&scroll)
            .flex_1()
            .w_full()
            .into_any_element()
        };

        let mut wrap = div()
            .flex_1()
            .w_full()
            .h_full()
            .bg(p.bg)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(header)
            .child(list_body);

        if let Some(img_path) = &self.clip_img_preview {
            wrap = wrap.child(
                div()
                    .h(px(130.0))
                    .p(px(8.0))
                    .bg(p.surface)
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        img(img_path.clone())
                            .max_w(px(360.0))
                            .max_h(px(114.0))
                            .object_fit(ObjectFit::Contain),
                    ),
            );
        }

        wrap
    }
}

impl Render for MadoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.palette = Palette::okami();
        let p = self.palette;

        let content = match self.mode {
            MadoMode::Apps => self.render_apps_mode(window, cx).into_any_element(),
            MadoMode::Power => self.render_power_mode(cx).into_any_element(),
            MadoMode::Clipboard => self.render_clipboard_mode(cx).into_any_element(),
        };

        div()
            .id("mado-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.context_menu.is_some() {
                    this.context_menu = None;
                    cx.notify();
                }
            }))
            .relative()
            .w_full()
            .h_full()
            .bg(p.bg).rounded(px(p.card_radius)).border_1().border_color(p.border)
            .text_color(p.text)
            .font_family(p.font_family)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(content)
            .when_some(self.tip.as_ref(),|d,(i,name)|d.child(div().absolute().left(px(56.)).top(px(52.+*i as f32*36.)).rounded_md().bg(p.surface).shadow_md().px_3().py_1().text_size(px(12.)).child(name.clone())))
            .when_some(self.edit_cat.as_ref(),|d,(cat,name)|d.child(div().absolute().top(px(80.)).left(px(220.)).w(px(360.)).rounded_lg().shadow_lg().bg(p.surface).p_4().flex().flex_col().gap_2().child(if *cat==AppCategory::Custom(0){"Nova categoria"}else{"Renomear categoria"}).child(format!("{name}│")).child(div().text_size(px(12.)).text_color(p.text_muted).child("Enter   Salvar      Esc   Cancelar"))))
    }
}

struct PidGuard(PathBuf);

impl PidGuard {
    fn acquire(mode_tag: &str) -> Self {
        let path = runtime_pid_file("mado");
        let _ = write_atomic_str(&path, &format!("{}:{mode_tag}\n", std::process::id()));
        Self(path)
    }
}

impl Drop for PidGuard {
    fn drop(&mut self) {
        if let Ok(raw) = fs::read_to_string(&self.0) {
            if raw.trim().starts_with(&format!("{}:", std::process::id())) {
                let _ = fs::remove_file(&self.0);
            }
        }
    }
}

fn handle_existing_instance(want_mode: &str, toggle: bool) -> bool {
    let path = runtime_pid_file("mado");
    let Ok(raw) = fs::read_to_string(&path) else {
        return false;
    };
    let trimmed = raw.trim();
    let (pid_s, prev_mode) = trimmed.split_once(':').unwrap_or((trimmed, ""));
    let Ok(pid) = pid_s.parse::<i32>() else {
        let _ = fs::remove_file(&path);
        return false;
    };
    if pid <= 1 {
        let _ = fs::remove_file(&path);
        return false;
    }
    if stop_previous_for(pid, "mado") {
        let _ = fs::remove_file(&path);
        return toggle && prev_mode == want_mode;
    }
    let _ = fs::remove_file(&path);
    false
}

pub fn run() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "mado") {
        args.remove(0);
    }
    let toggle = args.iter().any(|a| a == "--toggle" || a == "-t");
    let (mode, mode_tag) = if args.iter().any(|a| a == "--power" || a == "power") {
        (MadoMode::Power, "power")
    } else if args.iter().any(|a| a == "--clipboard" || a == "clipboard" || a == "clip") {
        (MadoMode::Clipboard, "clip")
    } else {
        (MadoMode::Apps, "apps")
    };

    if handle_existing_instance(mode_tag, toggle) {
        return;
    }

    let _guard = PidGuard::acquire(mode_tag);

    let (win_w, win_h, app_id, title) = match mode {
        MadoMode::Apps => (COMPACT_W, APPS_H, "mado", "mado — Apps"),
        MadoMode::Power => (580.0, 230.0, "mado-power", "mado — Energia"),
        MadoMode::Clipboard => (600.0, 490.0, "mado-clip", "mado — Clipboard"),
    };

    application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            app_id: Some(app_id.into()),
            titlebar: None,
            focus: true,
            show: true,
            ..Default::default()
        };

        cx.open_window(opts, move |window, cx| {
            window.set_window_title(title);
            cx.activate(true);
            cx.new(|cx| MadoView::new(mode, window, cx))
        })
        .detach_and_log_err(cx);
    });
}

fn erase(text: &mut String, word: bool, all: bool) {
    use unicode_segmentation::UnicodeSegmentation;
    let end = if all {
        0
    } else if word {
        text.trim_end().split_word_bound_indices().next_back().map_or(0, |(i,_)| i)
    } else {
        text.grapheme_indices(true).next_back().map_or(0, |(i,_)| i)
    };
    text.truncate(end);
}

#[test]
fn erase_whole_graphemes_and_words() {
    let mut s = String::from("um dois á👩‍💻");
    erase(&mut s,false,false);
    erase(&mut s,false,false);
    assert_eq!(s,"um dois ");
    erase(&mut s,true,false);
    assert_eq!(s,"um ");
    erase(&mut s,true,true);
    assert!(s.is_empty());
}
