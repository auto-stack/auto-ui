"""One Windows AutoCalc measurement using only process counters and client pixels.

python -B scripts/aace_perf_window.py --exe APP.exe --out NEW_DIRECTORY

Times are observed upper bounds. They include Win32 delivery, the application,
repaint, composition to the capture frame timestamp, but not PNG encoding. This does not
measure physical input hardware or monitor scanout. Run each binary separately.
"""
import argparse
import ctypes as ct
from ctypes import wintypes as wt
from hashlib import sha256
import json
import os
from pathlib import Path
import statistics
from uuid import UUID
import subprocess
import threading
from time import perf_counter as now, sleep

import numpy as np
from PIL import Image
import psutil


DIGITS = "314159"
POLL = 0.002
LIMIT = 10.0
IDLE = 0.75
PAUSE = 0.075
AFTER = 0.35


def ms(delta):
    return round(delta * 1000, 3)


def memory(process):
    info = process.memory_info()
    return dict(wset=info.rss, private=info.private, peak_wset=info.peak_wset,
                peak_pagefile=info.peak_pagefile)


class Win32:
    """All capture and input calls address the measured process's HWND."""
    def __init__(self):
        u = ct.WinDLL("user32", use_last_error=True)

        def bind(lib, name, result, *args):
            fn = getattr(lib, name)
            fn.restype, fn.argtypes = result, args
            return fn

        ptr, hwnd = ct.c_void_p, wt.HWND
        self.callback = ct.WINFUNCTYPE(wt.BOOL, hwnd, wt.LPARAM)
        self.dpi_context = bind(u, "SetThreadDpiAwarenessContext", ptr, ptr)
        self.enum = bind(u, "EnumWindows", wt.BOOL, self.callback, wt.LPARAM)
        self.visible = bind(u, "IsWindowVisible", wt.BOOL, hwnd)
        self.pid = bind(u, "GetWindowThreadProcessId", wt.DWORD, hwnd, ct.POINTER(wt.DWORD))
        self.client = bind(u, "GetClientRect", wt.BOOL, hwnd, ct.POINTER(wt.RECT))
        self.dpi = bind(u, "GetDpiForWindow", wt.UINT, hwnd)
        self.post = bind(u, "PostMessageW", wt.BOOL, hwnd, wt.UINT, wt.WPARAM, wt.LPARAM)
        self.scan = bind(u, "MapVirtualKeyW", wt.UINT, wt.UINT, wt.UINT)

    def owns(self, hwnd, pid):
        owner = wt.DWORD()
        return self.pid(hwnd, ct.byref(owner)) and owner.value == pid and self.visible(hwnd)

    def size(self, hwnd):
        rect = wt.RECT()
        if not self.client(hwnd, ct.byref(rect)):
            raise ct.WinError(ct.get_last_error())
        return rect.right, rect.bottom

    def window(self, pid):
        found = []

        @self.callback
        def visit(hwnd, _):
            if self.owns(hwnd, pid):
                rect = wt.RECT()
                if self.client(hwnd, ct.byref(rect)) and min(rect.right, rect.bottom) > 100:
                    found.append(hwnd)
                    return False
            return True

        self.enum(visit, 0)
        return found[0] if found else None


# WinRT's CreateForWindow targets a single HWND even if it is covered. Bind
# the Windows SDK interfaces directly to keep the probe independent of an SDK
# installation, helper executables and foreground control.
P = ct.c_void_p


def checked(hr):
    if hr < 0:
        raise OSError(f"Windows Graphics Capture HRESULT 0x{hr & 0xffffffff:08x}")


def method(obj, index, *args, result=ct.c_long):
    if not obj:
        raise RuntimeError("empty COM object")
    address = ct.cast(obj, ct.POINTER(ct.POINTER(P)))[0][index]
    types = [ct.c_uint64 if isinstance(a, int) else P for a in args]
    fn = ct.WINFUNCTYPE(result, P, *types)(address)
    hr = fn(obj, *args)
    if result == ct.c_long:
        checked(hr)


def query(obj, iid):
    out = P()
    method(obj, 0, UUID(iid).bytes_le, ct.byref(out))
    return out


def release(*objects):
    for obj in objects:
        if obj:
            method(obj, 2, result=ct.c_ulong)


def close(obj):
    closable = query(obj, "30d5a829-7fa4-4026-83bb-d75bae4ea99e")
    method(closable, 6)
    release(closable, obj)


class Graphics:
    """Initialize device and factories before timing application launch."""
    def __init__(self):
        self.winrt = ct.WinDLL("combase")
        checked(self.winrt.RoInitialize(1))
        d3d = ct.WinDLL("d3d11")
        self.device, self.context, self.win_device = P(), P(), P()
        # Hardware, BGRA support, D3D11_SDK_VERSION.
        checked(d3d.D3D11CreateDevice(None, 1, None, 0x20, None, 0, 7,
                                       ct.byref(self.device), None, ct.byref(self.context)))
        dxgi = query(self.device, "54ec77fa-1377-44e6-8c32-88fd5f44c84c")
        checked(d3d.CreateDirect3D11DeviceFromDXGIDevice(dxgi, ct.byref(self.win_device)))
        release(dxgi)
        self.item_factory = self.factory("GraphicsCaptureItem", "3628e81b-3cac-4c60-b7f4-23ce0e0c3356")
        self.pool_factory = self.factory("Direct3D11CaptureFramePool", "589b103f-6bbc-5df5-a991-02e28b3b66d5")

    def factory(self, name, iid):
        path = "Windows.Graphics.Capture." + name
        name, output = P(), P()
        checked(self.winrt.WindowsCreateString(path, len(path), ct.byref(name)))
        try:
            checked(self.winrt.RoGetActivationFactory(name, UUID(iid).bytes_le, ct.byref(output)))
        finally:
            self.winrt.WindowsDeleteString(name)
        return output

    def close(self):
        release(self.pool_factory, self.item_factory, self.win_device, self.context, self.device)
        self.winrt.RoUninitialize()


class Client:
    def __init__(self, graphics, hwnd, size):
        self.graphics = graphics
        self.size = w, h = size
        self.item, self.pool, self.session, self.staging = P(), P(), P(), P()
        # IGraphicsCaptureItemInterop.CreateForWindow, IGraphicsCaptureItem.Size.
        method(graphics.item_factory, 3, hwnd, UUID("79c3f95b-31f7-4ec2-a464-632ef5d30760").bytes_le,
               ct.byref(self.item))
        dimensions = ct.c_uint64()
        method(self.item, 7, ct.byref(dimensions))
        self.width, self.height = dimensions.value & 0xffffffff, dimensions.value >> 32
        # CreateFreeThreaded with DXGI_FORMAT_B8G8R8A8_UNORM and two frames.
        method(graphics.pool_factory, 6, graphics.win_device, 87, 2, dimensions.value,
               ct.byref(self.pool))
        method(self.pool, 10, self.item, ct.byref(self.session))
        control = query(self.session, "2c39ae40-7d2e-5044-804e-8b6799d4cf9e")
        method(control, 7, 0)  # IsCursorCaptureEnabled = false
        release(control)
        # D3D11_TEXTURE2D_DESC, staging / CPU read.
        desc = (ct.c_uint * 11)(self.width, self.height, 1, 1, 87, 1, 0, 3, 0, 0x20000, 0)
        method(graphics.device, 5, desc, None, ct.byref(self.staging))
        self.box = tuple(round(x) for x in (0.38*w, 0.265*h, 0.88*w, 0.37*h))
        self.durations = []
        self.image = None
        self.last = None
        self.polls = 0
        method(self.session, 6)  # StartCapture

    def close(self):
        close(self.session)
        close(self.pool)
        release(self.staging, self.item)

    def pixels(self, surface):
        # IDirect3DDxgiInterfaceAccess.GetInterface(ID3D11Texture2D).
        access = query(surface, "a9b3d012-3df2-4ee3-b8d1-8695f457d3c1")
        texture = P()
        method(access, 3, UUID("6f15aaf2-d208-4e89-9ab4-489535d34f9c").bytes_le, ct.byref(texture))
        context = self.graphics.context
        method(context, 47, self.staging, texture, result=None)  # CopyResource
        release(texture, access)
        mapped = (ct.c_size_t * 2)()
        method(context, 14, self.staging, 0, 1, 0, ct.byref(mapped))  # Map(READ)
        try:
            stride = mapped[1] & 0xffffffff
            data = (ct.c_ubyte * (self.height * stride)).from_address(mapped[0])
            image = np.ndarray((self.height, self.width, 4), np.uint8, data,
                               strides=(stride, 4, 1))
            # WGC includes the title bar and any visible frame edges.
            w, h = self.size
            x = max(0, (self.width-w)//2)
            y = max(0, self.height-h-x)
            return image[y:y+h, x:x+w].copy()
        finally:
            method(context, 15, self.staging, 0, result=None)  # Unmap

    def read(self):
        self.polls += 1
        start = now()
        frame = P()
        method(self.pool, 7, ct.byref(frame))  # TryGetNextFrame
        if not frame:
            return self.last or (0, None)
        ticks = ct.c_int64()
        surface = P()
        try:
            method(frame, 7, ct.byref(ticks))  # SystemRelativeTime in 100 ns QPC units
            method(frame, 6, ct.byref(surface))
            self.image = self.pixels(surface)
        finally:
            release(surface)
            close(frame)
        self.durations.append(ms(now()-start))
        stamp = ticks.value * 1e-7
        if not -0.1 < now() - stamp < 10:
            raise RuntimeError(f"unexpected frame QPC timestamp {stamp} at {now()}")
        self.last = stamp, self.readout()
        return self.last

    def readout(self):
        h, w = self.image.shape[:2]
        # Require a rendered operator column and bright glyphs in the dark
        # numeric readout. Reject blank, startup and incomplete captures.
        sample = self.image[h//2:4*h//5:8, 7*w//10:17*w//20:8]
        b, g, r = sample[:, :, 0], sample[:, :, 1], sample[:, :, 2]
        orange = (r > 210) & (g > 70) & (g < 175) & (b < 90)
        if np.count_nonzero(orange) < orange.size * 0.35:
            return None
        x0, y0, x1, y1 = self.box
        mask = self.image[y0:y1, x0:x1, 1] > 150
        if not 0.001 < np.count_nonzero(mask) / mask.size < 0.20:
            return None
        return mask

    def save(self, frames, name):
        frames[name] = self.image


def run(exe, out, report, frames):
    api = Win32()
    old_dpi = api.dpi_context(ct.c_void_p(-4))
    graphics = Graphics()
    env = dict(os.environ)
    for name in ("AUTOUI_MCP_PORT", "AUTOUI_AACE_TRACE", "AUTO_UI_THEME",
                 "AUTO_VM_POSITION", "ICED_BACKEND"):
        env.pop(name, None)
    env.update(AUTO_VM_WINDOW="480x680", AUTO_VM_STORAGE_FILE=str(out / "storage.json"))
    report.update(window_size="480x680", digits=DIGITS, idle_wait_ms=ms(IDLE),
                  inter_key_wait_ms=ms(PAUSE), after_wait_ms=ms(AFTER), poll_ms=ms(POLL),
                  memory_unit="bytes", capture="Windows.Graphics.Capture/CreateForWindow",
                  input="PostMessageW(WM_KEYDOWN/WM_KEYUP)", keys=[])
    hwnd = client = None
    with (out / "process.log").open("wb") as stream:
        start = now()
        proc = subprocess.Popen([exe], cwd=out, env=env, stdin=subprocess.DEVNULL,
                                stdout=stream, stderr=subprocess.STDOUT)
    report.update(pid=proc.pid, launch_ms=ms(now()-start))
    deadline = start + LIMIT
    # End the measured child even if it stops pumping messages.
    killer = threading.Timer(max(0, deadline - now() - 0.50), proc.kill)
    killer.daemon = True
    killer.start()

    def check():
        if now() >= deadline - 0.60:
            raise TimeoutError("10 s process budget expired")
        if proc.poll() is not None:
            raise RuntimeError(f"application exited with {proc.returncode}")
        if hwnd and not api.owns(hwnd, proc.pid):
            raise RuntimeError("lost measured window")

    try:
        process = psutil.Process(proc.pid)
        while not hwnd:
            check()
            hwnd = api.window(proc.pid)
            if not hwnd:
                sleep(POLL)
        report.update(window_ms=ms(now()-start), dpi=api.dpi(hwnd), hwnd=hwnd)
        while True:
            check()
            size = api.size(hwnd)
            if client is None or client.size != size:
                if client:
                    client.close()
                    client = None
                client = Client(graphics, hwnd, size)
            stamp, mask = client.read()
            if mask is not None:
                break
            sleep(POLL)
        report.update(first_frame_ms=ms(stamp-start), client_px=size, readout_px=client.box,
                      first_frame_polls=len(client.durations), first_memory=memory(process))
        client.save(frames, "first")
        sleep(max(0, stamp + IDLE - now()))
        check()
        report["idle"] = memory(process)
        _, previous = client.read()
        if previous is None or not np.array_equal(previous, mask):
            raise RuntimeError("main readout changed while idle")
        for index, key in enumerate(DIGITS, 1):
            check()
            if api.size(hwnd) != client.size:
                raise RuntimeError("client resized while measuring input")
            vk = ord(key)
            param = 1 | (api.scan(vk, 0) << 16)
            polls = len(client.durations)
            sent = now()
            if not (api.post(hwnd, 0x100, vk, param) and
                    api.post(hwnd, 0x101, vk, param | (3 << 30))):
                raise ct.WinError(ct.get_last_error())
            while True:
                check()
                stamp, mask = client.read()
                if mask is not None and stamp >= sent:
                    changed = int(np.count_nonzero(mask != previous))
                    if changed >= max(12, int(mask.size * 0.0006)):
                        break
                if now() - sent > 2.3:
                    raise TimeoutError(f"no readout repaint for digit {index}")
                sleep(POLL)
            report["keys"].append(dict(key=key, ms=ms(stamp-sent), changed_px=changed,
                                       polls=len(client.durations)-polls,
                                       mask_sha256=sha256(mask.tobytes()).hexdigest()))
            previous = mask
            client.save(frames, f"key-{index}")
            if index < len(DIGITS):
                sleep(max(0, stamp + PAUSE - now()))
        sleep(max(0, stamp + AFTER - now()))
        check()
        report["after"] = memory(process)
        _, final = client.read()
        if final is None or not np.array_equal(final, previous):
            raise RuntimeError("unstable final readout")
        times = [v["ms"] for v in report["keys"]]
        report.update(median_key_ms=statistics.median(times), mean_key_ms=statistics.mean(times),
                      peak=dict(wset=report["after"]["peak_wset"],
                                pagefile=report["after"]["peak_pagefile"]),
                      median_capture_ms=statistics.median(client.durations),
                      measurement_ms=ms(now()-start))
    finally:
        if client:
            report['median_capture_ms'] = statistics.median(client.durations) if client.durations else None
            client.close()
        if proc.poll() is None and hwnd and api.owns(hwnd, proc.pid):
            api.post(hwnd, 0x10, 0, 0)  # WM_CLOSE, only the window we launched
        try:
            proc.wait(timeout=max(0, min(0.25, deadline - now() - 0.12)))
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=1)
        killer.cancel()
        report.update(elapsed_ms=ms(now()-start), exit_code=proc.returncode)
        graphics.close()
        if old_dpi:
            api.dpi_context(old_dpi)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("requires Windows")
    exe, out = args.exe.resolve(strict=True), args.out.resolve()
    out.mkdir(parents=True)
    report = dict(exe=str(exe), ok=False)
    frames = {}
    try:
        run(exe, out, report, frames)
        report["ok"] = True
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
    report["sha256"] = sha256(exe.read_bytes()).hexdigest()
    # Leave PNG encoding and hashing outside the lifetime of the measured app.
    for name, image in frames.items():
        Image.fromarray(image[:, :, 2::-1]).save(out / f"{name}.png")
    payload = json.dumps(report, indent=2)
    (out / "report.json").write_text(payload + "\n", encoding="utf-8")
    print(payload)
    return int(not report["ok"])


if __name__ == "__main__":
    raise SystemExit(main())
