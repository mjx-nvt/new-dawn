import { Fragment, useState } from "react";
import { brandFile, useBrands } from "../../kernel/bridge/brands";
import { entityPatch, openEntity, useCreateEntity, useMergeEntities, useEntities, useUpdateEntity, type Entity } from "../../kernel/bridge/entities";
import MenuButton from "../../kernel/shell/MenuButton";
import { EntityChip } from "../../kernel/shell/EntityChip";
import styles from "./EntitiesPanel.module.css";

/** Settings → Entities (D-097, D-103): what meetings and projects are about, each with its brand. Edit
 *  opens the entity's page in the main window (it needs the room for its live page). Entities filter;
 *  they don't fence anything in. */
export default function EntitiesPanel() {
  const entities = useEntities(true);
  const brands = useBrands();
  const create = useCreateEntity();
  const merge = useMergeEntities();
  const update = useUpdateEntity();
  const [name, setName] = useState("");
  // A merge can't be undone (the merged entity is archived, empty): it asks first, in the row.
  const [merging, setMerging] = useState<{ from: Entity; into: Entity } | null>(null);
  const active = entities.data?.filter((t) => !t.archived) ?? [];
  const archived = entities.data?.filter((t) => t.archived) ?? [];
  const error = create.error ?? merge.error ?? update.error;
  const meetings = (e: Entity) => (e.meetings === 1 ? "1 meeting" : `${e.meetings} meetings`);

  const add = () => {
    if (!name.trim()) return;
    create.mutate({ name, color: "", meeting_type_id: null }, { onSuccess: () => setName("") });
  };

  return (
    <>
      <div className="group">
        {active.map((entity) => {
          const brand = brands.data?.find((b) => b.id === entity.brand_id);
          const logo = brand ? brandFile(brand, brand.tokens.logo) : null;
          return (
            <Fragment key={entity.id}>
              <div className="groupRow">
                <div className="rowText">
                  <p className={`rowLabel ${styles.label}`}>
                    <EntityChip entity={entity} />
                    {entity.is_default && <span className="chip chipPrimary">Default</span>}
                  </p>
                  <p className="rowHint">
                    {brand?.organisation && brand.organisation !== entity.name ? `${brand.organisation} · ` : ""}
                    {meetings(entity)}
                  </p>
                </div>
                <div className="rowControl">
                  {logo && <img className={styles.logo} src={logo} alt="" />}
                  <button type="button" className="btn btnSecondary btnCompact" onClick={() => void openEntity(entity.id)}>
                    Edit
                  </button>
                  <MenuButton
                    label={`More for ${entity.name}`}
                    items={[
                      ...active
                        .filter((other) => other.id !== entity.id)
                        .map((other) => ({ label: `Merge into ${other.name}`, onSelect: () => setMerging({ from: entity, into: other }) })),
                      { label: "Archive", separator: active.length > 1, onSelect: () => update.mutate({ id: entity.id, patch: entityPatch({ archived: true }) }) },
                    ]}
                  />
                </div>
              </div>
              {merging?.from.id === entity.id && (
                <div className="groupRow">
                  <p className="rowHint">
                    Move {entity.meetings === 1 ? "its meeting" : `its ${entity.meetings} meetings`}, projects and tasks into {merging.into.name}? {entity.name} is archived, and
                    this can't be undone.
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
          );
        })}
        {active.length === 0 &&
          [0, 1].map((i) => (
            <div key={i} className={`groupRow ${styles.ghost}`}>
              <p className="rowHint ghostText">{i === 0 ? "No entities yet — add one for each company you work with" : "\u00a0"}</p>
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
        A meeting has one entity; its brand — logo, colours, fonts, header, footer and signature — styles the meeting's minutes. Your Default styles meetings with
        none.
      </p>
      {error && (
        <p className="formError" role="alert">
          {error.message}
        </p>
      )}
      {archived.length > 0 && (
        <details className={styles.archived}>
          <summary className="groupTitle">Archived ({archived.length})</summary>
          <div className="group">
            {archived.map((entity) => (
              <div key={entity.id} className="groupRow">
                <div className="rowText">
                  <p className="rowLabel">
                    <EntityChip entity={entity} />
                  </p>
                  <p className="rowHint">{meetings(entity)}</p>
                </div>
                <div className="rowControl">
                  <button type="button" className="btn btnGhost btnCompact" onClick={() => update.mutate({ id: entity.id, patch: entityPatch({ archived: false }) })}>
                    Unarchive
                  </button>
                </div>
              </div>
            ))}
          </div>
        </details>
      )}
    </>
  );
}
