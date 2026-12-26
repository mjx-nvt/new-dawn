import { Fragment, useState } from "react";
import { useMeetingTypes } from "../../kernel/bridge/meetings";
import { TAG_COLORS, useCreateTag, useMergeTags, useTags, useUpdateTag, type Tag } from "../../kernel/bridge/tags";
import { useCurrentWorkspace } from "../../kernel/bridge/workspaces";
import MenuButton from "../../kernel/shell/MenuButton";
import { TagChip } from "../../kernel/shell/TagChip";
import styles from "./TagsPanel.module.css";

/** Settings → Tags (D-097): what meetings and projects are about — a name, a colour, a brand and the
 *  meeting type a new meeting with it starts as. Tags filter; they don't fence anything in. */
export default function TagsPanel() {
  const tags = useTags(true);
  const create = useCreateTag();
  const merge = useMergeTags();
  const update = useUpdateTag();
  const [name, setName] = useState("");
  const [editing, setEditing] = useState<string | null>(null);
  // A merge can't be undone (the merged tag is archived, empty): it asks first, in the row.
  const [merging, setMerging] = useState<{ from: Tag; into: Tag } | null>(null);
  const active = tags.data?.filter((t) => !t.archived) ?? [];
  const archived = tags.data?.filter((t) => t.archived) ?? [];
  const error = create.error ?? merge.error ?? update.error;

  const add = () => {
    if (!name.trim()) return;
    create.mutate({ name, color: "", brand_id: null, meeting_type_id: null }, { onSuccess: () => setName("") });
  };

  return (
    <>
      <div className="group">
        {active.map((tag) =>
          editing === tag.id ? (
            <TagEditor key={tag.id} tag={tag} onDone={() => setEditing(null)} />
          ) : (
            <Fragment key={tag.id}>
              <div className="groupRow">
                <div className="rowText">
                  <p className="rowLabel">
                    <TagChip tag={tag} />
                  </p>
                  <p className="rowHint">
                    {tag.brand_name} · {tag.meetings === 1 ? "1 meeting" : `${tag.meetings} meetings`}
                  </p>
                </div>
                <div className="rowControl">
                  <button type="button" className="btn btnSecondary btnCompact" onClick={() => setEditing(tag.id)}>
                    Edit
                  </button>
                  <MenuButton
                    label={`More for ${tag.name}`}
                    items={[
                      ...active
                        .filter((other) => other.id !== tag.id)
                        .map((other) => ({
                          label: `Merge into ${other.name}`,
                          onSelect: () => setMerging({ from: tag, into: other }),
                        })),
                      {
                        label: "Archive",
                        separator: active.length > 1,
                        onSelect: () => update.mutate({ id: tag.id, patch: { name: null, color: null, brand_id: null, meeting_type_id: null, archived: true } }),
                      },
                    ]}
                  />
                </div>
              </div>
              {merging?.from.id === tag.id && (
                <div className="groupRow">
                  <p className="rowHint">
                    Move {tag.meetings === 1 ? "its meeting" : `its ${tag.meetings} meetings`}, projects and tasks into {merging.into.name}?{" "}
                    {tag.name} is archived, and this can't be undone.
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
              <p className="rowHint ghostText">{i === 0 ? "No tags yet — add one for each company or project you work on" : "\u00a0"}</p>
            </div>
          ))}
        <form
          className={`groupRow ${styles.newTag}`}
          onSubmit={(e) => {
            e.preventDefault();
            add();
          }}
        >
          <input className="input" placeholder="New tag — a company or a project" value={name} onChange={(e) => setName(e.target.value)} />
          <div className="rowControl">
            <button type="submit" className="btn btnPrimary btnCompact" disabled={!name.trim() || create.isPending}>
              Add tag
            </button>
          </div>
        </form>
      </div>
      <p className="fieldHint" style={{ marginTop: "var(--space-3)" }}>
        A meeting has one tag; its brand styles the meeting's minutes. Merging moves one tag's meetings and projects to another.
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
            {archived.map((tag) => (
              <div key={tag.id} className="groupRow">
                <div className="rowText">
                  <p className="rowLabel">
                    <TagChip tag={tag} />
                  </p>
                  <p className="rowHint">{tag.meetings === 1 ? "1 meeting" : `${tag.meetings} meetings`}</p>
                </div>
                <div className="rowControl">
                  <button
                    type="button"
                    className="btn btnGhost btnCompact"
                    onClick={() => update.mutate({ id: tag.id, patch: { name: null, color: null, brand_id: null, meeting_type_id: null, archived: false } })}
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

/** A tag's name, colour and default meeting type, edited in its row. */
function TagEditor({ tag, onDone }: { tag: Tag; onDone: () => void }) {
  const { data: library } = useCurrentWorkspace();
  const types = useMeetingTypes(library?.slug);
  const update = useUpdateTag();
  const [name, setName] = useState(tag.name);
  const [color, setColor] = useState(tag.color);
  const [type, setType] = useState(tag.meeting_type_id ?? "");
  return (
    <form
      className={`groupRow ${styles.editor}`}
      onSubmit={(e) => {
        e.preventDefault();
        update.mutate({ id: tag.id, patch: { name, color, brand_id: null, meeting_type_id: type, archived: null } }, { onSuccess: onDone });
      }}
    >
      <label className="field">
        <span className="fieldLabel">Name</span>
        <input className="input" value={name} onChange={(e) => setName(e.target.value)} autoFocus />
      </label>
      <div className="field">
        <span className="fieldLabel">Colour</span>
        <div className={styles.swatches} role="radiogroup" aria-label="Colour">
          {TAG_COLORS.map((c) => (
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
