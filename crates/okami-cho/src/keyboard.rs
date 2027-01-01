const ROWS: [&str; 6] = [
    r#"1Esc 59F1 60F2 61F3 62F4 63F5 64F6 65F7 66F8 67F9 68F10 87F11 88F12 99Print 70Scroll 119Pause 0Fechar"#,
    r#"41'" 2·1! 3·2@ 4·3# 5·4$ 6·5% 7·6¨ 8·7& 9·8* 10·9( 11·0) 12-_ 13=+ 14⌫ 110Ins 102Home 104PgUp 69Num 98/ 55* 74-"#,
    r#"15Tab 16Q 17W 18E 19R 20T 21Y 22U 23I 24O 25P 26´` 27[{ 111Del 107End 109PgDn 71·7 72·8 73·9 78+"#,
    r#"58Caps 30A 31S 32D 33F 34G 35H 36J 37K 38L 39Ç 40~^ 43]} 28Enter -1_ -1_ -1_ 75·4 76·5 77·6 121."#,
    r#"42Shift 86\| 44Z 45X 46C 47V 48B 49N 50M 51,< 52.> 53;: 89/? 54Shift -1_ 103↑ -1_ 79·1 80·2 81·3 96↵"#,
    r#"29Ctrl 125Super 56Alt 57Espaço 100AltGr 126Super 127Menu 97Ctrl 105← 108↓ 106→ 82·0 -1_ 83, -1_"#,
];
use gpui::{
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    prelude::*,
    *,
};
use std::{
    collections::BTreeSet,
    io::Write,
    os::fd::{AsFd, FromRawFd},
};
use wayland_client::{
    Connection, delegate_noop,
    protocol::{wl_registry, wl_seat},
};
use xkbcommon::xkb;
mod protocol {
    use wayland_client;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("src/virtual.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("src/virtual.xml");
}
use protocol::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1 as Manager,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1 as Device,
};
struct Registry;
impl wayland_client::Dispatch<wl_registry::WlRegistry, wayland_client::globals::GlobalListContents>
    for Registry
{
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &wayland_client::globals::GlobalListContents,
        _: &Connection,
        _: &wayland_client::QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Registry:ignore wl_seat::WlSeat);
delegate_noop!(Registry:ignore Manager);
delegate_noop!(Registry:ignore Device);
// Keep the typing rows intact on narrow outputs. Derive both layers
// from ROWS so a key label or keycode never needs a second definition.
const SWITCH: &str = "999·123";
fn layout(narrow: bool, numbers: bool) -> [Vec<&'static str>; 6] {
    let mut rows = ROWS.map(|r| r.split_whitespace().collect::<Vec<_>>());
    if !narrow {
        return rows;
    }
    if numbers {
        rows[0] = [vec!["999ABC"], rows[0][11..].to_vec()].concat();
        for row in &mut rows[1..] {
            *row = row.split_off(row.len() - 7);
        }
    } else {
        rows[0].truncate(11);
        rows[0].extend([SWITCH, "0Fechar"]);
        for row in &mut rows[1..] {
            row.truncate(row.len() - 7);
        }
        rows[5].extend(["105←", "103↑", "108↓", "106→"]);
    }
    rows
}
struct Keyboard {
    numbers: bool,
    last_size: Option<Size<Pixels>>,
    connection: Connection,
    _queue: wayland_client::EventQueue<Registry>,
    device: Device,
    state: xkb::State,
    held: BTreeSet<u32>,
}
impl Keyboard {
    fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        let connection = Connection::connect_to_env()?;
        let (globals, queue) =
            wayland_client::globals::registry_queue_init::<Registry>(&connection)?;
        let handle = queue.handle();
        let seat: wl_seat::WlSeat = globals.bind(&handle, 1..=1, ())?;
        let manager: Manager = globals.bind(&handle, 1..=1, ())?;
        let device = manager.create_virtual_keyboard(&seat, &handle, ());
        let map =
            xkb::Keymap::new_from_names(&xkb::Context::new(0), "", "abnt2", "br", "", None, 0)
                .ok_or("Mapa ABNT2 indisponível")?;
        let mut bytes = map.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1).into_bytes();
        bytes.push(0);
        let fd = unsafe { libc::memfd_create(c"abnt2".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
        file.write_all(&bytes)?;
        device.keymap(1, file.as_fd(), bytes.len() as u32);
        connection.flush()?;
        Ok(Self {
            numbers: false,
            last_size: None,
            connection,
            _queue: queue,
            device,
            state: xkb::State::new(&map),
            held: BTreeSet::new(),
        })
    }
    fn send(&mut self, key: u32, down: bool) {
        let mut ts = std::mem::MaybeUninit::zeroed();
        let time = unsafe {
            libc::clock_gettime(libc::CLOCK_MONOTONIC, ts.as_mut_ptr());
            ts.assume_init()
        };
        self.device.key(
            (time.tv_sec * 1000 + time.tv_nsec / 1000000) as u32,
            key,
            down as u32,
        );
        self.state.update_key(
            (key + 8).into(),
            if down {
                xkb::KeyDirection::Down
            } else {
                xkb::KeyDirection::Up
            },
        );
        self.device.modifiers(
            self.state.serialize_mods(xkb::STATE_MODS_DEPRESSED),
            0,
            self.state.serialize_mods(xkb::STATE_MODS_LOCKED),
            0,
        );
    }
    fn press(&mut self, key: u32) {
        if matches!(key, 29 | 42 | 54 | 56 | 97 | 100 | 125 | 126) {
            let down = self.held.insert(key);
            if !down {
                self.held.remove(&key);
            }
            self.send(key, down);
        } else {
            self.send(key, true);
            self.send(key, false);
            for k in std::mem::take(&mut self.held) {
                self.send(k, false);
            }
        }
        if self.connection.flush().is_err() {
            eprintln!("Teclado sem conexão Wayland");
        }
    }
}
fn parse(token: &str) -> (i32, &str) {
    let n = token
        .strip_prefix('-')
        .unwrap_or(token)
        .trim_start_matches(|c: char| c.is_ascii_digit());
    (
        token[..token.len() - n.len()].parse().unwrap_or(-1),
        n.trim_start_matches('·'),
    )
}
impl Render for Keyboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::Palette::okami();
        // Only the mapped layer knows the scale of the actual output.
        if let Some(display) = window.display(cx) {
            let area = display.bounds().size;
            let (w, h) = keyboard_size(f32::from(area.width), f32::from(area.height));
            let target = size(px(w), px(h));
            if self.last_size != Some(target) {
                self.last_size = Some(target);
                if target != window.viewport_size() {
                    window.resize(target);
                }
            }
        }
        let width = f32::from(window.viewport_size().width);
        let compact = width < 940.;
        let narrow = width < 896.;
        let gap = if compact { 2. } else { 4. };
        let unit = if narrow {
            40.
        } else {
            ((width - 16. - 20. * gap) / 21.).clamp(1., 54.)
        };
        let mut root = div()
            .size_full()
            .bg(p.bg)
            .rounded_lg()
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .text_color(p.text)
            .font_family(p.font_family)
            .text_size(px(if width < 730. {
                10.
            } else if compact {
                11.
            } else {
                13.
            }));
        for (r, line) in layout(narrow, self.numbers).iter().enumerate() {
            let mut row = div().flex().flex_1().gap(px(gap));
            let total = line.len();
            for (j, token) in line.iter().copied().enumerate() {
                let (key, label) = parse(token);
                let fixed = !narrow && r > 0 && j + 7 >= total;
                if key < 0 {
                    row = row.child(
                        div()
                            .when(narrow, |d| d.flex_1())
                            .when(!narrow, |d| d.w(px(unit))),
                    );
                    continue;
                }
                let label = if compact {
                    match label {
                        "Fechar" => "×",
                        "Scroll" => "Scr",
                        "Print" => "Prt",
                        "Pause" => "Pau",
                        "Enter" => "↵",
                        "Shift" => "⇧",
                        "Super" => "◆",
                        "Home" => "⇱",
                        "PgUp" => "Pg↑",
                        "PgDn" => "Pg↓",
                        "Caps" => "⇪",
                        "AltGr" => "AG",
                        _ => label,
                    }
                } else {
                    label
                };
                let code = key as u32;
                let active = self.held.contains(&code) || code == 0;
                row = row.child(
                    div()
                        .id(("key", code as usize))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .cursor_pointer()
                        .when(fixed, |d| d.w(px(unit)))
                        .when(!fixed, |d| {
                            if code == 57 && !narrow {
                                d.w(px((width * 0.255).min(280.)))
                            } else {
                                d.flex_1()
                            }
                        })
                        .bg(if active { p.accent } else { p.surface_alt })
                        .text_color(if active { p.accent_fg } else { p.text })
                        .hover(move |s| s.bg(p.selected).text_color(p.text))
                        .child(label)
                        .on_click(cx.listener(move |v, _, w, cx| {
                            if code == 999 {
                                v.numbers = !v.numbers;
                                cx.notify();
                            } else if code == 0 {
                                w.remove_window();
                                cx.quit();
                            } else {
                                v.press(code);
                                cx.notify();
                            }
                        })),
                );
            }
            root = root.child(row);
        }
        root
    }
}
pub fn run() {
    let keyboard = match Keyboard::connect() {
        Ok(k) => k,
        Err(e) => {
            eprintln!("Teclado: {e}");
            return;
        }
    };
    gpui_platform::application().run(move |cx| {
        let (width, height) = cx
            .primary_display()
            .map(|display| {
                let area = display.visible_bounds().size;
                keyboard_size(f32::from(area.width), f32::from(area.height))
            })
            .unwrap_or((1080., 310.));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(width), px(height)),
                cx,
            ))),
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "okami-keyboard".into(),
                layer: Layer::Overlay,
                anchor: Anchor::BOTTOM,
                exclusive_zone: Some(px(0.)),
                exclusive_edge: None,
                margin: Some((px(0.), px(0.), px(18.), px(0.))),
                keyboard_interactivity: KeyboardInteractivity::None,
            }),
            focus: false,
            show: true,
            titlebar: None,
            ..Default::default()
        };
        cx.open_window(options, move |_, cx| cx.new(|_| keyboard))
            .detach_and_log_err(cx);
    });
}
#[::core::prelude::v1::test]
fn abnt2_keys() {
    let keys = ROWS
        .iter()
        .flat_map(|r| r.split_whitespace())
        .map(|t| parse(t).0)
        .filter(|k| *k > 0)
        .collect::<BTreeSet<_>>();
    assert_eq!(keys.len(), 107);
    for k in [39, 89, 103, 105, 106, 108, 121] {
        assert!(keys.contains(&k));
    }
}

#[::core::prelude::v1::test]
fn abnt2_symbols() {
    let map =
        xkb::Keymap::new_from_names(&xkb::Context::new(0), "", "abnt2", "br", "", None, 0).unwrap();
    let mut state = xkb::State::new(&map);
    assert_eq!(state.key_get_utf8(47u32.into()), "ç");
    assert_eq!(state.key_get_utf8(97u32.into()), "/");
    assert_eq!(
        xkb::keysym_get_name(state.key_get_one_sym(113u32.into())),
        "Left"
    );
    state.update_key(50u32.into(), xkb::KeyDirection::Down);
    assert_eq!(state.key_get_utf8(47u32.into()), "Ç");
    assert_eq!(state.key_get_utf8(97u32.into()), "?");
}

fn keyboard_size(width: f32, height: f32) -> (f32, f32) {
    (
        (width - 16.).clamp(1., 1080.),
        (height * 0.62)
            .clamp(276., 310.)
            .min((height - 18.).max(1.)),
    )
}
#[::core::prelude::v1::test]
fn fits_small_logical_outputs() {
    for (w, h) in [(640., 400.), (800., 500.), (960., 540.), (1920., 1080.)] {
        let (width, height) = keyboard_size(w, h);
        assert!(width + 16. <= w && height + 18. <= h);
    }
}

#[::core::prelude::v1::test]
fn narrow_layers_cover_abnt2() {
    let codes = |rows: [Vec<&str>; 6]| {
        rows.into_iter()
            .flatten()
            .map(|t| parse(t).0)
            .filter(|k| *k >= 0 && *k != 999)
            .collect::<BTreeSet<_>>()
    };
    let mut all = BTreeSet::new();
    for numbers in [false, true] {
        let rows = layout(true, numbers);
        assert!(rows.iter().all(|line| line.len() <= 14));
        assert!(rows[0].contains(&"0Fechar"));
        all.extend(codes(rows));
    }
    assert_eq!(all, codes(layout(false, false)));
}
