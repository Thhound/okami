"""Run the real Suzu daemon against private sysfs fixtures and D-Bus services."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def sandbox(binary):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'sys/bus/usb/devices').mkdir(parents=True)
        (root / 'sys/class/bluetooth').mkdir(parents=True)
        subprocess.run([
            'bwrap', '--unshare-all', '--die-with-parent', '--ro-bind', '/', '/',
            '--proc', '/proc', '--dev', '/dev', '--bind', tmp, '/tmp',
            '--ro-bind', str(root / 'sys'), '/sys', '--chdir', '/tmp',
            '--clearenv', '--setenv', 'PATH', '/usr/bin', '--setenv', 'HOME', '/tmp',
            '--setenv', 'XDG_RUNTIME_DIR', '/tmp', '--setenv', 'LANG', 'C.UTF-8',
            'dbus-run-session', '--', '/usr/bin/python3', str(Path(__file__).resolve()),
            '--inside', str(Path(binary).resolve())
        ], check=True)


def services():
    from gi.repository import Gio, GLib
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    nm = 'org.freedesktop.NetworkManager'
    om = 'org.freedesktop.DBus.ObjectManager'
    for service in [nm, 'org.bluez']:
        bus.call_sync('org.freedesktop.DBus', '/org/freedesktop/DBus',
                      'org.freedesktop.DBus', 'RequestName',
                      GLib.Variant('(su)', (service, 0)), None, 0, 3000, None)
    xml = f"""<node>
        <interface name="{nm}">
            <property name="State" type="u" access="read"/>
            <property name="Connectivity" type="u" access="read"/>
        </interface>
        <interface name="{om}">
            <method name="GetManagedObjects"><arg type="a{{oa{{sa{{sv}}}}}}" direction="out"/></method>
        </interface></node>"""
    interfaces = Gio.DBusNodeInfo.new_for_xml(xml).interfaces

    def prop(_, sender, path, interface, name):
        state = 20 if Path('offline').exists() else 70
        return GLib.Variant('u', state if name == 'State' else 4)

    def objects(_, sender, path, interface, method, params, call):
        props = {'Connected': GLib.Variant('b', True), 'Alias': GLib.Variant('s', 'Fone')}
        data = {'/org/bluez/hci0/dev_test': {'org.bluez.Device1': props}}
        call.return_value(GLib.Variant('(a{oa{sa{sv}}})', (data,)))

    bus.register_object('/org/freedesktop/NetworkManager', interfaces[0], None, prop, None)
    bus.register_object('/', interfaces[1], objects, None, None)
    Path('ready').touch()
    GLib.MainLoop().run()


def wait_for(check):
    for _ in range(100):
        if check():
            return
        time.sleep(.1)
    raise RuntimeError('Tempo de espera excedido')


def exercise(binary):
    os.environ['DBUS_SYSTEM_BUS_ADDRESS'] = os.environ['DBUS_SESSION_BUS_ADDRESS']
    server = subprocess.Popen([sys.executable, __file__, '--services'])
    wait_for(Path('ready').exists)
    daemon = subprocess.Popen([binary, 'suzu', '--daemon'])
    time.sleep(1)
    subprocess.run([binary, 'suzu', '--dnd-on'], check=True)
    time.sleep(2)
    usb = Path('sys/bus/usb/devices/1-1')
    usb.mkdir()
    for key, value in [('product', 'Mesa'), ('idVendor', '0001'), ('idProduct', '0002')]:
        (usb / key).write_text(value)
    adapter = Path('sys/class/bluetooth/hci0')
    adapter.mkdir()
    Path('offline').touch()
    history = Path('.cache/suzu/history.json')

    def messages():
        if not history.exists():
            return []
        return json.loads(history.read_text())

    try:
        wait_for(lambda: len(messages()) >= 3)
        usb.rename('unplugged')
        adapter.rmdir()
        Path('offline').unlink()
        wait_for(lambda: len(messages()) >= 6)
        time.sleep(2.2)
        records = messages()
        text = json.dumps(records, ensure_ascii=False)
        assert len(records) == 6, text
        for msg in ['USB conectado', 'USB desconectado', 'Bluetooth conectado',
                    'Bluetooth desconectado', 'Rede desconectada', 'Acesso à internet restabelecido']:
            assert msg in text, text
        print('Suzu OK — seis eventos, sem duplicação')
    except Exception:
        print(messages())
        raise
    finally:
        for process in (daemon, server):
            process.terminate()
            process.wait(timeout=3)


if __name__ == '__main__':
    if sys.argv[1] == '--services':
        services()
    elif sys.argv[1] == '--inside':
        assert Path.cwd() == Path('/tmp')
        exercise(sys.argv[2])
    else:
        sandbox(sys.argv[1])
