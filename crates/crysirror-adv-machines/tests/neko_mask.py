# SPDX-License-Identifier: MPL-2.0
"""Exercise NekoSDK 2007 BMP/ALP sprites and BeginSand via headless play."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from PIL import Image

from replay import words


def node(key, op, name="", args=()):
    header = words(key, 0, 0, op) + words(*args).ljust(128, b"\0") + words(key + 1) + bytes(64)
    strings = [b"", name.encode("cp932")] + [b""] * 31
    return header + b"".join(words(len(s) + 1) + s + b"\0" for s in strings)


def capture(player, root, commands, images, *, wipe=False):
    game = root / "game"
    (game / "script").mkdir(parents=True, exist_ok=True)
    (game / "parts").mkdir(exist_ok=True)
    Image.new("RGB", (800, 600), "blue").save(game / "base.bmp")
    for stem, image, mask in images:
        image.save(game / "parts" / f"{stem}.bmp")
        if mask is not None:
            assert len(mask) == image.width * image.height
            (game / "parts" / f"{stem}.alp").write_bytes(mask)
    # Hold the completed picture without text, skip input or a title overlay.
    if wipe:
        mask = Image.new("RGB", (800, 600))
        mask.paste("white", (400, 0, 800, 600))
        mask.save(game / "split.bmp")
        ops = [(10, "base.bmp"), (6,), *commands, (9, "split.bmp", (2, 2400)), (2, "", (60000,))]
    else:
        ops = [(10, "base.bmp"), *commands, (9,), (2, "", (60000,))]
    script = b"NEKOSDK_ADVSCRIPT2\0" + words(len(ops))
    script += b"".join(node(i, *op) for i, op in enumerate(ops, 1))
    (game / "script/test.bin").write_bytes(script)
    png = root / "frame.png"
    with tempfile.TemporaryDirectory(dir=root) as qa:
        result = subprocess.run(
            [player.resolve(), "play", game, "--headless", "--no-audio",
             "--frames", "65", "--data-dir", qa, "--capture", png],
            env={**os.environ, "CRYSIRROR_OFFSCREEN_PACING_MS": "2"},
            capture_output=True, timeout=60)
    (root / "play.log").write_bytes(result.stderr + result.stdout)
    assert result.returncode == 0, result.stderr[-1200:]
    report = json.loads(result.stdout.splitlines()[-1])
    assert not report["window_created"] and not report["audio_emitted"]
    session = report["runtime"]["sessions"][0]
    state = session["native"]
    assert session["engine"] == "nekosdk", session
    if wipe:
        phase = state["neko_transition"]
        assert phase["selector"] == 2 and 0 < phase["step_of_1024"] < 1023, phase
        with Image.open(png) as frame:
            return frame.convert("RGB")
    assert state["ops"] == len(ops), session
    assert state["pc"] == len(ops) + 1 and not state["halted"], state
    with Image.open(png) as frame:
        assert frame.size == (800, 600), frame.size
        return frame.convert("RGB")


def test_sprites(player, root):
    # The BMP has padded bottom-up rows. The ALP has tightly packed top-down
    # rows. Black is a real colour, including on a plate with no ALP.
    plate = Image.new("RGB", (93, 60), "black")
    mask = b"".join(bytes([a]) * (93 * 20) for a in (0, 128, 255))
    # Use an independent opacity command for the middle band's reference so
    # the test compares the same host blend space on every backend.
    half = (0, 0, 0, 302) + (0,) * 11 + (128, 0, 0, 0, 1)
    image = capture(player, root / "sprites", [
        (15, r"parts\masked.bmp", (0, 40, 60, 300)),
        (15, r"parts\plain.bmp", (0, 160, 60, 301)),
        (15, r"parts\plain.bmp", (0, 280, 60, 302)),
        (18, "", half),
    ], [("masked", plate, mask), ("plain", plate, None)])
    top, mid, bottom = [image.getpixel((80, y)) for y in (70, 90, 110)]
    plain = image.getpixel((200, 90))
    control = image.getpixel((320, 90))
    assert top == (0, 0, 255) and bottom == plain == (0, 0, 0), (top, bottom, plain)
    assert mid[:2] == (0, 0) and 0 < mid[2] < 255, mid
    assert max(abs(a - b) for a, b in zip(mid, control)) <= 2, (mid, control)
    assert image.getpixel((134, 90)) == top, "sprite exceeded its BMP bounds"
    print("NekoSDK ALP bands, plain BMP and opacity control", top, mid, bottom, plain, control)


def test_masked_wipe(player, root):
    # A loose ALP has a companion file. The host must receive a frozen
    # decoded image, never treat the ALP as a self-contained bitmap.
    image = capture(player, root / "wipe", [(15, "parts/plate.bmp", (0, 0, 0, 9999))],
                    [("plate", Image.new("RGB", (800, 600), "red"), bytes([128]) * 480000)],
                    wipe=True)
    sides = sorted(image.getpixel((x, 100)) for x in (100, 600))
    assert sides[0] == (0, 0, 255), sides
    r, g, b = sides[1]
    assert 0 < r < 255 and g == 0 and 0 < b < 255 and abs(r - b) <= 3, sides
    print("NekoSDK loose ALP captured by a mask transition", sides)


def test_particle_wipe(player, root):
    # Each script emits one stationary particle per list slot. Reuse the
    # slots after an explicit frame so both old and new meshes exist at once.
    commands = []
    images = []
    for name, color in (("old", "red"), ("next", "lime")):
        images.append((name, Image.new("RGB", (80, 80), color), bytes([255]) * 6400))
        if name == "next":
            commands.extend([(6,), (96, "", (320,)), (96, "", (321,))])
        for slot, x in ((320, 320), (321, 960)):
            commands.append((95, f"parts/{name}.bmp", (slot, 0, 0, 34, x, 320)))
    image = capture(player, root / "particle-wipe", commands, images, wipe=True)
    colors = sorted(image.getpixel((x, 200)) for x in (200, 600))
    assert colors == [(0, 255, 0), (255, 0, 0)], colors
    assert image.getpixel((400, 350)) == (0, 0, 255)
    print("NekoSDK staged particle replacement under a split mask passed", colors)


def profile_data(base):
    # The adapter reads four companion-slot constants from a PE data
    # section. This header has no entry point or executable section.
    data = bytearray(1024)
    data[:2] = b"MZ"
    data[60:64] = words(128)
    data[128:136] = b"PE\0\0\x4c\x01\x01\0"
    data[148] = 224
    data[152:154] = b"\x0b\x01"
    data[180:184] = words(0x400000)
    data[208:216] = words(8192, 512)
    data[376:381] = b".text"
    data[384:400] = words(512, 4096, 512, 512)
    for i in range(4):
        off = 512 + i * 24
        data[off:off+24] = (b"\x6a\0\x68" + words(9999 - i) + b"\xe8" + words(12) +
                            b"\x8b\x46\x08\x6a\0\x6a" + bytes([base + i, 0xe8]) + words(0))
    return data


def test_cg_retry(player, root):
    for primary in (True, False):
        directory = root / f"cg-{primary}"
        game = directory / "game"
        (game / "cg2").mkdir(parents=True, exist_ok=True)
        (game / "profile.exe").write_bytes(profile_data(111))
        Image.new("RGB", (64,64), "lime").save(game / "cg2/test.bmp")
        if primary:
            (game / "cg").mkdir(exist_ok=True)
            Image.new("RGB", (64,64), "red").save(game / "cg/test.bmp")
        image = capture(player, directory, [(11, "cg/test.bmp")], [])
        assert image.getpixel((32,32)) == ((255,0,0) if primary else (0,255,0))
    print("NekoSDK 2017 CG primary and alternate paths passed")


def test_frame_rekey(player, root):
    directory = root / "frame-rekey"
    game = directory / "game"
    game.mkdir(parents=True, exist_ok=True)
    (game / "profile.exe").write_bytes(profile_data(111))
    image = capture(player, directory, [
        (15, "parts/red.bmp", (0, 20, 50, 300)),
        (15, "parts/green.bmp", (0, 140, 50, 301)),
        (19, "change_sprite,301,1,none,none\nrandom_x,4,70,71", (300,)),
    ], [("red", Image.new("RGB", (32, 32), "red"), None),
        ("green", Image.new("RGB", (32, 32), "lime"), None)])
    assert image.getpixel((25, 55)) == (0, 0, 255)
    assert image.getpixel((75, 55)) == (255, 0, 0)
    assert image.getpixel((145, 55)) == (0, 0, 255)
    print("NekoSDK 2017 frame rekey and subsequent random_x passed")


def test_sheets(player, root):
    # A long negative stride keeps the second cell in flight. Blue is
    # the background, so it shows through only in the older two-fade mode.
    strip = Image.new("RGB", (193, 64), "red")
    strip.paste((0, 255, 0), (64, 0, 128, 64))
    strip.paste((255, 255, 255), (128, 0, 193, 64))
    for profile in (101, 111):
        directory = root / f"sheet-{profile}"
        game = directory / "game"
        game.mkdir(parents=True, exist_ok=True)
        (game / "profile.exe").write_bytes(profile_data(profile))
        commands = [(16, "parts/strip.bmp", (0, 40, y, 300 + i, 0, 0, 0, 3, (-92) & 0xffffffff, i))
                    for i, y in enumerate((20, 100))]
        image = capture(player, directory, commands, [("strip", strip, None)])
        held = image.getpixel((72, 52))
        mixed = image.getpixel((72, 132))
        print("NekoSDK sheet", profile, held, mixed)
        assert held == (0, 255, 0), held
        r, g, b = mixed
        assert r > 5 and g > 5 and (b > 5 if profile == 101 else b < 3), mixed
        assert image.getpixel((105, 132)) == (0, 0, 255)


def test_aura(player, root):
    black = Image.new("RGB", (128, 80))
    for profile, mode in [(101, 0), (111, 2)]:
        directory = root / f"aura-{profile}"
        game = directory / "game"
        for name in ("parts", "cfg"):
            (game / name).mkdir(parents=True, exist_ok=True)
        (game / "profile.exe").write_bytes(profile_data(profile))
        (game / "cfg/init.ini").write_bytes(b"FPS 30\n")
        (game / "parts/heat.txt").write_bytes(b"header\n#aura_pos\n50,16,112\n##\n")
        scene = [(15, "parts/back.bmp", (0, 60, 70, 299)),
                 (88, "parts/heat.bmp", (0, 60, 70, 300, 1, 1, 100, mode))]
        # 5A9508, 5A950F, 5A9523 draw heat, body, then outline.
        # Leave a solid vertical stripe on the body over the hot band.
        mask = (bytes(56) + bytes([255])*16 + bytes(56))*80
        image = capture(player, directory, scene, [
            ("back", black, None), ("heat", black, mask), ("heat_ol", black, bytes(128*80))])
        assert image.crop((116, 70, 132, 118)).getbbox() is None
        # Only the area defined in the optional text file should glow.
        assert image.getpixel((68, 80)) == (0, 0, 0)
        band = image.crop((76, 70, 172, 118))
        r, g, b = [hi for _, hi in band.getextrema()]
        assert g > 32 and ((r > 32 and b == 0) if mode == 0 else (r == 0 and b > 32)), (r,g,b)
        assert image.crop((76, 118, 172, 150)).getbbox() is None
        print("NekoSDK aura", profile, "peak RGB", (r,g,b))


def test_aura_wipe(player, root):
    # Exercise both directions. A staged deletion must retain the four
    # outgoing additive passes for just the visible side of the wipe.
    black = Image.new("RGB", (128, 80))
    for remove in (False, True):
        directory = root / f"aura-wipe-{remove}"
        game = directory / "game"
        for name in ("parts", "cfg"):
            (game / name).mkdir(parents=True, exist_ok=True)
        (game / "profile.exe").write_bytes(profile_data(111))
        (game / "cfg/init.ini").write_bytes(b"FPS 60\n")
        (game / "parts/heat.txt").write_bytes(b"header\n#aura_pos\n50,16,112\n##\n")
        commands = [(88, "parts/heat.bmp", (0, x, 70, slot, 1, 1, 100, 2))
                    for x, slot in [(60, 300), (460, 301)]]
        if remove:
            commands.extend([(6,), (96, "", (300,)), (96, "", (301,))])
        image = capture(player, directory, commands, [
            ("heat", black, bytes(128 * 80)), ("heat_ol", black, bytes(128 * 80))], wipe=True)
        peaks = [image.crop((x, 70, x + 96, 118)).getextrema()[1][1] for x in (76, 476)]
        assert peaks[int(remove)] > 32 and peaks[1 - int(remove)] == 0, peaks
        print("NekoSDK aura wipe, removed", remove, "green peaks", peaks)


def test_entries(player, root):
    # 2017 command 120 moves a loaded image to another slot, optionally
    # through the image entry factory. Check the axis of the *rendered*
    # displacement against the same scene with an immediate transfer.
    plate = Image.new("RGB", (256, 256))
    plate.putdata([(x, y, 32) for y in range(256) for x in range(256)])
    for selector in (0, 42, 43):
        directory = root / f"entry-{selector}"
        cfg = directory / "game/cfg"
        cfg.mkdir(parents=True, exist_ok=True)
        (cfg / "init.ini").write_bytes(b"FPS 30\n")
        commands = [(92, "parts/ramp.bmp", (0, 40, 20, 300, 0)),
                    (120, "", (300, 301, 0, 0, 1, selector, 4000))]
        image = capture(player, directory, commands, [("ramp", plate, None)])
        sample = image.crop((80, 60, 240, 220))
        if selector == 0:
            reference = list(sample.getdata())
            assert sample.getpixel((64, 64)) == (104, 104, 32)
            continue
        changes = [sum(abs(p[i] - q[i]) > 3 for p, q in zip(reference, sample.getdata()))
                   for i in range(3)]
        axis = selector - 42
        assert changes[axis] > 5000 and changes[1-axis] < 50 and changes[2] == 0, changes
        print("NekoSDK entry", selector, "changed pixels per channel", changes)


def test_sand(player, root):
    grain = Image.new("RGB", (64, 64), (0, 255, 0))
    for alpha in (0, 32):
        masks = [(f"0_000_{i:03}", grain, bytes([alpha]) * 4096) for i in range(3)]
        image = capture(player, root / f"sand-{alpha}", [(82, "", (0, 200, 50, 0))], masks)
        # Test coverage instead of relying on one particle's exact position.
        # Transparent grains leave the blue plane intact. Weak grains must
        # contribute green while retaining blue, even where grains overlap.
        colors = image.getcolors(image.width * image.height)
        if alpha == 0:
            assert colors == [(800 * 600, (0, 0, 255))], colors[:10]
        else:
            mixed = sum(n for n, (r, g, b) in colors if r == 0 and 0 < g < 255 and b > 0)
            assert mixed > 100 and not any(g == 255 for _, (_, g, _) in colors), (mixed, colors[:10])
            print("NekoSDK transparent and translucent sand passed, mixed pixels", mixed)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("player", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    directory = args.output.resolve() / "neko-mask"
    test_cg_retry(args.player, directory)
    test_frame_rekey(args.player, directory)
    test_sheets(args.player, directory)
    test_sprites(args.player, directory)
    test_entries(args.player, directory)
    test_aura(args.player, directory)
    test_aura_wipe(args.player, directory)
    test_sand(args.player, directory)
    test_masked_wipe(args.player, directory)
    test_particle_wipe(args.player, directory)
