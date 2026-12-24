"""Optional Playwright test. Capture a short tour from the real local dashboard."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile
from playwright.sync_api import sync_playwright
from smoke import service, free_port, ROOT


def check_builder(page, temp, cli):
    # Use a separate workspace so an accidental save cannot affect the demo.
    port = free_port()
    config = Path(temp) / "rustshift.json"
    config.write_text("{}", encoding="utf-8")
    with service([cli.resolve(), "--config", config, "ui", "--port", str(port)], port):
        page.goto(f"http://127.0.0.1:{port}/")
        page.set_default_timeout(8000)
        page.click("#open-spec")
        spec = Path(temp) / "api.yaml"
        spec.write_text('openapi: 3.0.3\npaths:\n  /items/{id}:\n    get: {}\n')
        page.set_input_files("#import-document", spec)
        page.locator("#operation").wait_for()
        page.click("#draft-form button")
        page.get_by_text("replace any", exact=False).wait_for()
        page.fill("#draft-path", "/items/42")
        page.click("#draft-form button")
        assert page.input_value("#draft-path") == "/items/{id}"
        page.click('[data-mode="manual"]')
        page.select_option("#draft-method", "POST")
        page.fill("#draft-path", "/items/search")
        page.click("#draft-form summary")
        page.fill("#draft-headers", '{"content-type":"application/json"}')
        page.fill("#draft-body", '{"name":"Lamp"}')
        page.click("#draft-form button")
        page.click('[data-mode="collection"]')
        collection = Path(temp) / "postman.json"
        collection.write_text(json.dumps({"item": [{"request": {
            "method": "GET", "url": "https://example.org/items?q=1",
            "header": [{"key": "Authorization", "value": "secret"}]
        }}]}))
        page.set_input_files("#import-document", collection)
        page.locator("#draft-count").filter(has_text="3 requests").wait_for()
        assert "secret" not in page.input_value("#draft")
        saved = Path(temp) / "corpus.jsonl"
        assert not saved.exists()
        page.click("#save-list")
        page.locator("#corpus-name").filter(has_text="3 cases").wait_for()
        rows = [json.loads(line) for line in saved.read_text().splitlines()]
        assert [row["path"] for row in rows] == ["/items/42", "/items/search", "/items?q=1"]
        assert rows[1]["method"] == "POST" and rows[1]["body"] == '{"name":"Lamp"}'
        assert rows[1]["headers"]["content-type"] == "application/json"
        page.click("#open-collection")
        page.set_input_files("#import-document", collection)
        page.locator("#draft-count").filter(has_text="1 request").wait_for()
        page.once("dialog", lambda dialog: dialog.dismiss())
        page.click("#save-list")
        assert len(saved.read_text().splitlines()) == 3
        page.click("#close-builder")
        if page.is_visible("#menu"):
            page.click("#menu")
        page.click("#open-mcp")
        page.locator("#mcp-dialog").wait_for()
        server = json.loads(page.inner_text("#mcp-config"))["mcpServers"]["rustshift"]
        assert Path(server["command"]).samefile(cli)
        assert server["args"] == ["--config", str(config), "mcp"]
        page.click("#close-mcp")
        page.set_viewport_size({"width": 390, "height": 844})
        if page.is_visible("#menu"):
            page.click("#menu")
        page.click("#build")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        assert page.locator("#builder").evaluate("el => el.scrollWidth <= el.clientWidth")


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
        check_builder(page, temp, args.cli)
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
