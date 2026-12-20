"""Run against a disposable, freshly booted emulator without the debug app."""
import argparse
import hashlib
import http.server
import json
import pathlib
import ssl
import subprocess
import tempfile
import threading
import time
import xml.etree.ElementTree as ET

parser = argparse.ArgumentParser()
parser.add_argument("--lan-only", action="store_true", help="Exercise Share routing without local yt-dlp")
for option in ("adb", "apk", "serial", "openssl"):
    parser.add_argument("--" + option, required=True)
args = parser.parse_args()
pkg = "io.github.vivegass.vgd.debug"
base = "io.github.vivegass.vgd"
if not args.serial.startswith("emulator-"):
    raise SystemExit("Use a disposable emulator")


def run(*cmd, timeout=60):
    return subprocess.check_output(cmd, timeout=timeout).decode("utf-8").strip()


def adb(*cmd, **kw):
    return run(args.adb, "-s", args.serial, *cmd, **kw)


def shell(*cmd):
    return adb("shell", *cmd)


def screen():
    shell("uiautomator", "dump", "/data/local/tmp/vgd-review.xml")
    root = ET.fromstring(shell("cat", "/data/local/tmp/vgd-review.xml"))
    return [n.get("text") for n in root.iter("node") if n.get("text")]


def launch(activity, *intent):
    result = shell("am", "start", "-W", "-n", f"{pkg}/{base}.{activity}", *intent)
    if "Status: ok" not in result:
        raise RuntimeError(result)


def share(url):
    launch("ShareActivity", "-a", "android.intent.action.SEND", "-t", "text/plain",
           "--es", "android.intent.extra.TEXT", url)


def streams(path):
    return run("ffmpeg", "-v", "error", "-xerror", "-i", path, "-map", "0",
               "-f", "streamhash", "-hash", "sha256", "-")


def wait_for(predicate, seconds, reason):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(1)
    raise RuntimeError(reason)


posts, gets = [], []


class Fixture(http.server.BaseHTTPRequestHandler):
    def reply(self, body, mime):
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        gets.append(self.path)
        if self.path != "/vgd-review.mp4":
            self.send_error(404)
            return
        self.reply(source.read_bytes(), "video/mp4")

    def do_POST(self):
        if self.path != "/lan/add" or self.headers.get("Authorization") != "Bearer review-token":
            self.send_error(403)
            return
        url = json.loads(self.rfile.read(int(self.headers["Content-Length"])))["url"]
        posts.append(url)
        self.reply(json.dumps({"ok": True, "added": int(not url.endswith("/zero.mp4"))}).encode(),
                   "application/json")


def local_download(url):
    share(url + "/vgd-review.mp4")
    remote = wait_for(lambda: shell("find /sdcard/Download -name vgd-review.mp4"),
                      420, "Android download timeout")
    dest = tmp / "result.mp4"
    adb("pull", remote, str(dest))
    expected = streams(source)
    if not expected or streams(dest) != expected or "/vgd-review.mp4" not in gets:
        raise RuntimeError("Downloaded streams differ")
    print("PASS Android: MP4 video and audio", flush=True)


def exercise():
    shell("appops", "set", pkg, "MANAGE_EXTERNAL_STORAGE", "allow")
    launch("MainActivity")
    wait_for(lambda: shell("run-as", pkg, "test -s files/vgd/settings.json && echo ready || true"),
             180, "Settings have not been initialized")
    url = f"http://10.0.2.2:{media.server_port}"
    if not args.lan_only:
        local_download(url)
    shell("am", "force-stop", pkg)
    settings = json.loads(shell("run-as", pkg, "cat", "files/vgd/settings.json"))
    pin = hashlib.sha256(ssl.PEM_cert_to_DER_cert(cert.read_text())).hexdigest()
    settings.update(lan_pc_url=f"https://10.0.2.2:{lan.server_port}",
                    lan_paired_token="review-token", lan_cert_pin=pin)
    file = tmp / "settings.json"
    file.write_text(json.dumps(settings), encoding="utf-8")
    adb("push", str(file), "/data/local/tmp/vgd-review.json")
    shell("run-as", pkg, "cp", "/data/local/tmp/vgd-review.json", "files/vgd/settings.json")
    launch("MainActivity")
    wait_for(lambda: "To PC" in screen(), 120, "Pair not loaded (requires English emulator)")
    for action in ("ok", "zero"):
        link = f"{url}/{action}.mp4"
        share(link)
        wait_for(lambda: link in posts, 20, f"No {action} POST")
        texts = screen()
        if ("Download on phone" in texts) != (action == "zero"):
            raise RuntimeError(f"Unexpected result: {texts}")
        if action == "zero":
            shell("input", "keyevent", "BACK")
        print(f"PASS warm /lan/add: {action}", flush=True)
    shell("am", "force-stop", pkg)
    share(url + "/cold.mp4")
    wait_for(lambda: url + "/cold.mp4" in posts or "/cold.mp4" in gets, 180,
             "Neither local download nor LAN delivery")
    if posts != [url + f"/{name}.mp4" for name in ("ok", "zero", "cold")] or any(
            path != "/vgd-review.mp4" for path in gets):
        raise RuntimeError(f"Unexpected delivery: LAN={posts}, local={gets}")
    print("PASS cold /lan/add")
    shell("am", "force-stop", pkg)
    share("https://open.spotify.com/track/1")
    wait_for(lambda: {"Download music", "To PC"}.issubset(screen()), 120,
             "Missing paired PC in cold music chooser")
    if len(posts) != 3 or any(path != "/vgd-review.mp4" for path in gets):
        raise RuntimeError("Unexpected delivery before music selection")
    print("PASS cold music chooser")

    # Corrupt only the disposable profile; neither file may yield an unpaired default.
    shell("am", "force-stop", pkg)
    file.write_text("{", encoding="utf-8")
    adb("push", str(file), "/data/local/tmp/vgd-review.json")
    for name in ("settings.json", "settings.bak"):
        shell("run-as", pkg, "cp", "/data/local/tmp/vgd-review.json", "files/vgd/" + name)
    share(url + "/invalid-settings.mp4")
    wait_for(lambda: "Download on phone" in screen(), 120,
             "Settings error did not require a local download decision")
    if len(posts) != 3 or any(path != "/vgd-review.mp4" for path in gets):
        raise RuntimeError("Unexpected delivery after settings error")
    print("PASS unreadable settings require confirmation")


if shell("getprop", "ro.kernel.qemu") != "1" or shell("pm", "list", "packages", pkg):
    raise SystemExit("Requires an emulator without the debug package")
wait_for(lambda: shell("test -d /sdcard/Android && echo ready || true"), 90,
         "Emulated storage is not mounted")
shell("mkdir", "-p", "/sdcard/Download")
if shell("find /sdcard/Download -name vgd-review.mp4"):
    raise SystemExit("Use a fresh emulator")
with tempfile.TemporaryDirectory() as work:
    tmp = pathlib.Path(work)
    source, cert, key = tmp / "source.mp4", tmp / "cert.pem", tmp / "key.pem"
    run("ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=480x270:rate=25",
        "-f", "lavfi", "-i", "sine=frequency=523", "-t", "8", "-c:v", "libx264",
        "-c:a", "aac", "-movflags", "+faststart", source)
    run(args.openssl, "req", "-quiet", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
        "-subj", "/CN=VGDReview", "-keyout", key, "-out", cert)
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(cert, key)
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as media, \
            http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as lan:
        lan.socket = ctx.wrap_socket(lan.socket, server_side=True)
        for server in (media, lan):
            threading.Thread(target=server.serve_forever, daemon=True).start()
        if "Success" not in adb("install", "-g", args.apk, timeout=180):
            raise RuntimeError("APK installation failed")
        try:
            exercise()
        except Exception:
            print("Delivery trace:", posts, gets, flush=True)
            print("Screen:", ascii(screen()), flush=True)
            print(ascii(adb("logcat", "-d", "-t", "1000", "AndroidRuntime:E", "*:S")[-2500:]))
            raise
        finally:
            shell("am", "force-stop", pkg)
            media.shutdown()
            lan.shutdown()
