// A package: one HTML file that holds a sealed document and opens it in any browser with its
// password. No window needed here: the same cryptography (PBKDF2-SHA-256 and AES-256-GCM, built
// into every current browser) seals in the program and opens in the file.

import { passphraseStrength } from "./strength.js";

export const ITERATIONS = 2_000_000;
export const MIN_PASSWORD = 12;
/** An own password has to be rated at least "good": whoever has the file may guess without limit. */
const MIN_LEVEL = 3;
const LABEL = "mumbin/package/1";
/** Letters and digits that cannot be mistaken for each other. */
const ALPHABET = "abcdefghjkmnpqrstuvwxyz23456789";

/** A password of 16 random characters (about 79 bits) in four groups. */
export function makePassword(random = (bytes) => crypto.getRandomValues(bytes)) {
    const limit = 256 - (256 % ALPHABET.length);
    let letters = "";
    while (letters.length < 16) {
        for (const value of random(new Uint8Array(24))) if (value < limit && letters.length < 16) letters += ALPHABET[value % ALPHABET.length];
    }
    return letters.match(/.{4}/g).join("-");
}

/** Why an own password is not accepted: "short", "weak" or null when it is fine. */
export function ownPasswordProblem(password) {
    const typed = normalized(password);
    if ([...typed].length < MIN_PASSWORD) return "short";
    return passphraseStrength(typed).level < MIN_LEVEL ? "weak" : null;
}

/**
 * The check value of a package file: the first 128 bits of its SHA-256, the same first 32
 * characters that `Get-FileHash` and `shasum -a 256` show. It travels apart from the file.
 */
export async function checkValue(file) {
    const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(file)));
    const hex = Array.from(digest.subarray(0, 16), (byte) => byte.toString(16).padStart(2, "0")).join("");
    return hex.toUpperCase().match(/.{4}/g).join("-");
}

/** The same password however it was typed. */
export const normalized = (password) => password.normalize("NFC").trim();

function base64(bytes) {
    let text = "";
    for (let index = 0; index < bytes.length; index += 0x8000) text += String.fromCharCode(...bytes.subarray(index, index + 0x8000));
    return btoa(text);
}

/** Seals `document` with `password`; everything in the result is base64 or a number. */
export async function seal(document, password, iterations = ITERATIONS) {
    const encoder = new TextEncoder();
    const salt = crypto.getRandomValues(new Uint8Array(16));
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const material = await crypto.subtle.importKey("raw", encoder.encode(normalized(password)), "PBKDF2", false, ["deriveKey"]);
    const key = await crypto.subtle.deriveKey({ name: "PBKDF2", hash: "SHA-256", salt, iterations }, material, { name: "AES-GCM", length: 256 }, false, ["encrypt"]);
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: encoder.encode(LABEL) }, key, encoder.encode(document));
    return { iterations, salt: base64(salt), iv: base64(iv), data: base64(new Uint8Array(data)) };
}

/** The script inside a package. It shows the document in a frame that may run nothing. */
export const OPENER = `
const byId = (id) => document.getElementById(id);
const pack = JSON.parse(byId("pack").textContent);
const bytes = (text) => Uint8Array.from(atob(text), (character) => character.charCodeAt(0));
const encoder = new TextEncoder();
function show(plain) {
    const frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-downloads allow-popups");
    frame.title = byId("title").textContent;
    frame.srcdoc = new TextDecoder().decode(plain);
    document.body.className = "open";
    document.body.replaceChildren(frame);
}
async function open() {
    const password = byId("password").value;
    const material = await crypto.subtle.importKey("raw", encoder.encode(password.normalize("NFC").trim()), "PBKDF2", false, ["deriveKey"]);
    const key = await crypto.subtle.deriveKey({ name: "PBKDF2", hash: "SHA-256", salt: bytes(pack.salt), iterations: pack.iterations }, material, { name: "AES-GCM", length: 256 }, false, ["decrypt"]);
    show(await crypto.subtle.decrypt({ name: "AES-GCM", iv: bytes(pack.iv), additionalData: encoder.encode("${LABEL}") }, key, bytes(pack.data)));
}
byId("form").addEventListener("submit", (event) => {
    event.preventDefault();
    byId("error").textContent = "";
    byId("go").disabled = true;
    byId("go").textContent = byId("go").dataset.busy;
    open().catch(() => {
        byId("error").textContent = byId("error").dataset.wrong;
        byId("go").disabled = false;
        byId("go").textContent = byId("go").dataset.label;
    });
});
if (!globalThis.crypto || !crypto.subtle) {
    byId("error").textContent = byId("error").dataset.unsupported;
    byId("go").disabled = true;
}
`;

const escape = (text) => text.replace(/[&<>"']/g, (character) => `&#${character.charCodeAt(0)};`);

const STYLE =
    ":root{color-scheme:dark light}*{box-sizing:border-box}body{margin:0;min-height:100vh;display:grid;place-items:center;padding:24px;" +
    "background:#171313;color:#f5f5f5;font:16px/1.5 'Segoe UI',system-ui,sans-serif}form{width:100%;max-width:380px;display:grid;gap:12px}" +
    "h1{font-size:22px;margin:0}p{margin:0;color:#c9bfbc}input,button{font:inherit;padding:12px 14px;border-radius:8px;width:100%}" +
    "input{border:1px solid #4a3a3a;background:#201919;color:inherit}button{border:0;background:#e30613;color:#fff;font-weight:700;cursor:pointer}" +
    "button:disabled{opacity:.6;cursor:default}#error{color:#ff8a90;min-height:1.5em}body.open{display:block;padding:0}" +
    "iframe{display:block;width:100%;height:100vh;border:0}footer{font-size:13px;color:#c9bfbc;border-top:1px solid #4a3a3a;padding-top:12px}";

/**
 * The whole file of a package. `sealed` is what `seal` returned; `texts` are the words around
 * the password field: language, title, text, field, button, busy, wrong, unsupported, and
 * check, the footer that says how to compare the check value. Nothing of the page itself appears
 * outside the sealed data, not even its name.
 */
export async function packageFile(sealed, texts) {
    const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(OPENER)));
    const policy = `default-src 'none'; script-src 'sha256-${base64(digest)}'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'`;
    const word = (key) => escape(texts[key] ?? "");
    return `<!DOCTYPE html>
<html lang="${word("language")}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="${policy}">
<meta name="referrer" content="no-referrer">
<title>${word("title")}</title>
<style>${STYLE}</style>
</head>
<body>
<form id="form">
<h1 id="title">${word("title")}</h1>
<p>${word("text")}</p>
<input id="password" type="password" autocomplete="off" spellcheck="false" autocapitalize="off" aria-label="${word("field")}" placeholder="${word("field")}" required>
<button id="go" type="submit" data-label="${word("button")}" data-busy="${word("busy")}">${word("button")}</button>
<p id="error" role="alert" data-wrong="${word("wrong")}" data-unsupported="${word("unsupported")}"></p>
<footer>${word("check")}</footer>
</form>
<script type="application/json" id="pack">${JSON.stringify(sealed)}</script>
<script>${OPENER}</script>
</body>
</html>
`;
}
