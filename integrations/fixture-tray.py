"""Private D-Bus tray menu for test-popups.sh."""
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName("org.okami.TestTray", bus)


class Tray(dbus.service.Object):
    @dbus.service.method("com.canonical.dbusmenu", in_signature="i", out_signature="b")
    def AboutToShow(self, item):
        return False

    @dbus.service.method("com.canonical.dbusmenu", in_signature="iias", out_signature="u(ia{sv}av)")
    def GetLayout(self, item, depth, names):
        children = [
            dbus.Struct((i, {"label": f"Ação {i} com uma descrição muito extensa para o menu"}, dbus.Array([],signature="v")),
                        signature="ia{sv}av", variant_level=1)
            for i in range(1, 17)
        ]
        return 1, (0, {}, children)


tray = Tray(name, "/Menu")
GLib.MainLoop().run()
