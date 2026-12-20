"""Bundle a native or cross-built executable and preserve Unix execute permissions."""
import argparse
import hashlib
import io
from pathlib import Path
import platform
import re
import tarfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def bundled_guide():
    # Repository links lead outside an extracted archive. Keep the source paths as text.
    guide = (ROOT / "docs/migration-tools.md").read_text(encoding="utf-8")
    guide = re.sub(r"\[([^\]]+)\]\(\.\./([^)]+)\)", r"\1 (repository file `\2`)", guide)
    return guide.encode("utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--os", choices=["windows", "macos", "linux"],
                        default={"Darwin": "macos"}.get(platform.system(), platform.system().lower()))
    parser.add_argument("--arch", choices=["arm64", "x64"],
                        default="arm64" if platform.machine().lower() in ("arm64", "aarch64") else "x64")
    args = parser.parse_args()
    windows = args.os == "windows"
    name = "rustshift.exe" if windows else "rustshift"
    binary = args.binary or ROOT / "target" / "release" / name
    with binary.open("rb") as handle:
        header = handle.read(64)
        if windows:
            assert header.startswith(b"MZ")
            handle.seek(int.from_bytes(header[60:64], "little"))
            assert handle.read(4) == b"PE\0\0"
            assert int.from_bytes(handle.read(2), "little") == (0xaa64 if args.arch == "arm64" else 0x8664)
    if args.os == "linux":
        assert header.startswith(b"\x7fELF")
        assert int.from_bytes(header[18:20], "little") == (183 if args.arch == "arm64" else 62)
    elif args.os == "macos":
        assert header.startswith(b"\xcf\xfa\xed\xfe")
        assert int.from_bytes(header[4:8], "little") == (0x100000c if args.arch == "arm64" else 0x1000007)
    folder = ROOT / "target" / "packages"
    folder.mkdir(parents=True, exist_ok=True)
    output = folder / (f"rustshift-{args.os}-{args.arch}" + (".zip" if windows else ".tar.gz"))
    files = {name: binary, "LICENSE": ROOT / "LICENSE"}
    guide = bundled_guide()
    if windows:
        with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            for dest, src in files.items():
                archive.write(src, dest)
            archive.writestr("migration-tools.md", guide)
        with zipfile.ZipFile(output) as archive:
            assert archive.testzip() is None and archive.read(name) == binary.read_bytes()
            assert archive.read("migration-tools.md") == guide
    else:
        with tarfile.open(output, "w:gz") as archive:
            for dest, src in files.items():
                info = archive.gettarinfo(str(src), arcname=dest)
                info.mode = 0o755 if dest == name else 0o644
                info.uid = info.gid = 0
                info.uname = info.gname = ""
                with src.open("rb") as handle:
                    archive.addfile(info, handle)
            info = tarfile.TarInfo("migration-tools.md")
            info.size = len(guide)
            archive.addfile(info, io.BytesIO(guide))
        with tarfile.open(output) as archive:
            assert archive.getmember(name).mode == 0o755
            assert archive.extractfile(name).read() == binary.read_bytes()
            assert archive.extractfile("migration-tools.md").read() == guide
    with output.open("rb") as handle:
        digest = hashlib.file_digest(handle, "sha256").hexdigest()
    output.with_name(output.name + ".sha256").write_text(f"{digest}  {output.name}\n", encoding="ascii")
    print(output, digest)


if __name__ == "__main__":
    main()
