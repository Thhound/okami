use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, Window, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point,
    prelude::*,
    px, size,
};
use okami_theme::AppId;
use okami_ui::UiPalette;
use std::{collections::HashMap, time::Duration};
use zbus::{
    Connection, Proxy,
    zvariant::{OwnedValue, Value},
};
type Node = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);
struct Entry {
    id: i32,
    label: String,
    enabled: bool,
    checked: bool,
    submenu: bool,
}
struct Menu {
    popup_size: okami_ui::PopupSize,
    proxy: Proxy<'static>,
    stack: Vec<i32>,
    rows: Vec<Entry>,
    focus: FocusHandle,
    hovered: bool,
}
async fn layout(proxy: &Proxy<'_>, id: i32) -> zbus::Result<Vec<Entry>> {
    let _ = proxy.call_method("AboutToShow", &(id,)).await;
    let (_, (_, _, items)): (u32, Node) = proxy
        .call("GetLayout", &(id, 1i32, Vec::<String>::new()))
        .await?;
    Ok(items
        .into_iter()
        .filter_map(|item| {
            let (id, props, children) = Node::try_from(item).ok()?;
            let text = |k: &str| {
                props
                    .get(k)
                    .and_then(|v| <&str>::try_from(v).ok())
                    .unwrap_or("")
            };
            let flag = |k: &str| {
                props
                    .get(k)
                    .and_then(|v| bool::try_from(v).ok())
                    .unwrap_or(true)
            };
            if !flag("visible") {
                return None;
            }
            let separator = text("type") == "separator";
            let label = if separator {
                String::new()
            } else {
                text("label")
                    .replace("__", "\0")
                    .replace('_', "")
                    .replace('\0', "_")
            };
            if !separator && label.is_empty() {
                return None;
            }
            Some(Entry {
                id,
                label,
                checked: props
                    .get("toggle-state")
                    .and_then(|v| i32::try_from(v).ok())
                    == Some(1),
                enabled: flag("enabled"),
                submenu: !children.is_empty() || text("children-display") == "submenu",
            })
        })
        .collect())
}
impl Menu {
    fn navigate(&mut self, mut stack: Vec<i32>, cx: &mut Context<Self>) {
        let p = self.proxy.clone();
        let id = *stack.last().unwrap_or(&0);
        cx.spawn(async move |this, cx| {
            if let Ok(rows) = cx
                .background_executor()
                .spawn(async move {
                    let result = layout(&p, id).await;
                    okami_core::diagnostics::record(
                        okami_core::diagnostics::Event::TrayMenu,
                        result.is_err().then_some(-1),
                    );
                    result
                })
                .await
            {
                let _ = this.update(cx, |m, cx| {
                    m.stack = std::mem::take(&mut stack);
                    m.rows = rows;
                    cx.notify();
                });
            }
        })
        .detach();
    }
}
impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.popup_size.fit(window, cx, menu_size(&self.rows), (12., 12.));
        let p = UiPalette::for_app(AppId::Obi);
        let mut list = div()
            .id(("items", self.stack.len()))
            .min_h_0()
            .overflow_y_scroll();
        for e in &self.rows {
            if e.label.is_empty() {
                list = list.child(div().h(px(1.)).my_1().bg(p.border_subtle));
                continue;
            }
            let id = e.id;
            let sub = e.submenu;
            list = list.child(
                div()
                    .id(("entry", id as usize))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(40.))
                    .flex_shrink_0()
                    .rounded(px(p.radius))
                    .when(!e.enabled, |d| d.opacity(0.45))
                    .when(e.enabled, |d| {
                        d.tab_index(0)
                            .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.selected).text_color(p.accent))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if sub {
                                    let mut stack = v.stack.clone();
                                    stack.push(id);
                                    v.navigate(stack, cx);
                                } else {
                                    let proxy = v.proxy.clone();
                                    cx.spawn(async move |_, cx| {
                                        cx.background_executor()
                                            .spawn(async move {
                                                let mut ts = libc::timespec {
                                                    tv_sec: 0,
                                                    tv_nsec: 0,
                                                };
                                                unsafe {
                                                    libc::clock_gettime(
                                                        libc::CLOCK_MONOTONIC,
                                                        &mut ts,
                                                    );
                                                }
                                                let stamp = (ts.tv_sec * 1000
                                                    + ts.tv_nsec / 1000000)
                                                    as u32;
                                                let _ = proxy
                                                    .call_method(
                                                        "Event",
                                                        &(id, "clicked", Value::I32(0), stamp),
                                                    )
                                                    .await;
                                            })
                                            .await;
                                        let _ = cx.update(|cx| cx.quit());
                                    })
                                    .detach();
                                }
                            }))
                    })
                    .when(e.checked, |d| {
                        d.child(div().text_color(p.accent).child("✓"))
                    })
                    .child(div().flex_1().min_w_0().truncate().child(e.label.clone()))
                    .when(sub, |d| d.child("›")),
            );
        }
        div()
            .id("tray-popup")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, ev: &KeyDownEvent, window, cx| {
                match ev.keystroke.key.as_str() {
                    "escape" => cx.quit(),
                    "up" => window.focus_prev(cx),
                    "tab" if ev.keystroke.modifiers.shift => window.focus_prev(cx),
                    "tab" | "down" => window.focus_next(cx),
                    _ => {}
                }
            }))
            .on_hover(cx.listener(|v, over: &bool, _, cx| {
                v.hovered = *over;
                if !over {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(450))
                            .await;
                        let _ = this.update(cx, |m, cx| {
                            if !m.hovered {
                                cx.quit()
                            }
                        });
                    })
                    .detach();
                }
            }))
            .max_h_full()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(p.card_radius))
            .border_1()
            .border_color(p.border)
            .bg(p.bg)
            .text_color(p.text)
            .font_family(p.font_family)
            .text_size(px(12.))
            .p_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .pb_1()
                    .child(
                        div()
                            .id("back")
                            .min_h(px(40.))
                            .flex()
                            .items_center()
                            .text_color(p.text_muted)
                            .child(if self.stack.len() > 1 {
                                "‹  Voltar"
                            } else {
                                "Bandeja"
                            })
                            .when(self.stack.len() > 1, |d| {
                                d.tab_index(0)
                                    .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|v, _, _, cx| {
                                        let mut s = v.stack.clone();
                                        s.pop();
                                        v.navigate(s, cx);
                                    }))
                            }),
                    )
                    .child(
                        div()
                            .id("dismiss")
                            .tab_index(0)
                            .min_w(px(40.))
                            .min_h(px(40.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .focus_visible(move |s| s.bg(p.selected).text_color(p.accent))
                            .px_2()
                            .py_1()
                            .cursor_pointer()
                            .rounded_md()
                            .hover(move |s| s.bg(p.hover))
                            .child("×")
                            .on_click(cx.listener(|_, _, _, cx| cx.quit())),
                    ),
            )
            .child(list)
    }
}
fn menu_size(rows: &[Entry]) -> (f32, f32) {
    let content: f32 = rows.iter().map(|e| if e.label.is_empty() { 9. } else { 40. }).sum();
    (282., (72. + content).min(530.))
}

fn menu_left(x: f32, width: f32, screen: f32) -> f32 {
    (x - width + 18.).clamp(6., (screen - width - 6.).max(6.))
}

#[test]
fn tray_menu_stays_inside_screen() {
    assert_eq!(menu_left(639., 282., 640.), 352.);
    assert_eq!(menu_left(2., 282., 640.), 6.);
    assert_eq!(menu_left(640., 282., 270.), 6.);
}

pub fn run(bus: String, path: String, x: f32, bar_width: Option<f32>) {
    let Ok((proxy, rows)) = smol::block_on(async {
        let conn = Connection::session().await?;
        let proxy = Proxy::new_owned(conn, bus, path, "com.canonical.dbusmenu").await?;
        let rows = layout(&proxy, 0).await?;
        Ok::<_, zbus::Error>((proxy, rows))
    }) else {
        return;
    };
    let (width, height) = menu_size(&rows);
    gpui_platform::application().run(move |cx: &mut App| {
        let screen = bar_width
            .or_else(|| cx.primary_display().map(|d| f32::from(d.bounds().size.width)))
            .unwrap_or(x + 24.);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.), px(0.)),
                size(px(width), px(height)),
            ))),
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "obi-menu".into(),
                layer: Layer::Overlay,
                anchor: Anchor::TOP | Anchor::LEFT,
                exclusive_zone: Some(px(0.)),
                exclusive_edge: None,
                margin: Some((px(6.), px(0.), px(0.), px(menu_left(x, width, screen)))),
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
            }),
            app_id: Some("obi-menu".into()),
            ..Default::default()
        };
        cx.open_window(opts, move |w, cx| {
            cx.new(|cx| {
                let focus = cx.focus_handle();
                focus.focus(w, cx);
                Menu {
                    popup_size: Default::default(),
                    proxy,
                    rows,
                    stack: vec![0],
                    focus,
                    hovered: false,
                }
            })
        })
        .detach_and_log_err(cx);
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_secs(60))
                .await;
            let _ = cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
