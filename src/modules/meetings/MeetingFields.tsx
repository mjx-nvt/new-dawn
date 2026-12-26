import { useEffect, useId, useRef } from "react";
import { useMeetingTypes, type Language } from "../../kernel/bridge/meetings";
import { useTags } from "../../kernel/bridge/tags";
import { LANGUAGE_LABEL } from "./format";

const LANGUAGES: Language[] = ["en", "vi", "auto"];
/** The tag a new meeting starts with on this Mac: the last one used (D-097). */
const LAST_TAG = "newdawn.lastTag";

export function rememberTag(tagId: string) {
  try {
    localStorage.setItem(LAST_TAG, tagId);
  } catch {
    // Storage may be unavailable; the next meeting just starts with no tag.
  }
}

function lastTag(): string {
  try {
    return localStorage.getItem(LAST_TAG) ?? "";
  } catch {
    return "";
  }
}

interface Props {
  /** The library's slug, for the meeting types (until the slug leaves, 0.13.0 N1). */
  slug: string;
  tagId: string;
  onTagChange: (tagId: string) => void;
  typeId: string;
  onTypeChange: (typeId: string) => void;
  language: Language;
  onLanguageChange: (language: Language) => void;
  /** False hides the tag and the meeting type: a quick translation makes no meeting. */
  withType?: boolean;
}

/** Tag · meeting type · language, shared by Import audio and New recording (D-097). The last tag is
 *  preselected; a tag brings its meeting type, and a meeting type its language. */
export default function MeetingFields(props: Props) {
  const tags = useTags();
  const types = useMeetingTypes(props.slug);
  const { typeId, onTypeChange, onLanguageChange, tagId, onTagChange } = props;

  const pickType = (id: string) => {
    onTypeChange(id);
    const type = types.data?.find((t) => t.id === id);
    if (type) onLanguageChange(type.language);
  };

  // Once: the last tag used on this Mac (if it still exists), else nothing.
  const presetTag = useRef(false);
  useEffect(() => {
    if (presetTag.current || !tags.data) return;
    presetTag.current = true;
    const last = lastTag();
    if (!tagId && tags.data.some((t) => t.id === last)) onTagChange(last);
  }, [tags.data, tagId, onTagChange]);

  // Once: the tag's meeting type, else the default type.
  const presetType = useRef(false);
  useEffect(() => {
    if (presetType.current || !types.data || !tags.data || typeId) return;
    const wanted = tags.data.find((t) => t.id === tagId)?.meeting_type_id ?? types.data.find((t) => t.is_default)?.id;
    if (!wanted) return;
    presetType.current = true;
    const type = types.data.find((t) => t.id === wanted);
    if (type) {
      onTypeChange(type.id);
      onLanguageChange(type.language);
    }
  }, [types.data, tags.data, tagId, typeId, onTypeChange, onLanguageChange]);

  return (
    <>
      <div className="fields">
        {props.withType !== false && (
          <label className="field">
            <span className="fieldLabel">Tag</span>
            <select
              className="input"
              value={tagId}
              onChange={(e) => {
                onTagChange(e.target.value);
                const type = tags.data?.find((t) => t.id === e.target.value)?.meeting_type_id;
                if (type) pickType(type);
              }}
            >
              <option value="">No tag</option>
              {tags.data?.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
            </select>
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
