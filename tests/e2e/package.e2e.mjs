// End-to-end check of packages: made in the real exe from a page with a picture, an attachment
// and a wrapped secret, with a suggested and with an own password; the file shows nothing without
// it, and opens in a real browser (Edge, by Playwright for Python) with everything inside.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { PNG } from "./fixture.mjs";
import { scenario } from "./scenario.mjs";
import { waitUntil } from "./wait.mjs";

const PASSWORD = "ein langes gemeinsames Passwort";
const OWN = "der blaue Hund malt gern Fenster";
const SECRET = "Kaktus-7xQ";

await scenario("package", "suggested password, check value like Get-FileHash, message, short and easy passwords refused, nothing readable, opens in Edge with picture, attachment and secret", async (t) => {
    const notebook = t.notebook();
    const out = t.tempDir();
    const app = await t.launch({ notebook, dataDir: t.tempDir(), env: { MUMBIN_E2E_EXPORT_DIR: out } });
    await app.setValue("#vault-autolock", "0", "change");
    await app.call("attachment_store", { name: "Home", fileName: "bild.png", data: [...PNG] });
    await app.call("attachment_store", { name: "Home", fileName: "plan.txt", data: [...Buffer.from("Der Plan")] });
    await app.call("vault_create", { passphrase: PASSWORD, sealed: false });
    const token = await app.call("secret_wrap", { text: SECRET });
    await app.call("page_save", { name: "Haus", body: `====== Haus ======\nWLAN: ${token}\n{{./bild.png}}\n`, stamp: null, force: true });
    await app.call("attachment_store", { name: "Haus", fileName: "bild.png", data: [...PNG] });
    await app.call("attachment_store", { name: "Haus", fileName: "plan.txt", data: [...Buffer.from("Der Plan")] });
    // Pages written past the editor show up once the window looks at the folder again.
    await app.sleep(1200);
    await app.evaluate("window.dispatchEvent(new Event('focus'))");
    await app.waitFor("document.querySelector('#tree .tree-row[data-page=\"Haus\"]') !== null");
    await app.openFromTree("Haus");

    const files = () => fs.readdirSync(out).filter((name) => name.endsWith(".html")).sort();
    const make = async (own) => {
        await app.click("#btn-page-menu");
        await app.click('#page-menu [data-action="package"]');
        await app.waitDialog("dlg-package");
        const suggested = await app.evaluate("document.getElementById('package-password').value");
        assert.match(suggested, /^[a-z2-9]{4}(-[a-z2-9]{4}){3}$/);
        if (own !== undefined) await app.setValue("#package-password", own, "input");
        await app.click("#dlg-package .primary");
        return suggested;
    };

    // ── with the suggested password ───────────────────────────────────
    /** Waits for the dialog after saving and returns the saved file with the check value shown. */
    const saved = async (count) => {
        await app.waitDialog("dlg-package-done");
        const code = await app.text("#package-check");
        assert.match(code, /^[0-9A-F]{4}(-[0-9A-F]{4}){7}$/);
        assert.equal(files().length, count);
        const file = path.join(out, `Päckchen-${code}.html`);
        const bytes = fs.readFileSync(file);
        assert.equal(createHash("sha256").update(bytes).digest("hex").slice(0, 32).toUpperCase(), code.replaceAll("-", ""), "the check value is not that of the file");
        return { code, file, raw: bytes.toString("utf8") };
    };
    const suggested = await make();
    const first = await saved(1);
    for (const secret of [SECRET, "Haus", "WLAN", "Der Plan", "RGVyIFBsYW4=", suggested, "wrap:"]) assert.ok(!first.raw.includes(secret), `the file shows ${secret}`);
    assert.ok(first.raw.includes("<footer>") && first.raw.includes("Get-FileHash") && !first.raw.includes(first.code), "the footer");

    // What the recipient does on Windows gives the same value.
    const shown = spawnSync("powershell", ["-NoProfile", "-Command", "(Get-FileHash -LiteralPath $env:MUMBIN_TEST_FILE).Hash"], { encoding: "utf8", timeout: 60000, env: { ...process.env, MUMBIN_TEST_FILE: first.file } });
    assert.equal(shown.stdout.trim().slice(0, 32), first.code.replaceAll("-", ""), shown.stderr);

    // The message holds file name, check value and password, and leaves the clipboard again.
    await app.click("#package-message");
    await waitUntil(async () => (await app.call("clipboard_text"))?.includes(suggested), { what: "the message on the clipboard" });
    const message = await app.call("clipboard_text");
    for (const part of [first.code, suggested, `Get-FileHash 'Päckchen-${first.code}.html'`]) assert.ok(message.includes(part), `the message lacks ${part}: ${message}`);
    await app.waitFor("!document.getElementById('package-message-copied').hidden");
    await waitUntil(async () => (await app.call("clipboard_text")) !== message, { timeout: 8000, what: "the clipboard to be cleared" });
    await app.click("#dlg-package-done .primary");
    await app.waitDialogClosed("dlg-package-done");

    const python = ["python", "python3", "py"].find((name) => spawnSync(name, ["-c", "import playwright"]).status === 0);
    assert.ok(python, "this test needs Python with Playwright");
    const result = spawnSync(python, ["-X", "utf8", path.resolve("tests/e2e/open_package.py"), first.file, suggested, path.resolve(".scratch/package.png")], { encoding: "utf8", timeout: 120000 });
    assert.equal(result.status, 0, result.stderr);
    const report = JSON.parse(result.stdout.trim().split("\n").at(-1));
    assert.ok(!report.before.includes("WLAN"), "something is readable before the password");
    assert.ok(report.before.includes("Get-FileHash"), "the footer is not shown");
    assert.match(report.wrong, /stimmt nicht/);
    for (const part of ["Haus", "WLAN", SECRET, "Anhänge", "plan.txt", "Erstellt mit Mumbin"]) assert.ok(report.text.includes(part), `the opened file lacks ${part}: ${report.text}`);
    assert.ok(report.picture > 0, "the picture is not shown");
    assert.equal(report.download, "Der Plan");
    // The test tool itself tries to run its helper in the sealed-off frame; the frame rightly refuses.
    assert.deepEqual(report.errors.filter((text) => !text.startsWith("Blocked script execution in 'about:srcdoc'")), [], "the browser reported errors");
    assert.ok(report.requests.every((url) => url.startsWith("file:") || url.startsWith("data:") || url.startsWith("about:")), `the file reached out: ${report.requests}`);

    // ── own passwords: too short and too easy are refused ───────────────
    const refused = async (typed, words) => {
        await app.setValue("#package-password", typed, "input");
        await app.click("#dlg-package .primary");
        await app.waitFor("!document.getElementById('package-error').hidden");
        assert.ok((await app.text("#package-error")).includes(words), await app.text("#package-error"));
        assert.equal(await app.evaluate("document.getElementById('dlg-package').open"), true);
    };
    await app.click("#btn-page-menu");
    await app.click('#page-menu [data-action="package"]');
    await app.waitDialog("dlg-package");
    assert.equal(await app.evaluate("document.getElementById('package-strength').hidden"), true, "the suggested password is judged");
    await refused("kurz", "mindestens");
    await refused("Sommer2026!!", "Zu leicht");
    assert.equal(await app.evaluate("document.getElementById('package-strength').hidden"), false);
    assert.equal(files().length, 1, "a refused password made a file");
    await app.setValue("#package-password", OWN, "input");
    await app.click("#dlg-package .primary");
    const second = await saved(2);
    assert.notEqual(second.code, first.code);
    assert.ok(!second.raw.includes(OWN));
    await app.click("#dlg-package-done .primary");
    await app.waitDialogClosed("dlg-package-done");

    // ── the same page as a protected PDF ────────────────────────────────
    await app.click("#btn-page-menu");
    await app.click('#page-menu [data-action="package"]');
    await app.waitDialog("dlg-package");
    const forPdf = await app.evaluate("document.getElementById('package-password').value");
    await app.click("#package-pdf");
    await app.click("#dlg-package .primary");
    await app.waitDialog("dlg-package-done", { timeout: 60000 });
    const code = await app.text("#package-check");
    assert.ok((await app.text("#package-report")).includes("plan.txt"), "the attachment left out is not named");
    const pdf = path.join(out, `Päckchen-${code}.pdf`);
    const bytes = fs.readFileSync(pdf);
    assert.equal(bytes.subarray(0, 5).toString("latin1"), "%PDF-");
    assert.equal(createHash("sha256").update(bytes).digest("hex").slice(0, 32).toUpperCase(), code.replaceAll("-", ""), "the check value is not that of the PDF");
    for (const secret of [SECRET, "WLAN", "Haus", forPdf]) {
        assert.ok(!bytes.includes(Buffer.from(secret)) && !bytes.includes(Buffer.from(secret, "utf16le").swap16()), `the PDF shows ${secret}`);
    }
    const opened = spawnSync(python, ["-X", "utf8", path.resolve("tests/e2e/open_pdf.py"), pdf, forPdf, path.resolve(".scratch/package-pdf.png")], { encoding: "utf8", timeout: 120000 });
    assert.equal(opened.status, 0, opened.stderr);
    const read = JSON.parse(opened.stdout.trim().split("\n").at(-1));
    assert.ok(read.locked, "the PDF opens without a password");
    assert.equal(read.wrong, 0, "a wrong password opened it");
    assert.ok(read.right > 0, "the password does not open it");
    assert.match(read.encryption, /R6.*256|256.*AES/);
    assert.equal(read.title, "", "the title is told");
    for (const part of ["Haus", "WLAN", SECRET, "plan.txt", "Erstellt mit Mumbin"]) assert.ok(read.text.includes(part), `the PDF lacks ${part}: ${read.text}`);
    assert.ok(read.pictures >= 1, "the picture is missing");
    // The hidden window is gone, and the readable page was not kept anywhere in the program's folder.
    const targets = await (await fetch(`http://127.0.0.1:${app.port}/json/list`)).json();
    assert.equal(targets.filter((entry) => entry.type === "page").length, 1, "the hidden window stayed");
    const kept = fs.readdirSync(app.dataDir, { recursive: true, withFileTypes: true }).filter((entry) => entry.isFile());
    for (const entry of kept) {
        let data;
        try {
            data = fs.readFileSync(path.join(entry.parentPath, entry.name));
        } catch {
            continue; // held open by the web engine
        }
        assert.ok(!data.includes(Buffer.from(SECRET)), `the secret was left in ${entry.name}`);
    }
});
