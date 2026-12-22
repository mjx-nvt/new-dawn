// New Dawn's notetaker (D-096): runs in the meeting's page before its own scripts. It hears what
// the notetaker receives — every remote audio track of the page's WebRTC connections, mixed at
// 16 kHz by Web Audio — and hands it to New Dawn through the `__nd` binding with the wall-clock
// time of its first sample. Nothing is sent anywhere else; the tab itself is muted.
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
  const tracks = new Set();
  let ctx = null;
  let sink = null;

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

  const capture = (track) => {
    if (track.kind !== "audio" || tracks.has(track.id)) return;
    tracks.add(track.id);
    start();
    if (ctx.state === "suspended") ctx.resume();
    const source = ctx.createMediaStreamSource(new MediaStream([track]));
    source.connect(sink);
    track.addEventListener("ended", () => {
      try {
        source.disconnect();
      } catch (e) {}
      tracks.delete(track.id);
    });
    send({ t: "track", n: tracks.size });
  };

  const Original = window.RTCPeerConnection;
  if (Original) {
    window.RTCPeerConnection = class extends Original {
      constructor(...args) {
        super(...args);
        this.addEventListener("track", (e) => capture(e.track));
      }
    };
  }
})();
