"""Exercise the actual GitHub Pages artifact, including offline reload and the single file."""
import argparse
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import re
import threading
from playwright.sync_api import sync_playwright, expect

SITE = Path(__file__).resolve().parents[1] / "target" / "pages"


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args):
        super().__init__(*args, directory=str(SITE))

    def do_GET(self):
        if not self.path.startswith("/rustShift/"):
            self.send_error(404)
            return
        self.path = self.path[len("/rustShift"):]
        super().do_GET()

    def log_message(self, *args):
        pass


def expect_start(page):
    expect(page.get_by_role("button", name="Create Workspace")).to_be_enabled()
    expect(page.get_by_role("button", name="Try Demo")).to_be_visible()
    expect(page.locator(".dashboard")).to_be_hidden()
    expect(page.locator("#history-rows button")).to_have_count(0)
    expect(page.locator("#endpoint-rows tr")).to_have_count(0)
    expect(page.locator("#download[href]")).to_have_count(0)
    expect(page.locator("#source")).to_be_empty()
    expect(page.locator("#target")).to_be_empty()
    assert page.evaluate("cases.length === 0 && !baseline.length && !runs.length")


def test_start(page):
    expect_start(page)
    page.click("#workspaces")
    expect(page.locator("#snapshot-list")).to_contain_text("No saved")
    expect(page.locator("#save-workspace")).to_be_hidden()
    page.click("#workspace-dialog [data-close]")
    page.click("#start-paste")
    page.click("#json-form button")
    expect(page.locator("#json-result")).to_contain_text("/stock")
    page.click("#done")
    page.click("#start-request")
    expect(page.locator("#compare-source")).to_have_value("")
    expect(page.locator("#compare-target")).to_have_value("")
    page.click("#close-compare")
    page.click("#create-workspace")
    page.click("#settings [data-close]")
    expect_start(page)
    page.click("#try-demo")
    expect(page.locator("#failed")).to_have_text("1")
    expect(page.locator("#differences")).to_contain_text("London East")
    page.click("#exit-demo")
    expect_start(page)
    page.click("#try-demo")
    expect(page.locator("#run-id")).to_have_text("Run #1")
    page.reload()
    expect_start(page)


def test_json(page):
    page.click("#paste")
    page.fill("#expected", '{"id":9007199254740993,"a/b":0,"extra":null}')
    page.fill("#observed", '{"id":9007199254740992,"a/b":1,"new":true}')
    page.click("#json-form button")
    result = page.locator("#json-result")
    for value in ("9007199254740993", "9007199254740992", "/a~1b", "Removed", "Added"):
        expect(result).to_contain_text(value)
    page.click("#done")
    page.click("#rules")
    page.fill("#ignored", "/trace")
    page.fill("#tolerance", '{"/price":-1}')
    page.click("#rule-form .primary")
    expect(page.locator("#rule-error")).to_contain_text("nonnegative")
    page.fill("#tolerance", '{"/price":0.01}')
    page.click("#rule-form .primary")
    expect(page.locator("#no-report")).to_be_visible()
    page.click("#paste")
    page.fill("#expected", '{"trace":"a","price":1}')
    page.fill("#observed", '{"trace":"b","price":1.01}')
    page.click("#json-form button")
    expect(result).to_contain_text("match")
    page.fill("#observed", '{"trace":"b","price":1.011}')
    page.click("#json-form button")
    expect(result).to_contain_text("/price")
    expect(result).not_to_contain_text("/trace")
    page.click("#done")
    page.click("#rules")
    page.select_option("#json-mode", "exact")
    page.click("#rule-form .primary")
    page.click("#paste")
    page.fill("#expected", '{"a":1}')
    page.fill("#observed", '{ "a": 1 }')
    page.click("#json-form button")
    expect(result).to_contain_text("body")
    page.click("#done")


def test_workspace(page):
    calls = []

    def respond(route):
        url = route.request.url
        calls.append(url)
        body = '{"stock":7}' if "source.test" in url else '{"stock":"7"}'
        route.fulfill(body=body, content_type="application/json",
                      headers={"access-control-allow-origin": "*"})

    page.route(re.compile(r"https://(source|target)\.test/"), respond)
    expect_start(page)
    page.click("#create-workspace")
    page.fill("#from", "https://source.test")
    page.fill("#to", "https://target.test")
    page.click("#origins .primary")
    expect(page.locator("#source")).to_have_text("https://source.test")
    expect(page.locator("#exit-demo")).to_be_hidden()
    expect(page.locator("#history-rows button")).to_have_count(0)
    expect(page.locator("#endpoint-rows tr")).to_have_count(0)
    expect(page.locator("#verify")).to_be_disabled()
    page.click("#curl")
    page.fill("#curl-value", "curl -d @file https://old.test")
    page.click("#parse-curl")
    expect(page.locator("#builder-error")).to_contain_text("file")
    page.fill("#curl-value", "curl 'https://old.test/items?q=42&token=secret' -H 'Authorization: secret'")
    page.click("#parse-curl")
    page.click("#draft-form button")
    assert "secret" not in page.input_value("#draft")
    page.click("#draft-rows .link:not(.danger)")
    page.click("#draft-rows .list-row:last-child .danger")
    page.click('[data-mode="manual"]')
    page.fill("#draft-path", "/health")
    page.click("#draft-form button")
    page.click("#save-list")
    expect(page.locator("#corpus-name")).to_contain_text("2 cases")
    assert not calls
    page.click("#capture")
    page.click("#verify")
    expect(page.locator("#failed")).to_have_text("2")
    expect(page.locator("#differences")).to_contain_text("/stock")
    assert calls == [f"https://{host}.test/{path}" for host in ("source", "target")
                     for path in ("items?q=42", "health")]
    page.click("#workspaces")
    page.fill("#snapshot-name", "Inventory")
    page.click("#save-workspace button")
    expect(page.locator("#storage-status")).to_contain_text("saved")
    page.context.set_offline(True)
    page.reload()
    expect(page.locator("#workspace-name")).to_have_text("Inventory")
    expect(page.locator("#differences")).to_contain_text("/stock")
    assert len(calls) == 4
    page.click("#edit-list")
    assert len(page.input_value("#draft").splitlines()) == 2
    page.click("#close-builder")
    page.click("#workspaces")
    page.once("dialog", lambda dialog: dialog.accept())
    page.click("#back-to-start")
    expect_start(page)
    page.click("#try-demo")
    page.click("#exit-demo")
    expect_start(page)
    page.click("#workspaces")
    page.click("#snapshot-list button:not(.danger)")
    expect(page.locator("#workspace-name")).to_have_text("Inventory")
    expect(page.locator("#failed")).to_have_text("2")
    assert len(calls) == 4
    page.click("#workspaces")
    page.once("dialog", lambda dialog: dialog.accept())
    page.click("#snapshot-list .danger")
    expect(page.locator("#snapshot-list")).to_contain_text("No saved")
    page.reload()
    expect_start(page)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--browser")
    args = parser.parse_args()
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server, sync_playwright() as pw:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        browser = pw.chromium.launch(executable_path=args.browser)
        page = browser.new_page(viewport={"width": 1400, "height": 900})
        page.set_default_timeout(8000)
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(f"http://127.0.0.1:{server.server_port}/rustShift/")
        expect(page.locator("#connection")).to_have_text("Offline ready")
        page.context.set_offline(True)
        page.reload()
        test_start(page)
        page.click("#try-demo")
        expect(page.locator("#failed")).to_have_text("1")
        expect(page.locator("#differences")).to_contain_text("London East")
        page.check("#blocked")
        expect(page.locator("#endpoint-rows tr")).to_have_count(1)
        page.click("#theme")
        expect(page.locator("html")).to_have_attribute("data-theme", "dark")
        test_json(page)
        page.click("#exit-demo")
        page.context.set_offline(False)
        test_workspace(page)
        page.goto((SITE / "offline.html").as_uri())
        expect_start(page)
        for width in (320, 390, 820, 1100):
            page.set_viewport_size({"width": width, "height": 850})
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.click("#try-demo")
        test_json(page)
        page.click("#verify")
        expect(page.locator("#run-id")).to_have_text("Run #2")
        for width in (320, 390, 820, 1100):
            page.set_viewport_size({"width": width, "height": 850})
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.set_viewport_size({"width": 390, "height": 844})
        page.click("#menu")
        page.click("#build")
        assert page.locator("#builder").evaluate("el => el.scrollWidth <= el.clientWidth")
        assert not errors, errors
        browser.close()
        server.shutdown()
    print("Pages dashboard, WebAssembly, snapshots and offline flows passed.")


if __name__ == "__main__":
    main()
