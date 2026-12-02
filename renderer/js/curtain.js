// The curtain covers the window at once. Covering is not locking, and the curtain says so.
// Separately, the window can be hidden from screen captures: that is chosen in the settings,
// starts with the program and can be switched off at any time.

import { api } from "./bridge.js";
import { matchesShortcut } from "./commands.js";
import { appName, t } from "./i18n.js";
import { preferences } from "./preferences.js";
import { $, fail, setTip } from "./ui.js";

export const CURTAIN_KEYS = "Ctrl+Shift+H";

const dialog = $("dlg-curtain");
const button = $("btn-curtain");
/** Captures do not see the window right now. */
let hidden = false;
let lockAll = () => Promise.resolve();

/** `lock` closes every key; the curtain offers it while one is open. */
export function setLock(lock) {
    lockAll = lock;
}

/** Called whenever a key was opened or closed. */
export function keysChanged(anythingOpen) {
    $("curtain-lock").hidden = !anythingOpen;
}

/** Marks the button while captures do not see the window. */
function showHidden() {
    button.classList.toggle("shielded", hidden);
    button.dataset.i18nTitle = hidden ? "curtain.tipShielded" : "curtain.tip";
    setTip(button, t(hidden ? "curtain.tipShielded" : "curtain.tip"));
    document.body.dataset.shielded = String(hidden);
}

/** The program started with the window hidden from captures if the setting was on. */
export function started() {
    hidden = preferences.shieldScreen;
    showHidden();
}

/** The setting changed: off works at once, on from the next start. */
export function apply() {
    if (!hidden || preferences.shieldScreen) return;
    hidden = false;
    showHidden();
    api.screenProtectOff().catch(fail);
}

/** Draws the curtain, or opens it again. */
export function toggle() {
    if (dialog.open) {
        dialog.close();
        return;
    }
    // The window title names the page: it is covered too, also in the task bar.
    api.window.maskTitle(appName).catch(() => {});
    dialog.showModal();
    $("curtain-show").focus();
}

dialog.addEventListener("close", () => api.window.maskTitle(null).catch(() => {}));
$("curtain-lock").addEventListener("click", () => {
    lockAll().then(() => $("curtain-show").focus(), fail);
});

// The shortcuts of the program rest while a dialog is open; this one must not.
window.addEventListener(
    "keydown",
    (event) => {
        if (event.defaultPrevented || !document.querySelector("dialog[open]") || !matchesShortcut(event, CURTAIN_KEYS)) return;
        event.preventDefault();
        toggle();
    },
    true,
);
