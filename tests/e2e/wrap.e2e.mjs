// End-to-end check of wrapped secrets in the real exe: wrapping marked words (the first time with
// a new password), nothing readable on disk, the label in text, table, task list and export,
// showing for a moment, copying past the clipboard history and the removal from the clipboard,
// the question for the password after locking, a wrong password, and unwrapping.

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { scenario } from "./scenario.mjs";
import { sleep, waitUntil } from "./wait.mjs";

const PASSWORD = "ein sehr langes gemeinsames Passwort";
const SECRET = "Kaktus-7xQ";

await scenario("wrap", "wrap, disk, label, show, copy and clear, lock and ask again, wrong password, table, tasks, export, unwrap", async (t) => {
    const notebook = t.notebook();
    const out = t.tempDir();
    const app = await t.launch({ notebook, dataDir: t.tempDir(), env: { MUMBIN_E2E_EXPORT_DIR: out } });
    const file = path.join(notebook, "Home.txt");
    const disk = () => fs.readFileSync(file, "utf8");
    const chip = "document.querySelector('.cm-content .wk-secret')";
    const menu = async (action) => {
        await app.clickElement(chip);
        await app.waitFor("!document.getElementById('secret-menu').hidden");
        await app.click(`#secret-menu [data-secret="${action}"]`);
    };
    const answer = async (password, twice = false) => {
        await app.waitDialog("dlg-vault");
        await app.setValue("#vault-new", password, "input");
        if (twice) await app.setValue("#vault-again", password, "input");
        await app.click("#vault-confirm");
        await app.waitDialogClosed("dlg-vault");
    };

    // Under test a "minute" of the automatic lock lasts a second: it is switched off here.
    await app.setValue("#vault-autolock", "0", "change");

    // ── wrap marked words, the first time with a new password ─────────
    await app.toEnd();
    await app.press("Enter");
    await app.type(`Router: ${SECRET}`);
    await app.press("s", { ctrl: true });
    await app.waitSaved();
    assert.ok(disk().includes(SECRET), "setup: the words are in the file before wrapping");
    await app.press("e", { ctrl: true, shift: true });
    await sleep(600);
    assert.equal(await app.evaluate("document.getElementById('dlg-vault').open"), false, "nothing marked: no question");
    for (let i = 0; i < SECRET.length; i += 1) await app.press("ArrowLeft", { shift: true });
    await app.press("e", { ctrl: true, shift: true });
    await app.waitDialog("dlg-vault");
    assert.ok((await app.text("#vault-title")).includes("Einwickeln"), "the question does not say what it is for");
    await answer(PASSWORD, true);
    await app.waitFor("window.__mumbin.getText().includes('{{wrap:')");
    await app.waitSaved();
    await waitUntil(() => !disk().includes(SECRET), { what: "the readable words to leave the file" });
    assert.match(disk(), /Router: \{\{wrap:[BCDFGHJKLMNPQRST]+\}\}/);
    await app.waitFor(`${chip}?.textContent.includes('••••••')`);
    await app.screenshot(".scratch/wrap.png");

    // ── show for a moment ─────────────────────────────────────────────
    await menu("show");
    await app.waitFor(`${chip}?.textContent === ${JSON.stringify(SECRET)}`);
    await app.waitFor(`${chip}?.textContent.includes('••••••')`, { timeout: 8000 });

    // ── copy without showing, gone again after a moment ───────────────
    await menu("copy");
    await waitUntil(async () => (await app.call("clipboard_text")) === SECRET, { what: "the secret on the clipboard" });
    assert.equal(await app.evaluate(`${chip}.textContent.includes('••••••')`), true);
    await waitUntil(async () => (await app.call("clipboard_text")) !== SECRET, { timeout: 8000, what: "the clipboard to be cleared" });

    // ── locked: the program asks, a wrong password opens nothing ──────
    await app.click("#vault-badge");
    await app.waitFor("document.getElementById('vault-badge').title.length > 0 && !document.getElementById('vault-badge').classList.contains('open')", { timeout: 8000 });
    await assert.rejects(app.call("secret_open", { payload: disk().match(/\{\{wrap:([A-Z]+)\}\}/)[1] }));
    await menu("show");
    await answer("das ist ganz sicher falsch");
    await app.waitFor("document.querySelector('#toast')?.hidden === false && document.querySelector('#toast').textContent.includes('stimmt nicht')", { timeout: 8000 });
    assert.equal(await app.evaluate(`${chip}.textContent.includes('••••••')`), true);
    await menu("show");
    await answer(PASSWORD);
    await app.waitFor(`${chip}?.textContent === ${JSON.stringify(SECRET)}`, { timeout: 8000 });
    await app.waitFor(`${chip}?.textContent.includes('••••••')`, { timeout: 8000 });

    // ── in a table and in a task the label stands in its place ────────
    const token = disk().match(/\{\{wrap:[A-Z]+\}\}/)[0];
    await app.toEnd();
    await app.press("Enter");
    await app.type(`[ ] PIN ändern ${token}`);
    await app.press("Enter");
    await app.press("Enter");
    await app.press("Enter");
    await app.type(`| Was | Wert |\n| WLAN | ${token} |`.replace("\n", "\n"));
    await app.press("s", { ctrl: true });
    await app.waitSaved();
    await app.evaluate("document.querySelector('.cm-scroller').scrollTop = 0");
    await app.click("#btn-tasks");
    await app.waitFor("[...document.querySelectorAll('#tasks-list .task-text')].some((e) => e.textContent.includes('PIN ändern'))");
    const task = await app.evaluate("[...document.querySelectorAll('#tasks-list .task-text')].find((e) => e.textContent.includes('PIN ändern')).textContent");
    assert.ok(task.includes("••••••") && !task.includes("wrap:"), task);
    await app.click("#btn-tasks");

    // ── an export keeps it wrapped ────────────────────────────────────
    await app.call("export_html", { scope: null, texts: { language: "de", contents: "Inhalt", exported: "Exportiert", printHint: "" } });
    const exported = fs.readdirSync(out, { recursive: true }).filter((name) => String(name).endsWith(".html")).map((name) => fs.readFileSync(path.join(out, String(name)), "utf8")).join("\n");
    assert.ok(exported.includes('class="wrapped"'), "the export has no label");
    assert.ok(!exported.includes(SECRET) && !exported.includes("wrap:"), "the export carries the secret or its package");

    // ── unwrap ────────────────────────────────────────────────────────
    // The cursor in the table: its source keeps the label instead of the letters.
    await app.toEnd();
    await app.waitFor(`[...document.querySelectorAll('.cm-line.wk-table-source')].some((line) => line.querySelector('.wk-secret'))`);
    assert.ok(!(await app.evaluate("document.querySelector('.cm-content').textContent.includes('wrap:')")), "the letters of a secret are on screen");
    await app.evaluate(`(() => {
        const view = document.querySelector('.cm-content').cmTile.root.view;
        view.dispatch({ selection: { anchor: view.state.doc.toString().indexOf('Router: ') }, scrollIntoView: true });
    })()`);
    await app.waitFor(`${chip}?.closest('.cm-line')?.textContent.startsWith('Router')`);
    await menu("unwrap");
    await app.waitFor(`window.__mumbin.getText().includes('Router: ${SECRET}')`, { timeout: 8000 });
    await waitUntil(() => disk().includes(`Router: ${SECRET}`), { what: "the words back in the file" });
});
