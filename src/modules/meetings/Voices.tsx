import { useState } from "react";
import type { Meeting, TranscriptSegment } from "../../kernel/bridge/meetings";
import { usePeople } from "../../kernel/bridge/people";
import { useFindSpeakers, useMergeSpeakers, useNameSpeaker, useNewLineSpeaker, useSetLineSpeaker, type MeetingSpeaker, type MeetingSpeakers, type Who } from "../../kernel/bridge/speakers";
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

/** A voice as a transcript label shows it: a guess reads "Lan?" (D-109). */
export function lineLabel(v: MeetingSpeaker): string {
  return v.state === "proposed" && v.person_name && !v.owner ? `${v.person_name}?` : voiceLabel(v);
}

/** Each voice's own muted colour, from the chart palette without orange and red (those mean
 *  primary and record); the owner is grey. */
const DOTS = [1, 2, 3, 4, 7, 8];
export function voiceColour(v: MeetingSpeaker): string {
  return v.owner ? "var(--ink-3)" : `var(--chart-${DOTS[(v.n - 1) % DOTS.length]})`;
}

const minutes = (ms: number) => (ms < 60_000 ? `${Math.max(1, Math.round(ms / 1000))} s` : `${Math.round(ms / 60_000)} min`);

/** Above the transcript (D-109, after Meetily): who spoke, one row per voice — listen, name,
 *  "Sounds like…", It's me, Not a person, merge several into one, and find them again with a
 *  number of people. Open by itself while some voice has no name. */
export function SpeakersPanel({
  meeting,
  speakers,
  hasLines,
  locked,
  onPick,
  onHear,
}: {
  meeting: Meeting;
  speakers: MeetingSpeakers | undefined;
  hasLines: boolean;
  locked: boolean;
  /** Shows the voice's longest line. */
  onPick: (voice: MeetingSpeaker) => void;
  /** None when the recording is gone (retention). */
  onHear?: (voice: MeetingSpeaker) => void;
}) {
  const find = useFindSpeakers(meeting.id);
  const merge = useMergeSpeakers(meeting.id);
  const [open, setOpen] = useState<boolean | null>(null);
  const [ticked, setTicked] = useState<string[]>([]);
  const [keep, setKeep] = useState("");
  const [count, setCount] = useState<number | null>(null);
  if (!speakers || !hasLines) return null;
  if (speakers.running || find.isPending) return <Finding durationMs={meeting.duration_ms ?? 0} />;
  const error = (find.error ?? merge.error) && <p className={styles.error} role="alert">{(find.error ?? merge.error)?.message}</p>;
  const canFind = !locked && !!meeting.audio_path;
  if (!speakers.voices.length) {
    if (!canFind) return error || null;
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
  const voices = [...speakers.voices].sort((a, b) => b.talk_ms - a.talk_ms);
  const todo = voices.filter(toName);
  const shown = open ?? todo.length > 0;
  const people = voices.filter((v) => v.state !== "ignored");
  const picked = voices.filter((v) => ticked.includes(v.id));
  // Keep the name the owner chose, else the one with a name, else who talked most.
  const kept = picked.find((v) => v.id === keep) ?? picked.find((v) => !toName(v)) ?? picked[0];
  const tick = (id: string) => setTicked((t) => (t.includes(id) ? t.filter((x) => x !== id) : [...t, id]));
  return (
    <div className={styles.panel}>
      <div className={styles.bar}>
        <button type="button" className="btn btnSecondary btnCompact" aria-expanded={shown} onClick={() => setOpen(!shown)}>
          Speakers {shown ? "▴" : "▾"}
        </button>
        {todo.length > 0 ? (
          <span className="chip chipPrimary">
            {todo.length} {todo.length === 1 ? "voice" : "voices"} to name
          </span>
        ) : (
          <span className="chip chipPositive">Everyone named</span>
        )}
        {!shown && <span className="fieldHint">Who spoke: {people.map(voiceLabel).filter((l, i, all) => all.indexOf(l) === i).join(", ") || "no one recognised"}</span>}
      </div>
      {shown && (
        <div className={`card ${styles.speakers}`}>
          <ul className={styles.voices}>
            {voices.map((v) => (
              <VoiceRow key={v.id} meetingId={meeting.id} voice={v} ticked={ticked.includes(v.id)} onTick={() => tick(v.id)} onPick={onPick} onHear={onHear} />
            ))}
          </ul>
          {picked.length >= 2 && kept && (
            <div className={styles.row}>
              <span className={styles.ask}>One person? Merge {picked.length} voices as</span>
              <select className="input" value={kept.id} aria-label="The name to keep" onChange={(e) => setKeep(e.target.value)}>
                {picked.map((v) => (
                  <option key={v.id} value={v.id}>
                    {voiceLabel(v)}
                  </option>
                ))}
              </select>
              <button
                type="button"
                className="btn btnPrimary btnCompact"
                disabled={merge.isPending}
                onClick={() => merge.mutate({ keep: kept.id, others: picked.filter((v) => v.id !== kept.id).map((v) => v.id) }, { onSuccess: () => setTicked([]) })}
              >
                Merge
              </button>
              <button type="button" className="btn btnGhost btnCompact" onClick={() => setTicked([])}>
                Cancel
              </button>
            </div>
          )}
          {canFind && (
            <div className={styles.row}>
              <label className={styles.row}>
                <span className="fieldHint">How many people spoke?</span>
                <select className="input" value={count ?? ""} onChange={(e) => setCount(e.target.value ? Number(e.target.value) : null)}>
                  <option value="">Auto</option>
                  {[2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => (
                    <option key={n} value={n}>
                      {n}
                    </option>
                  ))}
                </select>
              </label>
              <button type="button" className="btn btnSecondary btnCompact btnAi" onClick={() => find.mutate(count ?? undefined)}>
                <SparkleIcon /> Find again
              </button>
              <span className="fieldHint">Names you gave and lines you moved are kept</span>
            </div>
          )}
          {error}
        </div>
      )}
    </div>
  );
}

/** One voice in the panel: tick it to merge, its colour and name (shows its line), ▶ Listen,
 *  then whatever it still needs — a name, a yes or no to a guess, or Undo for "Not a person". */
function VoiceRow({
  meetingId,
  voice,
  ticked,
  onTick,
  onPick,
  onHear,
}: {
  meetingId: string;
  voice: MeetingSpeaker;
  ticked: boolean;
  onTick: () => void;
  onPick: (voice: MeetingSpeaker) => void;
  onHear?: (voice: MeetingSpeaker) => void;
}) {
  const people = usePeople();
  const name = useNameSpeaker(meetingId);
  const [draft, setDraft] = useState("");
  const say = (who: Who) => name.mutate({ speakerId: voice.id, who }, { onSuccess: () => setDraft("") });
  const ignored = voice.state === "ignored";
  const label = voiceLabel(voice);
  const listId = `speaker-names-${voice.id}`;
  return (
    <li className={ignored ? `${styles.voice} ${styles.ignored}` : styles.voice}>
      <input type="checkbox" checked={ticked} disabled={ignored} onChange={onTick} aria-label={`Select ${label} to merge`} />
      <span className={styles.dot} style={{ background: voiceColour(voice) }} aria-hidden />
      <button type="button" className={styles.voiceName} onClick={() => onPick(voice)} title="Show this voice in the transcript">
        {label}
        {label !== `Speaker ${voice.n}` && <span className="fieldHint"> · Speaker {voice.n}</span>}
      </button>
      <span className="fieldHint">
        {minutes(voice.talk_ms)} · {voice.lines} {voice.lines === 1 ? "line" : "lines"}
      </span>
      {onHear && (
        <button type="button" className="btn btnGhost btnCompact" onClick={() => onHear(voice)} title={`${formatClock(voice.sample_start_ms)}–${formatClock(voice.sample_end_ms)}`}>
          ▶ Listen
        </button>
      )}
      <span className={styles.voiceActions}>
        {ignored ? (
          <>
            <span className="fieldHint">Not a person</span>
            <button type="button" className="btn btnGhost btnCompact" disabled={name.isPending} onClick={() => say({ kind: "unknown" })}>
              Undo
            </button>
          </>
        ) : (
          <>
            {voice.state === "proposed" && voice.person_name && voice.person_id && (
              <>
                <span className={styles.ask}>Sounds like {voice.person_name}</span>
                <button type="button" className="btn btnSecondary btnCompact" disabled={name.isPending} onClick={() => say({ kind: "person", id: voice.person_id ?? "" })}>
                  Yes
                </button>
                <button type="button" className="btn btnGhost btnCompact" disabled={name.isPending} onClick={() => say({ kind: "unknown" })}>
                  No
                </button>
              </>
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
                placeholder={toName(voice) ? "Who is this?" : "Rename"}
                aria-label={`Name of ${label}`}
                onChange={(e) => setDraft(e.target.value)}
              />
              <datalist id={listId}>
                {(people.data ?? []).map((p) => (
                  <option key={p.id} value={p.name} />
                ))}
              </datalist>
              {draft.trim() && (
                <button type="submit" className="btn btnPrimary btnCompact" disabled={name.isPending}>
                  Name
                </button>
              )}
            </form>
            {!voice.owner && (
              <button type="button" className="btn btnGhost btnCompact" disabled={name.isPending} onClick={() => say({ kind: "owner" })}>
                It’s me
              </button>
            )}
            <button type="button" className="btn btnGhost btnCompact" disabled={name.isPending} onClick={() => say({ kind: "ignore" })} title="Music, noise, or not worth naming: no label, not asked again">
              Not a person
            </button>
          </>
        )}
      </span>
      {name.error && (
        <p className={styles.error} role="alert">
          {name.error.message}
        </p>
      )}
    </li>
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

/** The line select's "New speaker": someone no voice was found for. */
const NEW = "new";

/** Under a line: who said it — hear the voice, step through its lines, say who it is, or give
 *  just this line to another voice. */
export function VoiceCard({
  meetingId,
  line,
  speakers,
  place,
  onStep,
  onSample,
  onClose,
}: {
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
  const people = usePeople();
  const name = useNameSpeaker(meetingId);
  const move = useSetLineSpeaker(meetingId);
  const fresh = useNewLineSpeaker(meetingId);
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
          {saved && !name.isPending && <p className="fieldHint">Every line of this voice has the name — the summary and Tasks too — and New Dawn will recognise it in the next meetings.</p>}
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
          disabled={move.isPending || fresh.isPending}
          onChange={(e) => (e.target.value === NEW ? fresh.mutate(line.seq) : move.mutate({ seq: line.seq, speakerId: e.target.value || null }))}
        >
          <option value="">No one known</option>
          <option value={NEW}>New speaker</option>
          {speakers.map((v) => (
            <option key={v.id} value={v.id}>
              {voiceLabel(v)}
              {voiceLabel(v) !== `Speaker ${v.n}` ? ` (Speaker ${v.n})` : ""}
            </option>
          ))}
        </select>
      </label>
      {(move.error ?? fresh.error) && <p className={styles.error} role="alert">{(move.error ?? fresh.error)?.message}</p>}
    </div>
  );
}
