// End-to-end check of collecting in the real exe: off at first; once switched on, a text copied
// twice by another program is added to the page "Eingang", single or different copies are not,
// the setting survives a restart, content marked as not to be monitored is left alone, and
// switching it off ends it.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { scenario } from "./scenario.mjs";
import { sleep, waitUntil } from "./wait.mjs";

/** Runs a PowerShell script that copies like another program. */
function powershell(script) {
    const result = spawnSync("powershell", ["-NoProfile", "-NonInteractive", "-STA", "-Command", script], { encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr);
}
const quoted = (text) => `'${text.replaceAll("'", "''")}'`;
/** Copies each text, `gap` milliseconds apart. */
const copy = (texts, gap = 450) => powershell(texts.map((text) => `Set-Clipboard -Value ${quoted(text)}`).join(`; Start-Sleep -Milliseconds ${gap}; `));
/** Copies a text twice as a browser does: plain and as "HTML Format". */
const copyWeb = (text, html) => {
    const head = (a, b, c, d) => `Version:0.9
StartHTML:${a}
EndHTML:${b}
StartFragment:${c}
EndFragment:${d}
`;
    const pad = (n) => String(n).padStart(10, "0");
    const before = "<html><body><!--StartFragment-->";
    const after = "<!--EndFragment--></body></html>";
    const start = head(pad(0), pad(0), pad(0), pad(0)).length;
    const from = start + Buffer.byteLength(before);
    const to = from + Buffer.byteLength(html);
    const data = `${head(pad(start), pad(to + after.length), pad(from), pad(to))}${before}${html}${after}`;
    powershell(`Add-Type -AssemblyName System.Windows.Forms
foreach ($i in 1..2) {
  $data = New-Object System.Windows.Forms.DataObject
  $data.SetText(${quoted(text)})
  $data.SetData('HTML Format', (New-Object System.IO.MemoryStream (, [System.Text.Encoding]::UTF8.GetBytes(${quoted(data)}))))
  [System.Windows.Forms.Clipboard]::SetDataObject($data, $true)
  Start-Sleep -Milliseconds 450
}`);
};
/** Copies a text twice, marked the way password managers mark secrets. */
const copyHidden = (text) =>
    powershell(`Add-Type -AssemblyName System.Windows.Forms
foreach ($i in 1..2) {
  $data = New-Object System.Windows.Forms.DataObject
  $data.SetText(${quoted(text)})
  $data.SetData('ExcludeClipboardContentFromMonitorProcessing', (New-Object System.IO.MemoryStream (, [byte[]](0,0,0,0))))
  [System.Windows.Forms.Clipboard]::SetDataObject($data, $true)
  Start-Sleep -Milliseconds 450
}`);

await scenario("collect", "off at first, each double copy a page with date and time, single/different/hidden not, kept over a restart, waits for the key, switched off", async (t) => {
    const notebook = t.notebook();
    const options = { notebook, dataDir: t.tempDir() };
    let app = await t.launch(options);
    const folder = path.join(notebook, "Eingang");
    /** The pages below the inbox: file name and content. */
    const received = () => (fs.existsSync(folder) ? fs.readdirSync(folder).filter((name) => name.endsWith(".txt")).map((name) => ({ name, text: fs.readFileSync(path.join(folder, name), "utf8") })) : []);
    const inbox = () => received().map((page) => page.text).join("\n");
    const toggle = async () => {
        await app.press(",", { ctrl: true });
        await app.waitDialog("dlg-settings");
        await app.click("#set-collect");
        await app.press("Enter");
        await app.waitDialogClosed("dlg-settings");
    };

    copy(["vor dem Einschalten", "vor dem Einschalten"]);
    await sleep(2500);
    assert.equal(inbox(), "", "nothing may be collected while the setting is off");

    await toggle();
    await sleep(500);
    copy(["nur einmal kopiert"]);
    await sleep(1500);
    copy(["erster Text", "zweiter Text"]);
    await sleep(1500);
    copy(["langsam kopiert", "langsam kopiert"], 2200);
    await sleep(2000);
    assert.equal(inbox(), "", "only the same text twice within a moment counts");

    copy(["Zitat: Ein Geheimnis bleibt geheim.", "Zitat: Ein Geheimnis bleibt geheim."]);
    await waitUntil(() => inbox().includes("Ein Geheimnis bleibt geheim."), { what: "the double copy to arrive" });
    // A page of its own, with date and time as heading and, with dots, as name.
    const [first] = received();
    const heading = /====== \[(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})\] ======\r?\n\r?\nZitat: Ein Geheimnis bleibt geheim\./.exec(first.text);
    assert.ok(heading, first.text);
    assert.equal(first.name, `${heading[1].replaceAll(":", ".").replace(" ", "_")}.txt`);
    // The inbox is open in the tree and shows the page with brackets and colons.
    await app.waitFor("document.querySelector('#tree .tree-row[data-page^=\"Eingang:\"]') !== null");
    const label = await app.text('#tree .tree-row[data-page^="Eingang:"] .tree-label');
    assert.match(label, /^\[\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}\]$/);
    assert.ok(heading[1] && label.startsWith("[20"), label);
    await app.click('#tree .tree-row[data-page^="Eingang:"] .tree-label');
    await app.waitFor(`[...document.querySelectorAll('#crumbs .crumb')].at(-1)?.textContent === ${JSON.stringify(label)}`);
    await app.screenshot(path.resolve(".scratch/eingang.png"));

    // What a web page puts on the clipboard keeps its form.
    copyWeb("ein fettes Wort", "<p>ein <b>fettes</b> <a href='https://example.org'>Wort</a></p>");
    await waitUntil(() => inbox().includes("ein **fettes** [[https://example.org|Wort]]"), { what: `the web text with its form: ${inbox()}` });

    copyHidden("Passwort aus dem Tresor eines anderen");
    await sleep(2500);
    assert.ok(!inbox().includes("Passwort aus dem Tresor"), "hidden content was collected");

    assert.equal(received().length, 2, "one page for each text");

    // The setting is still on after a restart.
    await app.close();
    app = await t.launch(options);
    await sleep(500);
    copy(["nach dem Neustart", "nach dem Neustart"]);
    await waitUntil(() => inbox().includes("nach dem Neustart"), { timeout: 15000, what: "a page after the restart" });
    assert.equal(received().length, 3);
    assert.equal(inbox().split("Zitat:").length, 2, "a text arrived twice");

    // Where new pages are encrypted and the key is closed, the text waits for it.
    const passphrase = "ein langes Passwort zum Warten";
    await app.call("vault_create", { passphrase, sealed: false });
    await app.call("vault_encrypt_new", { on: true });
    await app.call("vault_lock");
    copy(["wartet auf den Schlüssel", "wartet auf den Schlüssel"]);
    await app.waitToast("wartet", { timeout: 15000 });
    assert.equal(received().length, 3);
    await app.call("vault_unlock", { passphrase });
    await waitUntil(() => received().length === 4, { timeout: 15000, what: "the waiting text" });
    assert.ok(received().some((page) => page.text.includes("swenc") && !page.text.includes("wartet auf")), "the new page is not encrypted");

    await toggle();
    await sleep(500);
    copy(["nach dem Ausschalten", "nach dem Ausschalten"]);
    await sleep(2500);
    assert.ok(!inbox().includes("nach dem Ausschalten"), "collected after it was switched off");
});
