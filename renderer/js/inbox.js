// Names and texts of the pages that arrived texts become. Pure functions; tested with `node --test`.

/** "2026-11-30 21:55:12": the date and time a text arrived; names sorted like this are in order of time. */
export function stamp(date) {
    const two = (number) => String(number).padStart(2, "0");
    const day = `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
    return `${day} ${two(date.getHours())}:${two(date.getMinutes())}:${two(date.getSeconds())}`;
}

/** The text of the page for one arrived text, with date and time as its heading. */
export const pageBody = (when, text) => `====== [${when}] ======\n\n${text.replace(/\r\n?/g, "\n").replace(/\n+$/, "")}\n`;

/** The name below the inbox; ":" separates pages, so the time is written with dots. */
export const inboxName = (inbox, when, number = 1) => `${inbox}:${when.replaceAll(":", ".")}${number > 1 ? ` ${number}` : ""}`;

/** The name of such a page as it is stored. */
const STAMPED = /^(\d{4}-\d{2}-\d{2}) (\d{2})\.(\d{2})\.(\d{2})( \d+)?$/;

/**
 * A part of a page name as it is shown: a received page reads "[2026-11-30 21:55:12]". Brackets
 * and colons cannot be part of a page name, as links and sub-pages are written with them.
 */
export function shownName(part) {
    const found = STAMPED.exec(part);
    return found ? `[${found[1]} ${found[2]}:${found[3]}:${found[4]}]${found[5] ?? ""}` : part;
}

/** A whole page name as it is shown. */
export const shownPath = (name) => name.split(":").map(shownName).join(":");
