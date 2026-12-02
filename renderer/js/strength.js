// How hard a passphrase is to guess, as a rough estimate in bits and a level from 0 to 4.
// No network, no word list download: a short list of the worst offenders plus a model in which
// a passphrase of ordinary words costs about as much as one dictionary word per word.
// It is a guide for the person, not a promise; the real protection is Argon2id plus length.

/** Passphrases that are in every attacker's first list (lower case, letters and digits only). */
const COMMON = new Set([
    "passwort", "password", "passwort1", "password1", "123456", "12345678", "123456789", "1234567890", "qwertz", "qwerty", "qwertzui",
    "qwertyuiop", "asdfghjk", "abc123", "abcd1234", "iloveyou", "ichliebedich", "letmein", "willkommen", "hallo", "hallo123", "geheim",
    "geheim123", "admin", "admin123", "welcome", "monkey", "dragon", "sonne", "sommer", "winter", "fussball", "football", "master",
    "login", "test1234", "mumbin", "notizen", "notizbuch", "tresor",
    // The examples the program itself shows.
    "dergelbehundtrinktkaltentee", "theyellowdogdrinkscoldtea",
]);

const SEQUENCES = ["0123456789", "abcdefghijklmnopqrstuvwxyz", "qwertzuiopasdfghjklyxcvbnm", "qwertyuiopasdfghjklzxcvbnm"];

const log2 = Math.log2;

/** Bits for a run of characters picked at random from the classes it uses. */
function randomBits(token) {
    let pool = 0;
    if (/\p{Ll}/u.test(token)) pool += 26;
    if (/\p{Lu}/u.test(token)) pool += 26;
    if (/\p{Nd}/u.test(token)) pool += 10;
    if (/[^\p{L}\p{Nd}]/u.test(token)) pool += 33;
    return [...token].length * log2(Math.max(pool, 2));
}

/** Signs that are typed instead of letters ("p@ssw0rd"). */
const LOOKALIKES = { "@": "a", 4: "a", 3: "e", 1: "i", "!": "i", 0: "o", $: "s", 5: "s", 7: "t" };

/** The word behind digits and signs at the end, with look-alikes read as letters. */
function disguised(text) {
    const stem = text.toLowerCase().replace(/[^\p{L}]+$/u, "");
    return [...stem].map((c) => LOOKALIKES[c] ?? c).join("").replace(/[^\p{L}]/gu, "");
}

/** Looks like a word of a language (vowels in a normal share), so it costs one word, not one random string. */
function looksLikeWord(token) {
    const letters = [...token.toLowerCase()];
    if (letters.length < 2 || !/^\p{L}+$/u.test(token)) return false;
    const vowels = letters.filter((c) => "aeiouyäöüéèàáíóú".includes(c)).length;
    return vowels / letters.length >= 0.2 && !/[^aeiouyäöüéèàáíóú]{5,}/i.test(token.replace(/sch|tsch|ch|ck|ng|ss|pf/gi, "x"));
}

/** Runs like 1234, abcd, qwert that are walked along the keyboard or the alphabet. */
function hasSequence(text) {
    const lower = text.toLowerCase();
    for (const sequence of SEQUENCES) {
        for (let i = 0; i + 4 <= sequence.length; i += 1) {
            const part = sequence.slice(i, i + 4);
            if (lower.includes(part) || lower.includes([...part].reverse().join(""))) return true;
        }
    }
    return false;
}

/** The runs a password is put together from: words (also "HausGarten"), numbers, signs. */
const PIECES = /\p{Lu}+(?!\p{Ll})|\p{Lu}?\p{Ll}+|\p{L}+|\p{Nd}+|[^\p{L}\p{Nd}]+/gu;

const isLetters = (piece) => /^\p{L}+$/u.test(piece);
const length = (list) => list.reduce((sum, piece) => sum + [...piece].length, 0);

/**
 * Put together by a person, not at random: the runs of letters are long on average, one is a word
 * of four letters or more, and words make up most of the letters.
 */
function madeOfWords(pieces) {
    const letters = pieces.filter(isLetters);
    const words = letters.filter((piece) => [...piece].length >= 3 && looksLikeWord(piece));
    if (!words.some((piece) => [...piece].length >= 4)) return false;
    return length(letters) >= 3.5 * letters.length && length(words) >= 0.7 * length(letters);
}

/** What one piece costs: a word as much as one entry of a word list, a year or a sign very little. */
function pieceBits(piece) {
    if (/^\p{Nd}+$/u.test(piece)) return /^(19|20)\d\d$/.test(piece) ? 7 : randomBits(piece);
    if (!isLetters(piece)) return 3 * [...piece].length;
    const word = 12.5 + 0.8 * Math.max(0, [...piece].length - 6);
    return looksLikeWord(piece) ? Math.min(randomBits(piece), word) : randomBits(piece);
}

/** The cost of one part between spaces or separators; `seen` holds what was counted before. */
function partBits(part, seen) {
    const once = (text, bits) => {
        const key = text.toLowerCase();
        if (seen.has(key)) return 1;
        seen.add(key);
        return bits;
    };
    const pieces = part.match(PIECES);
    if (pieces.length > 1 && pieces.some(isLetters) && !madeOfWords(pieces)) return once(part, randomBits(part));
    return pieces.reduce((sum, piece) => sum + once(piece, pieceBits(piece)), 0);
}

/** Signs standing for letters inside a word ("Sch4lke") cost an attacker a few bits, no more. */
function estimate(part, seen) {
    let swapped = 0;
    const plain = part.replace(/(?<=\p{L})[@431!0$57](?=\p{L})/gu, (sign) => {
        swapped += 1;
        return LOOKALIKES[sign];
    });
    const before = new Set(seen);
    const typed = partBits(part, seen);
    const pieces = plain.match(PIECES);
    if (!swapped || pieces.length > 3 || !madeOfWords(pieces)) return typed;
    return Math.min(typed, partBits(plain, before) + 2 * swapped);
}

/**
 * @returns {{bits: number, level: 0|1|2|3|4}} level: 0 very weak, 1 weak, 2 fair, 3 good, 4 strong
 */
export function passphraseStrength(passphrase) {
    const text = String(passphrase ?? "").normalize("NFC");
    if (!text) return { bits: 0, level: 0 };
    const plain = text.toLowerCase().replace(/[^\p{L}\p{Nd}]/gu, "");
    const known = [plain, plain.replace(/\d+$/u, ""), disguised(text)].some((word) => COMMON.has(word));
    if (known || new Set([...plain]).size <= 2) return { bits: Math.min(10, randomBits(text)), level: 0 };

    const seen = new Set();
    let bits = 0;
    for (const part of text.split(/[\s_\-.,;:]+/u).filter(Boolean)) bits += estimate(part, seen);
    if (hasSequence(text)) bits = Math.min(bits, 24);
    bits = Math.max(0, Math.min(bits, randomBits(text)));
    const level = bits < 28 ? 0 : bits < 40 ? 1 : bits < 56 ? 2 : bits < 72 ? 3 : 4;
    return { bits: Math.round(bits), level };
}
