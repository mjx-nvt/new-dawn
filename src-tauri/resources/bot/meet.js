// New Dawn's notetaker in Google Meet (D-096): joins as a guest with camera and microphone off,
// says it's taking notes in the chat, reports its state, who is in, and who is speaking. Selectors
// are the ones the maintained open-source bots use (late 2026); Meet changes them — each step
// fails soft and reports what it saw (`log`).
(() => {
  if (window.top !== window || window.__ndMeet) return;
  window.__ndMeet = true;
  const config = window.__ndConfig || {};
  const send = (m) => (window.__ndSend ? window.__ndSend(m) : undefined);
  const log = (m) => send({ t: "log", m: "meet: " + m });
  const body = () => (document.body ? document.body.innerText : "");
  const has = (...texts) => {
    const all = body();
    return texts.find((t) => all.includes(t));
  };
  const buttons = () => [...document.querySelectorAll('button, [role="button"]')];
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

  let state = "";
  let asked = false;
  let greeted = false;
  let leaving = false;
  let lastPeople = "";
  let lastSpeaking = "";
  const report = (s, why) => {
    if (s === state) return;
    state = s;
    send(why ? { t: "state", s, why } : { t: "state", s });
    log("state " + s + (why ? " (" + why + ")" : ""));
  };

  const LOBBY = ["Asking to be let in", "when someone lets you in", "Please wait until a meeting host brings you"];
  const DENIED = ["denied your request to join", "No one responded to your request", "You can’t join this video call", "You can't join this video call", "Meeting not found"];
  const ENDED = ["You've been removed from the meeting", "You’ve been removed from the meeting", "Meeting ended", "Call ended", "You left the meeting", "The call ended"];

  const leaveButton = () => document.querySelector('button[aria-label="Leave call"]');

  const tiles = () => [...document.querySelectorAll("div[data-participant-id]")];
  const tileName = (tile) => {
    const el = tile.querySelector("span.notranslate") || tile.querySelector("[data-self-name]");
    return el ? (el.getAttribute("data-self-name") || el.innerText || "").trim() : "";
  };
  // Meet's "speaking" marks are obfuscated classes that change between releases.
  const SPEAKING = ["Oaajhc", "HX2H7", "wEsLMd", "OgVli"];
  const speaking = (tile) => SPEAKING.some((c) => tile.querySelector("." + c) || tile.classList.contains(c));

  // The consent message: the chat opened once, the message written when its box shows (Meet no
  // longer says on the button whether the panel is open), the panel closed after.
  let chatAsked = 0;
  const chatButton = () => document.querySelector('button[data-panel-id="2"]') || labelled(/^chat with everyone/i);
  const greet = () => {
    if (greeted || !config.message) return;
    const box = [...document.querySelectorAll('textarea, [contenteditable="true"][role="textbox"]')].find(
      (el) => el.name !== "g-recaptcha-response" && el.offsetParent !== null,
    );
    if (!box) {
      if (Date.now() - chatAsked > 5000 && click(chatButton())) chatAsked = Date.now();
      return;
    }
    if (box.tagName === "TEXTAREA") type(box, config.message);
    else {
      box.focus();
      document.execCommand("insertText", false, config.message);
    }
    const sendButton = labelled(/send a message|^send$/i) || buttons().find((b) => (b.innerText || "").trim() === "send");
    if (!click(sendButton)) box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", bubbles: true }));
    greeted = true;
    log("consent message posted");
    setTimeout(() => box.offsetParent !== null && click(chatButton()), 1500);
  };

  const inCall = () => {
    // Who is in, and who speaks (names only; the notetaker's own tile left out).
    const all = tiles();
    // Its own tile left out (Meet's mark for it, or its name).
    const others = all.filter((t) => !t.querySelector("[data-self-name]") && tileName(t) !== config.name);
    const names = [...new Set(others.map(tileName).filter(Boolean))];
    const count = document.querySelector("[data-avatar-count]");
    const n = count ? Number(count.getAttribute("data-avatar-count")) || names.length + 1 : names.length + 1;
    const people = n + "|" + names.join(",");
    if (people !== lastPeople) {
      lastPeople = people;
      send({ t: "people", n, names });
    }
    const now = [...new Set(others.filter(speaking).map(tileName).filter(Boolean))].sort();
    if (now.join(",") !== lastSpeaking) {
      lastSpeaking = now.join(",");
      send({ t: "speaking", names: now });
    }
    click(labelled(/^got it$/i));
    greet();
  };

  const tick = () => {
    if (leaving) return;
    if (!location.host.endsWith("meet.google.com")) {
      if (state === "in") report("left", "Left the meeting page");
      return;
    }
    const ended = has(...ENDED);
    if (ended && asked) return report("left", ended);
    const denied = has(...DENIED);
    if (denied) return report("left", denied);
    const waiting = has(...LOBBY);
    if (waiting) return report("lobby");
    if (asked && leaveButton()) {
      // A "this meeting is being recorded / taking notes" notice asks to confirm.
      const notice = [...document.querySelectorAll('[role="dialog"]')].find((d) => /taking notes|will be shared with/i.test(d.innerText));
      if (notice) click([...notice.querySelectorAll("button")].find((b) => /join now/i.test(b.innerText)));
      report("in");
      return inCall();
    }
    // Before joining: as a guest (not signed in), no devices, the name, camera and microphone
    // off, then ask.
    click(labelled(/continue as guest/i));
    click(labelled(/continue without microphone and camera/i));
    const name = document.querySelector('input[type="text"][aria-label="Your name"]') ||
      [...document.querySelectorAll('input[type="text"]')].find((i) => i.offsetParent !== null && i.getAttribute("aria-hidden") !== "true");
    if (name && !name.value && config.name) type(name, config.name);
    click(document.querySelector('[aria-label*="Turn off microphone"]'));
    click(document.querySelector('[aria-label*="Turn off camera"]'));
    if (!asked) {
      const join = labelled(/^(ask to join|join now|join anyway)\b/i);
      if (join && (!name || name.value)) {
        asked = click(join);
        if (asked) report("joining");
      }
    }
  };

  window.__ndLeave = () => {
    leaving = true;
    if (!click(leaveButton())) click(labelled(/return to home screen|cancel/i));
    setTimeout(() => {
      click(labelled(/leave meeting|just leave the meeting/i));
      report("left", state === "in" ? undefined : "Left before it was let in");
    }, 1500);
  };

  setInterval(tick, 1000);
})();
