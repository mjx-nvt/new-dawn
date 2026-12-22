/** Which notetaker a meeting link gets: Meet and Teams join; Zoom is recorded on this Mac. */
export function linkPlatform(link: string): "meet" | "teams" | "zoom" | "other" | null {
  const text = link.trim();
  if (!text) return null;
  const host = text.replace(/^[a-z]+:\/\//i, "").split(/[/?#\s]/)[0].toLowerCase();
  if (host === "meet.google.com") return "meet";
  if (host === "teams.microsoft.com" || host === "teams.live.com" || host === "teams.cloud.microsoft") return "teams";
  if (host === "zoom.us" || host.endsWith(".zoom.us")) return "zoom";
  return "other";
}
