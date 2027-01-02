//! Modais e diálogos do Tana (Abrir com, Propriedades, SSH, Relatórios, Formatação e Renomear em Lote).

use super::*;

impl TanaView {
    pub(super) fn render_open_with_modal(
        &self,
        modal: &OpenWithModal,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let fname = modal
            .path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target_path = modal.path.clone();
        let mime = modal.mime.clone();
        let scroll = modal.scroll.clone();

        let mut list = div()
            .id("open-with-list")
            .w_full()
            .h(px(320.0))
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .flex()
            .flex_col()
            .gap(px(4.0));

        if modal.apps.is_empty() {
            list = list.child(
                div()
                    .p(px(16.0))
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .text_color(p.text_muted)
                    .child("Nenhum aplicativo compatível encontrado."),
            );
        } else {
            for (i, app) in modal.apps.iter().enumerate() {
                let app_run = app.clone();
                let app_def = app.clone();
                let p_run = target_path.clone();
                let mime_def = mime.clone();
                list = list.child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .py(px(6.0))
                        .bg(if app.is_recommended { p.surface } else { p.bg })
                        .border_1()
                        .border_color(p.border_subtle)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(okami_ui::typeface::text_px(11.5))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(p.text)
                                                .child(app.name.clone()),
                                        )
                                        .when(app.is_recommended, |d| {
                                            d.child(
                                                div()
                                                    .px(px(4.0))
                                                    .py(px(1.0))
                                                    .bg(p.bg)
                                                    .border_1()
                                                    .border_color(p.border_subtle)
                                                    .text_size(okami_ui::typeface::text_px(8.5))
                                                    .text_color(p.text_muted)
                                                    .child("COMPATÍVEL"),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(9.5))
                                        .text_color(p.text_muted)
                                        .overflow_x_hidden()
                                        .whitespace_nowrap()
                                        .child(app.desktop_id.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_shrink_0()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .id(("ow-def", i))
                                        .px(px(7.0))
                                        .py(px(3.0))
                                        .bg(p.bg)
                                        .border_1()
                                        .border_color(p.border_subtle)
                                        .text_size(okami_ui::typeface::text_px(10.0))
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.hover).border_color(p.border))
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            cx.stop_propagation();
                                            this.focus_handle.focus(w, cx);
                                            match set_default_desktop_app(
                                                &mime_def,
                                                &app_def.desktop_id,
                                            ) {
                                                Ok(()) => this.set_toast(
                                                    format!("✓ {} definido como padrão", app_def.name),
                                                    false,
                                                ),
                                                Err(e) => this.set_toast(e, true),
                                            }
                                            cx.notify();
                                        }))
                                        .child("Padrão"),
                                )
                                .child(
                                    div()
                                        .id(("ow-run", i))
                                        .px(px(9.0))
                                        .py(px(3.0))
                                        .bg(p.accent)
                                        .text_color(p.accent_fg)
                                        .text_size(okami_ui::typeface::text_px(10.0))
                                        .font_weight(FontWeight::BOLD)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            cx.stop_propagation();
                                            this.focus_handle.focus(w, cx);
                                            this.open_with_modal = None;
                                            match launch_desktop_app(&app_run, &p_run) {
                                                Ok(()) => this.set_toast(
                                                    format!("Abrindo com {}", app_run.name),
                                                    false,
                                                ),
                                                Err(e) => this.set_toast(e, true),
                                            }
                                            cx.notify();
                                        }))
                                        .child("Abrir"),
                                ),
                        ),
                );
            }
        }

        div()
            .id("open-with-backdrop")
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.open_with_modal = None;
                    this.focus_handle.focus(w, cx);
                    cx.notify();
                }),
            )
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x14141466))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("open-with-card")
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }))
                    .w(px(480.0))
                    .p(px(14.0))
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .pb(px(6.0))
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(12.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text)
                                            .child(format!("󰏌 Abrir '{fname}' com…")),
                                    )
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(9.5))
                                            .text_color(p.text_muted)
                                            .child(format!("MIME: {mime}")),
                                    ),
                            )
                            .child(
                                div()
                                    .id("ow-close-x")
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.hover))
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.open_with_modal = None;
                                        this.focus_handle.focus(w, cx);
                                        cx.notify();
                                    }))
                                    .child("✕"),
                            ),
                    )
                    .child(list),
            )
    }

    pub(super) fn render_properties_modal(
        &self,
        props: &FileProperties,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let is_exec = (props.mode & 0o111) != 0;
        let octal = format!("{:04o}", props.mode & 0o7777);
        let perm_str = format_permissions(props.mode, props.is_dir, props.is_symlink);
        let size_line = if props.size_unknown {
            "Indisponível ou acima do limite de leitura".to_owned()
        } else if let Some(n) = props.dir_items {
            format!(
                "{} ({} itens diretos)",
                format_size(props.size_bytes),
                if n > 1000 {
                    "1000+".to_string()
                } else {
                    n.to_string()
                }
            )
        } else {
            format!("{} ({} bytes)", format_size(props.size_bytes), props.size_bytes)
        };

        let kv = |k: &'static str, v: String| {
            div()
                .w_full()
                .flex()
                .flex_row()
                .gap(px(8.0))
                .text_size(okami_ui::typeface::text_px(10.5))
                .child(
                    div()
                        .w(px(110.0))
                        .flex_shrink_0()
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text_muted)
                        .child(k),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_x_hidden()
                        .whitespace_nowrap()
                        .text_color(p.text)
                        .child(v),
                )
        };

        let p_exec = props.path.clone();
        let sha_copy = props.sha256.clone();
        let md5_copy = props.md5.clone();

        div()
            .id("props-backdrop")
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.properties_modal = None;
                    this.focus_handle.focus(w, cx);
                    cx.notify();
                }),
            )
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x14141466))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("props-card")
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }))
                    .w(px(520.0))
                    .p(px(14.0))
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .pb(px(6.0))
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text)
                                    .child(format!("󰋼 Propriedades · {}", props.name)),
                            )
                            .child(
                                div()
                                    .id("props-close-x")
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.hover))
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.properties_modal = None;
                                        this.focus_handle.focus(w, cx);
                                        cx.notify();
                                    }))
                                    .child("✕"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .child(kv("Caminho", props.path.to_string_lossy().into_owned()))
                            .when_some(props.symlink_target.clone(), |d, t| {
                                d.child(kv("Destino link", t))
                            })
                            .child(kv("Tipo", format!("{} ({})", props.kind_label, props.mime)))
                            .child(kv("Tamanho", size_line))
                            .child(kv("Dono", props.owner_str.clone()))
                            .child(kv("Permissões", format!("{perm_str}  ({octal})")))
                            .child(kv("Modificado", props.modified_str.clone()))
                            .child(kv("Criado", props.created_str.clone())),
                    )
                    .when(!props.is_dir, |d| {
                        d.child(div().h(px(1.0)).bg(p.border_subtle))
                            .child(
                                div()
                                    .id("props-toggle-exec")
                                    .px(px(10.0))
                                    .py(px(7.0))
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.hover).border_color(p.border))
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        cx.stop_propagation();
                                        this.focus_handle.focus(w, cx);
                                        match set_executable_bit(&p_exec, !is_exec) {
                                            Ok(new_mode) => {
                                                if let Some(pm) = this.properties_modal.as_mut() {
                                                    pm.mode = new_mode;
                                                }
                                                this.refresh_all_panes(false, cx);
                                                this.set_toast(
                                                    if !is_exec {
                                                        "✓ Marcado como executável (+x)"
                                                    } else {
                                                        "✓ Permissão executável removida (-x)"
                                                    },
                                                    false,
                                                );
                                            }
                                            Err(e) => this.set_toast(e, true),
                                        }
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .text_size(okami_ui::typeface::text_px(11.0))
                                            .text_color(p.text)
                                            .child("Permitir executar arquivo como programa (chmod +x)"),
                                    )
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .bg(if is_exec { p.accent } else { p.bg })
                                            .text_color(if is_exec { p.accent_fg } else { p.text_muted })
                                            .border_1()
                                            .border_color(p.border)
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .font_weight(FontWeight::BOLD)
                                            .child(if is_exec { "ATIVO" } else { "OFF" }),
                                    ),
                            )
                            .child(
                                div()
                                    .p(px(8.0))
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(okami_ui::typeface::text_px(10.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(p.text_muted)
                                                    .child("VERIFICAÇÃO DE INTEGRIDADE (HASH)"),
                                            )
                                            .child(
                                                div()
                                                    .id("props-calc-hash")
                                                    .px(px(8.0))
                                                    .py(px(2.5))
                                                    .bg(p.bg)
                                                    .border_1()
                                                    .border_color(p.border)
                                                    .text_size(okami_ui::typeface::text_px(10.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(p.accent).text_color(p.accent_fg))
                                                    .on_click(cx.listener(|this, _, w, cx| {
                                                        cx.stop_propagation();
                                                        this.focus_handle.focus(w, cx);
                                                        this.compute_properties_hashes(cx);
                                                    }))
                                                    .child(if props.hashing {
                                                        "Calculando…"
                                                    } else {
                                                        "Calcular SHA-256 / MD5"
                                                    }),
                                            ),
                                    )
                                    .when_some(sha_copy, |b, sha| {
                                        let sha_c = sha.clone();
                                        b.child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(6.0))
                                                .text_size(okami_ui::typeface::text_px(9.5))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .overflow_x_hidden()
                                                        .whitespace_nowrap()
                                                        .text_color(p.text)
                                                        .child(format!("SHA256: {sha}")),
                                                )
                                                .child(
                                                    div()
                                                        .id("props-copy-sha")
                                                        .px(px(6.0))
                                                        .py(px(1.0))
                                                        .bg(p.bg)
                                                        .border_1()
                                                        .border_color(p.border_subtle)
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(p.hover))
                                                        .on_click(cx.listener(move |this, _, w, cx| {
                                                            this.focus_handle.focus(w, cx);
                                                            copy_text_to_clipboard(&sha_c);
                                                            this.set_toast("SHA-256 copiado", false);
                                                            cx.notify();
                                                        }))
                                                        .child("Copiar"),
                                                ),
                                        )
                                    })
                                    .when_some(md5_copy, |b, md5| {
                                        let md5_c = md5.clone();
                                        b.child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(6.0))
                                                .text_size(okami_ui::typeface::text_px(9.5))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .overflow_x_hidden()
                                                        .whitespace_nowrap()
                                                        .text_color(p.text_muted)
                                                        .child(format!("MD5:    {md5}")),
                                                )
                                                .child(
                                                    div()
                                                        .id("props-copy-md5")
                                                        .px(px(6.0))
                                                        .py(px(1.0))
                                                        .bg(p.bg)
                                                        .border_1()
                                                        .border_color(p.border_subtle)
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(p.hover))
                                                        .on_click(cx.listener(move |this, _, w, cx| {
                                                            this.focus_handle.focus(w, cx);
                                                            copy_text_to_clipboard(&md5_c);
                                                            this.set_toast("MD5 copiado", false);
                                                            cx.notify();
                                                        }))
                                                        .child("Copiar"),
                                                ),
                                        )
                                    }),
                            )
                    }),
            )
    }

    pub(super) fn render_add_ssh_modal(&self, form: &SshForm, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let fields = [
            (0, "Nome (ex: servidor-casa)", &form.name),
            (1, "Usuário SSH", &form.user),
            (2, "Host ou IP (ex: 192.0.2.20)", &form.host),
            (3, "Porta", &form.port),
            (4, "Caminho remoto", &form.remote_path),
        ];

        let mut card = div()
            .id("ssh-modal-card")
            .w(px(380.0))
            .p(px(16.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.radius))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .pb(px(6.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child("󰣀 Fixar Nova Ligação SSH / SFTP"),
                    )
                    .child(
                        div()
                            .id("ssh-modal-x")
                            .cursor_pointer()
                            .text_color(p.text_muted)
                            .hover(|s| s.text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.input_mode = InputMode::None;
                                cx.notify();
                            }))
                            .child("×"),
                    ),
            );

        for (idx, label, val) in fields {
            let active = form.active_field == idx;
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_muted)
                            .child(label),
                    )
                    .child(
                        div()
                            .id(("ssh-field", idx))
                            .w_full()
                            .h(px(28.0))
                            .px(px(8.0))
                            .bg(p.surface_alt)
                            .border_1()
                            .border_color(if active { p.accent } else { p.border_subtle })
                            .rounded(px(p.radius))
                            .flex()
                            .items_center()
                            .text_size(okami_ui::typeface::text_px(11.5))
                            .text_color(p.text)
                            .cursor_text()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let InputMode::AddSsh(ref mut f) = this.input_mode {
                                    f.active_field = idx;
                                }
                                cx.notify();
                            }))
                            .child(if active {
                                format!("{val}▏")
                            } else {
                                val.clone()
                            }),
                    ),
            );
        }

        let form_submit = form.clone();
        card = card.child(
            div()
                .pt(px(4.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(okami_ui::typeface::text_px(9.5))
                        .text_color(p.text_muted)
                        .child("Tab alterna campos · Enter salva"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(6.0))
                        .child(
                            div()
                                .id("ssh-cancel")
                                .px(px(10.0))
                                .py(px(5.0))
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border_subtle)
                                .rounded(px(p.radius))
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .text_color(p.text)
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.input_mode = InputMode::None;
                                    cx.notify();
                                }))
                                .child("Cancelar"),
                        )
                        .child(
                            div()
                                .id("ssh-save")
                                .px(px(12.0))
                                .py(px(5.0))
                                .bg(p.accent)
                                .text_color(p.accent_fg)
                                .rounded(px(p.radius))
                                .text_size(okami_ui::typeface::text_px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.save_ssh_form(form_submit.clone(), cx);
                                    cx.notify();
                                }))
                                .child("Fixar SSH"),
                        ),
                ),
        );

        div()
            .id("ssh-modal-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x00000055))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.input_mode = InputMode::None;
                cx.notify();
            }))
            .child(card)
    }


    pub(super) fn render_tool_report_modal(
        &self,
        report: &ToolReport,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let copy_out = report.output.clone();

        let mut pills_row = div().flex().flex_row().flex_wrap().gap(px(6.0));
        for (k, v) in &report.summary_pills {
            pills_row = pills_row.child(
                div()
                    .px(px(8.0))
                    .py(px(5.0))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border_subtle)
                    .rounded(px(p.radius))
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(8.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child(k.clone()),
                    )
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(11.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(v.clone()),
                    ),
            );
        }

        let card = div()
            .id("tool-report-card")
            .w(px(620.0))
            .max_h(px(540.0))
            .p(px(16.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.radius))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .pb(px(6.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text)
                                    .child(report.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .text_color(p.text_muted)
                                    .child(report.subtitle.clone()),
                            ),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(2.0))
                            .bg(if report.ok { p.surface } else { p.danger_bg })
                            .border_1()
                            .border_color(if report.ok { p.ok } else { p.danger })
                            .rounded(px(p.radius))
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if report.ok { p.ok } else { p.danger })
                            .child(if report.ok { "✓ OK" } else { "⚠ AVISO" }),
                    ),
            )
            .when(!report.summary_pills.is_empty(), |d| d.child(pills_row))
            .child(
                div()
                    .id("report-log-scroll")
                    .w_full()
                    .h(px(280.0))
                    .p(px(10.0))
                    .bg(p.surface_alt)
                    .border_1()
                    .border_color(p.border_subtle)
                    .rounded(px(p.radius))
                    .overflow_y_scroll()
                    .track_scroll(&self.report_scroll)
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .text_color(p.text)
                    .child(report.output.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("report-copy")
                            .px(px(10.0))
                            .py(px(5.0))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .rounded(px(p.radius))
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .text_color(p.text)
                            .cursor_pointer()
                            .hover(|s| s.bg(p.hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                copy_text_to_clipboard(&copy_out);
                                this.set_toast("Relatório copiado", false);
                                cx.notify();
                            }))
                            .child("Copiar relatório"),
                    )
                    .child(
                        div()
                            .id("report-close")
                            .px(px(12.0))
                            .py(px(5.0))
                            .bg(p.accent)
                            .text_color(p.accent_fg)
                            .rounded(px(p.radius))
                            .text_size(okami_ui::typeface::text_px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tool_report = None;
                                cx.notify();
                            }))
                            .child("Fechar (Esc)"),
                    ),
            );

        div()
            .id("tool-report-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x00000055))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.tool_report = None;
                cx.notify();
            }))
            .child(card)
    }

    pub(super) fn render_format_modal(&self, form: &FormatForm, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let fs_choices = [
            FormatFs::Fat32,
            FormatFs::Exfat,
            FormatFs::Ext4,
            FormatFs::Ntfs,
        ];
        let confirmed = form.is_confirmed();
        let submit_form = form.clone();

        let mut fs_row = div().flex().flex_row().gap(px(6.0));
        for (i, kind) in fs_choices.iter().enumerate() {
            let active = form.fs_kind == *kind;
            let k = *kind;
            fs_row = fs_row.child(
                div()
                    .id(("fmt-fs", i))
                    .flex_1()
                    .py(px(6.0))
                    .bg(if active { p.accent } else { p.surface })
                    .text_color(if active { p.accent_fg } else { p.text })
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .rounded(px(p.radius))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(if active { FontWeight::BOLD } else { FontWeight::MEDIUM })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let InputMode::FormatPartition(ref mut f) = this.input_mode {
                            f.fs_kind = k;
                        }
                        cx.notify();
                    }))
                    .child(kind.label()),
            );
        }

        let card = div()
            .id("fmt-modal-card")
            .w(px(440.0))
            .p(px(16.0))
            .bg(p.bg)
            .border_1()
            .border_color(p.danger)
            .rounded(px(p.radius))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .pb(px(6.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.danger)
                            .child(format!("󰆴 Formatar {}", form.part.dev_path)),
                    )
                    .child(
                        div()
                            .id("fmt-close-x")
                            .cursor_pointer()
                            .text_color(p.text_muted)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.input_mode = InputMode::None;
                                cx.notify();
                            }))
                            .child("×"),
                    ),
            )
            .child(
                div()
                    .p(px(8.0))
                    .bg(p.danger_bg)
                    .border_1()
                    .border_color(p.danger)
                    .rounded(px(p.radius))
                    .text_size(okami_ui::typeface::text_px(10.5))
                    .text_color(p.danger)
                    .child(format!(
                        "⚠ ATENÇÃO: Todos os arquivos em {} ({}, {}) serão apagados permanentemente!",
                        form.part.dev_path,
                        form.part.display_name(),
                        format_size(form.part.size_bytes)
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_muted)
                            .child("SISTEMA DE ARQUIVOS"),
                    )
                    .child(fs_row)
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .text_color(p.text_muted)
                            .child(form.fs_kind.hint()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_muted)
                            .child("Rótulo do volume (opcional)"),
                    )
                    .child(
                        div()
                            .id("fmt-lbl-input")
                            .w_full()
                            .h(px(28.0))
                            .px(px(8.0))
                            .bg(p.surface_alt)
                            .border_1()
                            .border_color(if form.active_field == 0 {
                                p.accent
                            } else {
                                p.border_subtle
                            })
                            .rounded(px(p.radius))
                            .flex()
                            .items_center()
                            .text_size(okami_ui::typeface::text_px(11.5))
                            .text_color(p.text)
                            .cursor_text()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let InputMode::FormatPartition(ref mut f) = this.input_mode {
                                    f.active_field = 0;
                                }
                                cx.notify();
                            }))
                            .child(if form.active_field == 0 {
                                format!("{}▏", form.label)
                            } else {
                                form.label.clone()
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.danger)
                            .child(format!(
                                "Confirmação: digite '{}' para liberar a formatação",
                                form.part.name
                            )),
                    )
                    .child(
                        div()
                            .id("fmt-confirm-input")
                            .w_full()
                            .h(px(28.0))
                            .px(px(8.0))
                            .bg(p.surface_alt)
                            .border_1()
                            .border_color(if form.active_field == 1 {
                                p.danger
                            } else {
                                p.border_subtle
                            })
                            .rounded(px(p.radius))
                            .flex()
                            .items_center()
                            .text_size(okami_ui::typeface::text_px(11.5))
                            .text_color(p.text)
                            .cursor_text()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let InputMode::FormatPartition(ref mut f) = this.input_mode {
                                    f.active_field = 1;
                                }
                                cx.notify();
                            }))
                            .child(if form.active_field == 1 {
                                format!("{}▏", form.confirm)
                            } else {
                                form.confirm.clone()
                            }),
                    ),
            )
            .child(
                div()
                    .pt(px(4.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .text_color(p.text_muted)
                            .child("Tab alterna campo · Esc cancela"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("fmt-cancel")
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .rounded(px(p.radius))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(p.text)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.input_mode = InputMode::None;
                                        cx.notify();
                                    }))
                                    .child("Cancelar"),
                            )
                            .child(
                                div()
                                    .id("fmt-submit")
                                    .px(px(12.0))
                                    .py(px(5.0))
                                    .bg(if confirmed { p.danger } else { p.surface })
                                    .text_color(if confirmed {
                                        p.accent_fg
                                    } else {
                                        p.text_muted
                                    })
                                    .border_1()
                                    .border_color(if confirmed {
                                        p.danger
                                    } else {
                                        p.border_subtle
                                    })
                                    .rounded(px(p.radius))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .when(confirmed, |d| d.cursor_pointer())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if confirmed {
                                            this.launch_format_partition(submit_form.clone(), cx);
                                        }
                                    }))
                                    .child("Formatar Agora"),
                            ),
                    ),
            );

        div()
            .id("fmt-modal-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x00000066))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.input_mode = InputMode::None;
                cx.notify();
            }))
            .child(card)
    }


    pub(super) fn apply_batch_rename(&mut self, form: BatchRenameForm, cx: &mut Context<Self>) {
        let plan = form.build_plan();
        if plan.has_conflicts() {
            self.set_toast(
                format!(
                    "Resolva {} conflito(s) antes de renomear",
                    plan.conflict_count()
                ),
                true,
            );
            return;
        }
        if plan.changed_count() == 0 {
            self.set_toast("Nenhuma alteração para aplicar", false);
            return;
        }
        let pane = form.pane;
        match execute_batch_rename(&plan) {
            Ok(applied) => {
                let count = applied.len();
                let new_paths: Vec<PathBuf> =
                    applied.iter().map(|(_, dst)| dst.clone()).collect();
                self.push_undo(UndoOp::Move(applied));
                self.input_mode = InputMode::None;
                self.refresh_all_panes(false, cx);
                self.panes[pane].selected.clear();
                for np in &new_paths {
                    self.panes[pane].selected.insert(np.clone());
                }
                if let Some(first_new) = new_paths.first() {
                    if let Some(idx) = self.panes[pane]
                        .rows
                        .iter()
                        .position(|r| &r.entry.path == first_new)
                    {
                        self.panes[pane].cursor_idx = Some(idx);
                        self.panes[pane].anchor_idx = Some(idx);
                        self.panes[pane]
                            .scroll
                            .scroll_to_item(idx/self.grid_columns[pane], ScrollStrategy::Nearest);
                    }
                }
                let msg = format!("✓ {} item(ns) renomeado(s) em lote", count);
                self.set_toast(msg.clone(), false);
                self.trigger_undo_banner(msg, cx);
            }
            Err(e) => self.set_toast(e, true),
        }
    }

    pub(super) fn render_batch_rename_modal(
        &self,
        form: &BatchRenameForm,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let plan = form.build_plan();
        let changed = plan.changed_count();
        let conflicts = plan.conflict_count();
        let can_apply = plan.can_apply();
        let total = plan.entries.len();

        let modes = [
            (BatchRenameMode::Replace, "Substituir (Ctrl+1)"),
            (BatchRenameMode::Numbering, "Numeração (Ctrl+2)"),
        ];
        let mut mode_row = div().flex().flex_row().gap(px(6.0));
        for (i, (m, label)) in modes.iter().enumerate() {
            let active = form.mode == *m;
            let target_mode = *m;
            mode_row = mode_row.child(
                div()
                    .id(("batch-mode", i))
                    .flex_1()
                    .py(px(6.0))
                    .bg(if active { p.accent } else { p.surface })
                    .text_color(if active { p.accent_fg } else { p.text })
                    .border_1()
                    .border_color(if active { p.accent } else { p.border_subtle })
                    .rounded(px(p.radius))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .font_weight(if active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let InputMode::BatchRename(ref mut f) = this.input_mode {
                            f.set_mode(target_mode);
                        }
                        cx.notify();
                    }))
                    .child(*label),
            );
        }

        let mut fields_col = div().flex().flex_col().gap(px(8.0));
        match form.mode {
            BatchRenameMode::Replace => {
                let fields = [
                    (0usize, "Localizar", &form.find),
                    (1usize, "Substituir por", &form.replace),
                ];
                for (idx, label, val) in fields {
                    let active = form.active_field == idx;
                    fields_col = fields_col.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_muted)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .id(("batch-field", idx))
                                    .w_full()
                                    .h(px(28.0))
                                    .px(px(8.0))
                                    .bg(p.surface_alt)
                                    .border_1()
                                    .border_color(if active {
                                        p.accent
                                    } else {
                                        p.border_subtle
                                    })
                                    .rounded(px(p.radius))
                                    .flex()
                                    .items_center()
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .text_color(p.text)
                                    .cursor_text()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let InputMode::BatchRename(ref mut f) = this.input_mode {
                                            f.set_active_field(idx);
                                        }
                                        cx.notify();
                                    }))
                                    .child(if active {
                                        form.render_active_with_caret()
                                    } else {
                                        val.clone()
                                    }),
                            ),
                    );
                }
            }
            BatchRenameMode::Numbering => {
                let pat_active = form.active_field == 0;
                fields_col = fields_col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(okami_ui::typeface::text_px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_muted)
                                .child("Padrão ({name} = nome, {n} = número, {ext} = extensão)"),
                        )
                        .child(
                            div()
                                .id(("batch-field", 0usize))
                                .w_full()
                                .h(px(28.0))
                                .px(px(8.0))
                                .bg(p.surface_alt)
                                .border_1()
                                .border_color(if pat_active {
                                    p.accent
                                } else {
                                    p.border_subtle
                                })
                                .rounded(px(p.radius))
                                .flex()
                                .items_center()
                                .text_size(okami_ui::typeface::text_px(11.5))
                                .text_color(p.text)
                                .cursor_text()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let InputMode::BatchRename(ref mut f) = this.input_mode {
                                        f.set_active_field(0);
                                    }
                                    cx.notify();
                                }))
                                .child(if pat_active {
                                    form.render_active_with_caret()
                                } else {
                                    form.pattern.clone()
                                }),
                        ),
                );

                let num_fields = [
                    (1usize, "Início", &form.start_number),
                    (2usize, "Passo", &form.step),
                    (3usize, "Dígitos", &form.padding),
                ];
                let mut num_row = div().flex().flex_row().gap(px(8.0));
                for (idx, label, val) in num_fields {
                    let active = form.active_field == idx;
                    num_row = num_row.child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_muted)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .id(("batch-field", idx))
                                    .w_full()
                                    .h(px(28.0))
                                    .px(px(8.0))
                                    .bg(p.surface_alt)
                                    .border_1()
                                    .border_color(if active {
                                        p.accent
                                    } else {
                                        p.border_subtle
                                    })
                                    .rounded(px(p.radius))
                                    .flex()
                                    .items_center()
                                    .text_size(okami_ui::typeface::text_px(11.5))
                                    .text_color(p.text)
                                    .cursor_text()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let InputMode::BatchRename(ref mut f) = this.input_mode {
                                            f.set_active_field(idx);
                                        }
                                        cx.notify();
                                    }))
                                    .child(if active {
                                        form.render_active_with_caret()
                                    } else {
                                        val.clone()
                                    }),
                            ),
                    );
                }
                fields_col = fields_col.child(num_row);
            }
        }

        let mut options_row = div().flex().flex_row().items_center().gap(px(8.0));
        options_row = options_row.child(
            div()
                .id("batch-opt-ext")
                .px(px(8.0))
                .py(px(4.0))
                .bg(if form.preserve_ext {
                    p.selected
                } else {
                    p.surface
                })
                .border_1()
                .border_color(if form.preserve_ext {
                    p.border
                } else {
                    p.border_subtle
                })
                .rounded(px(p.radius))
                .text_size(okami_ui::typeface::text_px(10.0))
                .text_color(p.text)
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    if let InputMode::BatchRename(ref mut f) = this.input_mode {
                        f.preserve_ext = !f.preserve_ext;
                    }
                    cx.notify();
                }))
                .child(if form.preserve_ext {
                    "☑ Preservar extensão"
                } else {
                    "☐ Preservar extensão"
                }),
        );
        if form.mode == BatchRenameMode::Replace {
            options_row = options_row.child(
                div()
                    .id("batch-opt-case")
                    .px(px(8.0))
                    .py(px(4.0))
                    .bg(if form.case_sensitive {
                        p.selected
                    } else {
                        p.surface
                    })
                    .border_1()
                    .border_color(if form.case_sensitive {
                        p.border
                    } else {
                        p.border_subtle
                    })
                    .rounded(px(p.radius))
                    .text_size(okami_ui::typeface::text_px(10.0))
                    .text_color(p.text)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let InputMode::BatchRename(ref mut f) = this.input_mode {
                            f.case_sensitive = !f.case_sensitive;
                        }
                        cx.notify();
                    }))
                    .child(if form.case_sensitive {
                        "☑ Diferenciar maiúsculas"
                    } else {
                        "☐ Diferenciar maiúsculas"
                    }),
            );
        }

        let mut preview_list = div()
            .id("batch-preview-list")
            .w_full()
            .max_h(px(260.0))
            .overflow_y_scroll()
            .track_scroll(&self.batch_rename_scroll)
            .bg(p.surface_alt)
            .border_1()
            .border_color(p.border_subtle)
            .rounded(px(p.radius))
            .flex()
            .flex_col();

        for (idx, entry) in plan.entries.iter().enumerate() {
            let has_conflict = entry.conflict.is_some();
            let row_bg = if has_conflict {
                p.danger_bg
            } else if idx % 2 == 1 {
                p.surface
            } else {
                p.bg
            };
            let new_color = if has_conflict {
                p.danger
            } else if entry.changed {
                p.ok
            } else {
                p.text_muted
            };

            let mut row = div()
                .w_full()
                .px(px(8.0))
                .py(px(4.0))
                .bg(row_bg)
                .border_b_1()
                .border_color(p.border_subtle)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .text_size(okami_ui::typeface::text_px(10.5))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_color(p.text_muted)
                        .child(entry.old_name.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(p.text_muted)
                        .child("→"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font_weight(if entry.changed || has_conflict {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(new_color)
                        .child(entry.new_name.clone()),
                );

            if let Some(ref conflict) = entry.conflict {
                row = row.child(
                    div()
                        .flex_shrink_0()
                        .px(px(5.0))
                        .py(px(1.0))
                        .bg(p.danger)
                        .text_color(p.accent_fg)
                        .text_size(okami_ui::typeface::text_px(9.0))
                        .font_weight(FontWeight::BOLD)
                        .child(conflict.label()),
                );
            }

            preview_list = preview_list.child(row);
        }

        let summary_text = if conflicts > 0 {
            format!("⚠ {conflicts} conflito(s) · {changed}/{total} alterado(s)")
        } else {
            format!("Prévia: {changed}/{total} item(ns) será(ão) renomeado(s)")
        };
        let form_submit = form.clone();

        let card = div()
            .id("batch-rename-card")
            .w(px(620.0))
            .p(px(16.0))
            .bg(p.bg)
            .border_1()
            .border_color(if conflicts > 0 { p.danger } else { p.border })
            .rounded(px(p.radius))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .pb(px(6.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(format!("󰑕 Renomear em Lote ({total} itens)")),
                    )
                    .child(
                        div()
                            .id("batch-rename-x")
                            .cursor_pointer()
                            .text_color(p.text_muted)
                            .hover(|s| s.text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.input_mode = InputMode::None;
                                cx.notify();
                            }))
                            .child("×"),
                    ),
            )
            .child(mode_row)
            .child(fields_col)
            .child(options_row)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if conflicts > 0 {
                                p.danger
                            } else {
                                p.text_muted
                            })
                            .child(summary_text),
                    )
                    .child(preview_list),
            )
            .child(
                div()
                    .pt(px(4.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .text_color(p.text_muted)
                            .child("Tab alterna campos · Enter aplica · Ctrl+Z desfaz"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("batch-cancel")
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .rounded(px(p.radius))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .text_color(p.text)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.input_mode = InputMode::None;
                                        cx.notify();
                                    }))
                                    .child("Cancelar"),
                            )
                            .child(
                                div()
                                    .id("batch-apply")
                                    .px(px(12.0))
                                    .py(px(5.0))
                                    .bg(if can_apply { p.accent } else { p.surface })
                                    .text_color(if can_apply {
                                        p.accent_fg
                                    } else {
                                        p.text_muted
                                    })
                                    .border_1()
                                    .border_color(if can_apply {
                                        p.accent
                                    } else {
                                        p.border_subtle
                                    })
                                    .rounded(px(p.radius))
                                    .text_size(okami_ui::typeface::text_px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.apply_batch_rename(form_submit.clone(), cx);
                                        cx.notify();
                                    }))
                                    .child(format!("Renomear ({changed})")),
                            ),
                    ),
            );

        div()
            .id("batch-rename-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x00000055))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.input_mode = InputMode::None;
                    cx.notify();
                }),
            )
            .child(card)
    }
}
