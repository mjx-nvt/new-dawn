import { useEffect, useRef, useState } from "react";
import {
  modelLabel,
  useChooseAiProvider,
  useCloudSettings,
  useSaveCloudKey,
  type CloudSettings,
  type Provider,
} from "../../kernel/bridge/models";
import styles from "./ModelsPanel.module.css";

const NAME: Record<Provider, string> = { local: "On this Mac", claude: "Claude", gemini: "Gemini" };
const CLAUDE_MODELS = ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"];
const GEMINI_MODEL = "gemini-3.8-flash";

const BILLING: Record<"claude" | "gemini", string> = {
  claude:
    "Billed to your Claude Console account, not your Claude subscription. Max, Ultra and Team plans include monthly API credits ($100 / $200 / up to $500): claim them once on claude.ai → Settings → Billing → API credits, then use a key from that Console organization. Pro and Free plans pay per use.",
  gemini:
    "A free key allows up to about 20 meetings a day (Google's 20 requests, counted from midnight Pacific time), and Google may use what you send to improve its products. With billing turned on it isn't used that way, and a meeting costs a few cents.",
};

const WHERE_KEY: Record<"claude" | "gemini", string> = {
  claude: "Create one in the Claude Console (platform.claude.com) → API keys.",
  gemini: "Create one in Google AI Studio (aistudio.google.com) → Get API key.",
};

function inUse(s: CloudSettings): string {
  if (s.provider === "local") return "On this Mac — nothing leaves it.";
  const model = s.provider === "claude" ? s.claude_model : GEMINI_MODEL;
  return `${modelLabel(model)} — transcript text, notes and names go to ${s.provider === "claude" ? "Anthropic" : "Google"}.`;
}

/** Settings → Models → Where your AI runs (D-107): one choice for every text job — this Mac, Claude
 *  or Gemini — with each provider's key (checked, kept owner-only on this Mac) and what it costs.
 *  Switching to a cloud provider asks once what leaves the Mac. */
export default function CloudChoice() {
  const settings = useCloudSettings();
  const s = settings.data;
  const [shown, setShown] = useState<Provider | null>(null);
  const [asking, setAsking] = useState<"claude" | "gemini" | null>(null);
  const choose = useChooseAiProvider();
  if (settings.error)
    return (
      <section className="section">
        <h2 className="sectionTitle">Where your AI runs</h2>
        <p className={`rowHint ${styles.error}`} role="alert">
          {settings.error.message}
        </p>
      </section>
    );
  if (!s) return null;
  const view = shown ?? s.provider;
  return (
    <section className="section">
      <h2 className="sectionTitle">Where your AI runs</h2>
      <p className="sectionSubtitle">Summaries, emails and every other text job. Transcription, voices and Live translation always stay on this Mac.</p>
      <div className="group">
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Text jobs</p>
            <p className="rowHint">{inUse(s)}</p>
          </div>
          <div className="rowControl">
            <div className="segmented" role="group" aria-label="Show the settings of">
              {(["local", "claude", "gemini"] as const).map((p) => (
                <button key={p} type="button" aria-pressed={view === p} onClick={() => setShown(p)}>
                  {NAME[p]}
                </button>
              ))}
            </div>
          </div>
        </div>
        {view === "local" ? (
          <div className="groupRow">
            <div className="rowText">
              <p className="rowLabel">On this Mac</p>
              <p className="rowHint">Qwen through Ollama, set below. Private: nothing leaves this Mac.</p>
            </div>
            <div className="rowControl">
              {s.provider === "local" ? (
                <span className="chip chipPrimary">In use</span>
              ) : (
                <button type="button" className="btn btnPrimary btnCompact" disabled={choose.isPending} onClick={() => choose.mutate({ provider: "local" })}>
                  Use this Mac
                </button>
              )}
            </div>
          </div>
        ) : (
          <ProviderRows key={view} provider={view} settings={s} onUse={() => setAsking(view)} />
        )}
        {choose.error && (
          <div className="groupRow">
            <p className={`rowHint ${styles.error}`} role="alert">
              {choose.error.message}
            </p>
          </div>
        )}
      </div>
      {asking && (
        <ConsentSheet
          provider={asking}
          model={asking === "claude" ? s.claude_model : GEMINI_MODEL}
          pending={choose.isPending}
          onCancel={() => setAsking(null)}
          onConfirm={() => choose.mutate({ provider: asking }, { onSettled: () => setAsking(null) })}
        />
      )}
    </section>
  );
}

function ProviderRows({ provider, settings, onUse }: { provider: "claude" | "gemini"; settings: CloudSettings; onUse: () => void }) {
  const save = useSaveCloudKey();
  const choose = useChooseAiProvider();
  const [key, setKey] = useState("");
  const has = provider === "claude" ? settings.has_claude_key : settings.has_gemini_key;
  const submit = () => save.mutate({ provider, key }, { onSuccess: () => setKey("") });
  return (
    <>
      {provider === "claude" && (
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Model</p>
            <p className="rowHint">One model for everything. Opus and Sonnet read a whole meeting at once; Haiku reads it in parts and costs the least.</p>
          </div>
          <div className="rowControl">
            <select
              className="input"
              aria-label="Claude model"
              value={settings.claude_model}
              disabled={choose.isPending}
              onChange={(e) => choose.mutate({ provider: settings.provider, claudeModel: e.target.value })}
            >
              {CLAUDE_MODELS.map((m) => (
                <option key={m} value={m}>
                  {modelLabel(m)}
                </option>
              ))}
            </select>
          </div>
        </div>
      )}
      {choose.error && (
        <div className="groupRow">
          <p className={`rowHint ${styles.error}`} role="alert">
            {choose.error.message}
          </p>
        </div>
      )}
      <div className="groupRow">
        <div className="rowText">
          <p className="rowLabel">API key</p>
          <p className="rowHint">
            {has ? "A key is saved on this Mac, owner-only and out of backups. Paste another to replace it." : `${WHERE_KEY[provider]} It is checked, then kept on this Mac only.`}
          </p>
        </div>
      </div>
      <div className="groupRow">
        <div className={styles.keyForm}>
          <input
            className={`input ${styles.addField}`}
            type="password"
            autoComplete="off"
            aria-label={`${NAME[provider]} API key`}
            placeholder={provider === "claude" ? "sk-ant-…" : "Your Gemini API key"}
            value={key}
            onChange={(e) => setKey(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && key.trim() && submit()}
          />
          <button type="button" className="btn btnSecondary btnCompact" disabled={!key.trim() || save.isPending} onClick={submit}>
            {save.isPending ? "Checking…" : "Check and save"}
          </button>
          {has && (
            <button type="button" className="btn btnGhost btnCompact" disabled={save.isPending} onClick={() => save.mutate({ provider, key: "" })}>
              Remove
            </button>
          )}
        </div>
      </div>
      {(save.error || save.isSuccess) && (
        <div className="groupRow">
          {save.error ? (
            <p className={`rowHint ${styles.error}`} role="alert">
              {save.error.message}
            </p>
          ) : (
            <p className="rowHint">{save.variables?.key ? "The key works and is saved." : "The key is removed."}</p>
          )}
        </div>
      )}
      <div className="groupRow">
        <div className="rowText">
          <p className="rowLabel">What it costs</p>
          <p className="rowHint">{BILLING[provider]}</p>
        </div>
      </div>
      <div className="groupRow">
        <div className="rowText">
          <p className="rowLabel">Use {NAME[provider]}</p>
          <p className="rowHint">
            {settings.provider === provider
              ? "Every text job but Live translation runs here now."
              : has
                ? "From the next job on. Summaries already written stay as they are."
                : "Save a key first."}
          </p>
        </div>
        <div className="rowControl">
          {settings.provider === provider ? (
            <span className="chip chipPrimary">In use</span>
          ) : (
            <button type="button" className="btn btnPrimary btnCompact" disabled={!has} onClick={onUse}>
              Use {NAME[provider]}
            </button>
          )}
        </div>
      </div>
    </>
  );
}

/** What leaves the Mac, said once before the switch. */
function ConsentSheet({
  provider,
  model,
  pending,
  onCancel,
  onConfirm,
}: {
  provider: "claude" | "gemini";
  model: string;
  pending: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  const company = provider === "claude" ? "Anthropic" : "Google";
  return (
    <dialog
      ref={dialog}
      className="glass sheet"
      aria-labelledby="cloud-consent-title"
      onCancel={(e) => {
        e.preventDefault();
        if (!pending) onCancel();
      }}
    >
      <div className="sheetBody">
        <h2 id="cloud-consent-title" className="sheetHeading">
          Use {modelLabel(model)} for the text jobs?
        </h2>
        <p className={styles.consent}>
          <strong>Sent to {company}:</strong> the transcript text, your notes and the names of the people in each meeting — for the summaries, emails, name checks,
          corrections, tasks, CRM, inbox, projects, the assistant and workflows.
        </p>
        <p className={styles.consent}>
          <strong>Never leaves this Mac:</strong> the audio, the voices and the recordings. Transcription, who spoke and Live translation stay here.
        </p>
        {provider === "gemini" && <p className={styles.consent}>On a free key, Google may use what you send to improve its products. With billing turned on, it isn't used that way.</p>}
        <p className="fieldHint">You can go back to “On this Mac” at any time; from then on nothing more is sent.</p>
        <div className="sheetActions">
          <button type="button" className="btn btnGhost" disabled={pending} onClick={onCancel}>
            Cancel
          </button>
          <button type="button" className="btn btnPrimary" disabled={pending} onClick={onConfirm}>
            Use {NAME[provider]}
          </button>
        </div>
      </div>
    </dialog>
  );
}
