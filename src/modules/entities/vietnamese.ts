/** The letters a font must have to print Vietnamese (D-103): "Tiếng Việt ạ ế ữ ỗ đ" and their kin. */
export const VIETNAMESE = ["ạ", "ế", "ữ", "ỗ", "đ", "Đ", "ơ", "ư", "ă", "â", "ê", "ô"];

/** Which of the Vietnamese letters `family` lacks, in this window: each letter is drawn with two
 *  different fallbacks behind the font, and a width that changes means a fallback drew it. Null
 *  when the font isn't here at all (not on this Mac, or its file didn't load). */
export async function missingVietnamese(family: string): Promise<string[] | null> {
  const name = `"${family.replace(/"/g, "")}"`;
  await document.fonts.load(`40px ${name}`, VIETNAMESE.join("") + "Ta").catch(() => undefined);
  const ctx = document.createElement("canvas").getContext("2d");
  if (!ctx) return [];
  const width = (text: string, fallback: string) => {
    ctx.font = `40px ${name}, ${fallback}`;
    return ctx.measureText(text).width;
  };
  const drawnByFallback = (text: string) => width(text, "monospace") !== width(text, "serif");
  if (drawnByFallback("Ta")) return null;
  return VIETNAMESE.filter(drawnByFallback);
}
