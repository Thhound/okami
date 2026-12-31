"""Short-lived Wayland surface for a StatusNotifierItem's exported DBusMenu (Okami Ardia themed)."""
import sys
import time
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("GtkLayerShell", "0.1")
from gi.repository import Gio, GLib, Gtk, Gdk, GtkLayerShell as Layer

bus, path, x = sys.argv[1:4]
extra = sys.argv[4:]
bg = extra[0] if len(extra) > 0 and extra[0].startswith("#") else "#111214"
fg = extra[1] if len(extra) > 1 and extra[1].startswith("#") else "#f2f4ee"
hover = extra[2] if len(extra) > 2 and extra[2].startswith("#") else "#212428"
border = extra[3] if len(extra) > 3 and extra[3].startswith("#") else "#2a2e33"
accent = extra[4] if len(extra) > 4 and extra[4].startswith("#") else "#a6ff00"
radius = extra[5] if len(extra) > 5 and extra[5].isdigit() else "10"

connection = Gio.bus_get_sync(Gio.BusType.SESSION, None)


def request(method, signature, *args):
    return connection.call_sync(
        bus,
        path,
        "com.canonical.dbusmenu",
        method,
        GLib.Variant(signature, args),
        None,
        Gio.DBusCallFlags.NONE,
        1600,
        None,
    ).unpack()


def click(_, item):
    try:
        request(
            "Event",
            "(isvu)",
            item,
            "clicked",
            GLib.Variant("i", 0),
            int(time.monotonic() * 1000) & 0xFFFFFFFF,
        )
    finally:
        Gtk.main_quit()


def layout(item):
    try:
        request("AboutToShow", "(i)", item)
    except GLib.Error:
        pass
    return request("GetLayout", "(iias)", item, 1, [])[1][2]


if x == "check":
    print(len(layout(0)))
    sys.exit(0)

win = Gtk.Window()
Layer.init_for_window(win)
Layer.set_namespace(win, "obi-menu")
Layer.set_layer(win, Layer.Layer.OVERLAY)
Layer.set_keyboard_mode(win, Layer.KeyboardMode.EXCLUSIVE)
for edge, offset in [(Layer.Edge.TOP, 8), (Layer.Edge.LEFT, max(8, int(x) - 222))]:
    Layer.set_anchor(win, edge, True)
    Layer.set_margin(win, edge, offset)
win.set_default_size(238, -1)
win.connect("delete-event", lambda *_: Gtk.main_quit())
win.connect("focus-out-event", lambda *_: Gtk.main_quit())
win.connect(
    "key-press-event",
    lambda _, e: Gtk.main_quit() if e.keyval == Gdk.KEY_Escape else False,
)
scroll = Gtk.ScrolledWindow()
scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
scroll.set_max_content_height(540)
scroll.set_propagate_natural_height(True)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
scroll.add(box)
win.add(scroll)

btn_radius = max(4, int(radius) - 3)
css = Gtk.CssProvider()
css.load_from_data(
    f"""
window {{
    background: {bg};
    border: 1px solid {border};
    border-radius: {radius}px;
    padding: 6px;
}}
button {{
    background: transparent;
    color: {fg};
    border: 0;
    border-radius: {btn_radius}px;
    box-shadow: none;
    text-shadow: none;
    font: 12px "JetBrainsMono Nerd Font", monospace;
    padding: 5px 10px;
    min-height: 22px;
}}
button:hover {{
    background: {hover};
    color: {accent};
}}
button:disabled {{
    opacity: 0.48;
}}
separator {{
    background: {border};
    min-height: 1px;
    margin: 4px 6px;
}}
box, viewport, scrolledwindow {{
    background: {bg};
}}
""".encode()
)
Gtk.StyleContext.add_provider_for_screen(
    Gdk.Screen.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
)


def button(text):
    b = Gtk.Button.new_with_label(text)
    b.get_child().set_xalign(0)
    box.add(b)
    return b


def show(stack):
    rows = layout(stack[-1])
    for child in box.get_children():
        child.destroy()
    if len(stack) > 1:
        button("‹  Voltar").connect("clicked", lambda _: show(stack[:-1]))
    for ident, props, children in rows:
        if not props.get("visible", True):
            continue
        if props.get("type") == "separator":
            box.add(Gtk.Separator())
            continue
        label = (
            props.get("label", "")
            .replace("__", "\0")
            .replace("_", "")
            .replace("\0", "_")
        )
        if not label:
            continue
        submenu = props.get("children-display") == "submenu" or children
        b = button(
            ("✓  " if props.get("toggle-state") == 1 else "")
            + label
            + ("   ›" if submenu else "")
        )
        b.set_sensitive(props.get("enabled", True))
        if submenu:
            b.connect("clicked", lambda _, i=ident: show(stack + [i]))
        else:
            b.connect("clicked", click, ident)
    button("×  Fechar").connect("clicked", lambda _: Gtk.main_quit())
    win.show_all()
    height = min(540, box.get_preferred_height()[1])
    scroll.set_min_content_height(height)
    win.resize(238, height + 14)


dismiss = None


def leave(_, event):
    global dismiss
    if event.detail != Gdk.NotifyType.INFERIOR and dismiss is None:
        dismiss = GLib.timeout_add(450, Gtk.main_quit)


def enter(*_):
    global dismiss
    if dismiss is not None:
        GLib.source_remove(dismiss)
        dismiss = None


win.connect("leave-notify-event", leave)
win.connect("enter-notify-event", enter)
GLib.timeout_add_seconds(60, Gtk.main_quit)
show([0])
Gtk.main()
