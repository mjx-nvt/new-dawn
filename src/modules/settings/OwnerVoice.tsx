import { useEffect, useRef, useState } from "react";
import { audioUrl } from "../../kernel/bridge/meetings";
import { cancelOwnerVoice, useForgetOwnerVoice, useOwnerVoice, useStartOwnerVoice, useStopOwnerVoice, type VoiceLang } from "../../kernel/bridge/profile";
import { formatDay } from "../../kernel/format/format";
import DangerButton from "../../kernel/shell/DangerButton";
import { formatClock } from "../meetings/format";
import styles from "./OwnerVoice.module.css";

/** What each recording asks for: a passage read aloud, then free talk — a voice heard both ways is
 *  recognised better in real meetings (D-095). */
const LANGS: { lang: VoiceLang; title: string; passage: string; then: string }[] = [
  {
    lang: "vi",
    title: "Tiếng Việt",
    passage:
      "Chào mọi người, hôm nay chúng ta họp để rà soát tiến độ dự án và thống nhất các bước tiếp theo. Tuần vừa rồi, nhóm kỹ thuật đã hoàn thành phần lớn hạng mục, nhưng vẫn còn vài vấn đề về ngân sách và thời hạn bàn giao. Tôi đề nghị mỗi bộ phận báo cáo ngắn gọn: việc đã làm, khó khăn gặp phải và hỗ trợ cần thiết. Sau đó, chúng ta sẽ chốt người phụ trách và ngày hoàn thành cho từng đầu việc.",
    then: "Rồi nói tự nhiên thêm khoảng nửa phút, như trong một cuộc họp: công việc tuần này, một dự án, bất cứ điều gì.",
  },
  {
    lang: "en",
    title: "English",
    passage:
      "Good morning, everyone, and thanks for joining. Today I'd like to review where we are on the project and agree on the next steps. Over the past week the team finished most of the planned work, but a few questions remain about the budget and the delivery date. Let's go around the table: share what's done, what's blocking you, and what support you need. Then we'll confirm an owner and a deadline for every action item.",
    then: "Then keep talking for about half a minute, as you would in a meeting: your week, a project, anything.",
  },
];

/** A good recording is about this long: the passage and half a minute of talk. */
const AIM_MS = 60_000;

/** Your voice (D-095): recorded once in each language you hold meetings in, so New Dawn knows you
 *  in every meeting — even the ones where you mostly take the notes. The welcome steps and
 *  Settings → General show it. */
export default function OwnerVoice({ hint }: { hint?: string }) {
  const voice = useOwnerVoice();
  const start = useStartOwnerVoice();
  const stop = useStopOwnerVoice();
  const forget = useForgetOwnerVoice();
  const recording = voice.data?.recording ?? null;
  // The take being learned (the recording itself is over by then).
  const [learning, setLearning] = useState<VoiceLang | null>(null);
  // A take still running when the page goes (Continue, another tab) is thrown away.
  const running = useRef(false);
  running.current = recording !== null;
  useEffect(
    () => () => {
      if (running.current) void cancelOwnerVoice().catch(() => undefined);
    },
    [],
  );
  const error = start.error ?? stop.error ?? forget.error;
  const fresh = () => {
    start.reset();
    stop.reset();
    forget.reset();
  };
  const done = (lang: VoiceLang) => {
    fresh();
    setLearning(lang);
    stop.mutate(true, { onSettled: () => setLearning(null) });
  };
  return (
    <div className={styles.voices}>
      {hint && <p className="fieldHint">{hint}</p>}
      {LANGS.map(({ lang, title, passage, then }) => {
        const sample = voice.data?.samples.find((s) => s.lang === lang) ?? null;
        const here = recording?.lang === lang ? recording : null;
        const level = here?.level ?? 0;
        const learningThis = learning === lang;
        return (
          <section key={lang} className={`card ${styles.card}`} aria-label={`Your voice in ${title}`}>
            <div className={styles.head}>
              <h3 className={styles.title}>{title}</h3>
              {sample ? <span className="chip chipPositive">Recorded</span> : <span className="ghostPill chip">Not yet</span>}
            </div>
            <blockquote className={styles.passage} lang={lang}>
              {passage}
            </blockquote>
            <p className="fieldHint" lang={lang}>
              {then}
            </p>
            {here || learningThis ? (
              <div className={styles.row}>
                <div className={styles.meter} role="meter" aria-label="Microphone level" aria-valuemin={0} aria-valuemax={1} aria-valuenow={level}>
                  <span style={{ width: `${Math.min(100, Math.sqrt(level) * 250)}%` }} />
                </div>
                {here && (
                  <span className={styles.clock}>
                    {formatClock(here.ms)} <span className="fieldHint">of about {formatClock(AIM_MS)}</span>
                  </span>
                )}
                {learningThis ? (
                  <span className="fieldHint" aria-busy="true">
                    Learning your voice…
                  </span>
                ) : (
                  <>
                    <button type="button" className="btn btnPrimary btnCompact" disabled={stop.isPending} onClick={() => done(lang)}>
                      Done
                    </button>
                    <button
                      type="button"
                      className="btn btnGhost btnCompact"
                      disabled={stop.isPending}
                      onClick={() => {
                        fresh();
                        stop.mutate(false);
                      }}
                    >
                      Cancel
                    </button>
                  </>
                )}
              </div>
            ) : (
              <div className={styles.row}>
                <button
                  type="button"
                  className="btn btnRecord btnCompact"
                  disabled={!voice.data || recording !== null || start.isPending || stop.isPending}
                  aria-label={`${sample ? "Record again" : "Record"} your voice in ${title}`}
                  onClick={() => {
                    fresh();
                    start.mutate(lang);
                  }}
                >
                  <span className="recordDot" aria-hidden="true" /> {sample ? "Record again" : "Record"}
                </button>
                {sample ? (
                  <>
                    {sample.path && <Listen key={sample.recorded_at} src={`${audioUrl(sample.path)}?v=${encodeURIComponent(sample.recorded_at)}`} title={title} />}
                    <span className="fieldHint">
                      Learned from {Math.round(sample.talk_ms / 1000)} s of speech · {formatDay(sample.recorded_at)}
                    </span>
                    <span className={styles.spacer} />
                    <DangerButton
                      confirm={`Forget your ${title} voice?`}
                      onConfirm={() => {
                        fresh();
                        forget.mutate(lang);
                      }}
                      disabled={forget.isPending}
                    >
                      Forget
                    </DangerButton>
                  </>
                ) : (
                  <span className="fieldHint">About a minute: read the passage, then keep talking.</span>
                )}
              </div>
            )}
          </section>
        );
      })}
      {error && (
        <p className="formError" role="alert">
          {error.message}
        </p>
      )}
    </div>
  );
}

/** Plays a saved recording (the query names the take, so a new one isn't served from cache). */
function Listen({ src, title }: { src: string; title: string }) {
  const audio = useRef<HTMLAudioElement>(null);
  const [playing, setPlaying] = useState(false);
  const [failed, setFailed] = useState(false);
  const toggle = () => {
    const a = audio.current;
    if (!a) return;
    if (!a.paused) {
      a.pause();
      a.currentTime = 0;
    } else void a.play().catch((e: unknown) => (e as Error).name !== "AbortError" && setFailed(true)); // Stop before it began isn't a failure
  };
  return (
    <>
      <audio ref={audio} src={src} preload="none" onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onEnded={() => setPlaying(false)} onError={() => setFailed(true)} />
      <button type="button" className="btn btnSecondary btnCompact" disabled={failed} aria-label={`${playing ? "Stop" : "Listen to"} your voice in ${title}`} onClick={toggle}>
        {failed ? "Can't be played" : playing ? "Stop" : "Listen"}
      </button>
    </>
  );
}
