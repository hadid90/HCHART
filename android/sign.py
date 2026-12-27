"""Fetches the latest build from the android-build branch and signs it for 64-bit phones, or for all with --all.
Run on the computer that has the key, from the repository: python android/sign.py KEY_FOLDER OUT.apk [--all]
KEY_FOLDER holds hchart.keystore and password.txt. Stops if the build is not of the current commit."""
import subprocess, sys, tempfile, zipfile
from pathlib import Path

key, out, full = Path(sys.argv[1]), Path(sys.argv[2]), "--all" in sys.argv[3:]
if out.exists():
    sys.exit(f"{out} is already there")


def git(*a):
    return subprocess.run(["git", *a], check=True, stdout=subprocess.PIPE).stdout


git("fetch", "-q", "--depth=1", "origin", "+refs/heads/android-build:refs/remotes/origin/android-build")
made = git("log", "-1", "--format=%s", "origin/android-build").decode().split()[-1]
head = git("rev-parse", "HEAD").decode().strip()
if made != head:
    sys.exit(f"The build is of {made}, not of {head}")
with tempfile.TemporaryDirectory() as t:
    t = Path(t)
    for f in ("HChart-unsigned.apk", "apksigner.jar"):
        (t / f).write_bytes(git("cat-file", "blob", f"origin/android-build:{f}"))
    # Without --all only one processor type, which keeps the file small enough to send.
    with zipfile.ZipFile(t / "HChart-unsigned.apk") as a, zipfile.ZipFile(t / "small.apk", "w") as b:
        for i in a.infolist():
            if not full and i.filename.startswith("lib/") and "arm64-v8a" not in i.filename:
                continue
            n = zipfile.ZipInfo(i.filename, (1981, 1, 1, 1, 1, 2))
            n.compress_type = i.compress_type
            b.writestr(n, a.read(i))
    tool = ["java", "-jar", str(t / "apksigner.jar")]
    subprocess.run([*tool, "sign", "--ks", str(key / "hchart.keystore"), "--ks-pass", f"file:{key / 'password.txt'}", "--v4-signing-enabled", "false", "--out", str(out), str(t / "small.apk")], check=True, stdin=subprocess.DEVNULL)
    subprocess.run([*tool, "verify", "--verbose", "--print-certs", str(out)], check=True, stdin=subprocess.DEVNULL)
