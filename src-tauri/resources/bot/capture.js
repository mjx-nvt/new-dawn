// New Dawn's notetaker (D-096): runs in the meeting's page before its own scripts. It hears what
// the notetaker receives — the remote audio tracks of the page's WebRTC connections, and whatever
// the page plays (Meet decodes the call itself and plays it through Web Audio), mixed at 16 kHz —
// and hands it to New Dawn through the `__nd` binding with the wall-clock time of its first
// sample. Its own (silent, fake) microphone is left out. Nothing is sent anywhere else; the tab
// itself is muted.
(() => {
  if (window.__ndHooked) return;
  window.__ndHooked = true;
  const send = (message) => {
    try {
      window.__nd(JSON.stringify(message));
    } catch (e) {
      // The binding isn't there (a page New Dawn didn't open): nothing to do.
    }
  };
  window.__ndSend = send;

  const RATE = 16000;
  // Every track heard: id → { track, how, analyser } (the analyser lets a test run see each one's level).
  const tracks = new Map();
  window.__ndTracks = tracks;
  let ctx = null;
  let sink = null;
  // Our own calls into the hooked APIs below aren't the page's.
  let ours = false;

  const start = () => {
    if (ctx) return;
    ctx = new AudioContext({ sampleRate: RATE });
    // 4096 frames = 256 ms a message.
    sink = ctx.createScriptProcessor(4096, 1, 1);
    sink.onaudioprocess = (e) => {
      const data = e.inputBuffer.getChannelData(0);
      const at = Date.now() - (data.length / RATE) * 1000;
      const bytes = new Uint8Array(data.buffer.slice(0));
      let text = "";
      for (let i = 0; i < bytes.length; i += 0x8000) {
        text += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
      }
      send({ t: "audio", at, d: btoa(text) });
    };
    // Processed but never heard.
    const silent = ctx.createGain();
    silent.gain.value = 0;
    sink.connect(silent);
    silent.connect(ctx.destination);
  };

  // The notetaker's own microphone tracks (getUserMedia): never part of the call it records.
  const local = new Set();
  const getUserMedia = MediaDevices.prototype.getUserMedia;
  MediaDevices.prototype.getUserMedia = function (...args) {
    return getUserMedia.apply(this, args).then((stream) => {
      stream.getTracks().forEach((t) => local.add(t.id));
      return stream;
    });
  };

  const capture = (track, how) => {
    if (!track || track.kind !== "audio" || tracks.has(track.id) || local.has(track.id)) return;
    const entry = { track, how, analyser: null };
    tracks.set(track.id, entry);
    start();
    if (ctx.state === "suspended") ctx.resume();
    const stream = new MediaStream([track]);
    ours = true;
    // Chrome hands Web Audio silence for a remote call track unless the track also plays in a
    // media element: a muted one, never attached to the page, is enough.
    const element = new Audio();
    element.muted = true;
    element.srcObject = stream;
    element.play().catch(() => {});
    const source = ctx.createMediaStreamSource(stream);
    ours = false;
    entry.analyser = ctx.createAnalyser();
    source.connect(entry.analyser);
    source.connect(sink);
    track.addEventListener("ended", () => {
      try {
        source.disconnect();
      } catch (e) {}
      element.srcObject = null;
      tracks.delete(track.id);
    });
    send({ t: "track", n: tracks.size, how });
  };
  const audioOf = (stream) => {
    try {
      return stream && typeof stream.getAudioTracks === "function" ? stream.getAudioTracks() : [];
    } catch (e) {
      return [];
    }
  };

  const Original = window.RTCPeerConnection;
  if (Original) {
    window.RTCPeerConnection = class extends Original {
      constructor(...args) {
        super(...args);
        this.addEventListener("track", (e) => capture(e.track, "connection"));
      }
    };
  }

  // Where else a page may play the call: a media element (in the page or not), its own Web
  // Audio, or a copy of a track.
  const srcObject = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "srcObject");
  Object.defineProperty(HTMLMediaElement.prototype, "srcObject", {
    configurable: true,
    enumerable: srcObject.enumerable,
    get() {
      return srcObject.get.call(this);
    },
    set(value) {
      srcObject.set.call(this, value);
      if (!ours) audioOf(value).forEach((t) => capture(t, "element"));
    },
  });
  const createSource = AudioContext.prototype.createMediaStreamSource;
  AudioContext.prototype.createMediaStreamSource = function (stream) {
    if (!ours) audioOf(stream).forEach((t) => capture(t, "webaudio"));
    return createSource.call(this, stream);
  };
  const clone = MediaStreamTrack.prototype.clone;
  MediaStreamTrack.prototype.clone = function () {
    const copy = clone.call(this);
    if (!ours && tracks.has(this.id)) capture(copy, "copy");
    if (local.has(this.id)) local.add(copy.id);
    return copy;
  };
})();
