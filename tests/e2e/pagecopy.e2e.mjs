// End-to-end check of "make a copy" in the real exe: from the page menu and the command list,
// with the files of the page, numbered when a copy is there already, and for a page with its own
// password, whose copy opens with the same one.

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { PNG } from "./fixture.mjs";
import { scenario } from "./scenario.mjs";

const PASSWORD = "ein sehr langes eigenes Seitenpasswort";

await scenario("pagecopy", "copy from menu and command list with files, numbered, empty page, page with its own password", async (t) => {
    const notebook = t.notebook();
    const app = await t.launch({ notebook, dataDir: t.tempDir() });
    const file = (...parts) => path.join(notebook, ...parts);
    const title = () => app.evaluate("[...document.querySelectorAll('#crumbs .crumb')].at(-1)?.textContent");
    const opened = (name) => app.waitFor(`[...document.querySelectorAll('#crumbs .crumb')].at(-1)?.textContent === ${JSON.stringify(name)}`, { timeout: 10000 });
    await app.setValue("#vault-autolock", "0", "change");

    // ── from the page menu, with a picture; unsaved typing goes along ──
    await app.jump("Zweite", "ZweiteSeite");
    await app.call("attachment_store", { name: "Zweite Seite", fileName: "bild.png", data: [...PNG] });
    await app.toEnd();
    await app.type(" Nachtrag");
    await app.pageMenu("duplicate");
    await app.waitToast("Kopie erstellt", { timeout: 10000 });
    await opened("Zweite Seite Kopie");
    await app.waitFor("window.__mumbin.getText().includes('Nachtrag')");
    assert.ok(fs.readFileSync(file("Zweite_Seite_Kopie.txt"), "utf8").includes("Nachtrag"));
    assert.deepEqual(fs.readFileSync(file("Zweite_Seite_Kopie", "bild.png")), PNG);
    await app.waitFor("document.querySelector('#tree .tree-row[data-page=\"Zweite Seite Kopie\"]') !== null");

    // ── again from the command list: numbered, the first copy stays ──
    await app.openFromTree("Zweite Seite");
    await opened("Zweite Seite");
    await app.command("Kopie der Seite erstellen");
    await opened("Zweite Seite Kopie 2");
    assert.ok(fs.existsSync(file("Zweite_Seite_Kopie_2.txt")) && fs.existsSync(file("Zweite_Seite_Kopie.txt")), `now on ${await title()}`);

    // ── a page with its own password: the copy is protected and open ──
    await app.openFromTree("Zweite Seite");
    await opened("Zweite Seite");
    await app.pageMenu("protectPage");
    await app.waitDialog("dlg-vault");
    // The fields are filled directly: keys typed into a test window can be disturbed.
    await app.setValue("#vault-new", PASSWORD, "input");
    await app.setValue("#vault-again", PASSWORD, "input");
    await app.click("#vault-confirm");
    await app.waitToast("eigenem Passwort geschützt", { timeout: 10000 });
    await app.pageMenu("duplicate");
    await opened("Zweite Seite Kopie 3");
    await app.waitFor("window.__mumbin.getText().includes('Nachtrag')", { timeout: 10000 });
    const copy = fs.readFileSync(file("Zweite_Seite_Kopie_3.txt"), "utf8");
    assert.ok(copy.includes("Encrypted: swenc3") && !copy.includes("Nachtrag"), copy);
    assert.ok(fs.existsSync(file("Zweite_Seite_Kopie_3", "bild.png.swenc")) && !fs.existsSync(file("Zweite_Seite_Kopie_3", "bild.png")));
    assert.deepEqual((await app.call("picture_read", { page: "Zweite Seite Kopie 3", src: "./bild.png" })), [...PNG]);

    // ── nothing to copy ──
    await app.call("page_save", { name: "Fertig", body: "x\n", stamp: null, force: true });
    const refused = await app.invoke("page_copy", { name: "Nirgends", word: "Kopie" });
    assert.equal(refused.code, "not-found");
    await app.screenshot(path.resolve(".scratch/kopie.png"));
});
