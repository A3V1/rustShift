"""Optional Playwright test. Capture a short tour from the real local dashboard."""
import argparse
from pathlib import Path
import subprocess
import tempfile
from playwright.sync_api import sync_playwright
from smoke import service, free_port, ROOT


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("cli", type=Path)
    parser.add_argument("--browser")
    parser.add_argument("--gif", type=Path)
    args = parser.parse_args()
    port = free_port()
    with service([args.cli.resolve(), "demo", "--port", str(port)], port), sync_playwright() as pw, \
            tempfile.TemporaryDirectory(dir=ROOT / "target") as temp:
        browser = pw.chromium.launch(executable_path=args.browser, headless=True)
        page = browser.new_page(viewport={"width": 1280, "height": 840})
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(f"http://127.0.0.1:{port}/")
        page.locator("#failed").filter(has_text="1").wait_for(timeout=10000)
        frames = []

        def frame(seconds):
            if args.gif:
                screenshot = Path(temp) / f"view-{len(frames)}.png"
                page.screenshot(path=screenshot, mask=[page.locator(".workspace-footer")], mask_color="#f2f5fa")
                frames.append((screenshot, seconds))

        frame(2)
        page.locator("#blocked").check()
        assert page.locator("#endpoint-rows tr").count() == 1
        page.locator("a[href='#readiness']").click()
        frame(2)
        page.locator(".group").first.click()
        page.locator("#failure").wait_for()
        page.locator("a[href='#regressions']").click()
        assert "London East" in page.locator("#differences").inner_text()
        frame(3)
        page.locator("#reproduce").click()
        page.get_by_text("The request still differs from the baseline.").wait_for()
        page.locator("#verify").click()
        page.get_by_text("Run #2", exact=True).wait_for()
        page.locator("a[href='#history']").click()
        frame(2)
        page.locator("#history button").last.click()
        page.get_by_text("Saved verification").wait_for()
        with page.expect_download() as download:
            page.locator("#download").click()
        assert "Run #1" in download.value.path().read_text(encoding="utf-8")
        page.set_viewport_size({"width": 390, "height": 844})
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        assert not errors, errors
        browser.close()
        if frames:
            import imageio_ffmpeg
            manifest = Path(temp) / "frames.txt"
            manifest.write_text("".join(f"file '{file.name}'\nduration {seconds}\n" for file, seconds in frames)
                                + f"file '{frames[-1][0].name}'\n")
            subprocess.run([imageio_ffmpeg.get_ffmpeg_exe(), "-loglevel", "error", "-y",
                            "-f", "concat", "-i", manifest, "-filter_complex",
                            "fps=2,scale=960:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse",
                            "-loop", "0", args.gif], check=True)
    print("Browser flow passed.")


if __name__ == "__main__":
    main()
