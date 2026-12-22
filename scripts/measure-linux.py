#!/usr/bin/env python3
"""Measure idle CPU, FPS and RAM of the Linux app in a private Xvfb.

    python3 scripts/measure-linux.py BINARY [--panes 1 4] [--seconds 20]
        [--prefs '{"calm_mode": true}'] [--output CMD] [--json FILE]

Uses its own HOME, display and D-Bus-free environment; never your profile.
FPS counts the frames Mesa hands to the X server, through a tiny preloaded
library (needs `cc`; without it FPS is null). Machines without a GPU draw with
llvmpipe: its drawing threads are reported separately from the app's.
"""
import argparse
import collections
import json
import os
import pathlib
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time

TICK = os.sysconf("SC_CLK_TCK")
# Wraps the libxcb calls Mesa's software and Present paths end a frame with.
COUNTER = r"""
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdlib.h>
#include <sys/mman.h>
static unsigned *counters;
__attribute__((constructor)) static void start(void) {
    const char *path = getenv("MEASURE_FRAMES");
    int file = path ? open(path, O_RDWR) : -1;
    if (file >= 0) counters = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, file, 0);
    unsetenv("LD_PRELOAD");
}
#define HOOK(index, name, library) \
    unsigned name(long a, long b, long c, long d, long e, long f, long g, long h, long i, \
                  long j, long k, long l, long m, long n, long o, long p) { \
        static unsigned (*real)(long, long, long, long, long, long, long, long, long, long, \
                                long, long, long, long, long, long); \
        if (!real) real = dlsym(dlopen(library, RTLD_NOW), #name); \
        if (counters && counters != MAP_FAILED) __atomic_add_fetch(&counters[index], 1, 0); \
        return real(a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p); \
    }
HOOK(0, xcb_put_image, "libxcb.so.1")
HOOK(1, xcb_shm_put_image, "libxcb-shm.so.0")
HOOK(2, xcb_present_pixmap, "libxcb-present.so.0")
"""
DRAW_PREFIXES = ("llvmpipe", "WSI", "vk", "lp_")


def threads(pid):
    """{tid: (name, cpu seconds, voluntary wakeups)}"""
    found = {}
    for task in pathlib.Path(f"/proc/{pid}/task").iterdir():
        try:
            stat = (task / "stat").read_text()
            status = (task / "status").read_text()
        except OSError:
            continue
        name = stat[stat.index("(") + 1 : stat.rindex(")")]
        fields = stat[stat.rindex(")") + 2 :].split()
        wakes = next(
            int(line.split()[1])
            for line in status.splitlines()
            if line.startswith("voluntary_ctxt")
        )
        found[int(task.name)] = (name, (int(fields[11]) + int(fields[12])) / TICK, wakes)
    return found


def memory(pid):
    """MB: Rss, Pss, private anonymous (heap), file-backed."""
    values = {}
    for line in pathlib.Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()[1:]:
        key, value = line.split(":")
        values[key] = int(value.split()[0]) / 1024
    return {
        "rss": round(values["Rss"], 1),
        "pss": round(values["Pss"], 1),
        "anon": round(values["Anonymous"], 1),
        "file": round(values["Rss"] - values["Anonymous"], 1),
        "peak": round(
            int(
                next(
                    line
                    for line in pathlib.Path(f"/proc/{pid}/status").read_text().splitlines()
                    if line.startswith("VmHWM")
                ).split()[1]
            )
            / 1024,
            1,
        ),
    }


def preferences(panes, extra, command, theme):
    tab = {"startup_command": command} if command else {}
    if theme:
        tab["theme_id"] = theme
    prefs = {
        "localization": {
            "mode": "manual",
            "manual_locale": "en",
            "first_run_language_confirmed": True,
        },
        "check_for_updates": False,
        "shader_backgrounds_enabled": False,
        "tab_groups": {
            "groups": [
                {
                    "name": "measure",
                    "layout": "grid" if panes > 1 else "single",
                    "visible_panes": panes,
                    "tabs": [tab for _ in range(panes)],
                }
            ],
            "restore_on_launch": True,
            "launch_group": "measure",
        },
    }
    prefs.update(extra)
    return prefs


def build_counter(home):
    """Compile the frame counter into the scratch home; False without `cc`."""
    if not shutil.which("cc"):
        return False
    (home / "counter.c").write_text(COUNTER)
    return not subprocess.run(
        ["cc", "-shared", "-fPIC", "-O1", "-o", home / "counter.so", home / "counter.c", "-ldl"],
        check=False,
    ).returncode


def count(frames):
    return struct.unpack("3I", frames.read_bytes()[:12])


def run(args, panes):
    home = pathlib.Path(tempfile.mkdtemp(prefix="buttonscli-measure-"))
    profile = home / ".buttonscli-native/profiles/default"
    profile.mkdir(parents=True)
    (profile / "native.json").write_text(
        json.dumps(
            {
                "schema_version": 1,
                "revision": 1,
                "preferences": preferences(panes, args.prefs, args.output, args.theme),
            }
        )
    )
    env = {
        "PATH": os.environ["PATH"],
        "HOME": str(home),
        "SHELL": "/bin/bash",
        "LANG": "C.UTF-8",
        "XDG_RUNTIME_DIR": str(home),
        "BUTTONSCLI_NO_UPDATE_CHECK": "1",
        "BUTTONSCLI_NATIVE_DISABLE_REMOTE_CONFIG": "1",
        "BUTTONSCLI_NATIVE_DISABLE_ACCOUNT": "1",
    }
    env.update(item.split("=", 1) for item in args.env)
    frames = home / "frames"
    frames.write_bytes(bytes(4096))
    if build_counter(home):
        env.update(LD_PRELOAD=str(home / "counter.so"), MEASURE_FRAMES=str(frames))
    read, write = os.pipe()
    xvfb = subprocess.Popen(
        ["Xvfb", "-displayfd", str(write), "-screen", "0", "1600x1000x24", "-nolisten", "tcp"],
        pass_fds=[write],
        stderr=subprocess.DEVNULL,
    )
    os.close(write)
    env["DISPLAY"] = ":" + os.read(read, 16).decode().strip()
    app = subprocess.Popen(
        [str(pathlib.Path(args.binary).resolve())],
        env=env,
        cwd=home,
        stdout=subprocess.DEVNULL,
        stderr=(home / "stderr.txt").open("w"),
    )
    try:
        time.sleep(args.settle)
        if app.poll() is not None:
            sys.exit(f"app exited early ({app.returncode}): {(home / 'stderr.txt').read_text()[-2000:]}")
        if args.shot:
            subprocess.run(
                ["import", "-window", "root", f"{args.shot}-{panes}.png"],
                env={**os.environ, "DISPLAY": env["DISPLAY"]},
                check=False,
            )
            time.sleep(2)
        if args.focus:
            subprocess.run(
                ["xdotool", "search", "--name", "^ButtonsCLI$", "windowfocus"],
                env={**os.environ, "DISPLAY": env["DISPLAY"]},
                stdout=subprocess.DEVNULL,
                check=False,
            )
            time.sleep(2)
        if args.hold:
            print(f"pid {app.pid} display {env['DISPLAY']} home {home}", flush=True)
            time.sleep(args.hold)
        before, start, drawn = threads(app.pid), time.time(), count(frames)
        timeline, last = [], drawn
        for _ in range(max(1, round(args.seconds))):
            time.sleep(1)
            now = count(frames)
            timeline.append(max(new - old for new, old in zip(now, last)))
            last = now
        shown = [new - old for new, old in zip(count(frames), drawn)]
        after, elapsed = threads(app.pid), time.time() - start
        cpu = collections.Counter()
        wakes = collections.Counter()
        for tid, (name, seconds, woke) in after.items():
            old = before.get(tid, (name, 0.0, 0))
            cpu[name] += seconds - old[1]
            wakes[name] += woke - old[2]
        drawing = sum(v for k, v in cpu.items() if k.startswith(DRAW_PREFIXES))
        total = sum(cpu.values())
        percent = lambda value: round(100 * value / elapsed, 2)
        return {
            "panes": panes,
            "fps": round(max(shown) / elapsed, 1) if (home / "counter.so").exists() else None,
            "frames_each_second": timeline,
            "cpu": percent(total),
            "cpu_app": percent(total - drawing),
            "cpu_llvmpipe": percent(drawing),
            "wakes_per_s": round(sum(wakes.values()) / elapsed, 1),
            "threads": len(after),
            "memory": memory(app.pid),
            "busiest": [
                f"{name} {percent(seconds)}% {wakes[name] / elapsed:.1f}/s"
                for name, seconds in cpu.most_common(5)
                if seconds or wakes[name]
            ],
        }
    finally:
        app.send_signal(signal.SIGTERM)
        try:
            app.wait(5)
        except subprocess.TimeoutExpired:
            app.kill()
        xvfb.terminate()
        xvfb.wait()
        shutil.rmtree(home, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("binary")
    parser.add_argument("--panes", type=int, nargs="+", default=[1, 4])
    parser.add_argument("--seconds", type=float, default=10)
    parser.add_argument("--settle", type=float, default=8)
    parser.add_argument("--prefs", type=json.loads, default={})
    parser.add_argument("--output", default="", help="command typed into every pane")
    parser.add_argument("--theme", default="", help="theme ID for every pane")
    parser.add_argument("--env", action="append", default=[], metavar="NAME=VALUE")
    parser.add_argument("--focus", action="store_true")
    parser.add_argument("--hold", type=float, default=0, help="extra seconds, printing the PID")
    parser.add_argument("--shot", help="screenshot path prefix (ImageMagick)")
    parser.add_argument("--json", type=pathlib.Path)
    args = parser.parse_args()
    results = []
    for panes in args.panes:
        result = run(args, panes)
        results.append(result)
        print(json.dumps(result), flush=True)
    if args.json:
        args.json.write_text(json.dumps(results, indent=1))


if __name__ == "__main__":
    main()
