//! Menus flutuantes e popovers do Tana (colunas, contexto e ferramentas de disco).

use super::*;

impl TanaView {
    pub(super) fn render_columns_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let c = &self.config.columns;
        let pane_idx = self.active_pane;
        let recursive_on = self.panes[pane_idx].filter_recursive;

        let action_row = |id: &'static str,
                          label: &'static str,
                          shortcut: &'static str,
                          on_run: Box<dyn Fn(&mut TanaView, &mut Context<TanaView>)>| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(4.5))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .cursor_pointer()
                .text_size(okami_ui::typeface::text_px(10.5))
                .text_color(p.text)
                .hover(|s| s.bg(p.hover))
                .on_click(cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    this.focus_handle.focus(w, cx);
                    this.columns_menu_open = false;
                    on_run(this, cx);
                    cx.notify();
                }))
                .child(label)
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .text_color(p.text_muted)
                        .child(shortcut),
                )
        };

        let toggle_row = |id: &'static str,
                          label: &'static str,
                          checked: bool,
                          on_toggle: Box<dyn Fn(&mut TanaView, &mut Context<TanaView>)>| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(4.5))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .cursor_pointer()
                .text_size(okami_ui::typeface::text_px(10.5))
                .text_color(p.text)
                .hover(|s| s.bg(p.hover))
                .on_click(cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    this.focus_handle.focus(w, cx);
                    on_toggle(this, cx);
                    this.config.save();
                    cx.notify();
                }))
                .child(label)
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_color(if checked { p.ok } else { p.border_subtle })
                        .child(if checked { "✓" } else { "○" }),
                )
        };

        let mut pop = div()
            .id("gear-popover")
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .absolute()
            .top(px(48.0))
            .right(px(16.0))
            .w(px(252.0))
            .py(px(6.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.card_radius))
            .shadow_lg()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(10.0))
                    .pb(px(3.0))
                    .text_size(okami_ui::typeface::text_px(9.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .child("AÇÕES RÁPIDAS"),
            )
            .child(action_row(
                "gm-new-tab",
                "󰓩 Nova aba",
                "t / Ctrl+T",
                Box::new(move |v, cx| {
                    let loc = v.panes[pane_idx].location.clone();
                    v.open_new_tab(pane_idx, loc, cx);
                }),
            ))
            .child(action_row(
                "gm-mkdir",
                "󰉗 Nova pasta",
                "Ctrl+Shift+N",
                Box::new(move |v, cx| v.create_folder_and_rename(pane_idx, cx)),
            ))
            .child(action_row(
                "gm-mkfile",
                "󰈔 Novo arquivo",
                "Ctrl+N",
                Box::new(move |v, _| v.start_new_file(pane_idx)),
            ))
            .child(action_row(
                "gm-term",
                "󰆍 Abrir terminal aqui",
                "F4",
                Box::new(move |v, _| {
                    if let Some(dir) = v.panes[pane_idx].paste_target_dir() {
                        if let Err(e) = open_terminal_in(&dir) {
                            v.set_toast(e, true);
                        }
                    }
                }),
            ))
            .child(action_row(
                "gm-refresh",
                "󰑐 Atualizar tudo",
                "F5",
                Box::new(|v, cx| {
                    v.refresh_storage_async(cx);
                    v.refresh_all_panes(true, cx);
                }),
            ))
            .child(div().my(px(4.0)).h(px(1.0)).bg(p.border_subtle))
            .child(
                div()
                    .px(px(10.0))
                    .pb(px(3.0))
                    .text_size(okami_ui::typeface::text_px(9.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text_muted)
                    .child("VISUALIZAÇÃO"),
            )
            .child(toggle_row(
                "gm-hidden",
                "Mostrar ocultos (Ctrl+H)",
                self.config.show_hidden,
                Box::new(|v, cx| v.toggle_hidden(cx)),
            ))
            .child(toggle_row(
                "gm-split",
                "Painel dividido (F3)",
                self.config.split_view,
                Box::new(|v, cx| v.toggle_split_view(cx)),
            ))
            .child(toggle_row(
                "gm-recursive",
                "Buscar em subpastas",
                recursive_on,
                Box::new(move |v, cx| {
                    v.panes[pane_idx].filter_recursive = !v.panes[pane_idx].filter_recursive;
                    if v.panes[pane_idx].filter_recursive && v.panes[pane_idx].filter.is_empty() {
                        v.input_mode = InputMode::Filter;
                    }
                    v.refresh_pane(pane_idx, cx);
                }),
            ))
            .child(toggle_row(
                "gm-dirs-first",
                "Pastas primeiro",
                self.config.folders_first,
                Box::new(|v, cx| {
                    v.config.folders_first = !v.config.folders_first;
                    v.refresh_all_panes(false, cx);
                }),
            ))
            .child(div().my(px(4.0)).h(px(1.0)).bg(p.border_subtle))
            .child(
                div()
                    .px(px(10.0))
                    .pb(px(3.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child("COLUNAS & ORDEM"),
                    )
                    .child(
                        div()
                            .id("gm-reset-cols")
                            .text_size(okami_ui::typeface::text_px(9.0))
                            .text_color(p.text_muted)
                            .cursor_pointer()
                            .hover(|s| s.text_color(p.text))
                            .on_click(cx.listener(|this, _, w, cx| {
                                cx.stop_propagation();
                                this.focus_handle.focus(w, cx);
                                this.config.column_order = ColumnKind::ALL.to_vec();
                                this.config.reset_all_column_widths();
                                this.config.save();
                                cx.notify();
                            }))
                            .child("Resetar"),
                    ),
            );

        let col_count = self.config.column_order.len();
        for (i, &col) in self.config.column_order.iter().enumerate() {
            let visible = c.is_visible(col);
            let is_name = col == ColumnKind::Name;
            pop = pop.child(
                div()
                    .px(px(10.0))
                    .py(px(3.5))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .hover(|s| s.bg(p.hover))
                    .child(
                        div()
                            .id(("gm-col-tog", i))
                            .flex_1()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(if visible { p.text } else { p.text_muted })
                            .when(!is_name, |d| {
                                d.cursor_pointer().on_click(cx.listener(move |this, _, w, cx| {
                                    cx.stop_propagation();
                                    this.focus_handle.focus(w, cx);
                                    this.config.columns.toggle(col);
                                    this.config.save();
                                    this.refresh_all_panes(false, cx);
                                    cx.notify();
                                }))
                            })
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if visible { p.ok } else { p.border_subtle })
                                    .child(if visible { "✓" } else { "○" }),
                            )
                            .child(col.label()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .id(("gm-col-up", i))
                                    .px(px(4.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .text_size(okami_ui::typeface::text_px(9.5))
                                    .text_color(if i > 0 { p.text } else { p.border_subtle })
                                    .when(i > 0, |d| {
                                        d.cursor_pointer()
                                            .hover(|s| s.bg(p.accent).text_color(p.accent_fg))
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                cx.stop_propagation();
                                                this.focus_handle.focus(w, cx);
                                                this.config.shift_column(col, -1);
                                                cx.notify();
                                            }))
                                    })
                                    .child("↑"),
                            )
                            .child(
                                div()
                                    .id(("gm-col-dn", i))
                                    .px(px(4.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .text_size(okami_ui::typeface::text_px(9.5))
                                    .text_color(if i + 1 < col_count {
                                        p.text
                                    } else {
                                        p.border_subtle
                                    })
                                    .when(i + 1 < col_count, |d| {
                                        d.cursor_pointer()
                                            .hover(|s| s.bg(p.accent).text_color(p.accent_fg))
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                cx.stop_propagation();
                                                this.focus_handle.focus(w, cx);
                                                this.config.shift_column(col, 1);
                                                cx.notify();
                                            }))
                                    })
                                    .child("↓"),
                            ),
                    ),
            );
        }

        pop.child(div().my(px(4.0)).h(px(1.0)).bg(p.border_subtle))
            .child(action_row(
                "gm-restore-favs",
                "󰑐 Restaurar favoritos padrão",
                "",
                Box::new(|v, cx| {
                    let before = v.config.sidebar_favorites.clone();
                    cx.spawn(async move |weak,cx| {
                        let favorites=cx.background_executor().spawn(async {default_sidebar_favorites()}).await;
                        let _=weak.update(cx,|v,cx|{
                            if before==v.config.sidebar_favorites {
                                v.config.sidebar_favorites=favorites;
                                v.config.save();
                                v.set_toast("Favoritos padrão restaurados",false);
                            } else {v.set_toast("Favoritos alterados durante a leitura",true);}
                            cx.notify();
                        });
                    }).detach();
                }),
            ))
    }

    pub(super) fn render_context_menu(
        &self,
        menu: &ContextMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let win_sz = window.viewport_size();
        let menu_w = 248.0;
        let est_h = if menu.target_path.is_some() { 510.0 } else { 220.0 };
        let x = f32::from(menu.position.x).min((f32::from(win_sz.width) - menu_w - 8.0).max(8.0));
        let y = f32::from(menu.position.y).min((f32::from(win_sz.height) - est_h - 8.0).max(8.0));

        let pane_idx = menu.pane;
        let has_clip = self.clipboard.is_some();

        let item = |id: &'static str,
                    label: String,
                    shortcut: &'static str,
                    danger: bool,
                    action: Box<dyn Fn(&mut TanaView, &mut Context<TanaView>)>| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(4.5))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .cursor_pointer()
                .text_size(okami_ui::typeface::text_px(10.5))
                .text_color(if danger { p.danger } else { p.text })
                .hover(|s| s.bg(if danger { p.danger_bg } else { p.hover }))
                .on_click(cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    this.focus_handle.focus(w, cx);
                    this.context_menu = None;
                    action(this, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .overflow_x_hidden()
                        .whitespace_nowrap()
                        .child(label),
                )
                .when(!shortcut.is_empty(), |d| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .text_size(okami_ui::typeface::text_px(9.0))
                            .text_color(p.text_muted)
                            .child(shortcut),
                    )
                })
        };

        let mut box_el = div()
            .id("ctx-menu")
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(menu_w))
            .max_h(px((f32::from(win_sz.height) - 16.0).max(200.0)))
            .py(px(5.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.radius))
            .shadow_lg()
            .flex()
            .flex_col();

        if let Some(target) = &menu.target_path {
            let t_open = target.clone();
            let t_tab = target.clone();
            let t_exp = target.clone();
            let t_split = target.clone();
            let t_term = if menu.target_is_dir {
                target.clone()
            } else {
                target.parent().unwrap_or(Path::new("/")).to_path_buf()
            };
            let t_pin = target.clone();
            let t_copy_path = target.clone();
            let t_open_with = target.clone();
            let t_props = target.clone();
            let t_symlink = target.clone();
            let is_dir = menu.target_is_dir;
            let is_exp = menu.target_is_expanded;
            let target_parent = target.parent().unwrap_or(Path::new("/")).to_path_buf();

            box_el = box_el.child(item(
                "cm-open",
                if is_dir {
                    "Abrir pasta".into()
                } else {
                    "Abrir".into()
                },
                "Enter",
                false,
                Box::new(move |this, cx| {
                    if is_dir {
                        this.navigate_pane(pane_idx, PaneLocation::Dir(t_open.clone()), cx);
                    } else {
                        this.open_file_and_record(&t_open);
                    }
                }),
            ));

            if is_dir {
                box_el = box_el
                    .child(item(
                        "cm-new-tab",
                        "󰓩 Abrir em nova aba".into(),
                        "Meio",
                        false,
                        Box::new(move |this, cx| {
                            this.open_new_tab(pane_idx, PaneLocation::Dir(t_tab.clone()), cx);
                        }),
                    ))
                    .child(item(
                        "cm-expand",
                        if is_exp {
                            "Recolher aqui".into()
                        } else {
                            "Expandir aqui".into()
                        },
                        "→",
                        false,
                        Box::new(move |this, cx| {
                            this.toggle_expand_dir(pane_idx, t_exp.clone(), cx);
                        }),
                    ))
                    .child(item(
                        "cm-other-pane",
                        "Abrir no outro painel".into(),
                        "F3",
                        false,
                        Box::new(move |this, cx| {
                            if !this.config.split_view {
                                this.config.split_view = true;
                                this.config.save();
                            }
                            let other = 1 - pane_idx;
                            this.navigate_pane(other, PaneLocation::Dir(t_split.clone()), cx);
                        }),
                    ))
                    .child(item(
                        "cm-pin",
                        "󰐃 Fixar nos Favoritos".into(),
                        "",
                        false,
                        Box::new(move |this, _| {
                            this.pin_folder(t_pin.clone());
                        }),
                    ));
            } else {
                // "Abrir com..."
                box_el = box_el.child(item(
                    "cm-open-with",
                    "󰏌 Abrir com…".into(),
                    "",
                    false,
                    Box::new(move |this, cx| {
                        this.open_with_modal_for(t_open_with.clone(), cx);
                    }),
                ));

                // Smart type-specific actions (.exe/.msi, .AppImage/.sh/exec, .deb/.rpm, .pkg.tar.zst, .iso/.img, images)
                let mut added_smart = false;
                if is_windows_exec(target) && cmd_exists("wine") {
                    let p_wine = target.clone();
                    box_el = box_el.child(item(
                        "cm-wine",
                        "󰍲 Executar com Wine".into(),
                        "",
                        false,
                        Box::new(move |this, _| match run_with_wine(&p_wine) {
                            Ok(()) => this.set_toast("󰍲 Iniciando no Wine...", false),
                            Err(e) => this.set_toast(e, true),
                        }),
                    ));
                    added_smart = true;
                }
                if is_deb_or_rpm(target) {
                    let p_pkg = target.clone();
                    let dest_pkg = target_parent.clone();
                    box_el = box_el.child(item(
                        "cm-extract-deb",
                        "󰗄 Extrair pacote .deb/.rpm".into(),
                        "",
                        false,
                        Box::new(move |this, cx| {
                            this.run_extract_deb_rpm(p_pkg.clone(), dest_pkg.clone(), cx);
                        }),
                    ));
                    added_smart = true;
                }
                if is_arch_pkg(target) {
                    let p_arch = target.clone();
                    box_el = box_el.child(item(
                        "cm-arch-pkg",
                        "󰏗 Instalar pacote (pacman -U)".into(),
                        "",
                        false,
                        Box::new(move |this, _| match install_arch_pkg_in_terminal(&p_arch) {
                            Ok(()) => this.set_toast("Abrindo pacman -U no terminal", false),
                            Err(e) => this.set_toast(e, true),
                        }),
                    ));
                    added_smart = true;
                }
                if is_disk_image(target) {
                    let p_iso = target.clone();
                    box_el = box_el.child(item(
                        "cm-mount-iso",
                        "󰗮 Montar imagem (loop)".into(),
                        "",
                        false,
                        Box::new(move |this, cx| {
                            this.run_mount_image(p_iso.clone(), cx);
                        }),
                    ));
                    added_smart = true;
                }
                if is_previewable_image(target) && !is_gvfs_path(target) {
                    let p_miru = target.clone();
                    let p_wall = target.clone();
                    box_el = box_el
                        .child(item(
                            "cm-miru-ann",
                            "󰏫 Anotar no miru".into(),
                            "",
                            false,
                            Box::new(move |this, _| match open_in_miru_annotate(&p_miru) {
                                Ok(()) => this.set_toast("Abrindo no miru...", false),
                                Err(e) => this.set_toast(e, true),
                            }),
                        ))
                        .child(item(
                            "cm-set-wall",
                            "󰸉 Definir como papel de parede".into(),
                            "",
                            false,
                            Box::new(move |this, _| match set_desktop_wallpaper(&p_wall) {
                                Ok(m) => this.set_toast(m, false),
                                Err(e) => this.set_toast(e, true),
                            }),
                        ));
                    added_smart = true;
                }
                let is_exec = is_executable_file(target);
                if is_script_or_appimage(target) || is_exec {
                    if !is_exec {
                        let p_chmod = target.clone();
                        box_el = box_el.child(item(
                            "cm-chmod-x",
                            "󰌾 Tornar executável (+x)".into(),
                            "",
                            false,
                            Box::new(move |this, cx| match set_executable_bit(&p_chmod, true) {
                                Ok(_) => {
                                    this.set_toast("✓ Permissão +x aplicada", false);
                                    this.refresh_all_panes(false, cx);
                                }
                                Err(e) => this.set_toast(e, true),
                            }),
                        ));
                    } else {
                        let p_run = target.clone();
                        let p_term_run = target.clone();
                        box_el = box_el
                            .child(item(
                                "cm-run-exec",
                                "󰐊 Executar programa".into(),
                                "",
                                false,
                                Box::new(move |this, _| match run_executable_direct(&p_run) {
                                    Ok(()) => this.set_toast("Executando...", false),
                                    Err(e) => this.set_toast(e, true),
                                }),
                            ))
                            .child(item(
                                "cm-run-term",
                                "󰆍 Executar no terminal".into(),
                                "",
                                false,
                                Box::new(move |this, _| {
                                    match run_executable_in_terminal(&p_term_run) {
                                        Ok(()) => this.set_toast("Executando no terminal...", false),
                                        Err(e) => this.set_toast(e, true),
                                    }
                                }),
                            ));
                    }
                    let _ = added_smart;
                }
            }

            box_el = box_el
                .child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle))
                .child(item(
                    "cm-copy",
                    "Copiar".into(),
                    "Ctrl+C",
                    false,
                    Box::new(move |this, _| this.copy_or_cut_selected(pane_idx, ClipOp::Copy)),
                ))
                .child(item(
                    "cm-cut",
                    "Recortar".into(),
                    "Ctrl+X",
                    false,
                    Box::new(move |this, _| this.copy_or_cut_selected(pane_idx, ClipOp::Cut)),
                ));

            if has_clip {
                let dest = if is_dir {
                    target.clone()
                } else {
                    target_parent.clone()
                };
                box_el = box_el.child(item(
                    "cm-paste",
                    if is_dir {
                        "Colar dentro".into()
                    } else {
                        "Colar aqui".into()
                    },
                    "Ctrl+V",
                    false,
                    Box::new(move |this, cx| this.paste_into(dest.clone(), cx)),
                ));
            }

            box_el = box_el
                .child(item(
                    "cm-dup",
                    "󰆏 Duplicar".into(),
                    "",
                    false,
                    Box::new(move |this, cx| {
                        let paths = this.panes[pane_idx].selected_paths_ordered();
                        this.run_duplicate_paths(paths, cx);
                    }),
                ))
                .child(item(
                    "cm-symlink",
                    "↗ Criar link simbólico".into(),
                    "",
                    false,
                    Box::new(move |this, cx| {
                        this.run_create_symlink(t_symlink.clone(), cx);
                    }),
                ))
                .child(item(
                    "cm-rename",
                    "Renomear".into(),
                    "F2",
                    false,
                    Box::new(move |this, _| this.start_rename(pane_idx)),
                ))
                .child(item(
                    "cm-copypath",
                    "Copiar caminho".into(),
                    "",
                    false,
                    Box::new(move |this, _| {
                        copy_text_to_clipboard(&t_copy_path.to_string_lossy());
                        this.set_toast("Caminho copiado", false);
                    }),
                ))
                .child(item(
                    "cm-term",
                    "Abrir terminal aqui".into(),
                    "F4",
                    false,
                    Box::new(move |this, _| {
                        if let Err(e) = open_terminal_in(&t_term) {
                            this.set_toast(e, true);
                        }
                    }),
                ));

            // Archive extract / compress actions
            box_el = box_el.child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle));
            if !is_dir && is_archive_file(target) {
                let arch_here = target.clone();
                let dest_here = target_parent.clone();
                let arch_sub = target.clone();
                let dest_sub = target_parent.clone();
                let stem_preview = archive_stem(target);
                box_el = box_el
                    .child(item(
                        "cm-ext-here",
                        "󰗄 Extrair aqui".into(),
                        "",
                        false,
                        Box::new(move |this, cx| {
                            this.run_extract_archive(
                                arch_here.clone(),
                                dest_here.clone(),
                                false,
                                cx,
                            );
                        }),
                    ))
                    .child(item(
                        "cm-ext-sub",
                        format!("󰗄 Extrair em {stem_preview}/"),
                        "",
                        false,
                        Box::new(move |this, cx| {
                            this.run_extract_archive(arch_sub.clone(), dest_sub.clone(), true, cx);
                        }),
                    ));
            }
            let dest_zip = target_parent.clone();
            let dest_zst = target_parent;
            box_el = box_el
                .child(item(
                    "cm-zip",
                    "󰀼 Compactar em .zip".into(),
                    "",
                    false,
                    Box::new(move |this, cx| {
                        let paths = this.panes[pane_idx].selected_paths_ordered();
                        this.run_compress_selected(
                            pane_idx,
                            paths,
                            dest_zip.clone(),
                            ArchiveFormat::Zip,
                            cx,
                        );
                    }),
                ))
                .child(item(
                    "cm-tarzst",
                    "󰀼 Compactar em .tar.zst".into(),
                    "",
                    false,
                    Box::new(move |this, cx| {
                        let paths = this.panes[pane_idx].selected_paths_ordered();
                        this.run_compress_selected(
                            pane_idx,
                            paths,
                            dest_zst.clone(),
                            ArchiveFormat::TarZst,
                            cx,
                        );
                    }),
                ))
                .child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle))
                .child(item(
                    "cm-props",
                    "󰋼 Propriedades".into(),
                    "Alt+Enter",
                    false,
                    Box::new(move |this, cx| {
                        this.open_properties_for(t_props.clone(), cx);
                    }),
                ))
                .child(item(
                    "cm-trash",
                    "Mover para Lixeira".into(),
                    "Ctrl+D",
                    false,
                    Box::new(move |this, cx| {
                        let paths = this.panes[pane_idx].selected_paths_ordered();
                        this.perform_trash_paths(paths, cx);
                    }),
                ))
                .child(item(
                    "cm-del",
                    "Excluir permanentemente".into(),
                    "Shift+Del",
                    true,
                    Box::new(move |this, _| {
                        let paths = this.panes[pane_idx].selected_paths_ordered();
                        if !paths.is_empty() {
                            this.input_mode = InputMode::ConfirmDelete {
                                pane: pane_idx,
                                paths,
                                trash_names: Vec::new(),
                                empty_all_trash: false,
                                allow_trash_choice: false,
                            };
                        }
                    }),
                ));
        } else {
            box_el = box_el
                .child(item(
                    "cm-mkdir",
                    "Nova pasta".into(),
                    "Ctrl+Shift+N",
                    false,
                    Box::new(move |this, cx| this.create_folder_and_rename(pane_idx, cx)),
                ))
                .child(item(
                    "cm-mkfile",
                    "Novo arquivo".into(),
                    "Ctrl+N",
                    false,
                    Box::new(move |this, _| this.start_new_file(pane_idx)),
                ));

            if has_clip {
                box_el = box_el.child(item(
                    "cm-paste-empty",
                    "Colar aqui".into(),
                    "Ctrl+V",
                    false,
                    Box::new(move |this, cx| {
                        if let Some(dest) = this.panes[pane_idx].current_dir().cloned() {
                            this.paste_into(dest, cx);
                        }
                    }),
                ));
            }

            box_el = box_el
                .child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle))
                .child(item(
                    "cm-term-empty",
                    "Abrir terminal aqui".into(),
                    "F4",
                    false,
                    Box::new(move |this, _| {
                        if let Some(dir) = this.panes[pane_idx].current_dir().cloned() {
                            if let Err(e) = open_terminal_in(&dir) {
                                this.set_toast(e, true);
                            }
                        }
                    }),
                ))
                .child(item(
                    "cm-pin-empty",
                    "󰐃 Fixar esta pasta nos Favoritos".into(),
                    "",
                    false,
                    Box::new(move |this, _| {
                        if let Some(dir) = this.panes[pane_idx].current_dir().cloned() {
                            this.pin_folder(dir);
                        }
                    }),
                ))
                .child(item(
                    "cm-hidden-empty",
                    if self.config.show_hidden {
                        "Ocultar arquivos ocultos".into()
                    } else {
                        "Mostrar arquivos ocultos".into()
                    },
                    "Ctrl+H",
                    false,
                    Box::new(|this, cx| this.toggle_hidden(cx)),
                ))
                .child(item(
                    "cm-refresh-empty",
                    "Atualizar".into(),
                    "F5",
                    false,
                    Box::new(|this, cx| this.refresh_all_panes(true, cx)),
                ));
        }

        box_el
    }

    pub(super) fn render_sidebar_context_menu(
        &self,
        menu: &SidebarContextMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let win_sz = window.viewport_size();
        let menu_w = 224.0;
        let est_h = 210.0;
        let x = f32::from(menu.position.x).min((f32::from(win_sz.width) - menu_w - 8.0).max(8.0));
        let y = f32::from(menu.position.y).min((f32::from(win_sz.height) - est_h - 8.0).max(8.0));

        let item = |id: &'static str,
                    label: &'static str,
                    danger: bool,
                    action: Box<dyn Fn(&mut TanaView, &mut Context<TanaView>)>| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(5.0))
                .cursor_pointer()
                .text_size(okami_ui::typeface::text_px(10.5))
                .text_color(if danger { p.danger } else { p.text })
                .hover(|s| s.bg(if danger { p.danger_bg } else { p.hover }))
                .on_click(cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    this.focus_handle.focus(w, cx);
                    this.sidebar_menu = None;
                    action(this, cx);
                    cx.notify();
                }))
                .child(label)
        };

        let mut box_el = div()
            .id("sb-ctx-menu")
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(menu_w))
            .py(px(5.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.radius))
            .shadow_lg()
            .flex()
            .flex_col();

        match &menu.target {
            SidebarContextTarget::Home => {
                let hp = PathBuf::from(&self.home_dir);
                let hp2 = hp.clone();
                let hp3 = hp.clone();
                let hp4 = hp.clone();
                box_el = box_el
                    .child(item(
                        "sbcm-home-open",
                        "Abrir Home",
                        false,
                        Box::new(move |this, cx| {
                            this.navigate_pane(this.active_pane, PaneLocation::Dir(hp.clone()), cx);
                        }),
                    ))
                    .child(item(
                        "sbcm-home-tab",
                        "󰓩 Abrir em nova aba",
                        false,
                        Box::new(move |this, cx| {
                            this.open_new_tab(this.active_pane, PaneLocation::Dir(hp2.clone()), cx);
                        }),
                    ))
                    .child(item(
                        "sbcm-home-split",
                        "Abrir no outro painel",
                        false,
                        Box::new(move |this, cx| {
                            if !this.config.split_view {
                                this.config.split_view = true;
                                this.config.save();
                            }
                            let other = 1 - this.active_pane;
                            this.navigate_pane(other, PaneLocation::Dir(hp3.clone()), cx);
                        }),
                    ))
                    .child(item(
                        "sbcm-home-term",
                        "Abrir terminal aqui",
                        false,
                        Box::new(move |this, _| {
                            if let Err(e) = open_terminal_in(&hp4) {
                                this.set_toast(e, true);
                            }
                        }),
                    ));
            }
            SidebarContextTarget::Favorite(idx) => {
                let idx = *idx;
                let fav_count = self.config.sidebar_favorites.len();
                if let Some(fav) = self.config.sidebar_favorites.get(idx).cloned() {
                    let p1 = fav.path.clone();
                    let p2 = fav.path.clone();
                    let p3 = fav.path.clone();
                    let cur_name = fav.name.clone();
                    box_el = box_el
                        .child(item(
                            "sbcm-fav-open",
                            "Abrir pasta",
                            false,
                            Box::new(move |this, cx| {
                                this.navigate_pane(
                                    this.active_pane,
                                    PaneLocation::Dir(p1.clone()),
                                    cx,
                                );
                            }),
                        ))
                        .child(item(
                            "sbcm-fav-tab",
                            "󰓩 Abrir em nova aba",
                            false,
                            Box::new(move |this, cx| {
                                this.open_new_tab(
                                    this.active_pane,
                                    PaneLocation::Dir(p2.clone()),
                                    cx,
                                );
                            }),
                        ))
                        .child(item(
                            "sbcm-fav-split",
                            "Abrir no outro painel",
                            false,
                            Box::new(move |this, cx| {
                                if !this.config.split_view {
                                    this.config.split_view = true;
                                    this.config.save();
                                }
                                let other = 1 - this.active_pane;
                                this.navigate_pane(other, PaneLocation::Dir(p3.clone()), cx);
                            }),
                        ))
                        .child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle));
                    if idx > 0 {
                        box_el = box_el.child(item(
                            "sbcm-fav-up",
                            "↑ Mover para cima",
                            false,
                            Box::new(move |this, _| {
                                if idx > 0 && idx < this.config.sidebar_favorites.len() {
                                    this.config.sidebar_favorites.swap(idx, idx - 1);
                                    this.config.save();
                                }
                            }),
                        ));
                    }
                    if idx + 1 < fav_count {
                        box_el = box_el.child(item(
                            "sbcm-fav-dn",
                            "↓ Mover para baixo",
                            false,
                            Box::new(move |this, _| {
                                if idx + 1 < this.config.sidebar_favorites.len() {
                                    this.config.sidebar_favorites.swap(idx, idx + 1);
                                    this.config.save();
                                }
                            }),
                        ));
                    }
                    box_el = box_el
                        .child(item(
                            "sbcm-fav-ren",
                            "Renomear atalho",
                            false,
                            Box::new(move |this, _| {
                                this.input_mode = InputMode::RenameFavorite {
                                    idx,
                                    text: cur_name.clone(),
                                };
                            }),
                        ))
                        .child(item(
                            "sbcm-fav-rm",
                            "Remover dos Favoritos",
                            true,
                            Box::new(move |this, _| {
                                if idx < this.config.sidebar_favorites.len() {
                                    let removed = this.config.sidebar_favorites.remove(idx);
                                    this.config.save();
                                    this.set_toast(
                                        format!("'{}' removido dos Favoritos", removed.name),
                                        false,
                                    );
                                }
                            }),
                        ));
                }
            }
            SidebarContextTarget::Trash => {
                let has_trash = self.trash_items_count > 0;
                box_el = box_el
                    .child(item(
                        "sbcm-trash-open",
                        "Abrir Lixeira",
                        false,
                        Box::new(|this, cx| {
                            this.navigate_pane(this.active_pane, PaneLocation::Trash, cx);
                        }),
                    ))
                    .child(item(
                        "sbcm-trash-tab",
                        "󰓩 Abrir em nova aba",
                        false,
                        Box::new(|this, cx| {
                            this.open_new_tab(this.active_pane, PaneLocation::Trash, cx);
                        }),
                    ))
                    .when(has_trash, |d| {
                        d.child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle))
                            .child(item(
                                "sbcm-trash-empty",
                                "󰩺 Esvaziar Lixeira",
                                true,
                                Box::new(|this, _| {
                                    this.input_mode = InputMode::ConfirmDelete {
                                        pane: this.active_pane,
                                        paths: Vec::new(),
                                        trash_names: Vec::new(),
                                        empty_all_trash: true,
                                        allow_trash_choice: false,
                                    };
                                }),
                            ))
                    });
            }
            SidebarContextTarget::Recent => {
                box_el = box_el
                    .child(item(
                        "sbcm-rec-open",
                        "Abrir Recentes",
                        false,
                        Box::new(|this, cx| {
                            this.navigate_pane(this.active_pane, PaneLocation::Recent, cx);
                        }),
                    ))
                    .child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle))
                    .child(item(
                        "sbcm-rec-clear",
                        "Limpar histórico de Recentes",
                        true,
                        Box::new(|this, cx| {
                            this.clear_recents_action(cx);
                        }),
                    ));
            }
            SidebarContextTarget::Device(part) => {
                let p_open = part.clone();
                let p_umount = part.clone();
                let p_eject = part.clone();
                let p_gear = part.clone();
                let can_unmount = part.can_unmount();
                let removable = part.removable;
                let pos = menu.position;
                box_el = box_el.child(item(
                    "sbcm-dev-open",
                    if part.mountpoint.is_some() {
                        "Abrir partição"
                    } else {
                        "Montar e abrir"
                    },
                    false,
                    Box::new(move |this, cx| {
                        this.click_device_card(p_open.clone(), cx);
                    }),
                ));
                if can_unmount {
                    box_el = box_el.child(item(
                        "sbcm-dev-umount",
                        "Desmontar",
                        false,
                        Box::new(move |this, cx| {
                            this.unmount_or_eject_device(p_umount.clone(), false, cx);
                        }),
                    ));
                }
                if can_unmount && removable {
                    box_el = box_el.child(item(
                        "sbcm-dev-eject",
                        "󰜥 Ejetar com segurança",
                        false,
                        Box::new(move |this, cx| {
                            this.unmount_or_eject_device(p_eject.clone(), true, cx);
                        }),
                    ));
                }
                box_el = box_el
                    .child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle))
                    .child(item(
                        "sbcm-dev-tools",
                        "󰒓 Ferramentas de disco…",
                        false,
                        Box::new(move |this, _| {
                            this.device_tools_menu = Some(DeviceToolsMenu {
                                position: pos,
                                target: DeviceMenuTarget::Partition(p_gear.clone()),
                            });
                        }),
                    ));
            }
            SidebarContextTarget::Ssh(idx) => {
                let idx = *idx;
                if let Some(bm) = self.config.ssh_bookmarks.get(idx).cloned() {
                    let is_mounted = self.storage.mounted_ssh.contains_key(&bm.sftp_uri());
                    let bm1 = bm.clone();
                    let bm2 = bm.clone();
                    let bm3 = bm.clone();
                    let ssh_cmd = bm.ssh_command();
                    box_el = box_el
                        .child(item(
                            "sbcm-ssh-open",
                            if is_mounted {
                                "Abrir servidor"
                            } else {
                                "Conectar via SFTP"
                            },
                            false,
                            Box::new(move |this, cx| {
                                this.connect_ssh_bookmark(bm1.clone(), cx);
                            }),
                        ))
                        .child(item(
                            "sbcm-ssh-term",
                            "󰆍 Abrir terminal SSH",
                            false,
                            Box::new(move |this, _| {
                                match open_ssh_in_terminal(&bm3.user, &bm3.host, bm3.port) {
                                    Ok(()) => this.set_toast(
                                        format!("Abrindo SSH em {}", bm3.name),
                                        false,
                                    ),
                                    Err(e) => this.set_toast(e, true),
                                }
                            }),
                        ))
                        .child(item(
                            "sbcm-ssh-copy",
                            "󰆏 Copiar comando SSH",
                            false,
                            Box::new(move |this, _| {
                                copy_text_to_clipboard(&ssh_cmd);
                                this.set_toast(format!("Copiado: {ssh_cmd}"), false);
                            }),
                        ));
                    if is_mounted {
                        box_el = box_el.child(item(
                            "sbcm-ssh-disc",
                            "󰜥 Desconectar",
                            false,
                            Box::new(move |this, cx| {
                                this.disconnect_ssh_bookmark(bm2.clone(), cx);
                            }),
                        ));
                    }
                    box_el = box_el
                        .child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle))
                        .child(item(
                            "sbcm-ssh-rm",
                            "Remover servidor",
                            true,
                            Box::new(move |this, _| {
                                if idx < this.config.ssh_bookmarks.len() {
                                    this.config.ssh_bookmarks.remove(idx);
                                    this.config.save();
                                    this.set_toast("Ligação SSH removida", false);
                                }
                            }),
                        ));
                }
            }
        }

        box_el
    }


    pub(super) fn render_device_tools_menu(
        &self,
        menu: &DeviceToolsMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let win_sz = window.viewport_size();
        let menu_w = 248.0;
        let menu_h = 215.0;
        let x = f32::from(menu.position.x).min((f32::from(win_sz.width) - menu_w - 8.0).max(8.0));
        let y = f32::from(menu.position.y).min((f32::from(win_sz.height) - menu_h - 8.0).max(8.0));

        let item = |id: &'static str,
                    label: &'static str,
                    danger: bool,
                    action: Box<dyn Fn(&mut TanaView, &mut Context<TanaView>)>| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(6.0))
                .cursor_pointer()
                .text_size(okami_ui::typeface::text_px(11.0))
                .text_color(if danger { p.danger } else { p.text })
                .hover(|s| s.bg(if danger { p.danger_bg } else { p.hover }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.device_tools_menu = None;
                        action(this, cx);
                        cx.notify();
                    }),
                )
                .child(label)
        };

        let mut box_el = div()
            .id("dev-tools-menu")
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(menu_w))
            .py(px(5.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.radius))
            .shadow_lg()
            .flex()
            .flex_col();

        match &menu.target {
            DeviceMenuTarget::Disk(disk) => {
                let d1 = disk.dev_path.clone();
                let m1 = disk.model.clone();
                let d2 = disk.dev_path.clone();
                let m2 = disk.model.clone();
                let mounted_part = disk
                    .partitions
                    .iter()
                    .find(|pt| pt.mountpoint.is_some() && !pt.is_system_boot())
                    .or_else(|| disk.partitions.iter().find(|pt| pt.mountpoint.is_some()))
                    .cloned();

                box_el = box_el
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
                            .child(format!("DISCO · {}", disk.dev_path)),
                    )
                    .child(item(
                        "dt-smart",
                        "󰓅 Verificar Saúde (SMART)",
                        false,
                        Box::new(move |this, cx| {
                            this.launch_disk_smart(d1.clone(), m1.clone(), false, cx);
                        }),
                    ))
                    .child(item(
                        "dt-smart-test",
                        "󰙨 Auto-teste SMART Rápido (~2m)",
                        false,
                        Box::new(move |this, cx| {
                            this.launch_disk_smart(d2.clone(), m2.clone(), true, cx);
                        }),
                    ));

                if let Some(mpart) = mounted_part {
                    let bench_part = mpart.clone();
                    box_el = box_el.child(item(
                        "dt-bench",
                        "󰓅 Teste de Velocidade (L/E)",
                        false,
                        Box::new(move |this, cx| {
                            this.launch_speed_bench(bench_part.clone(), cx);
                        }),
                    ));
                    if disk.trim_supported {
                        if let Some(mp) = mpart.mountpoint.clone() {
                            let lbl = mpart.display_name();
                            box_el = box_el.child(item(
                                "dt-trim",
                                "󰃢 Executar TRIM (SSD/NVMe)",
                                false,
                                Box::new(move |this, cx| {
                                    this.launch_fstrim(mp.clone(), lbl.clone(), cx);
                                }),
                            ));
                        }
                    }
                }
            }
            DeviceMenuTarget::Partition(part) => {
                let p_bench = part.clone();
                let p_fsck = part.clone();
                let parent_dev = format!("/dev/{}", part.parent_disk);
                let parent_model = if part.disk_model.is_empty() {
                    part.parent_disk.clone()
                } else {
                    part.disk_model.clone()
                };
                let is_protected = part.mountpoint.as_deref() == Some(Path::new("/"))
                    || part.is_system_boot();
                let p_fmt = part.clone();
                let trim_ok = !part.removable
                    && part.mountpoint.is_some()
                    && !part.is_system_boot();

                box_el = box_el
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
                            .child(format!("{} · {}", part.display_name(), part.dev_path)),
                    )
                    .child(item(
                        "pt-bench",
                        "󰓅 Teste de Velocidade (L/E)",
                        false,
                        Box::new(move |this, cx| {
                            this.launch_speed_bench(p_bench.clone(), cx);
                        }),
                    ))
                    .child(item(
                        "pt-fsck",
                        "󰄬 Verificar Integridade (fsck)",
                        false,
                        Box::new(move |this, cx| {
                            this.launch_fsck_check(p_fsck.clone(), cx);
                        }),
                    ))
                    .child(item(
                        "pt-smart",
                        "󰓅 Saúde SMART do Disco",
                        false,
                        Box::new(move |this, cx| {
                            this.launch_disk_smart(
                                parent_dev.clone(),
                                parent_model.clone(),
                                false,
                                cx,
                            );
                        }),
                    ));

                if trim_ok {
                    if let Some(mp) = part.mountpoint.clone() {
                        let lbl = part.display_name();
                        box_el = box_el.child(item(
                            "pt-trim",
                            "󰃢 Executar TRIM (SSD/NVMe)",
                            false,
                            Box::new(move |this, cx| {
                                this.launch_fstrim(mp.clone(), lbl.clone(), cx);
                            }),
                        ));
                    }
                }

                box_el = box_el.child(div().my(px(3.0)).h(px(1.0)).bg(p.border_subtle));
                if is_protected {
                    box_el = box_el.child(
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(p.text_muted)
                            .child("󰌾 Sistema protegido (não formatável)"),
                    );
                } else {
                    box_el = box_el.child(item(
                        "pt-format",
                        "󰆴 Formatar Partição...",
                        true,
                        Box::new(move |this, _| {
                            this.input_mode =
                                InputMode::FormatPartition(FormatForm::new(p_fmt.clone()));
                        }),
                    ));
                }
            }
        }

        box_el
    }

}
