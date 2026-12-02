import assert from "node:assert/strict";
import { test } from "node:test";
import { createHash } from "node:crypto";
import { MIN_PASSWORD, OPENER, checkValue, makePassword, normalized, ownPasswordProblem, packageFile, seal } from "../renderer/js/packagefile.js";

const WORDS = { language: "de", title: "Päckchen", text: "<Text>", field: "Passwort", button: "Öffnen", busy: "…", wrong: "Falsch", unsupported: "Geht nicht", check: "Erst <prüfen>" };

test("a suggested password is long, readable and never the same", () => {
    const first = makePassword();
    assert.match(first, /^[a-hjkmnp-z2-9]{4}(-[a-hjkmnp-z2-9]{4}){3}$/);
    assert.ok(first.length >= MIN_PASSWORD);
    assert.notEqual(makePassword(), first);
    // Values that would favour some letters are thrown away.
    let call = 0;
    const biased = (bytes) => bytes.fill(call++ === 0 ? 255 : 0);
    assert.equal(makePassword(biased), "aaaa-aaaa-aaaa-aaaa");
});

test("a password typed differently is the same", () => {
    assert.equal(normalized("  Café "), "Café");
});

test("what is sealed opens with the password only", async () => {
    const sealed = await seal("<h1>Geheim ä 🙂</h1>", "ein-langes-passwort", 1000);
    const decoder = new TextDecoder();
    const bytes = (text) => Uint8Array.from(Buffer.from(text, "base64"));
    const open = async (password) => {
        const material = await crypto.subtle.importKey("raw", new TextEncoder().encode(password), "PBKDF2", false, ["deriveKey"]);
        const key = await crypto.subtle.deriveKey({ name: "PBKDF2", hash: "SHA-256", salt: bytes(sealed.salt), iterations: sealed.iterations }, material, { name: "AES-GCM", length: 256 }, false, ["decrypt"]);
        return decoder.decode(await crypto.subtle.decrypt({ name: "AES-GCM", iv: bytes(sealed.iv), additionalData: new TextEncoder().encode("mumbin/package/1") }, key, bytes(sealed.data)));
    };
    assert.equal(await open("ein-langes-passwort"), "<h1>Geheim ä 🙂</h1>");
    await assert.rejects(open("ein-falsches-passwort"));
    assert.ok(!JSON.stringify(sealed).includes("Geheim"));
});

test("the file carries nothing readable, escapes its words and allows its own script only", async () => {
    const file = await packageFile(await seal("<p>Kaktus</p>", "ein-langes-passwort", 1000), WORDS);
    assert.ok(!file.includes("Kaktus"));
    assert.ok(file.includes("&#60;Text&#62;") && !file.includes("<Text>"));
    assert.ok(file.includes("<footer>Erst &#60;prüfen&#62;</footer>"), "the footer does not say how to check");
    assert.match(file, /script-src 'sha256-[A-Za-z0-9+/]{43}='; style-src/);
    assert.equal(file.split("<script>").length, 2, "one script that runs");
    assert.ok(file.includes(OPENER) && !OPENER.includes("</script"));
    // A browser hashes the script with plain line ends, whatever the source file uses.
    assert.ok(!file.includes("\r") && !OPENER.includes("\r"));
});

test("the check value is the beginning of the SHA-256 of the file as it is saved", async () => {
    const file = "<p>Päckchen 🙂</p>\n";
    const expected = createHash("sha256").update(Buffer.from(file, "utf8")).digest("hex").slice(0, 32).toUpperCase();
    assert.equal((await checkValue(file)).replaceAll("-", ""), expected);
    assert.match(await checkValue(file), /^[0-9A-F]{4}(-[0-9A-F]{4}){7}$/);
    assert.notEqual(await checkValue(`${file} `), await checkValue(file));
});

test("an own password has to be long and hard to guess", () => {
    assert.equal(ownPasswordProblem("kurz"), "short");
    for (const weak of ["aaaaaaaaaaaa", "123456789012", "Sommer2026!!", "P@ssw0rd1234!", "Passwort-2026", "Haus2026Garten", "Schalke04Fan", "mein eigenes langes Kennwort"]) {
        assert.equal(ownPasswordProblem(weak), "weak", `${weak} was accepted`);
    }
    for (const fine of ["der blaue Hund malt gern Fenster", "k9#Qx!2vLpR7", "Wolke Birne Kanu Fenster Löffel"]) {
        assert.equal(ownPasswordProblem(fine), null, `${fine} was refused`);
    }
});
