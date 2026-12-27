import type { Entity } from "../bridge/entities";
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
  return (
    <MenuButton
      label={current ? `Entity: ${current.name} — change` : "Add an entity"}
      className="btn btnGhost btnCompact"
      items={[
        ...entities.map((t) => ({ label: `${t.name}${t.id === value ? "  ✓" : ""}`, onSelect: () => onChange(t.id), disabled })),
        { label: "No entity", onSelect: () => onChange(null), separator: entities.length > 0, disabled: disabled || !value },
      ]}
    >
      {current ? <EntityChip entity={current} /> : <span className="chip ghostPill">No entity</span>}
    </MenuButton>
  );
}
