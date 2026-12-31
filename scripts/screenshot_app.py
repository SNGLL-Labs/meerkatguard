#!/usr/bin/env python3
"""Force MeerkatGuard window to foreground (AttachThreadInput trick) and capture it."""
import ctypes, pathlib, sys, time
from ctypes import wintypes

try:
    ctypes.WinDLL("shcore", use_last_error=True).SetProcessDpiAwareness(2)  # per-monitor DPI aware
except Exception:
    pass
user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
found = []
ENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

def cb(hwnd, lparam):
    if not user32.IsWindowVisible(hwnd):
        return True
    buf = ctypes.create_unicode_buffer(512)
    user32.GetWindowTextW(hwnd, buf, 512)
    if buf.value == "MeerkatGuard":
        rect = wintypes.RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(rect))
        if rect.right - rect.left > 400:  # main window, not a child/tooltip
            found.append(hwnd)
    return True

for _ in range(20):
    found.clear()
    user32.EnumWindows(ENUMPROC(cb), 0)
    if found:
        break
    time.sleep(0.5)
if not found:
    sys.exit("MeerkatGuard main window not found")
hwnd = found[0]

# Foreground-stealing workaround: attach our input queue to the current
# foreground window's thread and to the target window's thread.
user32.AllowSetForegroundWindow(0xFFFFFFFF)
fg = user32.GetForegroundWindow()
fg_thread = user32.GetWindowThreadProcessId(fg, None) if fg else 0
my_thread = kernel32.GetCurrentThreadId()
target_thread = user32.GetWindowThreadProcessId(hwnd, None)
attached_fg = attached_tg = False
if fg_thread and fg_thread != my_thread:
    attached_fg = bool(user32.AttachThreadInput(my_thread, fg_thread, True))
if target_thread and target_thread != my_thread:
    attached_tg = bool(user32.AttachThreadInput(my_thread, target_thread, True))
user32.ShowWindow(hwnd, 9)  # SW_RESTORE
user32.BringWindowToTop(hwnd)
ok = user32.SetForegroundWindow(hwnd)
print(f"SetForegroundWindow: {bool(ok)} (attached fg={attached_fg} target={attached_tg})")
time.sleep(1.2)
if attached_fg:
    user32.AttachThreadInput(my_thread, fg_thread, False)
if attached_tg:
    user32.AttachThreadInput(my_thread, target_thread, False)

rect = wintypes.RECT()
user32.GetWindowRect(hwnd, ctypes.byref(rect))
bbox = (rect.left, rect.top, rect.right, rect.bottom)
print(f"bbox={bbox} foreground={user32.GetForegroundWindow() == hwnd}")

from PIL import ImageGrab
out = pathlib.Path.home() / "AppData" / "Local" / "Temp" / "kilo" / "meerkatguard-window.png"
out.parent.mkdir(parents=True, exist_ok=True)
ImageGrab.grab(bbox=bbox).save(out)
print(f"saved {out}")
