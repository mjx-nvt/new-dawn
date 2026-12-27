import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { events, type MenuAction, type SettingsTab } from "../../bindings";

/** Refreshes your profile (edited in Settings) when any window changes it — with the previews that
 *  show your name. Mount once per window. */
export function useProfileSync() {
  const queryClient = useQueryClient();
  useEffect(() => {
    const unlisten = events.profileChanged.listen(() => {
      void queryClient.invalidateQueries({ queryKey: ["profile"] });
      void queryClient.invalidateQueries({ queryKey: ["template-preview"] });
      void queryClient.invalidateQueries({ queryKey: ["whisper-prompt"] });
      void queryClient.invalidateQueries({ queryKey: ["today"] });
    });
    return () => void unlisten.then((stop) => stop());
  }, [queryClient]);
}

/** Native menu items the UI has to act on. */
export function useMenuAction(handler: (action: MenuAction) => void) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    const unlisten = events.menuAction.listen((event) => latest.current(event.payload));
    return () => void unlisten.then((stop) => stop());
  }, []);
}

/** Settings → Entities → Edit: the main window is asked to show an entity's page. */
export function useOpenEntity(handler: (id: string) => void) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    const unlisten = events.openEntity.listen((event) => latest.current(event.payload.id));
    return () => void unlisten.then((stop) => stop());
  }, []);
}

/** The Settings window being asked to show a tab while it is already open. */
export function useOpenSettingsTab(handler: (tab: SettingsTab) => void) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    const unlisten = events.openSettingsTab.listen((event) => latest.current(event.payload.tab));
    return () => void unlisten.then((stop) => stop());
  }, []);
}

/** Tauri adds a page's side of an event listener by an eval that can land after `listen()` has
 *  resolved; a listener stopped before then (StrictMode's second mount, a quick page change) made
 *  Tauri's unregister throw, so the Rust side was never told and the dead handler kept getting
 *  events. Its page side is left to land unused; the Rust side is always removed. Call once, first. */
export function guardUnlisten() {
  type Internals = { unregisterListener: (event: string, eventId: number) => void };
  const internals = (window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__?: Internals }).__TAURI_EVENT_PLUGIN_INTERNALS__;
  if (!internals) return;
  const unregister = internals.unregisterListener;
  internals.unregisterListener = (event, eventId) => {
    try {
      unregister(event, eventId);
    } catch {
      // Not added yet: nothing on the page to remove.
    }
  };
}
