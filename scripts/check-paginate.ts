// Run: node --experimental-strip-types scripts/check-paginate.ts
import assert from "node:assert/strict";
import { SHEET, layout } from "../src/modules/minutes/paginate.ts";

const room = SHEET.bottom - SHEET.top;
const para = (h: number) => ({ h, mt: 0, mb: 10 });
const head = (h: number) => ({ h, mt: 20, mb: 8, keep: true });

// A heading that would end a sheet goes with the paragraph after it.
let { plan } = layout([para(room - 40), head(30), para(60)]);
assert.deepEqual(plan, [[{ block: 0 }], [{ block: 1 }, { block: 2 }]]);

// A table that doesn't fit splits between rows; the next sheet repeats its header.
const rows = Array.from({ length: 10 }, (_, k) => ({ top: k * 100, h: 100 }));
({ plan } = layout([para(room - 450), { h: 1000, mt: 0, mb: 0, parts: rows, header: 100 }]));
assert.deepEqual(plan, [[{ block: 0 }, { block: 1, from: 0, to: 4 }], [{ block: 1, from: 4, to: 10 }]]);

// A page break starts a new sheet.
({ plan } = layout([para(50), { h: 0, mt: 0, mb: 0, breaks: true }, para(50)]));
assert.equal(plan.length, 2);
console.log("paginate ok");
