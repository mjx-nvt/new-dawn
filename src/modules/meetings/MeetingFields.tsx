import { useEffect, useId, useRef, useState } from "react";
import { useMeetingTypes, type Language } from "../../kernel/bridge/meetings";
import { useEntities } from "../../kernel/bridge/entities";
import { NewEntityField } from "../../kernel/shell/EntityChip";
import { LANGUAGE_LABEL } from "./format";

const LANGUAGES: Language[] = ["en", "vi", "auto"];
/** The select's "New entity…" row. */
const NEW = "new-entity";
/** The entity a new meeting starts with on this Mac: the last one used (D-097). */
const LAST_ENTITY = "newdawn.lastEntity";

export function rememberEntity(entityId: string) {
  try {
    localStorage.setItem(LAST_ENTITY, entityId);
  } catch {
    // Storage may be unavailable; the next meeting just starts with no entity.
  }
}

function lastEntity(): string {
  try {
    return localStorage.getItem(LAST_ENTITY) ?? "";
  } catch {
    return "";
  }
}

interface Props {
  entityId: string;
  onEntityChange: (entityId: string) => void;
  typeId: string;
  onTypeChange: (typeId: string) => void;
  language: Language;
  onLanguageChange: (language: Language) => void;
  /** False hides the entity and the meeting type: a quick translation makes no meeting. */
  withType?: boolean;
}

/** Entity · meeting type · language, shared by Import audio and New recording (D-097). The last entity is
 *  preselected; an entity brings its meeting type, and a meeting type its language. */
export default function MeetingFields(props: Props) {
  const entities = useEntities();
  const types = useMeetingTypes();
  const { typeId, onTypeChange, onLanguageChange, entityId, onEntityChange } = props;
  const [naming, setNaming] = useState(false);

  const pickType = (id: string) => {
    onTypeChange(id);
    const type = types.data?.find((t) => t.id === id);
    if (type) onLanguageChange(type.language);
  };

  // Once: the last entity used on this Mac (if it still exists), else nothing.
  const presetEntity = useRef(false);
  useEffect(() => {
    if (presetEntity.current || !entities.data) return;
    presetEntity.current = true;
    const last = lastEntity();
    if (!entityId && entities.data.some((t) => t.id === last)) onEntityChange(last);
  }, [entities.data, entityId, onEntityChange]);

  // Once: the entity's meeting type, else the default type.
  const presetType = useRef(false);
  useEffect(() => {
    if (presetType.current || !types.data || !entities.data || typeId) return;
    const wanted = entities.data.find((t) => t.id === entityId)?.meeting_type_id ?? types.data.find((t) => t.is_default)?.id;
    if (!wanted) return;
    presetType.current = true;
    const type = types.data.find((t) => t.id === wanted);
    if (type) {
      onTypeChange(type.id);
      onLanguageChange(type.language);
    }
  }, [types.data, entities.data, entityId, typeId, onTypeChange, onLanguageChange]);

  return (
    <>
      <div className="fields">
        {props.withType !== false && (
          <label className="field">
            <span className="fieldLabel">Entity</span>
            {naming ? (
              <NewEntityField
                onCreated={(entity) => {
                  setNaming(false);
                  onEntityChange(entity.id);
                }}
                onCancel={() => setNaming(false)}
              />
            ) : (
              <select
                className="input"
                value={entityId}
                onChange={(e) => {
                  if (e.target.value === NEW) return setNaming(true);
                  onEntityChange(e.target.value);
                  const type = entities.data?.find((t) => t.id === e.target.value)?.meeting_type_id;
                  if (type) pickType(type);
                }}
              >
                <option value="">No entity</option>
                {entities.data?.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
                <option value={NEW}>New entity…</option>
              </select>
            )}
          </label>
        )}
        {props.withType !== false && (
          <label className="field">
            <span className="fieldLabel">Meeting type</span>
            <select
              className="input"
              value={props.typeId}
              onChange={(e) => pickType(e.target.value)}
            >
              <option value="">None</option>
              {types.data?.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
    </>
  );
}

/** Discussion, or one main presenter — with their name when the recording may never say it (D-038).
 *  `hint`: what the choice does (the live sheet's). */
export function FormatField({
  presentation,
  presenter,
  onChange,
  hint,
}: {
  presentation: boolean;
  presenter: string;
  onChange: (presentation: boolean, presenter: string) => void;
  hint?: string;
}) {
  const id = useId();
  return (
    <div className="field">
      <span className="fieldLabel" id={id}>
        Format
      </span>
      <div className="segmented" role="group" aria-labelledby={id}>
        <button type="button" aria-pressed={!presentation} onClick={() => onChange(false, presenter)}>
          Discussion
        </button>
        <button type="button" aria-pressed={presentation} onClick={() => onChange(true, presenter)}>
          One presenter
        </button>
      </div>
      {presentation && (
        <input
          className="input"
          aria-label="Presenter"
          value={presenter}
          placeholder="Presenter's name — if the recording may not say it"
          onChange={(e) => onChange(true, e.target.value)}
        />
      )}
      {hint && <p className="fieldHint">{hint}</p>}
    </div>
  );
}

/** The spoken-language segmented control. */
export function LanguageField({ id, value, onChange }: { id: string; value: Language; onChange: (l: Language) => void }) {
  return (
    <div className="field">
      <span className="fieldLabel" id={id}>
        Spoken language
      </span>
      <div className="segmented" role="group" aria-labelledby={id}>
        {LANGUAGES.map((l) => (
          <button key={l} type="button" aria-pressed={value === l} onClick={() => onChange(l)}>
            {LANGUAGE_LABEL[l]}
          </button>
        ))}
      </div>
    </div>
  );
}
