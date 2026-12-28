import { useState } from "react";
import DangerButton from "../../kernel/shell/DangerButton";
import type { Language } from "../../kernel/bridge/meetings";
import {
  useCreateMeetingType,
  useDeleteMeetingType,
  useMeetingTypeTemplates,
  useSetDefaultMeetingType,
  useUpdateMeetingType,
  type MeetingTypeView,
} from "../../kernel/bridge/templates";
import { LANGUAGE_LABEL } from "../meetings/format";
import styles from "./MeetingTypesPanel.module.css";
import TemplateEditor from "./TemplateEditor";
import settings from "./Settings.module.css";

const LANGUAGES: Language[] = ["en", "vi", "auto"];

/** Meeting types (D-028): weekly meeting, partner call… — a name, the language spoken, the one new
 *  meetings start with, and the template their summaries and minutes follow (D-106). An entity can
 *  pick one for its meetings. */
export default function MeetingTypesPanel() {
  const types = useMeetingTypeTemplates();

  return (
    <>
      <section className="section">
        <h2 className="sectionTitle">Meeting types</h2>
        <p className="sectionSubtitle">The kind of meeting, the language it's held in, and what its summary and minutes hold</p>
        {types.error && <p className={styles.error}>{types.error.message}</p>}
        <div className={styles.list}>
          {types.data?.length
            ? types.data.map((t) => <TypeRow key={t.id} type={t} only={types.data.length === 1} />)
            : [0, 1].map((i) => <div key={i} className={`${settings.slot} ghostCard`} />)}
        </div>
      </section>
      {<AddType />}
    </>
  );
}

function TypeRow({ type, only }: { type: MeetingTypeView; only: boolean }) {
  const update = useUpdateMeetingType();
  const makeDefault = useSetDefaultMeetingType();
  const remove = useDeleteMeetingType();
  const [name, setName] = useState(type.name);
  const error = update.error ?? makeDefault.error ?? remove.error;

  const saveName = () => {
    if (name.trim() && name.trim() !== type.name) update.mutate({ id: type.id, name, language: type.language });
    else setName(type.name);
  };

  return (
    <div className={`card ${styles.row}`}>
      <div className={styles.head}>
        <div className={styles.identity}>
          <input
            className={`input ${styles.name}`}
            value={name}
            aria-label="Meeting type name"
            maxLength={100}
            onChange={(e) => setName(e.target.value)}
            onBlur={saveName}
            onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && e.currentTarget.blur()}
          />
          <select
            className="input"
            aria-label="Spoken language"
            value={type.language}
            onChange={(e) => update.mutate({ id: type.id, name: name.trim() || type.name, language: e.target.value as Language })}
          >
            {LANGUAGES.map((l) => (
              <option key={l} value={l}>
                {LANGUAGE_LABEL[l]}
              </option>
            ))}
          </select>
          {type.is_default ? (
            <span className="chip chipPrimary">Default</span>
          ) : (
            <button type="button" className="btn btnGhost btnCompact" onClick={() => makeDefault.mutate(type.id)}>
              Make default
            </button>
          )}
        </div>
        {!only && (
          <DangerButton confirm="Delete this type?" onConfirm={() => remove.mutate(type.id)} disabled={remove.isPending} title="Its meetings keep everything but lose the type">
            Delete
          </DangerButton>
        )}
      </div>
      {error && (
        <p className={styles.error} role="alert">
          {error.message}
        </p>
      )}
      <TemplateEditor type={type} />
    </div>
  );
}

function AddType() {
  const create = useCreateMeetingType();
  const [name, setName] = useState("");
  const [language, setLanguage] = useState<Language>("auto");

  return (
    <section className="section">
      <h2 className="sectionTitle">Add a meeting type</h2>
      <form
        className={styles.addForm}
        onSubmit={(e) => {
          e.preventDefault();
          create.mutate({ name, language }, { onSuccess: () => setName("") });
        }}
      >
        <label className={`field ${styles.grow}`}>
          <span className="fieldLabel">Name</span>
          <input className="input" value={name} maxLength={100} placeholder="Partner call" onChange={(e) => setName(e.target.value)} />
        </label>
        <label className="field">
          <span className="fieldLabel">Spoken language</span>
          <select className="input" value={language} onChange={(e) => setLanguage(e.target.value as Language)}>
            {LANGUAGES.map((l) => (
              <option key={l} value={l}>
                {LANGUAGE_LABEL[l]}
              </option>
            ))}
          </select>
        </label>
        <button type="submit" className="btn btnPrimary" disabled={!name.trim() || create.isPending}>
          Add
        </button>
      </form>
      {create.error && (
        <p className={styles.error} role="alert">
          {create.error.message}
        </p>
      )}
    </section>
  );
}
