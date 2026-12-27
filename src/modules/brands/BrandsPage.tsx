import { getRouteApi, useNavigate } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import {
  brandFile,
  useBrandFontCss,
  useBrands,
  useCreateBrand,
  useDeleteBrand,
  useDuplicateBrand,
  usePickBrandFont,
  usePickBrandLogo,
  useSaveBrand,
  useSetDefaultBrand,
  type Brand,
  type BrandTokens,
  type FontChoice,
  type Labels,
  type LogoPosition,
} from "../../kernel/bridge/brands";
import MenuButton from "../../kernel/shell/MenuButton";
import PageHeader from "../../kernel/shell/PageHeader";
import { DOC_CSS, brandVars } from "../minutes/docStyle";
import Sheet from "../minutes/Sheet";
import styles from "./BrandsPage.module.css";

const route = getRouteApi("/shell/brands");

/** Fonts every brand can use: New Dawn's own (OFL, with Vietnamese) and this Mac's. */
const BUNDLED: [string, string][] = [
  ["be-vietnam-pro", "Be Vietnam Pro"],
  ["inter", "Inter"],
  ["noto-serif", "Noto Serif"],
  ["playfair-display", "Playfair Display"],
];
const SYSTEM = ["Palatino", "Arial", "Helvetica Neue", "Georgia", "Times New Roman", "Avenir Next", "Optima"];
const LABELS: [Labels, string][] = [
  ["en_vi", "EN · VI"],
  ["en", "English"],
  ["vi", "Tiếng Việt"],
];
const POSITIONS: [LogoPosition, string][] = [
  ["left", "Left"],
  ["center", "Centre"],
  ["right", "Right"],
];

/** Brands (D-098), like email signatures: the look of every document a meeting makes — edited here
 *  beside a live first page of sample minutes. */
export default function BrandsPage() {
  const { id } = route.useSearch();
  const navigate = useNavigate();
  const brands = useBrands();
  const brand = brands.data?.find((b) => b.id === id) ?? brands.data?.[0];
  const create = useCreateBrand();
  const duplicate = useDuplicateBrand();
  const remove = useDeleteBrand();
  // Deleting loses the brand's settings (its files go to the Trash): it asks first, beside the menu.
  const [deleting, setDeleting] = useState(false);
  const setDefault = useSetDefaultBrand();
  const show = (next: string) => void navigate({ to: "/brands", search: { id: next }, replace: true });
  const error = create.error ?? duplicate.error ?? remove.error ?? setDefault.error;

  return (
    <div className="page">
      <PageHeader
        eyebrow="Documents"
        title="Brands"
        actions={
          <button
            type="button"
            className="btn btnPrimary"
            disabled={create.isPending}
            onClick={() => create.mutate(`Brand ${(brands.data?.length ?? 0) + 1}`, { onSuccess: (b) => show((b as Brand).id) })}
          >
            New brand
          </button>
        }
      />
      <p className="sectionSubtitle">
        A brand is how a meeting's minutes look: logo, colours, fonts, header and footer, and how you sign them. Each entity has a brand.
      </p>
      <div className={styles.switcher}>
        <select className="input" aria-label="Brand" value={brand?.id ?? ""} onChange={(e) => {
            setDeleting(false);
            show(e.target.value);
          }}>
          {brands.data?.map((b) => (
            <option key={b.id} value={b.id}>
              {b.name}
              {b.is_default ? " — default" : ""}
            </option>
          ))}
        </select>
        {brand && (
          <MenuButton
            items={[
              { label: "Duplicate", onSelect: () => duplicate.mutate(brand.id, { onSuccess: (b) => show((b as Brand).id) }) },
              { label: "Make the default", disabled: brand.is_default, onSelect: () => setDefault.mutate(brand.id) },
              {
                label: brand.entities > 0 ? `Delete (used by ${brand.entities} ${brand.entities === 1 ? "entity" : "entities"})` : "Delete",
                danger: true,
                separator: true,
                disabled: brand.entities > 0 || (brands.data?.length ?? 0) < 2,
                onSelect: () => setDeleting(true),
              },
            ]}
          />
        )}
        {brand && deleting ? (
          <>
            <span className="fieldHint">Delete “{brand.name}”? Its logo and fonts go to the Trash.</span>
            <button type="button" className="btn btnGhost btnCompact" onClick={() => setDeleting(false)}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btnCompact btnDangerFilled"
              disabled={remove.isPending}
              onClick={() =>
                remove.mutate(brand.id, {
                  onSuccess: () => show(brands.data?.find((b) => b.id !== brand.id)?.id ?? ""),
                  onSettled: () => setDeleting(false),
                })
              }
            >
              Delete
            </button>
          </>
        ) : (
          brand && <span className="fieldHint">{brand.entities === 1 ? "Used by 1 entity" : `Used by ${brand.entities} entities`}</span>
        )}
      </div>
      {error && (
        <p className="formError" role="alert">
          {error.message}
        </p>
      )}
      {brand ? <Editor key={brand.id} brand={brand} /> : <p className="ghostText">No brand yet — make one.</p>}
    </div>
  );
}

function Editor({ brand }: { brand: Brand }) {
  const save = useSaveBrand();
  const pickLogo = usePickBrandLogo();
  const pickFont = usePickBrandFont();
  const [name, setName] = useState(brand.name);
  const [organisation, setOrganisation] = useState(brand.organisation);
  const [tokens, setTokens] = useState<BrandTokens>(brand.tokens);
  // Files and fonts come back from the backend; the rest is the draft.
  useEffect(() => {
    setTokens((t) => ({ ...t, logo: brand.tokens.logo, logo_white: brand.tokens.logo_white, heading_font: brand.tokens.heading_font, body_font: brand.tokens.body_font }));
  }, [brand.tokens.logo, brand.tokens.logo_white, brand.tokens.heading_font, brand.tokens.body_font]);

  // Saved a moment after the last change.
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const queue = (next: { name?: string; organisation?: string; tokens?: BrandTokens }) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(
      () => save.mutate({ id: brand.id, edit: { name: next.name ?? name, organisation: next.organisation ?? organisation, tokens: next.tokens ?? tokens } }),
      600,
    );
  };
  const set = (patch: Partial<BrandTokens>) => {
    const next = { ...tokens, ...patch };
    setTokens(next);
    queue({ tokens: next });
  };
  const preview: Brand = { ...brand, name, organisation, tokens };

  return (
    <div className={styles.columns}>
      <div className={styles.form}>
        <p className="groupTitle">Identity</p>
        <div className="group">
          <Field label="Name" hint="What you call it (the brand picker shows it)">
            <input className="input" value={name} onChange={(e) => (setName(e.target.value), queue({ name: e.target.value }))} />
          </Field>
          <Field label="Organisation" hint="On the minutes when there's no logo, and in the footer's {organisation}">
            <input className="input" value={organisation} onChange={(e) => (setOrganisation(e.target.value), queue({ organisation: e.target.value }))} />
          </Field>
          <Field label="Reference prefix" hint="The minutes' number: PREFIX-DDMMYYYY-01">
            <input className="input" value={tokens.reference_prefix} maxLength={8} onChange={(e) => set({ reference_prefix: e.target.value })} />
          </Field>
        </div>

        <p className="groupTitle">Logo</p>
        <div className="group">
          <div className="groupRow">
            <div className="rowText">
              <p className="rowLabel">Logo</p>
              <p className="rowHint">SVG or PNG; a white version is made from it</p>
            </div>
            <div className="rowControl">
              {brandFile(brand, tokens.logo) && <img className={styles.thumb} src={brandFile(brand, tokens.logo)!} alt="" />}
              <button type="button" className="btn btnSecondary btnCompact" onClick={() => pickLogo.mutate({ id: brand.id, white: false })}>
                {tokens.logo ? "Change…" : "Choose…"}
              </button>
              {tokens.logo && (
                <button type="button" className="btn btnGhost btnCompact" onClick={() => pickLogo.mutate({ id: brand.id, white: false, remove: true })}>
                  Remove
                </button>
              )}
            </div>
          </div>
          <div className="groupRow">
            <div className="rowText">
              <p className="rowLabel">White logo</p>
              <p className="rowHint">For dark backgrounds — made for you, or your own</p>
            </div>
            <div className="rowControl">
              {brandFile(brand, tokens.logo_white) && <img className={`${styles.thumb} ${styles.onDark}`} src={brandFile(brand, tokens.logo_white)!} alt="" />}
              <button type="button" className="btn btnSecondary btnCompact" onClick={() => pickLogo.mutate({ id: brand.id, white: true })}>
                Choose…
              </button>
            </div>
          </div>
          <Field label="Position">
            <div className="segmented" role="group" aria-label="Logo position">
              {POSITIONS.map(([value, label]) => (
                <button key={value} type="button" aria-pressed={tokens.logo_position === value} onClick={() => set({ logo_position: value })}>
                  {label}
                </button>
              ))}
            </div>
          </Field>
          <Field label="Height" hint={`${Math.round(tokens.logo_height_mm ?? 14)} mm`}>
            <input type="range" min={8} max={30} step={1} value={tokens.logo_height_mm ?? 14} onChange={(e) => set({ logo_height_mm: Number(e.target.value) })} />
          </Field>
        </div>
        {pickLogo.error && <p className="formError">{pickLogo.error.message}</p>}

        <p className="groupTitle">Colours</p>
        <div className="group">
          <Field label="Primary" hint="Titles, table headers and lines are made from it">
            <input className={styles.colour} type="color" value={tokens.primary} onChange={(e) => set({ primary: e.target.value.toUpperCase() })} />
          </Field>
          <Field label="Text">
            <input className={styles.colour} type="color" value={tokens.text} onChange={(e) => set({ text: e.target.value.toUpperCase() })} />
          </Field>
          <div className="groupRow">
            <div className={styles.swatches} aria-label="The colours made from the primary">
              {[brand.palette.deep, brand.palette.accent, brand.palette.tint78, brand.palette.tint88, brand.palette.tint93, brand.palette.tint97].map((c) => (
                <span key={c} style={{ background: c }} title={c} />
              ))}
            </div>
          </div>
        </div>

        <p className="groupTitle">Fonts</p>
        <div className="group">
          <FontField label="Headings" value={tokens.heading_font} onPick={(font) => set({ heading_font: font })} onFile={() => pickFont.mutate({ id: brand.id, heading: true })} />
          <FontField label="Body" value={tokens.body_font} onPick={(font) => set({ body_font: font })} onFile={() => pickFont.mutate({ id: brand.id, heading: false })} />
        </div>
        {pickFont.error && <p className="formError">{pickFont.error.message}</p>}

        <p className="groupTitle">Header</p>
        <div className="group">
          {[0, 1].map((i) => (
            <Field key={i} label={`Line ${i + 1}`} hint={i === 0 ? "Beside the logo — a slogan, a department" : "A second line (another language?)"}>
              <input
                className="input"
                value={tokens.header_lines[i] ?? ""}
                onChange={(e) => {
                  const lines = [...tokens.header_lines];
                  lines[i] = e.target.value;
                  set({ header_lines: lines });
                }}
              />
            </Field>
          ))}
        </div>

        <p className="groupTitle">Footer</p>
        <div className="group">
          <Field label="Left" hint="Several lines; {organisation} and {date} are filled in">
            <textarea className="input" rows={3} value={tokens.footer_left} onChange={(e) => set({ footer_left: e.target.value })} />
          </Field>
          <Field label="Right" hint="Address, website, phone… (the page number is always last)">
            <textarea className="input" rows={3} value={tokens.footer_right} onChange={(e) => set({ footer_right: e.target.value })} />
          </Field>
        </div>

        <p className="groupTitle">Signature</p>
        <div className="group">
          <Field label="Prepared by" hint="Empty: your name from Settings">
            <input className="input" value={tokens.signature_name} onChange={(e) => set({ signature_name: e.target.value })} />
          </Field>
          <Field label="Your title" hint="As this brand's minutes sign it">
            <input className="input" value={tokens.signature_title} onChange={(e) => set({ signature_title: e.target.value })} />
          </Field>
        </div>

        <p className="groupTitle">Document</p>
        <div className="group">
          <Field label="Labels" hint="The minutes' headings and field names">
            <div className="segmented" role="group" aria-label="Labels">
              {LABELS.map(([value, label]) => (
                <button key={value} type="button" aria-pressed={tokens.labels === value} onClick={() => set({ labels: value })}>
                  {label}
                </button>
              ))}
            </div>
          </Field>
          <Field label="Classification">
            <input className="input" value={tokens.classification} onChange={(e) => set({ classification: e.target.value })} />
          </Field>
        </div>
        {save.error && (
          <p className="formError" role="alert">
            {save.error.message}
          </p>
        )}
      </div>
      <div className={styles.preview} aria-label="Preview of the first page">
        <Preview brand={preview} />
      </div>
    </div>
  );
}

function Field({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <label className="groupRow">
      <div className="rowText">
        <p className="rowLabel">{label}</p>
        {hint && <p className="rowHint">{hint}</p>}
      </div>
      <div className={`rowControl ${styles.control}`}>{children}</div>
    </label>
  );
}

function FontField({ label, value, onPick, onFile }: { label: string; value: FontChoice; onPick: (font: FontChoice) => void; onFile: () => void }) {
  const key = `${value.kind}:${value.kind === "system" ? value.family : value.source}`;
  return (
    <Field label={label}>
      <select
        className="input"
        value={key}
        onChange={(e) => {
          const [kind, rest] = [e.target.value.split(":")[0], e.target.value.slice(e.target.value.indexOf(":") + 1)];
          if (kind === "add") return onFile();
          if (kind === "bundled") onPick({ kind: "bundled", source: rest, family: BUNDLED.find(([id]) => id === rest)?.[1] ?? rest });
          if (kind === "system") onPick({ kind: "system", source: "", family: rest });
        }}
      >
        <optgroup label="New Dawn's (with Vietnamese)">
          {BUNDLED.map(([id, family]) => (
            <option key={id} value={`bundled:${id}`}>
              {family}
            </option>
          ))}
        </optgroup>
        <optgroup label="On this Mac">
          {SYSTEM.map((family) => (
            <option key={family} value={`system:${family}`}>
              {family}
            </option>
          ))}
          {value.kind === "system" && !SYSTEM.includes(value.family) && <option value={key}>{value.family}</option>}
        </optgroup>
        {value.kind === "file" && (
          <optgroup label="This brand's">
            <option value={key}>{value.family}</option>
          </optgroup>
        )}
        <option value="add:">Add a font file…</option>
      </select>
    </Field>
  );
}

/** The first page of sample minutes in the brand, as it will print. */
function Preview({ brand }: { brand: Brand }) {
  const fonts = useBrandFontCss(brand.id);
  const t = brand.tokens;
  const en = t.labels !== "vi";
  const vi = t.labels !== "en";
  const both = (v: string, e: string) => (en && vi ? `${e} · ${v}` : en ? e : v);
  const date = new Date().toLocaleDateString("en-GB");
  return (
    <div className={styles.paper}>
      <style>{DOC_CSS + (fonts.data ?? "")}</style>
      <div className="ndDoc" style={brandVars(brand)}>
        <Sheet brand={brand} labels={t.labels} page={1} pages={3} date={date}>
          <p className="ndEyebrow">{both("Biên bản họp", "Meeting minutes")}</p>
          <h1>Weekly partner sync</h1>
          <table data-kind="facts">
            <tbody>
              <tr>
                <th>{both("Thời gian", "Date & time")}</th>
                <td>{date} — 10:00–11:30</td>
              </tr>
              <tr>
                <th>{both("Người lập", "Minute-taker")}</th>
                <td>
                  {t.signature_name || "You"}
                  {t.signature_title ? ` — ${t.signature_title}` : ""}
                </td>
              </tr>
              <tr>
                <th>{both("Số hiệu", "Reference")}</th>
                <td>{`${t.reference_prefix || "BB"}-${date.replace(/\//g, "")}-01`}</td>
              </tr>
              <tr>
                <th>{both("Phân loại", "Classification")}</th>
                <td>{t.classification}</td>
              </tr>
            </tbody>
          </table>
          <h2>1. {both("Tóm tắt", "Summary")}</h2>
          <p>The partners agreed the pilot's scope and its first milestone; the budget is confirmed for the first quarter.</p>
          <h2>2. {both("Quyết định", "Decisions")}</h2>
          <table data-kind="decisions">
            <thead>
              <tr>
                <th>#</th>
                <th>{both("Quyết định", "Decision")}</th>
                <th>{both("Người quyết định", "Decided by")}</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>QĐ-01</td>
                <td>Start the pilot on 15 January</td>
                <td>Lan Tran</td>
              </tr>
              <tr>
                <td>QĐ-02</td>
                <td>Weekly status every Monday</td>
                <td>Minh Le</td>
              </tr>
            </tbody>
          </table>
        </Sheet>
      </div>
    </div>
  );
}
