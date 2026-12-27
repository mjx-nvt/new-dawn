import { EditorContent, Node, mergeAttributes, useEditor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { useState } from "react";
import { FOOTER_FIELDS, footerDoc, footerMarkup, type FooterField } from "../minutes/footer";
import styles from "./EntityPage.module.css";

const FIELD_LABEL: Record<FooterField, string> = { organisation: "Organisation", date: "Date", page: "Page no.", pages: "Page count" };

/** A placeholder, as a chip in the editor: filled per sheet when printed. */
const FooterFieldNode = Node.create({
  name: "footerField",
  group: "inline",
  inline: true,
  atom: true,
  addAttributes: () => ({ name: { default: "page" } }),
  parseHTML: () => [{ tag: "span[data-field]", getAttrs: (el: HTMLElement) => ({ name: el.getAttribute("data-field") }) }],
  renderHTML: ({ node, HTMLAttributes }) => [
    "span",
    mergeAttributes(HTMLAttributes, { "data-field": node.attrs.name, class: `chip ${styles.fieldChip}` }),
    FIELD_LABEL[node.attrs.name as FooterField] ?? String(node.attrs.name),
  ],
  renderText: ({ node }) => `{${String(node.attrs.name)}}`,
});

/** One footer block (D-103): lines of rich text — bold, italic, a link — and the placeholders as
 *  chips; kept as the brand's footer markup (`minutes/footer.ts`). */
export default function FooterEditor({ value, label, onChange }: { value: string; label: string; onChange: (markup: string) => void }) {
  const [href, setHref] = useState<string | null>(null);
  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        heading: false,
        blockquote: false,
        bulletList: false,
        orderedList: false,
        listItem: false,
        listKeymap: false,
        codeBlock: false,
        code: false,
        horizontalRule: false,
        hardBreak: false,
        strike: false,
        underline: false,
        trailingNode: false,
        link: { openOnClick: false, autolink: false },
      }),
      FooterFieldNode,
    ],
    content: footerDoc(value),
    shouldRerenderOnTransaction: true, // the B / I / Link buttons follow the selection
    editorProps: { attributes: { class: styles.footerText, "aria-label": label, "aria-multiline": "true" } },
    onUpdate: ({ editor }) => onChange(footerMarkup(editor.getJSON())),
  });
  if (!editor) return null;
  const mark = (name: "bold" | "italic") => (
    <button
      type="button"
      className={`btn btnGhost btnCompact ${editor.isActive(name) ? styles.on : ""}`}
      aria-pressed={editor.isActive(name)}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => editor.chain().focus().toggleMark(name).run()}
    >
      {name === "bold" ? <b>B</b> : <i>I</i>}
    </button>
  );
  const keepLink = () => {
    const url = (href ?? "").trim();
    const chain = editor.chain().focus().extendMarkRange("link");
    if (url) chain.setLink({ href: /^[a-z]+:/i.test(url) ? url : `https://${url}` }).run();
    else chain.unsetLink().run();
    setHref(null);
  };
  return (
    <div className={styles.footerEditor}>
      <div className={styles.footerTools} role="toolbar" aria-label={`${label}: formatting`}>
        {mark("bold")}
        {mark("italic")}
        {href === null ? (
          <button
            type="button"
            className={`btn btnGhost btnCompact ${editor.isActive("link") ? styles.on : ""}`}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => setHref(String(editor.getAttributes("link").href ?? ""))}
          >
            Link
          </button>
        ) : (
          <input
            className="input"
            autoFocus
            placeholder="majoris.vn — empty removes it"
            aria-label="Link address"
            value={href}
            onChange={(e) => setHref(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") (e.preventDefault(), keepLink());
              if (e.key === "Escape") (e.preventDefault(), e.stopPropagation(), setHref(null));
            }}
            onBlur={keepLink}
          />
        )}
        <span className={styles.footerSep} aria-hidden />
        {FOOTER_FIELDS.map((name) => (
          <button
            key={name}
            type="button"
            className="btn btnGhost btnCompact"
            title={`Insert {${name}}`}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => editor.chain().focus().insertContent({ type: "footerField", attrs: { name } }).run()}
          >
            + {FIELD_LABEL[name]}
          </button>
        ))}
      </div>
      <EditorContent editor={editor} />
    </div>
  );
}
