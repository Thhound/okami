//! Views especiais do Tana: Dispositivos, Lixeira e Recentes.

use super::*;

impl TanaView {
    // =========================================================================
    // DISPOSITIVOS OVERVIEW (Panorama Geral + Deep Technical Hardware Specs!)
    // =========================================================================

    pub(super) fn render_devices_overview(&self, pane_idx: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let scroll = self.panes[pane_idx].devices_scroll.clone();

        let disk_count = self.storage.disks.len();
        let total_cap: u64 = self.storage.disks.iter().map(|d| d.size_bytes).sum();
        let total_used: u64 = self
            .storage
            .disks
            .iter()
            .flat_map(|d| d.partitions.iter())
            .filter_map(|pt| pt.used_bytes)
            .sum();
        let total_avail: u64 = self
            .storage
            .disks
            .iter()
            .flat_map(|d| d.partitions.iter())
            .filter_map(|pt| pt.avail_bytes)
            .sum();

        let mut inner = div()
            .w_full()
            .max_w(px(820.0))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            // Compact responsive header + inline stats
            .child(
                div()
                    .w_full()
                    .pb(px(6.0))
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(13.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text)
                                    .child("󰋊 Dispositivos"),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .text_color(p.text_muted)
                                    .child(format!(
                                        "{disk_count} disco(s) · {} total · {} livres · {} usados",
                                        format_size(total_cap),
                                        format_size(total_avail),
                                        format_size(total_used)
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id(("dev-rescan", pane_idx))
                            .px(px(8.0))
                            .py(px(3.0))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border_subtle)
                            .rounded(px(p.radius))
                            .text_size(okami_ui::typeface::text_px(10.0))
                            .text_color(p.text)
                            .cursor_pointer()
                            .hover(|s| s.bg(p.hover).border_color(p.border))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.focus_handle.focus(w, cx);
                                this.refresh_storage_async(cx);
                                this.set_toast("Dispositivos atualizados", false);
                                cx.notify();
                            }))
                            .child("󰑐 Atualizar"),
                    ),
            );

        let disks=&self.storage.disks;
        let selected=disks.iter().position(|disk|Some(&disk.dev_path)==self.panes[pane_idx].selected_disk.as_ref()).unwrap_or(0);
        if let Some(disk)=disks.get(selected){
            let narrow=self.config.split_view || self.preview_mode;
            let mut rail=div().flex().gap_1().when(narrow,|d|d.flex_wrap().w_full()).when(!narrow,|d|d.flex_col().w(px(178.)).flex_shrink_0());
            for (i,item) in disks.iter().enumerate(){
                let path=item.dev_path.clone();
                rail=rail.child(div().id(("disk-index",pane_idx*1000+i)).cursor_pointer().flex().flex_col().gap_1().p_2()
                    .border_l_2().border_color(if i==selected{p.accent}else{p.border_subtle})
                    .bg(if i==selected{p.selected}else{p.surface}).hover(move|s|s.bg(p.hover))
                    .child(div().truncate().text_size(px(13.)).child(if item.model.is_empty(){item.name.clone()}else{item.model.clone()}))
                    .child(div().text_size(px(11.)).text_color(p.text_muted).child(format!("{} · {}",item.name,format_size(item.size_bytes))))
                    .on_click(cx.listener(move|v,_,_,cx|{v.active_pane=pane_idx;v.panes[pane_idx].selected_disk=Some(path.clone());cx.notify();})));
            }
            inner=inner.child(div().flex().when(narrow,|d|d.flex_col()).gap_2().child(rail)
                .child(div().flex_1().min_w_0().child(self.render_disk_hardware_card(pane_idx,selected,disk,cx))));
        } else {inner=inner.child("Nenhum disco detectado");}

        div()
            .id(("dev-overview-scroll", pane_idx))
            .flex_1()
            .min_w_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .p(px(12.0))
            .flex()
            .flex_col()
            .child(inner)
    }

    fn render_disk_hardware_card(
        &self,
        pane_idx: usize,
        di: usize,
        disk: &DiskHardware,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;

        let link_str = if !disk.link_info.is_empty() {
            disk.link_info.clone()
        } else {
            disk.bus_badge()
        };
        let trim_str = if disk.trim_supported { "TRIM" } else { "sem TRIM" };
        let pt_str = if disk.pttype.is_empty() {
            "—"
        } else {
            disk.pttype.as_str()
        };
        let sched_str = if disk.scheduler.is_empty() {
            "—"
        } else {
            disk.scheduler.as_str()
        };
        let mut spec_chips: Vec<String> = vec![
            link_str,
            format!("{pt_str} · {}B/{}B", disk.log_sector, disk.phy_sector),
            format!("Sched: {sched_str}"),
            trim_str.to_string(),
            format!(
                "↓{} ↑{}",
                format_size(disk.read_bytes_boot),
                format_size(disk.written_bytes_boot)
            ),
        ];
        if !disk.firmware.is_empty() {
            spec_chips.push(format!("FW {}", disk.firmware));
        }
        if !disk.serial.is_empty() {
            spec_chips.push(format!("SN {}", disk.serial));
        }

        let card = div()
            .w_full()
            .p(px(9.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .rounded(px(p.radius))
            .flex()
            .flex_col()
            .gap(px(6.0))
            // Responsive Disk Header (Title + Badges)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .child(div().text_size(okami_ui::typeface::text_px(15.0)).text_color(p.text).child(disk.icon()))
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text)
                                    .child(disk.model.clone()),
                            )
                            .child(
                                div()
                                    .text_size(okami_ui::typeface::text_px(10.0))
                                    .text_color(p.text_muted)
                                    .child(format!(
                                        "{} · {} · {}",
                                        disk.dev_path,
                                        disk.media_label(),
                                        format_size(disk.size_bytes)
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .bg(p.accent)
                                    .text_color(p.accent_fg)
                                    .text_size(okami_ui::typeface::text_px(9.5))
                                    .font_weight(FontWeight::BOLD)
                                    .child(disk.bus_badge()),
                            )
                            .when_some(disk.temp_c, |d, t| {
                                d.child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(1.5))
                                        .bg(p.bg)
                                        .border_1()
                                        .border_color(p.border_subtle)
                                        .text_size(okami_ui::typeface::text_px(9.5))
                                        .text_color(if t >= 65.0 { p.danger } else { p.text })
                                        .child(format!("{:.0}°C", t)),
                                )
                            })
                            .child({
                                let gear_disk = disk.clone();
                                div()
                                    .id(("disk-gear", pane_idx * 1000 + di))
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .bg(p.bg)
                                    .border_1()
                                    .border_color(p.border)
                                    .text_size(okami_ui::typeface::text_px(10.5))
                                    .text_color(p.text)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.accent).text_color(p.accent_fg))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            this.close_all_menus();
                                            this.device_tools_menu = Some(DeviceToolsMenu {
                                                position: ev.position,
                                                target: DeviceMenuTarget::Disk(gear_disk.clone()),
                                            });
                                            cx.notify();
                                        }),
                                    )
                                    .child("󰒓")
                            }),
                    ),
            )
            // Full-width responsive specs strip (auto-wraps cleanly at any window width!)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(4.0))
                    .children(spec_chips.into_iter().map(|chip| {
                        div()
                            .px(px(6.0))
                            .py(px(1.5))
                            .bg(p.bg)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_size(okami_ui::typeface::text_px(9.5))
                            .text_color(p.text_muted)
                            .whitespace_nowrap()
                            .child(chip)
                    })),
            );

        // Compact partitions list
        let mut parts_box = div().flex().flex_col().gap(px(4.0));
        for (pi, part) in disk.partitions.iter().enumerate() {
            let ratio = part.usage_ratio();
            let click_part = part.clone();
            let umount_part = part.clone();
            let eject_part = part.clone();
            let can_unmount = part.can_unmount();
            let mounted_str = part
                .mountpoint
                .as_ref()
                .map(|m| m.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Desmontado".into());

            let uid = pane_idx * 100_000 + di * 100 + pi;
            let mut pcard = div()
                .w_full()
                .px(px(8.0))
                .py(px(6.0))
                .bg(p.bg)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(11.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(p.text)
                                        .child(part.display_name()),
                                )
                                .child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(9.5))
                                        .text_color(p.text_muted)
                                        .child(format!(
                                            "{} · {}",
                                            part.dev_path,
                                            if part.fstype.is_empty() {
                                                "—"
                                            } else {
                                                part.fstype.as_str()
                                            }
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(okami_ui::typeface::text_px(9.5))
                                        .text_color(if part.mountpoint.is_some() {
                                            p.text_muted
                                        } else {
                                            p.warn
                                        })
                                        .child(format!("· {mounted_str}")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .id(("ov-open", uid))
                                        .px(px(8.0))
                                        .py(px(2.5))
                                        .bg(p.accent)
                                        .text_color(p.accent_fg)
                                        .text_size(okami_ui::typeface::text_px(10.0))
                                        .font_weight(FontWeight::BOLD)
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, w, cx| {
                                            this.focus_handle.focus(w, cx);
                                            this.active_pane = pane_idx;
                                            this.click_device_card(click_part.clone(), cx);
                                        }))
                                        .child(if part.mountpoint.is_some() {
                                            "Abrir"
                                        } else {
                                            "Montar"
                                        }),
                                )
                                .when(can_unmount, |d| {
                                    d.child(
                                        div()
                                            .id(("ov-umount", uid))
                                            .px(px(7.0))
                                            .py(px(2.5))
                                            .bg(p.surface)
                                            .border_1()
                                            .border_color(p.border_subtle)
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .text_color(p.text)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(p.hover))
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.focus_handle.focus(w, cx);
                                                this.unmount_or_eject_device(
                                                    umount_part.clone(),
                                                    false,
                                                    cx,
                                                );
                                            }))
                                            .child("Desmontar"),
                                    )
                                })
                                .when(can_unmount && part.removable, |d| {
                                    d.child(
                                        div()
                                            .id(("ov-eject", uid))
                                            .px(px(7.0))
                                            .py(px(2.5))
                                            .bg(p.surface)
                                            .border_1()
                                            .border_color(p.border_subtle)
                                            .text_size(okami_ui::typeface::text_px(10.0))
                                            .text_color(p.text)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(p.hover))
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.focus_handle.focus(w, cx);
                                                this.unmount_or_eject_device(
                                                    eject_part.clone(),
                                                    true,
                                                    cx,
                                                );
                                            }))
                                            .child("󰜥"),
                                    )
                                })
                                .child({
                                    let pgear = part.clone();
                                    div()
                                        .id(("ov-gear", uid))
                                        .px(px(6.0))
                                        .py(px(2.5))
                                        .bg(p.surface)
                                        .border_1()
                                        .border_color(p.border_subtle)
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.accent).text_color(p.accent_fg))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                                cx.stop_propagation();
                                                this.close_all_menus();
                                                this.device_tools_menu = Some(DeviceToolsMenu {
                                                    position: ev.position,
                                                    target: DeviceMenuTarget::Partition(
                                                        pgear.clone(),
                                                    ),
                                                });
                                                cx.notify();
                                            }),
                                        )
                                        .child("󰒓")
                                }),
                        ),
                );

            if let Some(r) = ratio {
                let avail = part
                    .avail_bytes
                    .map(format_size)
                    .unwrap_or_else(|| "—".into());
                pcard = pcard.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(80.0))
                                .h(px(4.0))
                                .bg(p.bar_track)
                                .overflow_hidden()
                                .child(div().h_full().w(relative(r)).bg(if r >= 0.9 {
                                    p.danger
                                } else {
                                    p.bar_fill
                                })),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(okami_ui::typeface::text_px(9.5))
                                .text_color(p.text_muted)
                                .whitespace_nowrap()
                                .child(format!(
                                    "{avail} livres / {}",
                                    format_size(part.size_bytes)
                                )),
                        ),
                );
            }

            parts_box = parts_box.child(pcard);
        }

        card.child(parts_box)
    }

    // =========================================================================
    // TRASH VIEW
    // =========================================================================

    pub(super) fn render_trash_view(&self, pane_idx: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let pane = &self.panes[pane_idx];
        let count = pane.trash_rows.len();
        let has_sel = !pane.selected_trash.is_empty();
        let scroll = pane.scroll.clone();

        let action_bar = div()
            .w_full()
            .px(px(10.0))
            .py(px(7.0))
            .bg(p.surface_alt)
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(okami_ui::typeface::text_px(11.0))
                    .text_color(p.text_muted)
                    .child(format!("󰩺 Lixeira · {count} item(ns)")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.0))
                    .when(has_sel, |d| {
                        d.child(
                            div()
                                .id(("trash-restore", pane_idx))
                                .px(px(10.0))
                                .py(px(4.0))
                                .bg(p.accent)
                                .text_color(p.accent_fg)
                                .rounded(px(p.radius))
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .font_weight(FontWeight::BOLD)
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let names: Vec<String> = this.panes[pane_idx]
                                        .selected_trash
                                        .iter()
                                        .cloned()
                                        .collect();
                                    match restore_from_trash(&names) {
                                        Ok(n) => {
                                            this.set_toast(
                                                format!("✓ {n} item(ns) restaurado(s)"),
                                                false,
                                            );
                                            this.refresh_all_panes(true, cx);
                                        }
                                        Err(e) => this.set_toast(e, true),
                                    }
                                    cx.notify();
                                }))
                                .child("󰁯 Restaurar selecionados"),
                        )
                        .child(
                            div()
                                .id(("trash-del-sel", pane_idx))
                                .px(px(10.0))
                                .py(px(4.0))
                                .bg(p.bg)
                                .border_1()
                                .border_color(p.danger)
                                .text_color(p.danger)
                                .rounded(px(p.radius))
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let names: Vec<String> = this.panes[pane_idx]
                                        .selected_trash
                                        .iter()
                                        .cloned()
                                        .collect();
                                    this.input_mode = InputMode::ConfirmDelete {
                                        pane: pane_idx,
                                        paths: Vec::new(),
                                        trash_names: names,
                                        empty_all_trash: false,
                                        allow_trash_choice: false,
                                    };
                                    cx.notify();
                                }))
                                .child("Excluir"),
                        )
                    })
                    .when(count > 0, |d| {
                        d.child(
                            div()
                                .id(("trash-empty", pane_idx))
                                .px(px(10.0))
                                .py(px(4.0))
                                .bg(p.danger_bg)
                                .border_1()
                                .border_color(p.danger)
                                .text_color(p.danger)
                                .rounded(px(p.radius))
                                .text_size(okami_ui::typeface::text_px(10.5))
                                .font_weight(FontWeight::BOLD)
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.input_mode = InputMode::ConfirmDelete {
                                        pane: pane_idx,
                                        paths: Vec::new(),
                                        trash_names: Vec::new(),
                                        empty_all_trash: true,
                                        allow_trash_choice: false,
                                    };
                                    cx.notify();
                                }))
                                .child("Esvaziar Lixeira"),
                        )
                    }),
            );

        let hdr = div()
            .w_full()
            .h(px(26.0))
            .px(px(10.0))
            .bg(p.surface)
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .text_size(okami_ui::typeface::text_px(10.0))
            .font_weight(FontWeight::BOLD)
            .text_color(p.text_muted)
            .child(div().flex_1().child("NOME"))
            .child(div().w(px(220.0)).px(px(6.0)).child("CAMINHO ORIGINAL"))
            .child(
                div()
                    .w(px(80.0))
                    .px(px(6.0))
                    .flex()
                    .justify_end()
                    .child("TAMANHO"),
            )
            .child(
                div()
                    .w(px(130.0))
                    .px(px(6.0))
                    .flex()
                    .justify_end()
                    .child("EXCLUÍDO EM"),
            );

        let body = if count == 0 {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(okami_ui::typeface::text_px(12.0))
                .text_color(p.text_muted)
                .child("A Lixeira está vazia")
                .into_any_element()
        } else {
            uniform_list(
                ("trash-ul", pane_idx),
                count,
                cx.processor(move |this, range: Range<usize>, _window, cx| {
                    let p = this.palette;
                    let mut items = Vec::with_capacity(range.len());
                    for idx in range {
                        let Some(tr) = this.panes[pane_idx].trash_rows.get(idx).cloned() else {
                            continue;
                        };
                        let is_sel = this.panes[pane_idx]
                            .selected_trash
                            .contains(&tr.trash_name);
                        let orig_dir = tr
                            .original_path
                            .parent()
                            .map(|d| shorten_home(d, &this.home_dir))
                            .unwrap_or_else(|| "/".into());

                        items.push(
                            div()
                                .id(("tr-row", pane_idx * 100_000 + idx))
                                .w_full()
                                .h(px(27.0))
                                .px(px(10.0))
                                .bg(if is_sel {
                                    p.selected
                                } else if idx % 2 == 1 {
                                    p.surface_alt
                                } else {
                                    p.bg
                                })
                                .border_b_1()
                                .border_color(p.border_subtle)
                                .flex()
                                .flex_row()
                                .items_center()
                                .cursor_pointer()
                                .hover(|s| if is_sel { s } else { s.bg(p.hover) })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                        this.select_row(
                                            pane_idx,
                                            idx,
                                            ev.modifiers.control,
                                            ev.modifiers.shift,
                                            cx,
                                        );
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .overflow_x_hidden()
                                        .child(
                                            div()
                                                .text_size(okami_ui::typeface::text_px(12.0))
                                                .text_color(p.text_muted)
                                                .child(tr.icon),
                                        )
                                        .child(
                                            div()
                                                .whitespace_nowrap()
                                                .text_size(okami_ui::typeface::text_px(11.5))
                                                .text_color(p.text)
                                                .child(tr.display_name),
                                        ),
                                )
                                .child(
                                    div()
                                        .w(px(220.0))
                                        .px(px(6.0))
                                        .overflow_x_hidden()
                                        .whitespace_nowrap()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text_muted)
                                        .child(orig_dir),
                                )
                                .child(
                                    div()
                                        .w(px(80.0))
                                        .px(px(6.0))
                                        .flex()
                                        .justify_end()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text_muted)
                                        .child(if tr.is_dir {
                                            "Pasta".into()
                                        } else {
                                            format_size(tr.size)
                                        }),
                                )
                                .child(
                                    div()
                                        .w(px(130.0))
                                        .px(px(6.0))
                                        .flex()
                                        .justify_end()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text_muted)
                                        .child(tr.deleted_at),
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

        div()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(action_bar)
            .child(hdr)
            .child(body)
    }

    // =========================================================================
    // RECENT FILES VIEW (also supports image hover preview!)
    // =========================================================================

    pub(super) fn render_recent_view(&self, pane_idx: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let pane = &self.panes[pane_idx];
        let count = pane.recent_rows.len();
        let scroll = pane.scroll.clone();

        let hdr = div()
            .w_full()
            .h(px(26.0))
            .px(px(10.0))
            .bg(p.surface_alt)
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .text_size(okami_ui::typeface::text_px(10.0))
            .font_weight(FontWeight::BOLD)
            .text_color(p.text_muted)
            .child(div().flex_1().child("NOME"))
            .child(div().w(px(210.0)).px(px(6.0)).child("PASTA"))
            .child(
                div()
                    .w(px(80.0))
                    .px(px(6.0))
                    .flex()
                    .justify_end()
                    .child("TAMANHO"),
            )
            .child(
                div()
                    .w(px(130.0))
                    .px(px(6.0))
                    .flex()
                    .justify_end()
                    .child("ACESSADO"),
            )
            .child(div().w(px(58.0)).px(px(4.0)).flex().justify_end().child("IR"));

        let body = if count == 0 {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(okami_ui::typeface::text_px(12.0))
                .text_color(p.text_muted)
                .child("Nenhum arquivo recente encontrado")
                .into_any_element()
        } else {
            uniform_list(
                ("recent-ul", pane_idx),
                count,
                cx.processor(move |this, range: Range<usize>, _window, cx| {
                    let p = this.palette;
                    let mut items = Vec::with_capacity(range.len());
                    for idx in range {
                        let Some(rec) = this.panes[pane_idx].recent_rows.get(idx).cloned() else {
                            continue;
                        };
                        let is_sel = this.panes[pane_idx].selected.contains(&rec.path);
                        let parent_p = rec.path.parent().map(|d| d.to_path_buf());
                        let can_img = !rec.is_dir && is_previewable_image(&rec.path);
                        let h_path = rec.path.clone();
                        let h_name = rec.name.clone();
                        let h_size = rec.size;

                        items.push(
                            div()
                                .id(("rec-row", pane_idx * 100_000 + idx))
                                .w_full()
                                .h(px(27.0))
                                .px(px(10.0))
                                .bg(if is_sel {
                                    p.selected
                                } else if idx % 2 == 1 {
                                    p.surface_alt
                                } else {
                                    p.bg
                                })
                                .border_b_1()
                                .border_color(p.border_subtle)
                                .flex()
                                .flex_row()
                                .items_center()
                                .cursor_pointer()
                                .hover(|s| if is_sel { s } else { s.bg(p.hover) })
                                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                    if can_img && !this.preview_mode {
                                        if *hovered {
                                            if this
                                                .hover_preview
                                                .as_ref()
                                                .is_none_or(|hp| hp.path != h_path)
                                            {
                                                this.load_hover_dimensions(h_path.clone(), cx);
                                                let dims = None;
                                                this.hover_preview = Some(ImagePreview {
                                                    path: h_path.clone(),
                                                    name: h_name.clone(),
                                                    size_bytes: h_size,
                                                    dims,
                                                });
                                                cx.notify();
                                            }
                                        } else if this
                                            .hover_preview
                                            .as_ref()
                                            .is_some_and(|hp| hp.path == h_path)
                                        {
                                            this.hover_preview = None;
                                            cx.notify();
                                        }
                                    } else if *hovered && this.hover_preview.is_some() {
                                        this.hover_preview = None;
                                        cx.notify();
                                    }
                                }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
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
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .overflow_x_hidden()
                                        .child(
                                            div()
                                                .text_size(okami_ui::typeface::text_px(12.0))
                                                .text_color(p.text_muted)
                                                .child(rec.icon),
                                        )
                                        .child(
                                            div()
                                                .whitespace_nowrap()
                                                .text_size(okami_ui::typeface::text_px(11.5))
                                                .text_color(p.text)
                                                .child(rec.name),
                                        ),
                                )
                                .child(
                                    div()
                                        .w(px(210.0))
                                        .px(px(6.0))
                                        .overflow_x_hidden()
                                        .whitespace_nowrap()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text_muted)
                                        .child(rec.parent_display),
                                )
                                .child(
                                    div()
                                        .w(px(80.0))
                                        .px(px(6.0))
                                        .flex()
                                        .justify_end()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text_muted)
                                        .child(format_size(rec.size)),
                                )
                                .child(
                                    div()
                                        .w(px(130.0))
                                        .px(px(6.0))
                                        .flex()
                                        .justify_end()
                                        .text_size(okami_ui::typeface::text_px(10.5))
                                        .text_color(p.text_muted)
                                        .child(rec.visited_display),
                                )
                                .child(
                                    div()
                                        .id(("rec-go", pane_idx * 100_000 + idx))
                                        .w(px(58.0))
                                        .px(px(4.0))
                                        .flex()
                                        .justify_end()
                                        .text_size(okami_ui::typeface::text_px(10.0))
                                        .text_color(p.text_muted)
                                        .hover(|s| s.text_color(p.text))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                if let Some(dir) = &parent_p {
                                                    this.navigate_pane(
                                                        pane_idx,
                                                        PaneLocation::Dir(dir.clone()),
                                                        cx,
                                                    );
                                                    cx.notify();
                                                }
                                            }),
                                        )
                                        .child("Pasta ›"),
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

        div()
            .flex_1()
            .w_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(hdr)
            .child(body)
    }

}
