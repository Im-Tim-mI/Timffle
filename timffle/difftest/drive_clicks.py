#!/usr/bin/env python3
"""Click stage points of a difftest SWF in real Flash 32 (Wine) or, with RUFFLE_BIN, in that desktop player.

usage: drive_clicks.py <test> <display-number> <stage_w> <stage_h> <start_delay_s> x,y ...
  x,y are stage pixels. Each click: move 3 px up-left of the point, move onto it, press, release.
  The SWF window is found on a private Xvfb; the stage is assumed to sit at the bottom of the window,
  centred horizontally (Flash projector under Wine: menu bar above; desktop player: no frame).
Env: FLASH_EXE, WINE_DIR, WINEPREFIX, DIFFTEST (difftest dir), DIFFTEST_HTTP_PORT (default 18765), RUFFLE_BIN.
Example (btn_nohit, expected-interactive/btn_nohit.txt):
  drive_clicks.py btn_nohit 91 960 300 12 80,150 240,150 400,150 560,150 720,150 880,150 400,200
"""
import ctypes, os, re, subprocess, sys, time
D = os.environ["DIFFTEST"]
test, dnum = sys.argv[1], sys.argv[2]
sw, sh, start_delay = int(sys.argv[3]), int(sys.argv[4]), float(sys.argv[5])
pts = [tuple(int(v) for v in s.split(",")) for s in sys.argv[6:]]
port = os.environ.get("DIFFTEST_HTTP_PORT", "18765")
runner = "ruffle" if os.environ.get("RUFFLE_BIN") else "flash"
res = os.path.join(D, "results", runner, test + ".txt")
if os.path.exists(res): os.remove(res)
os.makedirs(os.path.join(D, "logs", runner), exist_ok=True)
xvfb = subprocess.Popen(["Xvfb", ":" + dnum, "-screen", "0", "1280x800x24"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(1.5)
env = dict(os.environ); env.update(DISPLAY=":" + dnum, WINEDLLOVERRIDES="mscoree,mshtml=", WINEDEBUG="-all")
url = "http://127.0.0.1:%s/t/%s/%s.swf" % (port, runner, test)
logf = open(os.path.join(D, "logs", runner, test + ".log"), "wb")
if runner == "ruffle":
    cmd = ["dbus-run-session", "--", env["RUFFLE_BIN"], "--no-gui", "--width", str(sw), "--height", str(sh), url]
else:
    wine = os.path.join(env["WINE_DIR"], "wine") if env.get("WINE_DIR") else "wine"
    cmd = [wine, env["FLASH_EXE"], url]
p = subprocess.Popen(cmd, env=env, stdout=logf, stderr=subprocess.STDOUT, start_new_session=True)
x11 = ctypes.CDLL("libX11.so.6"); xt = ctypes.CDLL("libXtst.so.6")
x11.XOpenDisplay.restype = ctypes.c_void_p; x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
xt.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong]
xt.XTestFakeButtonEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
def find_window():
    out = subprocess.run(["xwininfo", "-display", ":" + dnum, "-root", "-children"], capture_output=True, text=True).stdout
    best = None
    for m in re.finditer(r"(0x[0-9a-f]+) .*?(\d+)x(\d+)\+(-?\d+)\+(-?\d+)", out):
        w, h, x, y = (int(m.group(i)) for i in range(2, 6))
        if w < 100 or h < 100: continue
        if "IsViewable" not in subprocess.run(["xwininfo", "-display", ":" + dnum, "-id", m.group(1)], capture_output=True, text=True).stdout: continue
        if best is None or w * h > best[0] * best[1]: best = (w, h, x, y)
    return best
time.sleep(start_delay)
d = x11.XOpenDisplay((":" + dnum).encode())
win = find_window(); print("window", win, flush=True)
if win:
    w, h, ox, oy = win
    b = (w - sw) // 2
    x0, y0 = ox + b, oy + h - sh - b
    print("stage origin", x0, y0, flush=True)
    for (x, y) in pts:
        xt.XTestFakeMotionEvent(d, -1, x0 + x - 3, y0 + y - 3, 0); x11.XSync(d, 0); time.sleep(0.3)
        xt.XTestFakeMotionEvent(d, -1, x0 + x, y0 + y, 0); x11.XSync(d, 0); time.sleep(0.4)
        xt.XTestFakeButtonEvent(d, 1, 1, 0); x11.XSync(d, 0); time.sleep(0.08)
        xt.XTestFakeButtonEvent(d, 1, 0, 0); x11.XSync(d, 0); time.sleep(0.6)
        print("clicked", x, y, flush=True)
t0 = time.time()
while time.time() - t0 < 75:
    if os.path.exists(res) and os.path.getsize(res) > 0: break
    if p.poll() is not None: break
    time.sleep(0.5)
time.sleep(1)
try: os.killpg(p.pid, 9)
except Exception: pass
xvfb.kill()
print(open(res).read() if os.path.exists(res) else "NO RESULT")
