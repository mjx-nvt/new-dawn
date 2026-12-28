// The brand footer's markup (D-103): parsing, filling and the editor's round trip.
// node --experimental-strip-types scripts/check-footer.ts
import assert from "node:assert/strict";
import { footerDoc, footerLines, footerMarkup } from "../src/modules/minutes/footer.ts";

const old = "Fabrikam\n12 Lotus Street, HCMC\nPage {page} / {pages} · Trang {page} / {pages}";
assert.deepEqual(footerLines(old)[2], [{ text: "Page " }, { field: "page" }, { text: " / " }, { field: "pages" }, { text: " · Trang " }, { field: "page" }, { text: " / " }, { field: "pages" }]);
assert.equal(footerMarkup(footerDoc(old)), old, "a plain footer survives the editor as it was");

const rich = "**Majoris** *Digital* ***both*** [majoris.vn](https://majoris.vn) {organisation}\n\nA \\*star\\* and \\{braces\\}";
assert.deepEqual(footerLines(rich)[0], [
  { text: "Majoris", bold: true },
  { text: " " },
  { text: "Digital", italic: true },
  { text: " " },
  { text: "both", bold: true, italic: true },
  { text: " " },
  { text: "majoris.vn", href: "https://majoris.vn" },
  { text: " " },
  { field: "organisation" },
]);
assert.deepEqual(footerLines(rich)[1], [], "an empty line stays a line");
assert.deepEqual(footerLines(rich)[2], [{ text: "A " }, { text: "*" }, { text: "star" }, { text: "*" }, { text: " and " }, { text: "{" }, { text: "braces" }, { text: "}" }]);
assert.equal(footerMarkup(footerDoc(rich)), rich, "rich text survives the editor");
assert.equal(footerMarkup(footerDoc("")), "");
console.log("footer: ok");
