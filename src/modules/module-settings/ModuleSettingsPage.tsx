import { getRouteApi, useNavigate } from "@tanstack/react-router";
import { useModules } from "../../kernel/bridge/modules";
import AssistantAgentsPanel from "../settings/AssistantAgentsPanel";
import DevelopersPanel from "../settings/DevelopersPanel";
import PlaneDevelopersPanel from "../settings/PlaneDevelopersPanel";
import DataModelPanel from "../settings/DataModelPanel";
import styles from "./ModuleSettingsPage.module.css";

const route = getRouteApi("/shell/module-settings");

export const MODULE_SETTINGS_TABS = [
  { id: "crm", label: "CRM" },
  { id: "projects", label: "Projects" },
] as const;

export type ModuleSettingsTab = (typeof MODULE_SETTINGS_TABS)[number]["id"];

/** A module's own settings in the main window — the CRM's data model, agents and API, the
 *  Projects API. Everything else is in the Settings window. */
export default function ModuleSettingsPage() {
  const { tab, object } = route.useSearch();
  const navigate = useNavigate();
  // The Projects pane while the module is on (D-059): its API isn't served when it's off.
  const projectsOn = useModules().data?.projects !== false;

  return (
    <div className="page">
      <p className="eyebrow">Settings</p>
      <h1 className="pageTitle">{tab === "crm" ? "CRM settings" : "Projects settings"}</h1>
      <p className="pageMeta">{tab === "crm" ? "The data model, the CRM agent and the API." : "The Projects API."}</p>

      <div className={styles.panel}>
        {tab === "crm" ? (
          <>
            <DataModelPanel objectName={object} onOpen={(name) => void navigate({ to: "/module-settings", search: { tab: "crm", object: name }, replace: true })} onBack={() => void navigate({ to: "/module-settings", search: { tab: "crm" }, replace: true })} />
            {!object && <AssistantAgentsPanel />}
            {!object && <DevelopersPanel />}
          </>
        ) : projectsOn ? (
          <PlaneDevelopersPanel />
        ) : (
          <p className="ghostText">The Projects module is off — turn it on in Settings → General.</p>
        )}
      </div>
    </div>
  );
}
