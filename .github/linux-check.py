#!/usr/bin/env python3
"""Uses the Linux build the way a player would: finds a made-up Steam game, installs OptiScaler in it and removes it again.

Run by build.yml on a virtual screen. Pictures of every page go to the folder given as the second argument.
"""
import os
import subprocess
import sys
import time
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

app, shots = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
shots.mkdir(parents=True, exist_ok=True)
steam = Path.home() / ".steam/steam"
apps = steam / "steamapps"
game = apps / "common/Demo Game"


def put(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(content if isinstance(content, bytes) else content.encode())


def picture(path, size, colors):
    path.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["convert", "-size", size, f"gradient:{colors}", str(path)], check=True)


def make_game():
    header = bytearray(0x80 + 4096)  # just enough of a 64-bit Windows program
    header[:2], header[0x3C], header[0x80:0x86] = b"MZ", 0x80, b"PE\0\0\x64\x86"
    put(game / "Demo.exe", bytes(header))
    put(game / "nvngx_dlss.dll", "the game's own file")
    put(game / "DXGI.dll", "another mod")  # Windows would take this for dxgi.dll
    put(apps / "compatdata/999999/pfx/drive_c/users/steamuser/Documents/note.txt", "x")
    put(apps / "libraryfolders.vdf", f'"libraryfolders"\n{{\n\t"0"\n\t{{\n\t\t"path"\t\t"{steam}"\n\t}}\n}}\n')
    put(apps / "appmanifest_999999.acf", '"AppState"\n{\n\t"name"\t\t"Demo Game"\n\t"installdir"\t\t"Demo Game"\n}\n')
    picture(steam / "appcache/librarycache/999999/library_600x900.jpg", "600x900", "#ff7a3c-#2a1030")
    picture(steam / "appcache/librarycache/999999/library_hero.jpg", "1920x620", "#2a1030-#ff7a3c")


def parts(node):
    yield node
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child:
            yield from parts(child)


def find(name, wait=20):
    """The part of the window with this name that can be pressed."""
    end = time.time() + wait
    while time.time() < end:
        desktop = Atspi.get_desktop(0)
        for i in range(desktop.get_child_count()):
            try:
                for node in parts(desktop.get_child_at_index(i)):
                    action = node.get_action_iface()
                    if node.get_name() == name and action and action.get_n_actions():
                        return node
            except Exception:  # the window changed while it was read
                pass
        time.sleep(0.5)
    shot("missing")
    sys.exit(f"not found: {name}")


def press(name, wait=20):
    assert find(name, wait).get_action_iface().do_action(0), name
    time.sleep(1.5)


def shot(name):
    subprocess.run(["import", "-window", "root", str(shots / f"{name}.png")], check=True)


def wait_for(what, check, seconds):
    end = time.time() + seconds
    while not check():
        if time.time() > end:
            shot("timeout")
            sys.exit(f"did not happen: {what}")
        time.sleep(0.5)


def files():
    return {p.name: p.read_bytes() for p in game.rglob("*") if p.is_file()}


make_game()
before = files()
started = time.time()
process = subprocess.Popen([str(app)])
find("Demo Game")
print(f"window with the game after {time.time() - started:.1f} s")
time.sleep(2)
shot("1-library")
press("Demo Game")
shot("2-game")
press("Install OptiScaler")
press("Continue")  # there is already a dxgi.dll
find("Copy", 150)
shot("3-launch-option")
installed = files()
assert installed["DXGI.dll"][:2] == b"MZ" and "dxgi.dll" not in installed and "OptiScaler.ini" in installed, sorted(installed)
press("Copy")
copied = subprocess.run(["xclip", "-o", "-selection", "clipboard"], capture_output=True, text=True, timeout=10).stdout
assert copied == "WINEDLLOVERRIDES=dxgi=n,b %command%", copied
press("OptiScaler")
shot("4-optiscaler")
press("DLSS files")
shot("5-files")
press("Crashes and saves")
shot("6-crashes")
press("OptiScaler")
press("Remove")
shot("7-remove")
press("Remove")
wait_for("OptiScaler is removed", lambda: files() == before, 20)
press("This PC")
time.sleep(1)
shot("8-pc")
press("Settings")
shot("9-settings")
memory = dict(line.split(":") for line in Path(f"/proc/{process.pid}/smaps_rollup").read_text().splitlines()[1:])
print("private memory", int(memory["Private_Dirty"].split()[0]) // 1024, "MB")
assert process.poll() is None, "the app stopped by itself"
subprocess.run("xdotool search --onlyvisible --name OptiApp windowclose || true", shell=True)
print("everything worked")
process.terminate()
