import { getRouteApi, useNavigate } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import {
  brandFile,
  useBrandFontCss,
  useBrands,
  usePickBrandFont,
  usePickBrandLogo,
  useSaveBrand,
  type Brand,
  type BrandTokens,
  type FontChoice,
  type Labels,
  type LogoPosition,
} from "../../kernel/bridge/brands";
import { ENTITY_COLORS, entityPatch, useCopyEntityBrand, useCreateEntity, useEntities, useMergeEntities, useUpdateEntity, type Entity } from "../../kernel/bridge/entities";
import { useMeetingTypes } from "../../kernel/bridge/meetings";
import MenuButton from "../../kernel/shell/MenuButton";
import PageHeader from "../../kernel/shell/PageHeader";
import { DOC_CSS, brandVars } from "../minutes/docStyle";
import FooterEditor from "./FooterEditor";
import { missingVietnamese } from "./vietnamese";
import Sheet from "../minutes/Sheet";
import styles from "./EntityPage.module.css";

const route = getRouteApi("/shell/entities");

/** Fonts every brand can use: New Dawn's own (OFL, with Vietnamese) and this Mac's. */
const BUNDLED: [string, string][] = [
  ["be-vietnam-pro", "Be Vietnam Pro"],
  ["ibm-plex-sans", "IBM Plex Sans"],
  ["ibm-plex-serif", "IBM Plex Serif"],
  ["inter", "Inter"],
  ["noto-sans", "Noto Sans"],
  ["noto-serif", "Noto Serif"],
  ["playfair-display", "Playfair Display"],
  ["source-serif-4", "Source Serif 4"],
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

/** An entity's page (D-103): what its meetings are about — its name, colour and Default — and its
 *  brand, the look of the documents they make, beside a live first page of sample minutes. */
export default function EntityPage() {
  const { id } = route.useSearch();
  const navigate = useNavigate();
  const entities = useEntities(true);
  const all = entities.data ?? [];
  const active = all.filter((e) => !e.archived);
  const entity = all.find((e) => e.id === id) ?? active.find((e) => e.is_default) ?? active[0];
  const brand = useBrands().data?.find((b) => b.id === entity?.brand_id);
  const create = useCreateEntity();
  const update = useUpdateEntity();
  const merge = useMergeEntities();
  // A merge can't be undone (the merged entity is archived, empty): it asks first, beside the menu.
  const [merging, setMerging] = useState<Entity | null>(null);
  // Copying another entity's brand replaces the draft: the editor starts again from the saved one.
  const [copies, setCopies] = useState(0);
  const show = (next: string) => void navigate({ to: "/entities", search: { id: next }, replace: true });
  const error = create.error ?? update.error ?? merge.error;
  const newName = () => {
    const names = new Set(active.map((e) => e.name.toLowerCase()));
    let n = active.length + 1;
    while (names.has(`entity ${n}`)) n++;
    return `Entity ${n}`;
  };

  return (
    <div className="page">
      <PageHeader
        eyebrow="Entities"
        title={entity?.name ?? "Entities"}
        actions={
          <button type="button" className="btn btnPrimary" disabled={create.isPending} onClick={() => create.mutate({ name: newName(), color: "", meeting_type_id: null }, { onSuccess: (e) => show(e.id) })}>
            New entity
          </button>
        }
      />
      <p className="sectionSubtitle">What a meeting or project is about — usually a company. Its brand is how its minutes look.</p>
      <div className={styles.switcher}>
        <select className="input" aria-label="Entity" value={entity?.id ?? ""} onChange={(e) => (setMerging(null), show(e.target.value))}>
          {entity?.archived && <option value={entity.id}>{entity.name} — archived</option>}
          {active.map((e) => (
            <option key={e.id} value={e.id}>
              {e.name}
              {e.is_default ? " — Default" : ""}
            </option>
          ))}
        </select>
        {entity && (
          <MenuButton
            label={`More for ${entity.name}`}
            items={[
              ...active
                .filter((other) => other.id !== entity.id && !entity.archived)
                .map((other) => ({ label: `Merge into ${other.name}`, onSelect: () => setMerging(other) })),
              entity.archived
                ? { label: "Unarchive", onSelect: () => update.mutate({ id: entity.id, patch: entityPatch({ archived: false }) }) }
                : { label: "Archive", separator: active.length > 1, onSelect: () => update.mutate({ id: entity.id, patch: entityPatch({ archived: true }) }) },
            ]}
          />
        )}
        {entity && merging ? (
          <>
            <span className="fieldHint">
              Move {entity.meetings === 1 ? "its meeting" : `its ${entity.meetings} meetings`}, projects and tasks into {merging.name}? {entity.name} is archived, and this can't be undone.
            </span>
            <button type="button" className="btn btnGhost btnCompact" onClick={() => setMerging(null)}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btnCompact btnDangerFilled"
              disabled={merge.isPending}
              onClick={() => merge.mutate({ from: entity.id, into: merging.id }, { onSuccess: () => show(merging.id), onSettled: () => setMerging(null) })}
            >
              Merge into {merging.name}
            </button>
          </>
        ) : (
          entity && (
            <span className="fieldHint">
              {entity.archived ? "Archived · " : ""}
              {entity.meetings === 1 ? "1 meeting" : `${entity.meetings} meetings`}
            </span>
          )
        )}
      </div>
      {error && (
        <p className="formError" role="alert">
          {error.message}
        </p>
      )}
      {entity && brand ? (
        <Editor key={`${entity.id}:${copies}`} entity={entity} brand={brand} others={active.filter((e) => e.id !== entity.id)} onCopied={() => setCopies((n) => n + 1)} />
      ) : entities.isSuccess ? (
        <div className="group">
          {[0, 1].map((i) => (
            <div key={i} className={`groupRow ${styles.ghost}`}>
              <p className="rowHint ghostText">{i === 0 ? "No entities yet — add one for each company you work with" : "\u00a0"}</p>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}

/** The entity's own settings, saved as they change (the name when you leave it). */
function EntityGroup({ entity }: { entity: Entity }) {
  const types = useMeetingTypes();
  const update = useUpdateEntity();
  const [name, setName] = useState(entity.name);
  useEffect(() => setName(entity.name), [entity.name]);
  const change = (patch: Parameters<typeof entityPatch>[0]) => update.mutate({ id: entity.id, patch: entityPatch(patch) });
  return (
    <>
      <p className="groupTitle">Entity</p>
      <div className="group">
        <Field label="Name" hint="On its meetings, projects and tasks">
          <input
            className="input"
            value={name}
            maxLength={60}
            onChange={(e) => setName(e.target.value)}
            onBlur={() => name.trim() && name.trim() !== entity.name && change({ name: name.trim() })}
            onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
        </Field>
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Colour</p>
          </div>
          <div className={`rowControl ${styles.swatches}`} role="radiogroup" aria-label="Colour">
            {ENTITY_COLORS.map((c) => (
              <button key={c} type="button" role="radio" aria-checked={entity.color === c} aria-label={c} className={styles.swatch} style={{ background: `var(--${c})` }} onClick={() => change({ color: c })} />
            ))}
          </div>
        </div>
        <Field label="New meetings start as">
          <select className="input" value={entity.meeting_type_id ?? ""} onChange={(e) => change({ meeting_type_id: e.target.value })}>
            <option value="">The default meeting type</option>
            {types.data?.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </Field>
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Your Default</p>
            <p className="rowHint">Styles meetings with no entity, and gives your title outside a meeting</p>
          </div>
          <div className="rowControl">
            {entity.is_default ? (
              <span className="chip chipPrimary">Default</span>
            ) : (
              <button type="button" className="btn btnSecondary btnCompact" disabled={entity.archived || update.isPending} onClick={() => change({ is_default: true })}>
                Make the default
              </button>
            )}
          </div>
        </div>
      </div>
      {update.error && <p className="formError">{update.error.message}</p>}
    </>
  );
}

function Editor({ entity, brand, others, onCopied }: { entity: Entity; brand: Brand; others: Entity[]; onCopied: () => void }) {
  const save = useSaveBrand();
  const pickLogo = usePickBrandLogo();
  const pickFont = usePickBrandFont();
  const copy = useCopyEntityBrand();
  const fonts = useBrandFontCss(brand.id);
  const [from, setFrom] = useState("");
  const [organisation, setOrganisation] = useState(brand.organisation);
  const [tokens, setTokens] = useState<BrandTokens>(brand.tokens);
  // Files and fonts come back from the backend; the rest is the draft.
  useEffect(() => {
    setTokens((t) => ({ ...t, logo: brand.tokens.logo, logo_white: brand.tokens.logo_white, heading_font: brand.tokens.heading_font, body_font: brand.tokens.body_font }));
  }, [brand.tokens.logo, brand.tokens.logo_white, brand.tokens.heading_font, brand.tokens.body_font]);

  // Saved a moment after the last change.
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const queue = (next: { organisation?: string; tokens?: BrandTokens }) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => save.mutate({ id: brand.id, edit: { organisation: next.organisation ?? organisation, tokens: next.tokens ?? tokens } }), 600);
  };
  const set = (patch: Partial<BrandTokens>) => {
    const next = { ...tokens, ...patch };
    setTokens(next);
    queue({ tokens: next });
  };
  const preview: Brand = { ...brand, organisation, tokens };

  return (
    <div className={styles.columns}>
      <div className={styles.form}>
        <EntityGroup entity={entity} />

        <h2 className={`sectionTitle ${styles.brandTitle}`}>Brand</h2>
        <p className="sectionSubtitle">Optional: how {entity.name}'s minutes look. Left empty, they print plainly under its name.</p>
        <p className="groupTitle">Organisation</p>
        <div className="group">
          <Field label="As printed" hint="On the minutes when there's no logo, and in the footer's {organisation}">
            <input className="input" value={organisation} placeholder={entity.name} onChange={(e) => (setOrganisation(e.target.value), queue({ organisation: e.target.value }))} />
          </Field>
          <Field label="Copy brand from" hint="Its logo, colours, fonts, header, footer and signature replace these">
            <select className="input" value={from} onChange={(e) => setFrom(e.target.value)} disabled={others.length === 0}>
              <option value="">{others.length ? "Another entity…" : "No other entity"}</option>
              {others.map((o) => (
                <option key={o.id} value={o.id}>
                  {o.name}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="btn btnSecondary btnCompact"
              disabled={!from || copy.isPending}
              onClick={() => (clearTimeout(timer.current), copy.mutate({ from, to: entity.id }, { onSuccess: onCopied }))}
            >
              Copy
            </button>
          </Field>
        </div>
        {copy.error && <p className="formError">{copy.error.message}</p>}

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
          <Field label="Accent" hint={tokens.accent ? "Table header rows and the section titles' rule" : "Empty: made from the primary"}>
            <input className={styles.colour} type="color" value={tokens.accent || brand.palette.table} onChange={(e) => set({ accent: e.target.value.toUpperCase() })} />
            {tokens.accent && (
              <button type="button" className="btn btnGhost btnCompact" onClick={() => set({ accent: "" })}>
                Clear
              </button>
            )}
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
          <FontField label="Headings" fallback="Times" value={tokens.heading_font} loaded={fonts.data} onPick={(font) => set({ heading_font: font })} onFile={() => pickFont.mutate({ id: brand.id, heading: true })} />
          <FontField label="Body" fallback="the Mac's system font" value={tokens.body_font} loaded={fonts.data} onPick={(font) => set({ body_font: font })} onFile={() => pickFont.mutate({ id: brand.id, heading: false })} />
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
          {(["footer_left", "footer_right"] as const).map((key) => (
            <div key={key} className={`groupRow ${styles.footerRow}`}>
              <div className="rowText">
                <p className="rowLabel">{key === "footer_left" ? "Left" : "Right"}</p>
                <p className="rowHint">{key === "footer_left" ? "Your organisation, a date…" : "Address, website, phone — and the page number"}</p>
              </div>
              <FooterEditor value={tokens[key]} label={`Footer, ${key === "footer_left" ? "left" : "right"}`} onChange={(markup) => set({ [key]: markup })} />
            </div>
          ))}
        </div>

        <p className="groupTitle">Signature</p>
        <div className="group">
          <Field label="Prepared by" hint="Empty: your name from Settings">
            <input className="input" value={tokens.signature_name} onChange={(e) => set({ signature_name: e.target.value })} />
          </Field>
          <Field label="Your title" hint="As this entity's minutes sign it, and in your emails about it">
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
          <Field label="Reference prefix" hint="The minutes' number: PREFIX-DDMMYYYY-01">
            <input className="input" value={tokens.reference_prefix} maxLength={8} onChange={(e) => set({ reference_prefix: e.target.value })} />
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

function FontField({
  label,
  fallback,
  value,
  loaded,
  onPick,
  onFile,
}: {
  label: string;
  /** What prints a letter the font lacks (the document's own fallback). */
  fallback: string;
  value: FontChoice;
  /** The brand's @font-face rules, once loaded: an uploaded font is checked after them. */
  loaded: string | undefined;
  onPick: (font: FontChoice) => void;
  onFile: () => void;
}) {
  const key = `${value.kind}:${value.kind === "system" ? value.family : value.source}`;
  // A Mac's font or an uploaded one is checked for Vietnamese; New Dawn's have it (checked when bundled).
  const [missing, setMissing] = useState<string[] | null | undefined>(undefined);
  useEffect(() => {
    if (value.kind === "bundled" || (value.kind === "file" && loaded === undefined)) return setMissing(undefined);
    let live = true;
    void missingVietnamese(value.family).then((m) => live && setMissing(m));
    return () => void (live = false);
  }, [value.kind, value.family, loaded]);
  const hint =
    value.kind === "bundled"
      ? "Has every Vietnamese letter"
      : missing === undefined
        ? "Checking its Vietnamese letters…"
        : missing === null
          ? `Not found on this Mac: it prints in ${fallback}`
          : missing.length
            ? `Missing ${missing.join(" ")} — ${missing.length === 1 ? "it prints" : "they print"} in ${fallback}`
            : "Has every Vietnamese letter";
  return (
    <Field label={label} hint={hint}>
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
          <optgroup label="This entity's">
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
        <Sheet brand={brand} page={1} pages={3} date={date}>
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
