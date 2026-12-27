import { Fragment, useState } from "react";
import { useBrands } from "../../kernel/bridge/brands";
import { useMeetingTypes } from "../../kernel/bridge/meetings";
import { ENTITY_COLORS, useCreateEntity, useMergeEntities, useEntities, useUpdateEntity, type Entity } from "../../kernel/bridge/entities";
import MenuButton from "../../kernel/shell/MenuButton";
import { EntityChip } from "../../kernel/shell/EntityChip";
import styles from "./EntitiesPanel.module.css";

/** Settings → Entities (D-097): what meetings and projects are about — a name, a colour, a brand and the
 *  meeting type a new meeting with it starts as. Entities filter; they don't fence anything in. */
export default function EntitiesPanel() {
  const entities = useEntities(true);
  const create = useCreateEntity();
  const merge = useMergeEntities();
  const update = useUpdateEntity();
  const [name, setName] = useState("");
  const [editing, setEditing] = useState<string | null>(null);
  // A merge can't be undone (the merged entity is archived, empty): it asks first, in the row.
  const [merging, setMerging] = useState<{ from: Entity; into: Entity } | null>(null);
  const active = entities.data?.filter((t) => !t.archived) ?? [];
  const archived = entities.data?.filter((t) => t.archived) ?? [];
  const error = create.error ?? merge.error ?? update.error;

  const add = () => {
    if (!name.trim()) return;
    create.mutate({ name, color: "", brand_id: null, meeting_type_id: null }, { onSuccess: () => setName("") });
  };

  return (
    <>
      <div className="group">
        {active.map((entity) =>
          editing === entity.id ? (
            <EntityEditor key={entity.id} entity={entity} onDone={() => setEditing(null)} />
          ) : (
            <Fragment key={entity.id}>
              <div className="groupRow">
                <div className="rowText">
                  <p className="rowLabel">
                    <EntityChip entity={entity} />
                  </p>
                  <p className="rowHint">
                    {entity.brand_name} · {entity.meetings === 1 ? "1 meeting" : `${entity.meetings} meetings`}
                  </p>
                </div>
                <div className="rowControl">
                  <button type="button" className="btn btnSecondary btnCompact" onClick={() => setEditing(entity.id)}>
                    Edit
                  </button>
                  <MenuButton
                    label={`More for ${entity.name}`}
                    items={[
                      ...active
                        .filter((other) => other.id !== entity.id)
                        .map((other) => ({
                          label: `Merge into ${other.name}`,
                          onSelect: () => setMerging({ from: entity, into: other }),
                        })),
                      {
                        label: "Archive",
                        separator: active.length > 1,
                        onSelect: () => update.mutate({ id: entity.id, patch: { name: null, color: null, brand_id: null, meeting_type_id: null, archived: true } }),
                      },
                    ]}
                  />
                </div>
              </div>
              {merging?.from.id === entity.id && (
                <div className="groupRow">
                  <p className="rowHint">
                    Move {entity.meetings === 1 ? "its meeting" : `its ${entity.meetings} meetings`}, projects and tasks into {merging.into.name}?{" "}
                    {entity.name} is archived, and this can't be undone.
                  </p>
                  <div className="rowControl">
                    <button type="button" className="btn btnGhost btnCompact" onClick={() => setMerging(null)}>
                      Cancel
                    </button>
                    <button
                      type="button"
                      className="btn btnCompact btnDangerFilled"
                      disabled={merge.isPending}
                      onClick={() => merge.mutate({ from: merging.from.id, into: merging.into.id }, { onSettled: () => setMerging(null) })}
                    >
                      Merge into {merging.into.name}
                    </button>
                  </div>
                </div>
              )}
            </Fragment>
          ),
        )}
        {active.length === 0 &&
          [0, 1].map((i) => (
            <div key={i} className={`groupRow ${styles.ghost}`}>
              <p className="rowHint ghostText">{i === 0 ? "No entities yet — add one for each company or project you work on" : "\u00a0"}</p>
            </div>
          ))}
        <form
          className={`groupRow ${styles.newEntity}`}
          onSubmit={(e) => {
            e.preventDefault();
            add();
          }}
        >
          <input className="input" placeholder="New entity — a company or a project" value={name} onChange={(e) => setName(e.target.value)} />
          <div className="rowControl">
            <button type="submit" className="btn btnPrimary btnCompact" disabled={!name.trim() || create.isPending}>
              Add entity
            </button>
          </div>
        </form>
      </div>
      <p className="fieldHint" style={{ marginTop: "var(--space-3)" }}>
        A meeting has one entity; its brand styles the meeting's minutes. Merging moves one entity's meetings and projects to another.
      </p>
      {error && (
        <p className="formError" role="alert">
          {error.message}
        </p>
      )}
      {archived.length > 0 && (
        <>
          <p className="groupTitle">Archived</p>
          <div className="group">
            {archived.map((entity) => (
              <div key={entity.id} className="groupRow">
                <div className="rowText">
                  <p className="rowLabel">
                    <EntityChip entity={entity} />
                  </p>
                  <p className="rowHint">{entity.meetings === 1 ? "1 meeting" : `${entity.meetings} meetings`}</p>
                </div>
                <div className="rowControl">
                  <button
                    type="button"
                    className="btn btnGhost btnCompact"
                    onClick={() => update.mutate({ id: entity.id, patch: { name: null, color: null, brand_id: null, meeting_type_id: null, archived: false } })}
                  >
                    Unarchive
                  </button>
                </div>
              </div>
            ))}
          </div>
        </>
      )}
    </>
  );
}

/** An entity's name, colour, brand and default meeting type, edited in its row. */
function EntityEditor({ entity, onDone }: { entity: Entity; onDone: () => void }) {
  const types = useMeetingTypes();
  const brands = useBrands();
  const update = useUpdateEntity();
  const [name, setName] = useState(entity.name);
  const [color, setColor] = useState(entity.color);
  const [type, setType] = useState(entity.meeting_type_id ?? "");
  const [brand, setBrand] = useState(entity.brand_id);
  return (
    <form
      className={`groupRow ${styles.editor}`}
      onSubmit={(e) => {
        e.preventDefault();
        update.mutate({ id: entity.id, patch: { name, color, brand_id: brand, meeting_type_id: type, archived: null } }, { onSuccess: onDone });
      }}
    >
      <label className="field">
        <span className="fieldLabel">Name</span>
        <input className="input" value={name} onChange={(e) => setName(e.target.value)} autoFocus />
      </label>
      <div className="field">
        <span className="fieldLabel">Colour</span>
        <div className={styles.swatches} role="radiogroup" aria-label="Colour">
          {ENTITY_COLORS.map((c) => (
            <button
              key={c}
              type="button"
              role="radio"
              aria-checked={color === c}
              aria-label={c}
              className={styles.swatch}
              style={{ background: `var(--${c})` }}
              onClick={() => setColor(c)}
            />
          ))}
        </div>
      </div>
      <label className="field">
        <span className="fieldLabel">Brand of its minutes</span>
        <select className="input" value={brand} onChange={(e) => setBrand(e.target.value)}>
          {brands.data?.map((b) => (
            <option key={b.id} value={b.id}>
              {b.name}
            </option>
          ))}
        </select>
      </label>
      <label className="field">
        <span className="fieldLabel">New meetings start as</span>
        <select className="input" value={type} onChange={(e) => setType(e.target.value)}>
          <option value="">The default meeting type</option>
          {types.data?.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name}
            </option>
          ))}
        </select>
      </label>
      {update.error && <p className="formError">{update.error.message}</p>}
      <div className={styles.actions}>
        <button type="button" className="btn btnGhost btnCompact" onClick={onDone}>
          Cancel
        </button>
        <button type="submit" className="btn btnPrimary btnCompact" disabled={!name.trim() || update.isPending}>
          Save
        </button>
      </div>
    </form>
  );
}
