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

/** The Settings window being asked to show a tab while it is already open. */
export function useOpenSettingsTab(handler: (tab: SettingsTab) => void) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    const unlisten = events.openSettingsTab.listen((event) => latest.current(event.payload.tab));
    return () => void unlisten.then((stop) => stop());
  }, []);
}
