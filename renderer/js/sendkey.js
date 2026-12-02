// The shortcut that sends marked text from any program to the open notebook: registers it with
// the program as the settings say, and lets the person choose another one.

import { COMMANDS } from "./actions.js";
import { api } from "./bridge.js";
import { matchesShortcut, shortcutLabel } from "./commands.js";
import { currentLanguage, errorText, t } from "./i18n.js";
import { preferences, storePreferences } from "./preferences.js";
import { $, showToast } from "./ui.js";

const field = $("set-sendkey");
const error = $("set-sendkey-error");
let capturing = false;

const label = () => shortcutLabel(preferences.sendKey, currentLanguage());

/** Shows the shortcut and what it does. */
export function show() {
    field.textContent = capturing ? t("settings.sendKeyPress") : label();
    $("set-sendkey-hint").textContent = t("settings.sendKeyHint", { key: label() });
}

/** Says what is wrong in the settings, or as a note while they are closed. */
function refuse(message) {
    error.textContent = message;
    error.hidden = false;
    if (!$("dlg-settings").open) showToast(message);
}

/** Registers what the settings say. */
export async function apply() {
    error.hidden = true;
    try {
        await api.sendKeySet(preferences.sendKeyOn ? preferences.sendKey : null);
    } catch (problem) {
        refuse(errorText(problem));
    }
}

/** Takes `chosen` if the program can register it; otherwise the one before stays. */
async function choose(chosen) {
    capturing = false;
    let problem = null;
    try {
        await api.sendKeySet(chosen);
        preferences.sendKey = chosen;
        storePreferences();
    } catch (refused) {
        problem = errorText(refused);
    }
    show();
    await apply();
    if (problem) refuse(problem);
}

/** The shortcut a key press stands for, like "Ctrl+Shift+M"; null while only modifiers are down. */
export function combination(event) {
    const key = /^Key([A-Z])$/.exec(event.code)?.[1] ?? /^(?:Digit|Numpad)(\d)$/.exec(event.code)?.[1] ?? /^(F\d{1,2})$/.exec(event.code)?.[1];
    if (!key) return null;
    return [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key].filter(Boolean).join("+");
}

function end() {
    if (!capturing) return;
    capturing = false;
    show();
    apply();
}

field.addEventListener("click", () => {
    capturing = true;
    error.hidden = true;
    show();
    // While choosing, the old shortcut is free, so that it can be pressed again.
    api.sendKeySet(null).catch(() => {});
});
field.addEventListener("blur", end);
field.addEventListener("keydown", (event) => {
    if (!capturing || event.key === "Tab") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") return end();
    const chosen = combination(event);
    if (!chosen) return;
    // The shortcut would be taken from the program itself too.
    if (COMMANDS.some((command) => command.keys && matchesShortcut(event, command.keys))) {
        error.textContent = t("settings.sendKeyOwn");
        error.hidden = false;
        return;
    }
    error.hidden = true;
    choose(chosen);
});
