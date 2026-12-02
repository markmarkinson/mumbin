// Wrapped secrets: a few words of a page sealed in place. The page shows a label instead of
// them; copying, showing and unwrapping go through the program, which needs the open vault.

import { api } from "./bridge.js";
import { editor } from "./editor.js";
import { t } from "./i18n.js";
import { createPopup } from "./menus.js";
import * as pages from "./pages.js";
import { state } from "./state.js";
import { $, fail, showToast } from "./ui.js";
import * as vault from "./vault.js";
import { SECRET_LABEL, WRAPPED } from "./wiki.js";

/** How long "show" keeps a secret readable. */
const SHOWN_FOR = 10_000;
const MAX_BYTES = 4000;

const menu = $("secret-menu");
const popup = createPopup(menu);
/** The wrapped secret the menu is about. */
let chosen = null;

const ensureOpen = () => vault.ensureOpen({ title: t("wrap.vaultTitle"), text: t("wrap.vaultText") });

/** Wraps the marked words. */
export async function wrapSelection() {
    if (state.readOnly || state.locked) return;
    const { text, from, to } = editor.context();
    if (!text.trim()) {
        showToast(t("wrap.selectFirst"));
        return;
    }
    if (/[\r\n]/.test(text) || text.includes("{{wrap:") || new TextEncoder().encode(text).length > MAX_BYTES) {
        showToast(t("error.not-wrappable"));
        return;
    }
    const page = state.page;
    if (!(await ensureOpen())) return;
    const token = await api.secretWrap(text);
    // Unlocking draws the page again: wrap only what is still where it was marked.
    if (state.page !== page || editor.slice(from, to) !== text) {
        showToast(t("wrap.selectAgain"));
        return;
    }
    editor.replaceRange(from, to, token);
    // The readable words must not stay in the file.
    await pages.save();
    showToast(t("wrap.done"));
}

/** The menu of a wrapped secret that was clicked. */
export function openMenu(chip, x, y) {
    chosen = chip.dataset.payload;
    menu.querySelector('[data-secret="unwrap"]').disabled = state.readOnly;
    popup.open(x, y);
}

const chipOf = (payload) => document.querySelector(`.wk-secret[data-payload="${CSS.escape(payload)}"]`);

/** Writes the secret onto its label for a moment. */
/** Whole minutes for the note about the clipboard. */
export const minutes = (seconds) => Math.max(1, Math.round(seconds / 60));

function reveal(payload, secret) {
    const chip = chipOf(payload);
    if (!chip) return;
    chip.textContent = secret;
    chip.classList.add("revealed");
    clearTimeout(Number(chip.dataset.timer));
    chip.dataset.timer = String(
        setTimeout(() => {
            chip.textContent = SECRET_LABEL;
            chip.classList.remove("revealed");
        }, window.__mumbin ? SHOWN_FOR / 5 : SHOWN_FOR),
    );
}

const ACTIONS = {
    async copy(payload) {
        showToast(t("wrap.copied", { n: minutes(await api.secretCopy(payload)) }));
    },
    async show(payload) {
        reveal(payload, await api.secretOpen(payload));
    },
    async unwrap(payload) {
        const secret = await api.secretOpen(payload);
        if (!editor.replaceFirst(`{{wrap:${payload}}}`, secret)) return;
        await pages.save();
        showToast(t("wrap.unwrapped"));
    },
};

menu.addEventListener("click", async (event) => {
    const action = event.target.closest("[data-secret]")?.dataset.secret;
    const payload = chosen;
    popup.close();
    if (!action || !payload || !WRAPPED.test(`{{wrap:${payload}}}`)) return;
    const page = state.page;
    try {
        if (!(await ensureOpen()) || state.page !== page) return;
        await ACTIONS[action](payload);
    } catch (error) {
        fail(error);
    }
});
