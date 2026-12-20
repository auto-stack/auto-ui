"""Process-level controls for the Spark launcher. Never access a real display."""

import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import time
import unittest

SCRIPTS = Path(__file__).resolve().parent
BOOT = """
import platform, secrets, sys
platform.machine = lambda: 'aarch64'
secrets.token_hex = lambda n: 'fixed'
sys.path.insert(0, sys.argv.pop(1))
import spark_weston
spark_weston.x_server = lambda n: (102, 'Xephyr') if n == '8' else (101, 'Xorg')
spark_weston.xorg_scope = lambda pid: 'session-77.scope'
spark_weston.parent_display = lambda pid: '9'
sys.exit(spark_weston.main())
"""

# These are real child processes and UNIX sockets. Only desktop tools are faked.
TOOLS = r"""
import os, signal, socket, subprocess, sys, time
from pathlib import Path
name = Path(sys.argv[0]).name
case = os.environ['TEST_SCENARIO']
if name == 'loginctl':
    if sys.argv[1] == 'show-user':
        print("78" if case == "switched" and Path("compositor").exists() else "77")
    else:
        print("Display=:9\nScope=session-77.scope")
        print(f"User={os.getuid()}\nActive=yes\nType=x11\nRemote=no")
        locked = case == 'locked' or case == 'lock-running' and Path('descendant').exists()
        print('LockedHint=yes' if locked else 'LockedHint=no')
    sys.exit()
if name == 'rqhost':
    key = Path(os.environ['XDG_RUNTIME_DIR']).name[-5:]
    assert sys.argv[1:] == ['rqhost', '--pipe', key]
    assert os.environ['GSETTINGS_BACKEND'] == 'memory'
    assert os.environ['WAYLAND_DEBUG'] == 'client' and 'DISPLAY' not in os.environ
    assert Path(os.environ['WAYLAND_DISPLAY']).is_absolute()
    ipc = Path(os.environ['XDG_RUNTIME_DIR']) / 'autoos-rq'
    ipc.mkdir(mode=0o700)
    if case == 'rq-fail':
        sys.exit(17)
    if case == 'rq-residue':
        (ipc / 'unknown').write_text('preserve')
    listener = socket.socket(socket.AF_UNIX)
    listener.bind(str(ipc / (key + '.sock')))
    if case == "rq-stale":
        os._exit(0)
    listener.listen()
    while not Path('client').exists():
        time.sleep(.01)
    sys.exit()
if name == 'xdpyinfo':
    sys.exit(0 if os.environ.get('DISPLAY') in (':8', ':9') else 2)
if name == 'wayland-info':
    assert os.environ['WAYLAND_DISPLAY'] == 'ui279-fixed'
    assert 'DISPLAY' not in os.environ and 'WAYLAND_SOCKET' not in os.environ
    if case == 'probe-hung':
        time.sleep(20)
    for key in ['wl_compositor', 'wl_seat', 'wl_output', 'xdg_wm_base']:
        if key != 'xdg_wm_base' or case != 'incomplete':
            print(f"interface: '{key}', version:  4, name:  1")
    sys.exit(0)
if '--version' in sys.argv:
    print('weston 13.0.0')
    sys.exit()
if '--help' in sys.argv:
    print('--backend=BACKEND --renderer=NAME --no-config --socket=NAME --shell=NAME')
    print('Options for x11:')
    sys.exit()
assert os.environ['DISPLAY'] in (':8', ':9')
assert 'WAYLAND_DISPLAY' not in os.environ and 'WAYLAND_SOCKET' not in os.environ
assert '--no-config' in sys.argv and '--xwayland' not in sys.argv
assert '--shell=kiosk-shell.so' in sys.argv
assert '--backend=x11' in sys.argv and '--renderer=pixman' in sys.argv
p = Path(os.environ['XDG_RUNTIME_DIR']) / 'ui279-fixed'
assert '--socket=' + p.name in sys.argv
if case == 'dead':
    sys.exit(42)
sock = socket.socket(socket.AF_UNIX)
lock = p.with_suffix('.lock')
def stop(*args):
    if case != 'stale':
        p.unlink(missing_ok=True)
        lock.unlink(missing_ok=True)
    sys.exit()
signal.signal(signal.SIGTERM, stop)
if case == 'fake-file':
    p.touch()
elif case == 'foreign':
    child = subprocess.Popen([sys.executable, '-c',
        "import socket, sys, time; s=socket.socket(socket.AF_UNIX); s.bind(sys.argv[1]); s.listen(); time.sleep(20)", str(p)])
else:
    sock.bind(str(p))
    sock.listen()
lock.touch()
Path('compositor').write_text(str(os.getpid()))
time.sleep(20)
"""
CLIENT = """
import json, os, signal, sys, time, subprocess
from pathlib import Path
env = {k:os.getenv(k) for k in ['DISPLAY','WAYLAND_SOCKET','WAYLAND_DISPLAY','WINIT_UNIX_BACKEND','XAUTHORITY','GDK_BACKEND']}
data = [env,sys.argv[1:]]
case = os.environ['TEST_SCENARIO']
if case in ['timeout', 'interrupt', 'lost', 'lock-running']:
    p = subprocess.Popen([sys.executable,'-c','import time; time.sleep(20)'])
    Path('descendant').write_text(str(p.pid))
    if case == 'lost':
        os.kill(int(Path('compositor').read_text()),signal.SIGTERM)
    time.sleep(20)
Path('client').write_text(json.dumps(data))
sys.exit(7 if case == 'fail' else 0)
"""


@unittest.skipUnless(sys.platform == "linux", "Linux process and UNIX socket checks")
class WestonTests(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.work = Path(t.name)
        self.sock = self.work / 'ui279-fixed'
        self.lock = self.sock.with_suffix('.lock')
        for tool in ['xdpyinfo', 'weston', 'wayland-info', 'rqhost', 'loginctl']:
            path = self.work / tool
            path.write_text('#!' + sys.executable + '\n' + TOOLS)
            path.chmod(0o700)
        self.env = dict(PATH=str(self.work), XDG_RUNTIME_DIR=t.name, DISPLAY=':9',
                        WAYLAND_DISPLAY='original', WAYLAND_SOCKET='42', WINIT_UNIX_BACKEND='x11',
                        XAUTHORITY='private', GDK_BACKEND='x11', TEST_SCENARIO='ok')

    def invoke(self, case='ok', *, check=False, timeout='3', options=()):
        args = ['check'] if check else [
            'run', '--ready-timeout', '1', '--timeout', timeout, *options,
            '--', sys.executable, '-c', CLIENT, 'a b', '$(touch injected)']
        proc = subprocess.Popen([sys.executable, '-B', '-c', BOOT, str(SCRIPTS), *args],
                                env=dict(self.env, TEST_SCENARIO=case), cwd=self.work,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        if case == 'interrupt':
            deadline = time.monotonic() + 2
            while not (self.work / 'descendant').exists() and time.monotonic() < deadline:
                time.sleep(.01)
            proc.send_signal(signal.SIGINT)
        try:
            _, self.log = proc.communicate(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.communicate()
            self.fail('unbounded launcher')
        self.assertNotIn('Traceback', self.log)
        for file in ['descendant', 'compositor']:
            path = self.work / file
            if path.exists():
                self.assertFalse(Path('/proc', path.read_text()).exists(), file)
        return proc.returncode

    def test_isolated_argv_and_clean_reopen(self):
        for _ in range(2):
            self.assertEqual(self.invoke(), 0, self.log)
            env, args = json.loads((self.work / 'client').read_text())
            self.assertEqual(env.pop('WAYLAND_DISPLAY'), self.sock.name)
            self.assertFalse(any(env.values()))
            self.assertEqual(args, ['a b', '$(touch injected)'])
            self.assertFalse((self.work / 'injected').exists())
            self.assertFalse(self.sock.exists())
            self.assertFalse(self.lock.exists())

    def test_missing_display(self):
        del self.env['DISPLAY']
        self.assertEqual(self.invoke(check=True), 2, self.log)
        self.assertIn('DISPLAY', self.log)

    def test_locked_login(self):
        self.assertEqual(self.invoke('locked'), 2, self.log)
        self.assertIn('unlocked', self.log)
        self.assertFalse((self.work / 'compositor').exists())

    def test_forwarded_display(self):
        self.env['DISPLAY'] = 'localhost:10.0'
        self.assertEqual(self.invoke(), 2, self.log)
        self.assertIn('local :N', self.log)

    def test_other_login_display(self):
        self.env['DISPLAY'] = ':99'
        self.assertEqual(self.invoke(), 2, self.log)
        self.assertIn('wrong login DISPLAY', self.log)

    def test_switch_during_start(self):
        self.assertEqual(self.invoke('switched'), 2, self.log)
        self.assertIn('session changed', self.log)
        self.assertFalse((self.work / 'client').exists())

    def test_explicit_xephyr(self):
        self.env['DISPLAY'] = ':8'
        self.assertEqual(self.invoke(options=['--xephyr-pid', '103']), 2, self.log)
        self.assertEqual(self.invoke(options=['--xephyr-pid', '102']), 0, self.log)

    def test_locked_during_run(self):
        self.assertEqual(self.invoke('lock-running'), 2, self.log)
        self.assertTrue((self.work / 'descendant').exists())
        self.assertFalse(self.sock.exists())
        self.assertFalse(self.lock.exists())

    def test_missing_tool(self):
        (self.work / 'wayland-info').unlink()
        self.assertEqual(self.invoke(check=True), 2, self.log)
        self.assertIn('wayland-info', self.log)

    def test_unsafe_runtime(self):
        self.work.chmod(0o755)
        self.assertEqual(self.invoke(check=True), 2, self.log)
        self.assertIn('0700', self.log)

    def test_lock_collision(self):
        self.lock.write_text('another owner')
        self.assertEqual(self.invoke(), 2, self.log)
        self.assertEqual(self.lock.read_text(), 'another owner')
        self.assertFalse((self.work / 'compositor').exists())

    def test_socket_collision(self):
        with socket.socket(socket.AF_UNIX) as other:
            other.bind(str(self.sock))
            other.listen()
            self.assertEqual(self.invoke(), 2, self.log)
            self.assertTrue(self.sock.is_socket())
            self.assertFalse((self.work / 'compositor').exists())

    def test_wrong_socket_type(self):
        self.assertEqual(self.invoke('fake-file'), 3, self.log)
        self.assertFalse((self.work / 'client').exists())

    def test_wrong_peer(self):
        self.assertEqual(self.invoke('foreign'), 3, self.log)
        self.assertIn('peer', self.log)
        self.assertFalse((self.work / 'client').exists())

    def test_missing_xdg_shell(self):
        self.assertEqual(self.invoke('incomplete'), 3, self.log)
        self.assertIn('xdg_wm_base', self.log)
        self.assertFalse((self.work / 'client').exists())

    def test_probe_timeout(self):
        self.assertEqual(self.invoke('probe-hung'), 124, self.log)
        self.assertFalse((self.work / 'client').exists())

    def test_dead_before_ready(self):
        self.assertEqual(self.invoke('dead'), 3, self.log)
        self.assertFalse((self.work / 'client').exists())

    def test_client_failed(self):
        self.assertEqual(self.invoke('fail'), 4, self.log)
        self.assertIn('7', self.log)
        self.assertTrue((self.work / 'client').exists())

    def test_timeout(self):
        self.assertEqual(self.invoke('timeout', timeout='.35'), 124, self.log)
        self.assertTrue((self.work / 'descendant').exists())
        self.assertFalse(self.sock.exists())

    def test_interrupt(self):
        self.assertEqual(self.invoke('interrupt'), 130, self.log)
        self.assertTrue((self.work / 'descendant').exists())
        self.assertFalse(self.sock.exists())

    def test_compositor_lost(self):
        self.assertEqual(self.invoke('lost'), 3, self.log)
        self.assertTrue((self.work / 'descendant').exists())

    def test_stale_socket(self):
        self.assertEqual(self.invoke('stale'), 5, self.log)
        self.assertTrue(self.sock.exists())
        self.assertTrue(self.lock.exists())

    def test_private_rq(self):
        self.assertEqual(self.invoke(options=['--rq-host', 'rqhost', '--trace']), 0, self.log)
        self.assertFalse(list(self.work.glob('rq-*')))
        env, _ = json.loads((self.work / 'client').read_text())
        self.assertEqual(env['WAYLAND_DISPLAY'], str(self.sock))
        self.assertIn('"rqhost": 0', self.log)

    def test_rq_start_failure(self):
        self.assertEqual(self.invoke('rq-fail', options=['--rq-host', 'rqhost', '--trace']), 4, self.log)
        self.assertFalse((self.work / 'client').exists())
        self.assertFalse(list(self.work.glob('rq-*')))

    def test_dead_rq_socket(self):
        self.assertEqual(self.invoke('rq-stale', options=['--rq-host', 'rqhost', '--trace']), 4, self.log)
        self.assertFalse((self.work / 'client').exists())

    def test_rq_preserves_unknown_files(self):
        self.assertEqual(self.invoke('rq-residue', options=['--rq-host', 'rqhost', '--trace']), 5, self.log)
        self.assertEqual(next(self.work.glob('rq-*/autoos-rq/unknown')).read_text(), 'preserve')

    def test_unsafe_close_module(self):
        module = self.work / 'spark_weston_close.so'
        module.touch()
        module.chmod(0o666)
        self.assertEqual(self.invoke(options=['--close-module', str(module)]), 2, self.log)
        self.assertFalse((self.work / 'compositor').exists())

    def test_unrelated_process_survives(self):
        with subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(7)']) as other:
            try:
                self.assertEqual(self.invoke('interrupt'), 130, self.log)
                self.assertIsNone(other.poll())
            finally:
                other.terminate()

    def test_x_server_allows_deleted_exe_suffix(self):
        import struct
        import unittest.mock as mock
        sys.path.insert(0, str(SCRIPTS))
        try:
            import spark_weston
            fake_sock = mock.MagicMock()
            fake_sock.__enter__.return_value = fake_sock
            fake_sock.getsockopt.return_value = struct.pack("iII", 1234, os.getuid(), 0)
            with mock.patch("spark_weston.socket.socket", return_value=fake_sock), \
                 mock.patch("spark_weston.os.readlink", return_value="/usr/lib/xorg/Xorg (deleted)"):
                self.assertEqual(spark_weston.x_server("1"), (1234, "Xorg"))
        finally:
            sys.path.remove(str(SCRIPTS))

    def test_scale_option_passed_and_rejects_zero(self):
        self.assertEqual(self.invoke(options=['--scale', '2']), 0, self.log)
        self.assertIn('"scale": 2', self.log)
        self.assertEqual(self.invoke(options=['--scale', '0']), 2, self.log)
        self.assertIn('positive integer', self.log)


if __name__ == '__main__':
    unittest.main()
