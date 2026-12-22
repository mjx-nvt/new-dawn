// New Dawn's notetaker in Microsoft Teams (D-096): joins the meeting in the browser as a guest with
// camera and microphone off, turns on live captions in its own view, and reports its state, who is
// in, and who is speaking (captions' authors and the speaking outline). Selectors are the ones the
// maintained open-source bots use (late 2026); each step fails soft and reports what it saw.
(() => {
  if (window.top !== window || window.__ndTeams) return;
  window.__ndTeams = true;
  const config = window.__ndConfig || {};
  const send = (m) => (window.__ndSend ? window.__ndSend(m) : undefined);
  const log = (m) => send({ t: "log", m: "teams: " + m });
  const body = () => (document.body ? document.body.innerText : "");
  const has = (...texts) => {
    const all = body().toLowerCase();
    return texts.find((t) => all.includes(t.toLowerCase()));
  };
  const buttons = () => [...document.querySelectorAll('button, [role="button"], [role="menuitem"], [role="menuitemcheckbox"], [role="menuitemradio"]')];
  // A control whose label or text matches (each tried alone: an anchored pattern must see its start).
  const labelled = (re) =>
    buttons().find((b) => re.test((b.getAttribute("aria-label") || "").trim()) || re.test((b.innerText || "").trim()));
  const click = (el) => {
    if (!el || el.disabled || el.getAttribute("aria-disabled") === "true") return false;
    el.click();
    return true;
  };
  const type = (el, value) => {
    const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  };
  // Teams keeps Join disabled for names with other characters.
  const guestName = (config.name || "New Dawn notetaker").replace(/[^\p{L}\p{N} \-'._@]/gu, "").trim();

  let state = "";
  let asked = false;
  let leaving = false;
  let captionTries = 0;
  let lastPeople = "";
  let lastSpeaking = "";
  let rows = 0;
  const report = (s, why) => {
    if (s === state) return;
    state = s;
    send(why ? { t: "state", s, why } : { t: "state", s });
    log("state " + s + (why ? " (" + why + ")" : ""));
  };

  const LOBBY = ["Someone will let you in shortly", "Waiting for someone to let you in", "Waiting to be admitted"];
  const DENIED = ["you were denied access to the meeting"];
  const ENDED = ["the meeting has ended", "call ended", "you’ve been removed", "you've been removed"];

  const leaveButton = () =>
    document.querySelector('#hangup-button, button[data-tid="hangup-main-btn"]') ||
    buttons().find((b) => /^leave\b/i.test(b.getAttribute("aria-label") || ""));

  const captionsOn = () => {
    if (document.querySelector('[data-tid="closed-caption-renderer-wrapper"]') || captionTries > 6) return;
    captionTries += 1;
    const item = labelled(/^(captions|show live captions|turn on live captions)$/i);
    if (click(item)) return log("captions on");
    const speech = buttons().find((b) => /language/i.test(b.innerText || "") && /speech/i.test(b.innerText || ""));
    if (click(speech)) {
      setTimeout(() => click(labelled(/live captions/i)), 500);
      return;
    }
    click(document.querySelector('#callingButtons-showMoreBtn, button[aria-label="More"], button[aria-label="More options"]'));
    setTimeout(() => {
      if (!document.querySelector('[data-tid="closed-caption-renderer-wrapper"]')) {
        const again = labelled(/^(captions|show live captions|turn on live captions)$/i);
        if (!click(again)) document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      }
    }, 700);
  };

  const captions = () => {
    const wrap = document.querySelector('[data-tid="closed-caption-renderer-wrapper"]');
    if (!wrap) return;
    const authors = [...wrap.querySelectorAll('[data-tid="author"]')];
    const texts = [...wrap.querySelectorAll('[data-tid="closed-caption-text"]')];
    authors.forEach((author, k) => {
      const text = texts[k];
      if (!text) return;
      if (!text.dataset.nd) {
        rows += 1;
        text.dataset.nd = "r" + rows;
      }
      const words = (text.innerText || "").trim();
      if (words && text.dataset.ndSeen !== words) {
        text.dataset.ndSeen = words;
        send({ t: "caption", id: text.dataset.nd, name: (author.innerText || "").trim(), text: words });
      }
    });
  };

  const inCall = () => {
    captionsOn();
    captions();
    // Who speaks: the outline around a video tile; the tile's data-tid is the person's name.
    const now = [...document.querySelectorAll('[data-tid="voice-level-stream-outline"]')]
      .filter((o) => {
        const style = getComputedStyle(o);
        return style.display !== "none" && style.visibility !== "hidden" && Number(style.opacity) > 0.1;
      })
      .map((o) => (o.closest("[data-stream-type][data-tid]") || {}).dataset?.tid || "")
      .filter((n) => n && n !== guestName);
    const speaking = [...new Set(now)].sort().join(",");
    if (speaking !== lastSpeaking) {
      lastSpeaking = speaking;
      send({ t: "speaking", names: speaking ? speaking.split(",") : [] });
    }
    const roster = document.querySelector('button[data-tid*="roster" i]');
    const counted = roster ? Number(((roster.innerText || roster.getAttribute("aria-label") || "").match(/\d+/) || [])[0]) : 0;
    const alone = has("you're the only one here", "you’re the only one here", "waiting for others to join");
    const n = alone ? 1 : counted || 0;
    const names = [...document.querySelectorAll("[data-stream-type][data-tid]")]
      .map((t) => t.dataset.tid)
      .filter((name) => name && name !== guestName && !/^(local|screen)/i.test(name));
    const people = n + "|" + [...new Set(names)].join(",");
    if (people !== lastPeople) {
      lastPeople = people;
      send({ t: "people", n: n || names.length + 1, names: [...new Set(names)] });
    }
  };

  const tick = () => {
    if (leaving) return;
    const ended = has(...ENDED);
    if (ended && asked) return report("left", ended);
    const denied = has(...DENIED);
    if (denied) return report("left", "Denied access");
    if (/login\.microsoftonline\.com|login\.live\.com/.test(location.host)) {
      return report("left", "This meeting wants a signed-in Microsoft account");
    }
    if (has(...LOBBY)) return report("lobby");
    if (asked && leaveButton()) {
      report("in");
      return inCall();
    }
    // The "use the app" page, the no-devices question, the name, camera and microphone, join.
    click(
      document.querySelector('button[aria-label="Join meeting from this browser"], button[aria-label="Continue on this browser"], button[aria-label="Join on this browser"]') ||
        labelled(/^(continue on this browser|join from browser|join on the web instead)$/i),
    );
    click(labelled(/continue without audio or video/i));
    const name = document.querySelector('input[data-tid="prejoin-display-name-input"]') || document.querySelector('input[placeholder*="name" i]');
    if (name && !name.value) type(name, guestName);
    const camera = document.querySelector('input[data-tid="toggle-video"]');
    if (camera && camera.checked) click(camera);
    const mute = document.querySelector('input[data-tid="toggle-mute"]');
    if (mute && !mute.checked) click(mute);
    if (!asked) {
      const join = document.querySelector('[data-tid="prejoin-join-button"]') || labelled(/^join now$/i);
      if (join && (!name || name.value) && click(join)) {
        asked = true;
        report("joining");
      }
    }
  };

  window.__ndLeave = () => {
    leaving = true;
    if (!click(leaveButton())) click(labelled(/^cancel$/i));
    setTimeout(() => {
      click([...document.querySelectorAll('[role="dialog"] button')].find((b) => /^leave$/i.test((b.innerText || "").trim())));
      report("left", state === "in" ? undefined : "Left before it was let in");
    }, 1500);
  };

  setInterval(tick, 1000);
})();
