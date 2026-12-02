"""Opens a package the way its recipient does: in a browser, from the file system, with the password.
Usage: python open_package.py FILE PASSWORD [SCREENSHOT]   -> prints a JSON report"""
import json
import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

file, password = Path(sys.argv[1]).resolve(), sys.argv[2]
report = {"errors": [], "requests": []}
with sync_playwright() as p:
    browser = p.chromium.launch(channel="msedge")
    page = browser.new_page(viewport={"width": 900, "height": 700}, accept_downloads=True)
    page.on("console", lambda message: message.type == "error" and report["errors"].append(message.text))
    page.on("request", lambda request: report["requests"].append(request.url.split("?")[0]))
    page.goto(file.as_uri())
    report["before"] = page.inner_text("body")
    page.fill("#password", "ein ganz falsches passwort")
    page.click("#go")
    page.locator("#error:not(:empty)").wait_for(timeout=30000)  # the file's policy forbids waiting by evaluating text
    report["wrong"] = page.inner_text("#error")
    page.fill("#password", "  " + password + " ")
    page.click("#go")
    page.wait_for_selector("iframe", timeout=30000)
    frame = page.frame_locator("iframe")
    frame.locator("main").wait_for(timeout=15000)
    report["text"] = frame.locator("body").inner_text()
    frame.locator("img").first.wait_for(timeout=15000)
    report["picture"] = frame.locator("img").first.evaluate("image => image.complete && image.naturalWidth")
    with page.expect_download(timeout=15000) as download:
        frame.locator("a[download='plan.txt']").click()
    report["download"] = Path(download.value.path()).read_text(encoding="utf-8")
    if len(sys.argv) > 3:
        page.screenshot(path=sys.argv[3])
    browser.close()
print(json.dumps(report))
