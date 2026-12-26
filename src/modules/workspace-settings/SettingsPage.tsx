import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import { useOpenSettingsTab, useWorkspacesSync } from "../../kernel/bridge/events";
import type { SettingsTab } from "../../kernel/bridge/settings";
import ModelsPanel from "../models/ModelsPanel";
import AboutTab from "./AboutTab";
import AccountsPanel from "./AccountsPanel";
import BackupPanel from "./BackupPanel";
import GeneralTab from "./GeneralTab";
import StoragePanel from "./StoragePanel";
import TagsPanel from "./TagsPanel";
import BrandsPanel from "./BrandsPanel";
import MeetingTypesPanel from "./MeetingTypesPanel";
import PeoplePanel from "./PeoplePanel";
import VocabularyPanel from "./VocabularyPanel";
import AgentsPanel from "./AgentsPanel";
import { useCurrentWorkspace } from "../../kernel/bridge/workspaces";
import styles from "./SettingsPage.module.css";

const route = getRouteApi("/settings");

/** Every setting of the app (plan v6: one library); a module's own data model and API are in the
 *  main window (CRM settings, Projects settings). */
export const SETTINGS_TABS: { id: SettingsTab; label: string; group: string }[] = [
  { id: "general", label: "General", group: "App" },
  { id: "accounts", label: "Accounts", group: "App" },
  { id: "tags", label: "Tags", group: "App" },
  { id: "brands", label: "Brands", group: "App" },
  { id: "types", label: "Meeting types", group: "Meetings" },
  { id: "people", label: "People", group: "Meetings" },
  { id: "vocabulary", label: "Vocabulary", group: "Meetings" },
  { id: "agents", label: "Agents", group: "Meetings" },
  { id: "backup", label: "Backup", group: "App" },
  { id: "storage", label: "Storage", group: "App" },
  { id: "models", label: "Models", group: "AI on this Mac" },
  { id: "about", label: "About", group: "" },
];

function Pane({ tab }: { tab: SettingsTab }) {
  const slug = useCurrentWorkspace().data?.slug ?? "";
  switch (tab) {
    case "general":
      return <GeneralTab />;
    case "accounts":
      return <AccountsPanel />;
    case "tags":
      return <TagsPanel />;
    case "brands":
      return <BrandsPanel />;
    case "types":
      return slug ? <MeetingTypesPanel slug={slug} /> : null;
    case "people":
      return slug ? <PeoplePanel slug={slug} /> : null;
    case "vocabulary":
      return slug ? <VocabularyPanel slug={slug} /> : null;
    case "agents":
      return slug ? <AgentsPanel slug={slug} /> : null;
    case "backup":
      return <BackupPanel />;
    case "storage":
      return <StoragePanel />;
    case "models":
      return <ModelsPanel />;
    case "about":
      return <AboutTab />;
  }
}

/** The Settings window: a glass sidebar of panes on the left, the chosen pane on the right. */
export default function SettingsPage() {
  const { tab } = route.useSearch();
  const navigate = useNavigate();
  useWorkspacesSync();
  useOpenSettingsTab((next) => void navigate({ to: "/settings", search: { tab: next }, replace: true }));
  const current = SETTINGS_TABS.find((t) => t.id === tab);
  const groups = [...new Set(SETTINGS_TABS.map((t) => t.group))];

  return (
    <div className={styles.window}>
      <div className={styles.strip} data-tauri-drag-region="deep" />
      <nav className={styles.sidebar} aria-label="Settings">
        {groups.map((group) => (
          <div key={group} className={styles.group}>
            {group && <p className={styles.groupLabel}>{group}</p>}
            {SETTINGS_TABS.filter((t) => t.group === group).map((item) => (
              <Link
                key={item.id}
                to="/settings"
                search={{ tab: item.id }}
                replace
                aria-current={item.id === tab ? "page" : undefined}
                className={item.id === tab ? `${styles.item} ${styles.active}` : styles.item}
              >
                {item.label}
              </Link>
            ))}
          </div>
        ))}
      </nav>
      <main className={`content-root ${styles.content}`}>
        <div className={styles.pane}>
          <h1 className={styles.paneTitle}>{current?.label}</h1>
          <Pane tab={tab} />
        </div>
      </main>
    </div>
  );
}
