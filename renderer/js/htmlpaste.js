// Text from a web page or an office program arrives as HTML beside the plain text. This turns that
// HTML into the page format: headings, bold, italic, links, lists, tables and code. The HTML is
// only read (an inert document: nothing in it runs or loads); what is not understood stays text.

/** Spreadsheets put only the rows on the clipboard, without the table around them. */
const TABLE_PART = /^(?:\s|<!--[\s\S]*?-->|<\/?col(?:group)?\b[^>]*>)*<(?:tr|td|th|tbody|thead)\b/i;
/** Longer HTML is left alone and pasted as plain text. */
const MAX_HTML = 2_000_000;
const SKIPPED = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "IFRAME", "OBJECT", "SVG", "HEAD", "TITLE", "BUTTON", "SELECT", "TEXTAREA", "IMG", "VIDEO", "AUDIO", "CANVAS"]);
const BLOCKS = new Set(["P", "DIV", "SECTION", "ARTICLE", "MAIN", "HEADER", "FOOTER", "ASIDE", "NAV", "FIGURE", "FIGCAPTION", "DL", "DT", "DD", "FORM", "FIELDSET", "ADDRESS", "DETAILS", "SUMMARY", "CAPTION", "CENTER"]);
/** Only HTML that carries some structure is worth converting; the rest is as good as its plain text. */
const MEANINGFUL = "h1,h2,h3,h4,h5,h6,ul,ol,li,table,a[href],b,strong,i,em,s,del,strike,mark,code,pre,blockquote,hr,[style*='font-weight']";
const MARKS = { STRONG: "**", B: "**", EM: "//", I: "//", CITE: "//", DEL: "~~", S: "~~", STRIKE: "~~", MARK: "__" };

const style = (element, name) => new RegExp(`(?:^|;)\\s*${name}\\s*:\\s*([^;]+)`, "i").exec(element.getAttribute("style") ?? "")?.[1].trim().toLowerCase() ?? "";

const hidden = (element) => SKIPPED.has(element.tagName) || element.hasAttribute("hidden") || style(element, "display") === "none";

/** An address that may stand in a page as a link. */
function address(element) {
    const href = (element.getAttribute("href") ?? "").trim();
    return /^(https?:\/\/|mailto:)[^\s]+$/i.test(href) ? href.replace(/\|/g, "%7C").replace(/\]/g, "%5D") : null;
}

/** Puts `mark` around the words of every line; spaces stay outside. */
function around(text, open, close = open) {
    return text
        .split("\n")
        .map((line) => {
            const [, before, words, after] = /^(\s*)([\s\S]*?)(\s*)$/.exec(line);
            // A line that holds the mark already would be cut apart by it.
            if (!words || words.includes(open) || (open === "//" && /\/\/|:$/.test(words))) return line;
            return `${before}${open}${words}${close}${after}`;
        })
        .join("\n");
}

/** The marks an element adds to its text, from its name and its own style. */
function marksOf(element) {
    const weight = style(element, "font-weight");
    const marks = new Set();
    const named = MARKS[element.tagName];
    const heavy = weight === "bold" || weight === "bolder" || Number(weight) >= 600;
    // Some editors wrap everything in <b style="font-weight:normal">.
    if (named && !(named === "**" && weight && !heavy)) marks.add(named);
    if (element.tagName === "SPAN") {
        if (heavy) marks.add("**");
        if (style(element, "font-style") === "italic") marks.add("//");
        if (style(element, "text-decoration").includes("line-through")) marks.add("~~");
    }
    return [...marks];
}

function inline(node, active) {
    if (node.nodeType === 3) return node.textContent.replace(/[\s ]+/g, " ");
    if (node.nodeType !== 1 || hidden(node)) return "";
    const tag = node.tagName;
    if (tag === "BR") return "\n";
    if (tag === "INPUT") return "";
    const children = (marks) => [...node.childNodes].map((child) => inline(child, marks)).join("");
    if (tag === "CODE" || tag === "KBD" || tag === "SAMP" || tag === "TT") {
        const text = node.textContent.replace(/\s+/g, " ");
        return text.includes("''") ? text : around(text, "''");
    }
    if (tag === "A") {
        const url = address(node);
        const label = children(active).replace(/\s+/g, " ").trim();
        if (!url) return children(active);
        if (!label || label === url || `${label}/` === url) return url;
        return `[[${url}|${label.replace(/\]\]/g, "] ]")}]]`;
    }
    if (tag === "SUB" || tag === "SUP") {
        const text = children(active).trim();
        return text && !/[{}\n]/.test(text) ? `${tag === "SUB" ? "_" : "^"}{${text}}` : text;
    }
    const added = marksOf(node).filter((mark) => !active.includes(mark));
    return added.reduce((text, mark) => around(text, mark), children([...active, ...added]));
}

/** One table cell on one line. */
const cell = (element) => inline(element, []).trim().replace(/\\/g, "\\\\").replace(/\|/g, "\\|").replace(/\n+/g, "\\n") || " ";

function table(element) {
    const rows = [...element.querySelectorAll("tr")]
        .filter((row) => row.closest("table") === element && !hidden(row))
        .map((row) => [...row.children].filter((child) => /^T[HD]$/.test(child.tagName)).map(cell))
        .filter((row) => row.length);
    const columns = Math.max(0, ...rows.map((row) => row.length));
    if (!rows.length) return "";
    // A table of one column or one row is page layout, not data.
    if (columns < 2 || rows.length < 2) return rows.map((row) => row.join(" ").trim()).join("\n");
    const line = (row) => `| ${Array.from({ length: columns }, (_, i) => row[i] ?? " ").join(" | ")} |`;
    return [line(rows[0].map((text) => text.replace(/\*\*/g, ""))), `|${":--|".repeat(columns)}`, ...rows.slice(1).map(line)].join("\n");
}

function list(element, depth) {
    const lines = [];
    let number = Number(element.getAttribute("start")) || 1;
    for (const item of element.children) {
        if (hidden(item)) continue;
        if (item.tagName === "UL" || item.tagName === "OL") {
            lines.push(list(item, depth + 1));
            continue;
        }
        const nested = [...item.children].filter((child) => child.tagName === "UL" || child.tagName === "OL");
        const own = [...item.childNodes].filter((child) => !nested.includes(child));
        const text = own.map((child) => inline(child, [])).join("").replace(/\s*\n\s*/g, " ").replace(/ {2,}/g, " ").trim();
        const box = item.querySelector(":scope > input[type=checkbox], :scope > p > input[type=checkbox]");
        const bullet = box ? (box.hasAttribute("checked") ? "[*]" : "[ ]") : element.tagName === "OL" ? `${number}.` : "*";
        if (text) {
            lines.push(`${"\t".repeat(depth)}${bullet} ${text}`);
            number += 1;
        }
        for (const child of nested) lines.push(list(child, depth + 1));
    }
    return lines.filter(Boolean).join("\n");
}

/** The blocks below `element`, in order. */
function blocks(element, out) {
    let loose = "";
    const flush = () => {
        const text = loose.split("\n").map((line) => line.replace(/ {2,}/g, " ").trim()).join("\n").replace(/^\n+|\n+$/g, "");
        if (text) out.push(text);
        loose = "";
    };
    const add = (text) => {
        flush();
        if (text) out.push(text);
    };
    for (const node of element.childNodes) {
        if (node.nodeType !== 1) {
            loose += inline(node, []);
            continue;
        }
        if (hidden(node)) continue;
        const tag = node.tagName;
        // A part of a list copied from a page arrives as items without their list.
        if (tag === "LI") {
            if (node.previousElementSibling?.tagName === "LI") continue;
            const items = [];
            for (let item = node; item?.tagName === "LI"; item = item.nextElementSibling) items.push(item);
            add(list({ children: items, tagName: "UL", getAttribute: () => null }, 0));
        } else if (/^H[1-6]$/.test(tag)) {
            const text = inline(node, ["**"]).replace(/\s+/g, " ").trim();
            const signs = "=".repeat(7 - Math.min(Number(tag[1]), 5));
            add(text && `${signs} ${text} ${signs}`);
        } else if (tag === "UL" || tag === "OL") add(list(node, 0));
        else if (tag === "TABLE") add(table(node));
        else if (tag === "PRE") {
            const code = node.textContent.replace(/\r\n?/g, "\n").replace(/^\n+|\n+$/g, "");
            add(code && !/^\t*'''\s*$/m.test(code) ? `'''\n${code}\n'''` : code);
        } else if (tag === "HR") add("-".repeat(20));
        else if (tag === "BLOCKQUOTE") {
            const inner = [];
            blocks(node, inner);
            add(inner.join("\n\n").replace(/^(?=.)/gm, "\t"));
        } else if (BLOCKS.has(tag) || [...node.children].some((child) => BLOCKS.has(child.tagName) || /^(H[1-6]|UL|OL|TABLE|PRE|BLOCKQUOTE)$/.test(child.tagName))) {
            flush();
            blocks(node, out);
        } else loose += inline(node, []);
    }
    flush();
}

/**
 * The HTML as page text, or null when the plain text is the better choice: no structure in it,
 * code from an editor, too large, or nothing readable came out.
 */
export function markupFromHtml(html) {
    if (!html || html.length > MAX_HTML) return null;
    const source = TABLE_PART.test(html) ? `<table>${html}</table>` : html;
    const body = new DOMParser().parseFromString(source, "text/html").body;
    if (!body || !body.querySelector(MEANINGFUL)) return null;
    // Editors for program code send styled text in which every space counts.
    const first = body.firstElementChild;
    if (first && style(first, "white-space").startsWith("pre") && !first.querySelector("h1,h2,h3,ul,ol,table")) return null;
    const out = [];
    blocks(body, out);
    return out.join("\n\n").replace(/\n{3,}/g, "\n\n") || null;
}

/** Whether a text typed at `position` of `text` lies in a code block or a table, where marks have no place. */
export function plainOnly(text, position) {
    const before = text.slice(0, position);
    const fences = before.match(/^\t*'''[ \t]*$/gm)?.length ?? 0;
    const line = before.slice(before.lastIndexOf("\n") + 1);
    return fences % 2 === 1 || line.trimStart().startsWith("|");
}

/** Starts a line of its own: a heading, list, table or code block. */
const BLOCK_START = /^(\t*(\*|\[[ *x<>]\]|\d+\.) |=+ |\||'{3}|-{5}|\t)/;

/** `markup` with the line breaks it needs when it replaces `text` from `from` to `to`. */
export function placed(markup, text, from, to) {
    const lines = markup.split("\n");
    const before = from > 0 && text[from - 1] !== "\n" && BLOCK_START.test(lines[0]) ? "\n" : "";
    const after = to < text.length && text[to] !== "\n" && BLOCK_START.test(lines.at(-1)) ? "\n" : "";
    return `${before}${markup}${after}`;
}

/**
 * What goes into the page for a clipboard that holds `plain` text and maybe `html`; `asPlain`
 * keeps the text as it is.
 */
export function pasted(plain, html, text, from, to) {
    const markup = plainOnly(text, from) ? null : markupFromHtml(html);
    return markup === null ? String(plain ?? "").replace(/\r\n?/g, "\n") : placed(markup, text, from, to);
}
