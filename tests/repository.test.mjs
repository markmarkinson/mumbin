// Notebooks and vaults are the owner's private data and never belong in the repository. Tests make
// theirs in temporary folders. `.gitignore` keeps vault files out; this test also notices a
// notebook that was put anywhere into the project folder, before anything of it is committed.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";

const root = path.resolve(import.meta.dirname, "..");
/** Folders that are never versioned, or not ours. */
const SKIPPED = new Set([".git", "node_modules", ".scratch", "dist"]);
/** Files only a notebook has. */
const NOTEBOOK_FILE = /^(notebook\.mumbin|\.securewiki-vault(\.bak)?|.+\.swenc|\.mnm)$/i;

test("no notebook and no vault lies in the project folder", () => {
    const found = [];
    const walk = (folder) => {
        for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
            const full = path.join(folder, entry.name);
            if (entry.isDirectory() && !SKIPPED.has(entry.name)) walk(full);
            else if (entry.isFile() && NOTEBOOK_FILE.test(entry.name)) found.push(path.relative(root, full));
        }
    };
    walk(root);
    assert.deepEqual(found, [], "move this notebook out of the project folder");
});

test("vault files cannot be added to the repository by accident", () => {
    const names = ["a/notebook.mumbin", "a/.securewiki-vault", "a/.securewiki-vault.bak", "a/b/bild.png.swenc", "a/.mnm", "a/.mumbin-rekey/commit.json"];
    const run = spawnSync("git", ["check-ignore", "--no-index", ...names], { cwd: root, encoding: "utf8" });
    assert.deepEqual(run.stdout.split(/\r?\n/).filter(Boolean), names);
});
