// End-to-end check of the curtain in the real exe: it covers the window (also over an open dialog
// and in the window title), opens again and can lock everything. Whether Windows leaves the window
// out of screen captures is asked from outside the program: off at first, on from the start after
// the setting, off at once when the setting is taken back.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { scenario } from "./scenario.mjs";
import { waitUntil } from "./wait.mjs";

const PASSWORD = "ein langes Seitenpasswort heute";

/** What Windows holds about the windows of the program: title and display affinity (17 = left out of captures). */
function windowsOf(pid) {
    const script = `
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Win {
  delegate bool Proc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Proc p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool GetWindowDisplayAffinity(IntPtr h, out uint a);
  public static List<string> Of(uint wanted) {
    var list = new List<string>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p == wanted && IsWindowVisible(h)) { var s = new StringBuilder(512); GetWindowTextW(h, s, 512); uint a;
        if (!GetWindowDisplayAffinity(h, out a)) a = 999;
        if (s.Length > 0) list.Add(a + "|" + s); }
      return true; }, IntPtr.Zero);
    return list;
  }
}
"@
[Console]::OutputEncoding = [Text.Encoding]::UTF8
[Win]::Of(${pid})`;
    const result = spawnSync("powershell", ["-NoProfile", "-NonInteractive", "-Command", script], { encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr);
    const line = result.stdout.split(/\r?\n/).find((entry) => entry.includes("|"));
    assert.ok(line, `no window of process ${pid}: ${result.stdout} ${result.stderr}`);
    return { affinity: Number(line.slice(0, line.indexOf("|"))), title: line.slice(line.indexOf("|") + 1) };
}

await scenario("curtain", "cover and uncover, over a dialog, window title, lock from the curtain, hidden from captures after a restart, off at once", async (t) => {
    const options = { notebook: t.notebook(), dataDir: t.tempDir() };
    let app = await t.launch(options);
    const shielded = (wanted) => app.waitFor(`document.body.dataset.shielded === "${wanted}"`, { timeout: 8000 });
    const drawn = "document.getElementById('dlg-curtain').open";
    const affinity = (wanted, message) => waitUntil(() => windowsOf(app.pid).affinity === wanted, { what: message });

    // Nothing was chosen: captures see the window.
    await shielded(false);
    await affinity(0, "a first start must be visible to captures");
    const title = windowsOf(app.pid).title;
    assert.ok(title.includes("Testnotizbuch"), `setup: the title names the notebook: ${title}`);

    // ── the curtain by button and by keyboard ─────────────────────────
    await app.click("#btn-curtain");
    await app.waitFor(drawn);
    await waitUntil(() => windowsOf(app.pid).title === "Mumbin", { what: "the window title to be covered" });
    assert.equal(await app.evaluate("document.getElementById('curtain-lock').hidden"), true, "there is nothing to lock");
    const covered = await app.evaluate("document.getElementById('dlg-curtain').contains(document.elementFromPoint(40, 200))");
    assert.equal(covered, true, "the side bar is not covered");
    await app.screenshot(".scratch/curtain.png");
    await app.press("Enter");
    await app.waitFor(`!${drawn}`);
    await waitUntil(() => windowsOf(app.pid).title === title, { what: "the window title to come back" });
    await app.press("h", { ctrl: true, shift: true });
    await app.waitFor(drawn);
    await app.press("h", { ctrl: true, shift: true });
    await app.waitFor(`!${drawn}`);
    await app.press("o", { ctrl: true });
    await app.waitFor("document.querySelector('dialog[open]') !== null");
    await app.press("h", { ctrl: true, shift: true });
    await app.waitFor(drawn);
    await app.press("Escape");
    await app.waitFor(`!${drawn}`);
    await app.press("Escape");
    await app.waitFor("document.querySelector('dialog[open]') === null");

    // ── lock everything from the curtain ──────────────────────────────
    await app.jump("Zweite", "ZweiteSeite");
    await app.click("#btn-page-menu");
    await app.click('#page-menu [data-action="protectPage"]');
    await app.waitDialog("dlg-vault");
    await app.setValue("#vault-new", PASSWORD, "input");
    await app.setValue("#vault-again", PASSWORD, "input");
    await app.click("#vault-confirm");
    await app.waitDialogClosed("dlg-vault");
    await app.click("#btn-curtain");
    await app.waitFor(`${drawn} && !document.getElementById('curtain-lock').hidden`);
    await app.click("#curtain-lock");
    await app.waitFor("document.getElementById('locked-panel').hidden === false", { timeout: 8000 });
    assert.equal(await app.evaluate(drawn), true, "locking must not open the curtain");
    await app.waitFor("document.getElementById('curtain-lock').hidden === true");
    await app.click("#curtain-show");
    await app.waitFor(`!${drawn}`);

    // ── hidden from captures: from the next start ─────────────────────
    const setting = async () => {
        await app.press(",", { ctrl: true });
        await app.waitDialog("dlg-settings");
        await app.click("#set-shield");
    };
    await setting();
    await app.sleep(600);
    assert.equal(windowsOf(app.pid).affinity, 0, "switching it on works from the next start only");
    await app.close();
    app = await t.launch(options);
    await shielded(true);
    await affinity(17, "the window to be left out of captures after the restart");

    // ── and off at once ───────────────────────────────────────────────
    await setting();
    await shielded(false);
    await affinity(0, "switching it off to work at once");
    await app.close();
    app = await t.launch(options);
    await shielded(false);
    await affinity(0, "the window to stay visible after the next start");
});
