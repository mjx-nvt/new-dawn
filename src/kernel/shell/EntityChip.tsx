import { useState } from "react";
import { useCreateEntity, type Entity } from "../bridge/entities";
import MenuButton from "./MenuButton";

/** An entity (D-097): a neutral chip, its colour a dot. */
export function EntityChip({ entity }: { entity: Pick<Entity, "name" | "color"> }) {
  return (
    <span className="chip">
      <span className="entityDot" style={{ background: `var(--${entity.color})` }} aria-hidden />
      {entity.name}
    </span>
  );
}

/** The meeting's entity as a chip that opens a menu of entities (and "No entity"); a ghost chip when none. */
export function EntityPicker({
  entities,
  value,
  onChange,
  disabled,
}: {
  entities: Entity[];
  value: string | null;
  onChange: (entityId: string | null) => void;
  disabled?: boolean;
}) {
  const current = entities.find((t) => t.id === value);
  const [naming, setNaming] = useState(false);
  if (naming)
    return (
      <NewEntityField
        onCreated={(entity) => {
          setNaming(false);
          onChange(entity.id);
        }}
        onCancel={() => setNaming(false)}
      />
    );
  return (
    <MenuButton
      label={current ? `Entity: ${current.name} — change` : "Add an entity"}
      className="btn btnGhost btnCompact"
      items={[
        ...entities.map((t) => ({ label: `${t.name}${t.id === value ? "  ✓" : ""}`, onSelect: () => onChange(t.id), disabled })),
        { label: "No entity", onSelect: () => onChange(null), separator: entities.length > 0, disabled: disabled || !value },
        { label: "New entity…", onSelect: () => setNaming(true), separator: true, disabled },
      ]}
    >
      {current ? <EntityChip entity={current} /> : <span className="chip ghostPill">No entity</span>}
    </MenuButton>
  );
}

/** "New entity…" in a picker (D-103): Enter makes it — the next free colour, its own empty brand —
 *  and hands it back; Esc or leaving the field gives up. */
export function NewEntityField({ onCreated, onCancel }: { onCreated: (entity: Entity) => void; onCancel: () => void }) {
  const create = useCreateEntity();
  const [name, setName] = useState("");
  return (
    <span className="newEntityField">
      <input
        className="input"
        autoFocus
        placeholder="New entity's name"
        aria-label="New entity's name"
        value={name}
        maxLength={60}
        disabled={create.isPending}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault(); // not the dialog's Esc
            e.stopPropagation();
            onCancel();
          } else if (e.key === "Enter") {
            e.preventDefault();
            if (name.trim()) create.mutate({ name: name.trim(), color: "", meeting_type_id: null }, { onSuccess: onCreated });
          }
        }}
        onBlur={() => !create.isPending && !create.error && onCancel()}
      />
      {create.error && <span className="formError">{create.error.message}</span>}
    </span>
  );
}
