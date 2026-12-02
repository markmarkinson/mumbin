import assert from "node:assert/strict";
import { test } from "node:test";
import { inboxName, pageBody, shownName, shownPath, stamp } from "../renderer/js/inbox.js";

test("date and time are written as year, month, day and the time of day", () => {
    assert.equal(stamp(new Date(2026, 0, 5, 7, 3, 9)), "2026-01-05 07:03:09");
    assert.equal(stamp(new Date(2026, 10, 30, 23, 59, 59)), "2026-11-30 23:59:59");
});

test("the page is named without the colons that separate pages", () => {
    assert.equal(inboxName("Eingang", "2026-11-30 21:55:12"), "Eingang:2026-11-30 21.55.12");
    assert.equal(inboxName("Eingang", "2026-11-30 21:55:12", 2), "Eingang:2026-11-30 21.55.12 2");
});

test("the page starts with date and time in brackets as its heading", () => {
    assert.equal(pageBody("2026-11-30 21:55:12", "eins\r\nzwei\n\n"), "====== [2026-11-30 21:55:12] ======\n\neins\nzwei\n");
});

test("such a page is shown with brackets and colons, other names as they are", () => {
    assert.equal(shownName("2026-11-30 21.55.12"), "[2026-11-30 21:55:12]");
    assert.equal(shownName("2026-11-30 21.55.12 2"), "[2026-11-30 21:55:12] 2");
    assert.equal(shownPath("Eingang:2026-11-30 21.55.12"), "Eingang:[2026-11-30 21:55:12]");
    for (const other of ["Version 1.2.3", "30-11-2026 21.55.12", "2026-11-30", "Notiz 2026-11-30 21.55.12"]) assert.equal(shownName(other), other);
});
