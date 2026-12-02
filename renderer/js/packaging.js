// "Hand on as a package": suggests a password, has the program put the page together, seals it
// and has it saved where the person wants it.

import { api } from "./bridge.js";
import { showDialog } from "./dialogs.js";
import { editor } from "./editor.js";
import { currentLanguage, t } from "./i18n.js";
import { MIN_PASSWORD, checkValue, makePassword, ownPasswordProblem, packageFile, seal } from "./packagefile.js";
import * as pages from "./pages.js";
import { minutes } from "./secrets.js";
import { state } from "./state.js";
import { passphraseStrength } from "./strength.js";
import { $, fail, withProgress } from "./ui.js";
import * as vault from "./vault.js";
import { WRAPPED } from "./wiki.js";

const field = $("package-password");
let suggested = "";
/** What the sender passes on beside the file; empty while no package was just saved. */
let message = "";

/** The bar under an own password; the suggested one needs no judging. */
function showStrength() {
    const typed = field.value.trim();
    const own = typed !== "" && typed !== suggested;
    const { level } = passphraseStrength(typed);
    $("package-strength").hidden = !own;
    $("package-strength").dataset.level = String(level);
    $("package-strength-text").textContent = own ? t(`strength.${level}`) : "";
}

function suggest() {
    suggested = makePassword();
    field.value = suggested;
    $("package-error").hidden = true;
    $("package-copied").hidden = true;
    showStrength();
}

/** Copies past the clipboard history; says so inside the dialog, a toast would lie behind it. */
function copySecretly(text, note) {
    if (!text) return;
    api.secretCopyText(text).then((seconds) => {
        note.textContent = t("wrap.copied", { n: minutes(seconds) });
        note.hidden = false;
    }, fail);
}

field.addEventListener("input", () => {
    $("package-error").hidden = true;
    showStrength();
});
$("package-new").addEventListener("click", suggest);
$("package-copy").addEventListener("click", () => copySecretly(field.value.trim(), $("package-copied")));
$("package-message").addEventListener("click", () => copySecretly(message, $("package-message-copied")));

/** The password and the kind of file ("html" or "pdf"); null: give up. */
async function askPackage() {
    suggest();
    const answer = await showDialog($("dlg-package"), {
        onOpen: () => setTimeout(() => field.select(), 0),
        collect() {
            const typed = field.value.trim();
            const problem = typed === suggested ? null : ownPasswordProblem(typed);
            $("package-error").hidden = !problem;
            $("package-error").textContent = problem ? t(problem === "short" ? "package.short" : "package.weak", { n: MIN_PASSWORD }) : "";
            return problem ? undefined : { password: typed, kind: $("package-pdf").checked ? "pdf" : "html" };
        },
    });
    field.value = "";
    return answer;
}

/** Saves the page that is open and opens the vault for its wrapped secrets; null: give up. */
async function prepare() {
    if (!state.page || state.locked) return null;
    await pages.save();
    const page = state.page;
    // Wrapped secrets go along readable only with the vault open; giving up leaves them wrapped.
    if (WRAPPED.test(editor.getText())) await vault.ensureOpen();
    return state.page === page ? page : null;
}

/** Shows the check value of the saved file and offers the message that goes with it. */
async function showCheck(path, code, password, made) {
    const file = path.split(/[\\/]/).pop();
    message = t("package.check.message", { file, code, password });
    $("package-check").textContent = code;
    $("package-report").textContent = report(path, made);
    $("package-message-copied").hidden = true;
    await showDialog($("dlg-package-done"));
    message = "";
}

function report(path, made) {
    const notes = [t("package.saved", { path })];
    if (made.wrapped) notes.push(t("package.stillWrapped", { n: made.wrapped }));
    if (made.leftOut.length) notes.push(t("package.leftOut", { names: made.leftOut.join(", ") }));
    return notes.join(" ");
}

/** Words of the document itself, whichever file it becomes. */
const documentTexts = () => ({
    language: currentLanguage(),
    attachments: t("dock.files"),
    footer: t("package.footer"),
});

/** A web page that carries its own lock: sealed here, with the check value in its name. */
async function saveWebPage(page, password) {
    const made = await api.packageBuild(page, editor.getText(), documentTexts());
    const file = await packageFile(await seal(made.html, password), {
        language: currentLanguage(),
        title: t("package.fileTitle"),
        text: t("package.fileText"),
        field: t("vault.passphrase"),
        button: t("package.fileOpen"),
        busy: t("package.fileBusy"),
        wrong: t("package.fileWrong"),
        unsupported: t("package.fileUnsupported"),
        check: t("package.check.footer"),
    });
    const code = await checkValue(file);
    const path = await api.packageSave(`${t("package.fileName")}-${code}`, file);
    return path && { path, code, wrapped: made.wrapped, leftOut: made.leftOut };
}

/** The open page as a package. */
export async function packagePage() {
    const page = await prepare();
    if (!page) return;
    const answer = await askPackage();
    if (!answer || state.page !== page) return;
    const { password, kind } = answer;
    // The program prints and locks a PDF itself.
    const saved = await withProgress(() =>
        kind === "pdf" ? api.packagePdf(page, editor.getText(), password, t("package.fileName"), documentTexts()) : saveWebPage(page, password),
    );
    if (saved) await showCheck(saved.path, saved.code, password, saved);
}
