// End-to-end check of pasting in the real exe: web page text keeps its form, Ctrl+Shift+V and code
// blocks keep plain text, text wins over a picture; and the shortcut that sends marked text can be
// chosen, is refused when it would break something, and is noticed when another program holds it.
// Most paste events are made inside the window; the last part goes over the clipboard of the
// computer, with what a spreadsheet puts there.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { PNG, readPageFile } from "./fixture.mjs";
import { scenario } from "./scenario.mjs";
import { waitUntil } from "./wait.mjs";

const HTML = `<h2>Öffnungszeiten</h2><p>Wir sind <b>montags</b> und <i>freitags</i> da, <s>sonntags</s>. Mehr auf <a href="https://example.org/zeiten?a=1&amp;b=2">unserer <b>Seite</b></a> oder <a href="javascript:alert(1)">hier</a>.</p>
<ul><li>Montag<ul><li>9 bis 17 Uhr</li></ul></li><li><input type="checkbox" checked> erledigt</li></ul><ol start="3"><li>drei</li><li>vier</li></ol>
<table><thead><tr><th>Tag</th><th>Uhr</th></tr></thead><tbody><tr><td>Mo | Di</td><td><code>9-17</code></td></tr></tbody></table>
<blockquote><p>Zitat</p></blockquote><pre>zeile  eins
  zeile zwei</pre><script>window.pasted = true</script><img src="x" onerror="window.pasted = true">`;

const EXPECTED = `===== Öffnungszeiten =====

Wir sind **montags** und //freitags// da, ~~sonntags~~. Mehr auf [[https://example.org/zeiten?a=1&b=2|unserer **Seite**]] oder hier.

* Montag
\t* 9 bis 17 Uhr
[*] erledigt

3. drei
4. vier

| Tag | Uhr |
|:--|:--|
| Mo \\| Di | ''9-17'' |

\tZitat

'''
zeile  eins
  zeile zwei
'''`;

/** Puts on the clipboard what Excel puts there: the rows inside the fragment, the table around it. */
function copyCells() {
    const rows = "<col width=80><tr><td>Tag</td><td>Uhr</td></tr><tr><td>Mo</td><td>9</td></tr>";
    const before = "<html><body><table><!--StartFragment-->";
    const after = "<!--EndFragment--></table></body></html>";
    const pad = (n) => String(n).padStart(10, "0");
    const head = (a, b, c, d) => `Version:0.9\r\nStartHTML:${pad(a)}\r\nEndHTML:${pad(b)}\r\nStartFragment:${pad(c)}\r\nEndFragment:${pad(d)}\r\n`;
    const start = head(0, 0, 0, 0).length;
    const from = start + before.length;
    const data = `${head(start, from + rows.length + after.length, from, from + rows.length)}${before}${rows}${after}`;
    const script = `Add-Type -AssemblyName System.Windows.Forms
$data = New-Object System.Windows.Forms.DataObject
$data.SetText("Tag Uhr\`nMo 9")
$data.SetData('HTML Format', (New-Object System.IO.MemoryStream (, [System.Text.Encoding]::UTF8.GetBytes('${data}'))))
[System.Windows.Forms.Clipboard]::SetDataObject($data, $true)`;
    const result = spawnSync("powershell", ["-NoProfile", "-NonInteractive", "-STA", "-Command", script], { encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr);
}

await scenario("paste", "web text keeps its form, plain on request and in code, text before picture, shortcut chosen, refused and noticed when taken", async (t) => {
    const notebook = t.notebook();
    // This test is about the shortcut itself, so its programs register it for real.
    const env = { MUMBIN_E2E_SEND_KEY: "1" };
    const app = await t.launch({ notebook, dataDir: t.tempDir(), env });

    const convert = (html) => app.evaluate(`import('./js/htmlpaste.js').then((m) => m.markupFromHtml(${JSON.stringify(html)}))`);
    assert.equal((await convert(HTML)).replaceAll("[*] erledigt", "[*] erledigt"), EXPECTED);
    assert.equal(await app.evaluate("window.pasted ?? null"), null, "something in the pasted HTML ran");
    assert.equal(await convert("<div><span style='color:red'>nur Text</span></div>"), null);
    assert.equal(await convert("<div style='white-space: pre;'><div><b>let</b> x = 1</div></div>"), null, "code from an editor was reformatted");
    assert.equal(await convert("<b style='font-weight:normal'><p>ganz normal <span style='font-weight:700'>fett</span></p></b>"), "ganz normal **fett**");
    assert.equal(await convert("<li>eins</li><li>zwei</li>"), "* eins\n* zwei");
    assert.equal(await convert("<col width=80><col width=80><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr>"), "| a | b |\n|:--|:--|\n| c | d |");
    assert.equal(await convert("<h1>Titel</h1><p><a href='https://a.de/'>https://a.de</a></p>"), "====== Titel ======\n\nhttps://a.de/");

    // ── pasting into a page ─────────────────────────────────────────────
    const fresh = async (page, body) => {
        await app.call("page_save", { name: page, body, stamp: null, force: true });
        await app.sleep(900);
        await app.evaluate("window.dispatchEvent(new Event('focus'))");
        await app.waitFor(`document.querySelector('#tree .tree-row[data-page="${page}"]') !== null`);
        await app.openFromTree(page);
        await app.toEnd();
    };
    const paste = (plain, html, { shift = false, picture = false } = {}) =>
        app.evaluate(`(() => {
            const target = document.querySelector('.cm-content');
            target.focus();
            if (${shift}) target.dispatchEvent(new KeyboardEvent('keydown', { code: 'KeyV', key: 'V', ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
            const data = new DataTransfer();
            data.setData('text/plain', ${JSON.stringify(plain)});
            data.setData('text/html', ${JSON.stringify(html)});
            if (${picture}) data.items.add(new File([new Uint8Array(${JSON.stringify([...PNG])})], 'image.png', { type: 'image/png' }));
            target.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
        })()`);
    const saved = async (page, wanted) => {
        await app.press("s", { ctrl: true });
        await waitUntil(() => readPageFile(notebook, page).replaceAll("\r\n", "\n").includes(wanted), { what: `${JSON.stringify(wanted)} on ${page}: ${readPageFile(notebook, page)}` });
        return readPageFile(notebook, page).replaceAll("\r\n", "\n");
    };
    const SHORT = "<p>ein <b>fettes</b> <a href='https://example.org'>Wort</a></p>";
    await fresh("Formatiert", "Davor:");
    await paste("ein fettes Wort", SHORT);
    await saved("Formatiert", "Davor:\nein **fettes** [[https://example.org|Wort]]");
    await fresh("Liste", "Davor:");
    await paste("eins", "<ul><li>eins</li></ul>");
    await saved("Liste", "Davor:\n* eins");
    await fresh("Schlicht", "Davor:");
    await paste("ein fettes Wort", SHORT, { shift: true });
    await saved("Schlicht", "Davor:\nein fettes Wort");
    await fresh("Kasten", "'''\ncode\n");
    await paste("ein fettes Wort", SHORT);
    assert.ok(!(await saved("Kasten", "ein fettes Wort")).includes("**"), "formatting went into a code block");
    await fresh("Beides", "Davor:");
    await paste("Zelle eins", "<table><tr><td>Zelle eins</td></tr></table>", { picture: true });
    assert.ok(!(await saved("Beides", "Davor:\nZelle eins")).includes("{{"), "the picture replaced the text");

    // ── the shortcut ────────────────────────────────────────────────────
    const openSettings = async () => {
        await app.press(",", { ctrl: true });
        await app.waitDialog("dlg-settings");
    };
    const key = () => app.text("#set-sendkey");
    const problem = () => app.evaluate("document.getElementById('set-sendkey-error').hidden ? null : document.getElementById('set-sendkey-error').textContent");
    const choose = async (name, modifiers) => {
        await app.click("#set-sendkey");
        await app.waitFor("document.getElementById('set-sendkey').textContent.includes('drücken')");
        await app.press(name, modifiers);
        await app.sleep(500);
    };
    await openSettings();
    assert.equal(await key(), "Strg+M");
    assert.equal(await app.evaluate("document.getElementById('set-sendkey-on').checked"), true, "on from the start");
    await choose("F9", { ctrl: true, shift: true });
    assert.equal(await key(), "Strg+Umschalt+F9");
    assert.equal(await problem(), null);
    // One that every program needs is refused, and the one before stays.
    await choose("c", { ctrl: true });
    assert.match(await problem(), /Kopieren/);
    assert.equal(await key(), "Strg+Umschalt+F9");
    // One of the program's own is not taken either; the field keeps waiting until Esc.
    await choose("b", { ctrl: true });
    assert.match(await problem(), /selbst/);
    await app.press("Escape");
    await app.sleep(500);
    assert.equal(await key(), "Strg+Umschalt+F9");
    assert.equal(await app.evaluate("document.getElementById('dlg-settings').open"), true, "Esc closed the settings");
    assert.equal(await problem(), null);
    await app.click("#dlg-settings .primary");
    await app.waitDialogClosed("dlg-settings");

    // ── over the real clipboard, as a spreadsheet fills it ──────────────
    copyCells();
    await fresh("Tabelle", "Davor:");
    await app.send("Input.dispatchKeyEvent", { type: "keyDown", key: "v", code: "KeyV", modifiers: 2, commands: ["paste"] });
    const grid = "| Tag | Uhr |\n|:--|:--|\n| Mo | 9 |";
    await saved("Tabelle", `Davor:\n${grid}`);
    await fresh("Rechtsklick", "Davor:");
    await app.evaluate("document.querySelector('.cm-content').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 500, clientY: 300 }))");
    await app.click('#edit-menu [data-edit="paste"]');
    await saved("Rechtsklick", grid);
    await fresh("Nurtext", "Davor:");
    await app.send("Input.dispatchKeyEvent", { type: "keyDown", key: "V", code: "KeyV", modifiers: 10, commands: ["pasteAndMatchStyle"] });
    assert.ok(!(await saved("Nurtext", "Tag Uhr")).includes("|"), "Ctrl+Shift+V did not keep the plain text");

    // The shortcut the settings suggest can be registered (and is given back at once).
    const suggested = await app.invoke("send_key_set", { shortcut: "Ctrl+M" });
    console.log(`  Ctrl+M on this computer: ${suggested.ok ? "free" : suggested.code}`);
    await app.invoke("send_key_set", { shortcut: "Ctrl+Shift+F9" });

    // A second program asking for the same combination is told that it is taken.
    const other = await t.launch({ notebook: t.notebook(), dataDir: t.tempDir(), env });
    const refused = await other.invoke("send_key_set", { shortcut: "Ctrl+Shift+F9" });
    assert.equal(refused.code, "shortcut-taken");
    // Given up here, it is free for the other.
    await openSettings();
    await app.click("#set-sendkey-on");
    await app.sleep(500);
    await app.click("#dlg-settings .primary");
    await app.waitDialogClosed("dlg-settings");
    assert.ok((await other.invoke("send_key_set", { shortcut: "Ctrl+Shift+F9" })).ok);
    await other.call("send_key_set", { shortcut: null });
});
