import type { Tag } from "../bridge/tags";
import MenuButton from "./MenuButton";

/** A tag (D-097): a neutral chip, its colour a dot. */
export function TagChip({ tag }: { tag: Pick<Tag, "name" | "color"> }) {
  return (
    <span className="chip">
      <span className="tagDot" style={{ background: `var(--${tag.color})` }} aria-hidden />
      {tag.name}
    </span>
  );
}

/** The meeting's tag as a chip that opens a menu of tags (and "No tag"); a ghost chip when none. */
export function TagPicker({
  tags,
  value,
  onChange,
  disabled,
}: {
  tags: Tag[];
  value: string | null;
  onChange: (tagId: string | null) => void;
  disabled?: boolean;
}) {
  const current = tags.find((t) => t.id === value);
  return (
    <MenuButton
      label={current ? `Tag: ${current.name} — change` : "Add a tag"}
      className="btn btnGhost btnCompact"
      items={[
        ...tags.map((t) => ({ label: `${t.name}${t.id === value ? "  ✓" : ""}`, onSelect: () => onChange(t.id), disabled })),
        { label: "No tag", onSelect: () => onChange(null), separator: tags.length > 0, disabled: disabled || !value },
      ]}
    >
      {current ? <TagChip tag={current} /> : <span className="chip ghostPill">No tag</span>}
    </MenuButton>
  );
}
