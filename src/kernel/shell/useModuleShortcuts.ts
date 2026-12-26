import { useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { ALL_MODULES, useModules } from "../bridge/modules";
import { useCurrentWorkspace } from "../bridge/workspaces";

/** ⌘1…⌘7 open the sidebar's modules in order: Today, Meetings, Live, Tasks, Email, then Projects
 *  and CRM when they are on. */
export function useModuleShortcuts() {
  const navigate = useNavigate();
  const modules = useModules(useCurrentWorkspace().data?.slug).data ?? ALL_MODULES;

  useEffect(() => {
    const go = [
      () => navigate({ to: "/today" }),
      () => navigate({ to: "/meetings", search: {} }),
      () => navigate({ to: "/live", search: {} }),
      () => navigate({ to: "/tasks" }),
      () => navigate({ to: "/email" }),
      ...(modules.projects ? [() => navigate({ to: "/projects", search: {} })] : []),
      ...(modules.crm ? [() => navigate({ to: "/crm", search: { tab: "people" } })] : []),
    ];
    function onKeyDown(event: KeyboardEvent) {
      if (!event.metaKey || event.shiftKey || event.altKey || event.ctrlKey) return;
      const open = go[Number(event.key) - 1];
      if (!open) return;
      event.preventDefault();
      void open();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate, modules.projects, modules.crm]);
}
