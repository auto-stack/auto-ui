"""Run a Windows UI smoke test with only one EXE and no child processes.

Uses pywin32 only in the test runner. The tested executable has no dependency
on this harness. The job restriction is installed before the first thread runs.
"""
from contextlib import contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
from uuid import uuid4


class Process:
    def __init__(self, handle, pid):
        self.handle, self.pid = handle, pid
        self.returncode = None

    def poll(self):
        import win32event
        import win32process
        if win32event.WaitForSingleObject(self.handle, 0) == 0:
            self.returncode = win32process.GetExitCodeProcess(self.handle)
        return self.returncode

    def wait(self, timeout=None):
        import win32event
        if win32event.WaitForSingleObject(self.handle, -1 if timeout is None else int(timeout * 1000)):
            raise subprocess.TimeoutExpired("native UI", timeout)
        return self.poll()

    def kill(self):
        import win32process
        if self.poll() is None:
            win32process.TerminateProcess(self.handle, 1)


@contextmanager
def isolated(cmd, out, overrides):
    directory = out.resolve() / "isolated"
    directory.mkdir()
    source = Path(cmd[0]).resolve(strict=True)
    exe = directory / source.name
    shutil.copy2(source, exe)
    digest = sha256(exe.read_bytes()).hexdigest()
    assert digest == sha256(source.read_bytes()).hexdigest()
    args = [str(exe), *map(str, cmd[1:])]

    if os.name != "nt":
        env = {key: os.environ[key] for key in ("HOME", "USER", "TMPDIR", "XDG_RUNTIME_DIR",
                                                "DISPLAY", "WAYLAND_DISPLAY", "LD_LIBRARY_PATH")
               if key in os.environ}
        env.update(PATH="/usr/bin:/bin", **overrides)
        proc = subprocess.Popen(args, cwd=str(directory), env=env, stdin=subprocess.DEVNULL,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                start_new_session=True)
        try:
            yield proc
            if proc.wait(timeout=5) != 0:
                out_bytes = proc.stdout.read() if proc.stdout else b""
                raise RuntimeError(f"native binary exit {proc.returncode}: {out_bytes[:400]!r}")
            if list(directory.iterdir()) != [exe]:
                raise RuntimeError("unexpected companion file in isolated directory")
            result = dict(executable=str(exe), sha256=digest, pid=proc.pid, exit=proc.returncode,
                          processes=1, path=env["PATH"], argv=args)
            (out / "isolation.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=3)
            if proc.stdout:
                proc.stdout.close()
        return

    import win32job
    import win32process
    import win32con

    system = Path(os.environ["SystemRoot"])
    env = {key: os.environ[key] for key in ("WINDIR", "SystemDrive", "SystemRoot", "TEMP", "TMP",
                                            "USERPROFILE", "LOCALAPPDATA", "APPDATA") if key in os.environ}
    env.update(PATH=str(system / "System32"), **overrides)
    job = win32job.CreateJobObject(None, "AACE-test-" + uuid4().hex)
    info = win32job.QueryInformationJobObject(job, win32job.JobObjectExtendedLimitInformation)
    info["BasicLimitInformation"].update(
        LimitFlags=win32job.JOB_OBJECT_LIMIT_ACTIVE_PROCESS | win32job.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        ActiveProcessLimit=1)
    win32job.SetInformationJobObject(job, win32job.JobObjectExtendedLimitInformation, info)
    h, thread, pid, _ = win32process.CreateProcess(
        str(exe), subprocess.list2cmdline(args), None, None, False,
        win32con.CREATE_SUSPENDED | win32con.CREATE_UNICODE_ENVIRONMENT, env, str(directory),
        win32process.STARTUPINFO())
    proc = Process(h, pid)
    try:
        win32job.AssignProcessToJobObject(job, h)
        win32process.ResumeThread(thread)
        yield proc
        if proc.wait(timeout=5) != 0:
            raise RuntimeError(f"native EXE exit {proc.returncode}")
        accounting = win32job.QueryInformationJobObject(job, win32job.JobObjectBasicAccountingInformation)
        if accounting["TotalProcesses"] != 1 or list(directory.iterdir()) != [exe]:
            raise RuntimeError("extra process or unexpected companion file")
        result = dict(executable=str(exe), sha256=digest, pid=pid, exit=proc.returncode,
                      processes=accounting["TotalProcesses"], path=env["PATH"], argv=args)
        (out / "isolation.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    finally:
        proc.kill()
        thread.Close()
        h.Close()
        job.Close()
