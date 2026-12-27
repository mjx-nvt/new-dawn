import type { ReactNode } from "react";
import { brandFile, type Brand } from "../../kernel/bridge/brands";
import { footerLines, type FooterField } from "./footer";

/** One A4 sheet of a document in a brand: its header (logo, the two lines) and footer (the two
 *  blocks, their placeholders filled for this sheet) around `children`. */
export default function Sheet({
  brand,
  page,
  pages,
  date,
  logoSrc,
  children,
}: {
  brand: Brand;
  page: number;
  pages: number;
  date: string;
  /** The logo's URL when not the window's (the print page reads it from disk). */
  logoSrc?: string | null;
  children: ReactNode;
}) {
  const t = brand.tokens;
  const logo = logoSrc !== undefined ? logoSrc : brandFile(brand, t.logo);
  const lines = t.header_lines.filter((l) => l.trim());
  const values: Record<FooterField, string> = { organisation: brand.organisation || brand.name, date, page: String(page), pages: String(pages) };
  return (
    <section className="ndSheet">
      <header className="ndHeader" data-logo={t.logo_position}>
        {logo ? <img className="ndLogo" src={logo} alt="" /> : <span className="ndOrg">{brand.organisation || brand.name}</span>}
        {lines.length > 0 && (
          <div className="ndLines">
            {lines.map((line, i) => (
              <span key={i}>{line}</span>
            ))}
          </div>
        )}
      </header>
      <div className="ndBody">{children}</div>
      <footer className="ndFooter">
        <FooterBlock markup={t.footer_left} values={values} />
        {t.footer_right.trim() && <FooterBlock markup={t.footer_right} values={values} />}
      </footer>
    </section>
  );
}

function FooterBlock({ markup, values }: { markup: string; values: Record<FooterField, string> }) {
  return (
    <div>
      {footerLines(markup).map((runs, i) => (
        <div key={i}>
          {runs.length === 0
            ? "\u00a0"
            : runs.map((r, j) => {
                if ("field" in r) return <span key={j}>{values[r.field]}</span>;
                let node: ReactNode = r.text;
                if (r.italic) node = <em>{node}</em>;
                if (r.bold) node = <strong>{node}</strong>;
                // The PDF keeps the link; in the app a click stays put (the window never leaves New Dawn).
                return r.href ? <a key={j} href={r.href} onClick={(e) => e.preventDefault()}>{node}</a> : <span key={j}>{node}</span>;
              })}
        </div>
      ))}
    </div>
  );
}
