import type { ReactNode } from "react";
import { brandFile, type Brand, type Labels } from "../../kernel/bridge/brands";
import { fillFooter, pageLabel } from "./docStyle";

/** One A4 sheet of a document in a brand: its header (logo, the two lines) and footer (the two
 *  blocks and the page number) around `children`. */
export default function Sheet({
  brand,
  labels,
  page,
  pages,
  date,
  logoSrc,
  children,
}: {
  brand: Brand;
  labels: Labels;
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
        <span>{fillFooter(t.footer_left, brand, date)}</span>
        {t.footer_right.trim() && <span>{fillFooter(t.footer_right, brand, date)}</span>}
        <span className="ndPage">{pageLabel(labels, page, pages)}</span>
      </footer>
    </section>
  );
}
