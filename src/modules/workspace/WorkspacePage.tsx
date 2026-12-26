import { getRouteApi, useNavigate } from "@tanstack/react-router";
import { useEffect } from "react";
import { openSettings, type SettingsTab } from "../../kernel/bridge/settings";
import { useModules } from "../../kernel/bridge/modules";
import { useCurrentWorkspace } from "../../kernel/bridge/workspaces";
import AssistantAgentsPanel from "../workspace-settings/AssistantAgentsPanel";
import DevelopersPanel from "../workspace-settings/DevelopersPanel";
import PlaneDevelopersPanel from "../workspace-settings/PlaneDevelopersPanel";
import DataModelPanel from "../workspace-settings/DataModelPanel";
import styles from "./WorkspacePage.module.css";

const route = getRouteApi("/shell/workspace");

/** The panes this page had before the library (plan v6): they are Settings panes now, and an old
 *  link opens them there. */
const MOVED = { overview: "general", types: "types", people: "people", vocabulary: "vocabulary", agents: "agents" } as const satisfies Record<string, SettingsTab>;

export const WORKSPACE_TABS = [
  { id: "crm", label: "CRM" },
  { id: "projects", label: "Projects" },
  ...Object.keys(MOVED).map((id) => ({ id: id as keyof typeof MOVED, label: "" })),
] as const;

export type WorkspaceTab = "crm" | "projects" | keyof typeof MOVED;

/** A module's own settings in the main window — the CRM's data model, agents and API, the
 *  Projects API. Everything else is in the Settings window. */
export default function WorkspacePage() {
  const { tab, object } = route.useSearch();
  const navigate = useNavigate();
  const slug = useCurrentWorkspace().data?.slug ?? "";
  // The Projects pane while the module is on (D-059): its API isn't served when it's off.
  const projectsOn = useModules(slug || undefined).data?.projects !== false;
  const moved = tab !== "crm" && tab !== "projects" ? MOVED[tab] : null;
  useEffect(() => {
    if (!moved) return;
    void openSettings(moved);
    void navigate({ to: "/today", replace: true });
  }, [moved, navigate]);
  if (moved) return null;

  return (
    <div className="page">
      <p className="eyebrow">Settings</p>
      <h1 className="pageTitle">{tab === "crm" ? "CRM settings" : "Projects settings"}</h1>
      <p className="pageMeta">{tab === "crm" ? "The data model, the CRM agent and the API." : "The Projects API."}</p>

      <div className={styles.panel}>
        {!slug ? (
          <div className={`${styles.slot} ghostCard`} />
        ) : tab === "crm" ? (
          <>
            <DataModelPanel slug={slug} objectName={object} onOpen={(name) => void navigate({ to: "/workspace", search: { tab: "crm", object: name }, replace: true })} onBack={() => void navigate({ to: "/workspace", search: { tab: "crm" }, replace: true })} />
            {!object && <AssistantAgentsPanel key={slug} slug={slug} />}
            {!object && <DevelopersPanel key={slug} slug={slug} />}
          </>
        ) : projectsOn ? (
          <PlaneDevelopersPanel key={slug} slug={slug} />
        ) : (
          <p className="ghostText">The Projects module is off — turn it on in Settings → General.</p>
        )}
      </div>
    </div>
  );
}
