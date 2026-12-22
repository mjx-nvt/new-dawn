import { useState } from "react";
import type { Meeting, TranscriptSegment } from "../../kernel/bridge/meetings";
import { usePeople } from "../../kernel/bridge/people";
import { useFindSpeakers, useNameSpeaker, useSetLineSpeaker, type MeetingSpeaker, type MeetingSpeakers, type Who } from "../../kernel/bridge/speakers";
import MenuButton from "../../kernel/shell/MenuButton";
import { SparkleIcon } from "../../kernel/shell/icons";
import AiProgress from "./AiProgress";
import { formatClock } from "./format";
import styles from "./Voices.module.css";

/** Who spoke (D-093): a voice the owner still has to name — not the owner, not set aside, and not
 *  a person the owner named or the app recognised. */
export function toName(v: MeetingSpeaker): boolean {
  return !v.owner && v.state !== "ignored" && !(v.person_name && (v.state === "auto" || v.state === "named"));
}

/** A voice as the transcript shows it. */
export function voiceLabel(v: MeetingSpeaker): string {
  if (v.owner) return "You";
  if (v.person_name && (v.state === "auto" || v.state === "named")) return v.person_name;
  return `Speaker ${v.n}`;
}

const minutes = (ms: number) => (ms < 60_000 ? `${Math.max(1, Math.round(ms / 1000))} s` : `${Math.round(ms / 60_000)} min`);

/** Above the transcript: who spoke and the voices still to name (pick one to hear it and name it
 *  on its line), or "Find who spoke" for a meeting whose voices weren't found yet. */
export function VoicesBar({
  slug,
  meeting,
  speakers,
  hasLines,
  locked,
  onPick,
}: {
  slug: string;
  meeting: Meeting;
  speakers: MeetingSpeakers | undefined;
  hasLines: boolean;
  locked: boolean;
  onPick: (voice: MeetingSpeaker) => void;
}) {
  const find = useFindSpeakers(slug, meeting.id);
  if (!speakers || !hasLines) return null;
  if (speakers.running || find.isPending) return <Finding durationMs={meeting.duration_ms ?? 0} />;
  const error = find.error && <p className={styles.error} role="alert">{find.error.message}</p>;
  const voices = speakers.voices.filter((v) => v.state !== "ignored");
  if (!speakers.voices.length) {
    if (locked || !meeting.audio_path) return error || null;
    return (
      <div className={styles.bar}>
        <button type="button" className="btn btnSecondary btnCompact btnAi" onClick={() => find.mutate()}>
          <SparkleIcon /> Find who spoke
        </button>
        <span className="fieldHint">Speaker 1, 2… on every line; voices you name are recognised next time</span>
        {error}
      </div>
    );
  }
  // Who talked most first: naming them labels most of the transcript.
  const todo = speakers.voices.filter(toName).sort((a, b) => b.talk_ms - a.talk_ms);
  return (
    <div className={styles.bar}>
      {todo.length > 0 ? (
        <MenuButton
          label="Voices to name"
          className="btn btnSecondary btnCompact"
          items={todo.map((v) => ({
            label: `Speaker ${v.n} · ${minutes(v.talk_ms)}${v.state === "proposed" && v.person_name ? ` · ${v.person_name}?` : ""}`,
            onSelect: () => onPick(v),
          }))}
        >
          <span className="chip chipPrimary">{todo.length}</span> {todo.length === 1 ? "voice" : "voices"} to name
        </MenuButton>
      ) : (
        <span className="chip chipPositive">Everyone named</span>
      )}
      <span className="fieldHint">Who spoke: {voices.map(voiceLabel).filter((l, i, all) => all.indexOf(l) === i).join(", ") || "no one recognised"}</span>
      {!locked && meeting.audio_path && (
        <MenuButton items={[{ label: "Find who spoke again", onSelect: () => find.mutate() }]} label="Who spoke — more" />
      )}
      {error}
    </div>
  );
}

/** While a meeting's voices are found: mounted when the finding starts, so the clock does too. */
function Finding({ durationMs }: { durationMs: number }) {
  const [startedAt] = useState(Date.now);
  // ≈ 20 s for an hour of audio on an M1 Pro, after a few seconds to load (D-094).
  const eta = durationMs * 0.006 + 3_000;
  return (
    <div className={styles.bar}>
      <div className={styles.grow}>
        <AiProgress label="Finding who spoke" fraction={null} startedAt={startedAt} etaMs={Math.max(0, eta - (Date.now() - startedAt))} name="Finding who spoke" />
      </div>
    </div>
  );
}

/** Under a line: who said it — hear the voice, step through its lines, say who it is, or give
 *  just this line to another voice. */
export function VoiceCard({
  slug,
  meetingId,
  line,
  speakers,
  place,
  onStep,
  onSample,
  onClose,
}: {
  slug: string;
  meetingId: string;
  line: TranscriptSegment;
  speakers: MeetingSpeaker[];
  /** This line among the voice's lines (0-based) and how many it has. */
  place: { index: number; count: number } | null;
  onStep: (direction: -1 | 1) => void;
  /** None when the recording is gone (retention). */
  onSample?: (voice: MeetingSpeaker) => void;
  onClose: () => void;
}) {
  const voice = speakers.find((v) => v.id === line.speaker_id) ?? null;
  const people = usePeople(slug);
  const name = useNameSpeaker(slug, meetingId);
  const move = useSetLineSpeaker(slug, meetingId);
  const [draft, setDraft] = useState("");
  const [saved, setSaved] = useState(false);
  const say = (who: Who) =>
    voice &&
    name.mutate(
      { speakerId: voice.id, who },
      {
        onSuccess: () => {
          setDraft("");
          setSaved(who.kind !== "unknown" && who.kind !== "ignore");
        },
      },
    );
  const listId = `voice-names-${line.seq}`;
  return (
    <div className={`card ${styles.card}`} role="group" aria-label={voice ? `${voiceLabel(voice)}, the voice of this line` : "Who said this line"}>
      {voice ? (
        <>
          <div className={styles.head}>
            <p className={styles.title}>
              {voiceLabel(voice)}
              {voice.state === "auto" && (
                // No score: the meeting's platform showed this person speaking (D-096).
                <span className="chip chipNeutral" title={voice.score != null ? `Sounds ${Math.round(voice.score * 100)} % like them` : "Shown speaking by the meeting's app"}>
                  {voice.score != null ? "Recognised by voice" : "Named in the meeting"}
                </span>
              )}
            </p>
            <span className="fieldHint">
              {minutes(voice.talk_ms)} · {voice.lines} {voice.lines === 1 ? "line" : "lines"}
            </span>
            {onSample && (
              <button type="button" className="btn btnGhost btnCompact" onClick={() => onSample(voice)} title={`${formatClock(voice.sample_start_ms)}–${formatClock(voice.sample_end_ms)}`}>
                ▶ Hear the voice
              </button>
            )}
            {place && place.count > 1 && (
              <span className={styles.step}>
                <button type="button" className="btn btnGhost btnCompact" aria-label="This voice's previous line" disabled={place.index === 0} onClick={() => onStep(-1)}>
                  ‹
                </button>
                <span className="fieldHint">
                  {place.index + 1} of {place.count}
                </span>
                <button type="button" className="btn btnGhost btnCompact" aria-label="This voice's next line" disabled={place.index >= place.count - 1} onClick={() => onStep(1)}>
                  ›
                </button>
              </span>
            )}
            <button type="button" className={`btn btnGhost btnCompact ${styles.close}`} onClick={onClose} aria-label="Close">
              ✕
            </button>
          </div>

          {voice.state === "proposed" && voice.person_name && voice.person_id && (
            <div className={styles.row}>
              <span className={styles.ask}>Sounds like {voice.person_name}.</span>
              <button type="button" className="btn btnSecondary btnCompact" disabled={name.isPending} onClick={() => say({ kind: "person", id: voice.person_id ?? "" })}>
                Yes, {voice.person_name}
              </button>
              <button type="button" className="btn btnGhost btnCompact" disabled={name.isPending} onClick={() => say({ kind: "unknown" })}>
                Someone else
              </button>
            </div>
          )}

          <form
            className={styles.row}
            onSubmit={(e) => {
              e.preventDefault();
              if (draft.trim()) say({ kind: "new", name: draft.trim() });
            }}
          >
            <input
              className="input"
              list={listId}
              value={draft}
              placeholder={toName(voice) ? "Who is this?" : "Someone else? Type a name"}
              aria-label={`Name of ${voiceLabel(voice)}`}
              autoFocus={toName(voice)}
              onChange={(e) => {
                setDraft(e.target.value);
                setSaved(false);
              }}
            />
            <datalist id={listId}>
              {(people.data ?? []).map((p) => (
                <option key={p.id} value={p.name} />
              ))}
            </datalist>
            <button type="submit" className="btn btnPrimary btnCompact" disabled={!draft.trim() || name.isPending}>
              Name
            </button>
            {!voice.owner && (
              <button type="button" className="btn btnGhost btnCompact" disabled={name.isPending} onClick={() => say({ kind: "owner" })}>
                It’s me
              </button>
            )}
            {voice.state !== "ignored" && (
              <button type="button" className="btn btnGhost btnCompact" disabled={name.isPending} onClick={() => say({ kind: "ignore" })} title="Not a person (music, noise), or not worth naming: no label, not asked again">
                Not a person
              </button>
            )}
          </form>
          {saved && !name.isPending && <p className="fieldHint">Every line of this voice has the name, and New Dawn will recognise it in the next meetings. Write the summary again for it to use the name.</p>}
          {name.error && <p className={styles.error} role="alert">{name.error.message}</p>}
        </>
      ) : (
        <div className={styles.head}>
          <p className={styles.title}>No voice found for this line</p>
          <button type="button" className={`btn btnGhost btnCompact ${styles.close}`} onClick={onClose} aria-label="Close">
            ✕
          </button>
        </div>
      )}

      <label className={styles.row}>
        <span className="fieldHint">Only this line is said by</span>
        <select
          className="input"
          value={line.speaker_id ?? ""}
          disabled={move.isPending}
          onChange={(e) => move.mutate({ seq: line.seq, speakerId: e.target.value || null })}
        >
          <option value="">No one known</option>
          {speakers.map((v) => (
            <option key={v.id} value={v.id}>
              {voiceLabel(v)}
              {voiceLabel(v) !== `Speaker ${v.n}` ? ` (Speaker ${v.n})` : ""}
            </option>
          ))}
        </select>
      </label>
      {move.error && <p className={styles.error} role="alert">{move.error.message}</p>}
    </div>
  );
}
