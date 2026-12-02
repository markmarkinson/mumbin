// Collecting: text sent from another program - by copying it twice, or with the shortcut -
// becomes a new page below "Inbox" in the open notebook, named by date and time. While that
// is not possible (locked, read-only) it waits, in memory only.

import { api } from "./bridge.js";
import { markupFromHtml } from "./htmlpaste.js";
import { inboxName, pageBody, shownName, stamp } from "./inbox.js";
import { t } from "./i18n.js";
import * as pages from "./pages.js";
import { preferences } from "./preferences.js";
import { state } from "./state.js";
import { leafName } from "./pagenames.js";
import * as tree from "./tree.js";
import { fail, showToast } from "./ui.js";

const POLL_MS = 700;

let timer = null;
let busy = false;
let waiting = [];
/** What was said last about waiting text, so it is said once. */
let told = "";

function wait(message) {
    if (told !== message) showToast(message);
    told = message;
}

/** Writes one arrived text as a page of its own; returns the page name. */
async function newPage(item) {
    const when = stamp(item.at);
    for (let number = 1; ; number += 1) {
        const name = await api.pageNameFromInput(inboxName(t("collect.page"), when, number));
        // Two texts of the same second get two pages.
        if ((await api.readPage(name)).exists) continue;
        await api.savePage(name, pageBody(when, markupFromHtml(item.html) ?? item.text), null);
        return name;
    }
}

async function store() {
    if (!state.notebook) return;
    if (state.readOnly) return wait(t("collect.waitingReadOnly", { n: waiting.length }));
    if (state.notebook.locked) return wait(t("collect.waitingLocked", { n: waiting.length }));
    let last = "";
    try {
        await pages.transition(async () => {
            await pages.save();
            while (waiting.length) {
                last = await newPage(waiting[0]);
                waiting.shift();
            }
        });
    } catch (error) {
        // New pages of this notebook are encrypted and its key is closed: the texts wait.
        if (error?.code !== "locked") throw error;
        return wait(t("collect.waitingLocked", { n: waiting.length }));
    }
    if (!last) return;
    told = "";
    // The inbox is open in the tree, so that the new page can be seen.
    tree.expandAncestors(last);
    await pages.treeChanged();
    showToast(t("collect.stored", { name: shownName(leafName(last)) }));
}

async function tick() {
    if (busy) return;
    busy = true;
    try {
        const arrived = await api.collectTake();
        waiting.push(...arrived.map((item) => ({ ...item, at: new Date() })));
        if (waiting.length) await store();
    } catch (error) {
        fail(error);
    } finally {
        busy = false;
    }
}

/** Switches collecting to what the settings say. */
export function apply() {
    clearInterval(timer);
    timer = null;
    const wanted = preferences.collect || preferences.sendKeyOn;
    api.collectSet(preferences.collect).catch(fail);
    if (wanted) timer = setInterval(tick, POLL_MS);
    else {
        // Nothing of it stays behind, neither here nor in the program.
        waiting = [];
        api.collectTake().catch(fail);
    }
}
