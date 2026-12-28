// Checks that every Persian text of the window has an English one in gui/ui/lang.js: node test/lang.mjs
import fs from "node:fs";

const read = (name) => fs.readFileSync(new URL(`../gui/ui/${name}`, import.meta.url), "utf8");
const persian = /[\u0600-\u06ff]/;
const used = new Set();
const problems = [];

const js = read("app.js");
const skipped = /\/\/.*|\/\*[^]*?\*\/|"(?:\\.|[^"\\])*"|(?<=[(,=[!&|?:]\s*)\/(?:\\.|\[(?:\\.|[^\]\\])*\]|[^/\\\n])+\//y;
/** Reads code up to the brace that ends it, or up to the end. */
function code(i) {
  for (let depth = 0; i < js.length; i++) {
    skipped.lastIndex = i;
    const [part] = skipped.exec(js) ?? [];
    if (part) {
      if (part[0] === '"' && persian.test(part) && !['"فارسی"', '"۰۱۲۳۴۵۶۷۸۹"'].includes(part)) problems.push(`without the tag t: ${part}`);
      i += part.length - 1;
    } else if (js[i] === "`") i = template(i + 1, /\Wt$/.test(js.slice(i - 2, i)));
    else if (js[i] === "{") depth++;
    else if (js[i] === "}" && !depth--) return i;
  }
}
/** Reads a template up to its last mark. */
function template(i, tagged) {
  let key = "";
  for (let values = 0; js[i] !== "`"; i++) {
    if (js.startsWith("${", i)) {
      key += `{${values++}}`;
      i = code(i + 2);
    } else key += js[i] === "\\" ? js[i] + js[++i] : js[i];
  }
  if (tagged) used.add(key);
  else if (persian.test(key)) problems.push(`without the tag t: ${key}`);
  return i;
}
code(0);

const html = (read("index.html") + read("message.html")).matchAll(/>([^<>]+)<|(?:aria-label|title|placeholder)="([^"]+)"/g);
for (const [, text, attribute] of html) if (persian.test(text ?? attribute)) used.add((text ?? attribute).trim());

const known = new Set([...read("lang.js").matchAll(/^ {2}"(.*?)": "/gm)].map((match) => match[1]));
for (const text of used) if (!known.has(text)) problems.push(`not translated: ${text}`);
for (const text of known) if (!used.has(text)) problems.push(`not used any more: ${text}`);
console.log(problems.join("\n") || `${used.size} texts, all translated`);
process.exitCode = problems.length ? 1 : 0;
