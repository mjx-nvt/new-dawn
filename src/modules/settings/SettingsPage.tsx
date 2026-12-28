import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import { useOpenSettingsTab, useProfileSync } from "../../kernel/bridge/events";
import { useCalendarSync } from "../../kernel/bridge/calendar";
import type { SettingsTab } from "../../kernel/bridge/settings";
import AdvancedPanel from "../models/AdvancedPanel";
import ModelsPanel from "../models/ModelsPanel";
import AboutTab from "./AboutTab";
import AccountsPanel from "./AccountsPanel";
import BackupPanel from "./BackupPanel";
import GeneralTab from "./GeneralTab";
import StoragePanel from "./StoragePanel";
import EntitiesPanel from "./EntitiesPanel";
import MeetingTypesPanel from "./MeetingTypesPanel";
import PeoplePanel from "./PeoplePanel";
import VocabularyPanel from "./VocabularyPanel";
import styles from "./SettingsPage.module.css";

const route = getRouteApi("/settings");

/** Every setting of the app (plan v6: one library; nine panes since plan 0.13.8 S1); a module's
 *  own data model and API are in the main window (CRM settings, Projects settings). A tab with
 *  `shows` is an old id other code may still open: it shows that pane and isn't listed. */
export const SETTINGS_TABS: { id: SettingsTab; label: string; group: string; shows?: SettingsTab }[] = [
  { id: "general", label: "General", group: "App" },
  { id: "models", label: "AI", group: "App" },
  { id: "accounts", label: "Accounts", group: "App" },
  { id: "entities", label: "Entities", group: "App" },
  { id: "types", label: "Meeting types", group: "Meetings" },
  { id: "people", label: "People & voices", group: "Meetings" },
  { id: "vocabulary", label: "Vocabulary", group: "Meetings" },
  { id: "storage", label: "Storage & backup", group: "" },
  { id: "advanced", label: "Advanced", group: "" },
  { id: "about", label: "About", group: "" },
  { id: "backup", label: "Storage & backup", group: "", shows: "storage" },
  { id: "agents", label: "Advanced", group: "", shows: "advanced" },
];

const LISTED = SETTINGS_TABS.filter((t) => !t.shows);

function Pane({ tab }: { tab: SettingsTab }) {
  switch (tab) {
    case "general":
      return <GeneralTab />;
    case "accounts":
      return <AccountsPanel />;
    case "entities":
      return <EntitiesPanel />;
    case "types":
      return <MeetingTypesPanel />;
    case "people":
      return <PeoplePanel />;
    case "vocabulary":
      return <VocabularyPanel />;
    case "backup":
    case "storage":
      return (
        <>
          <BackupPanel />
          <StoragePanel />
        </>
      );
    case "advanced":
      return <AdvancedPanel key="advanced" />;
    case "agents":
      return <AdvancedPanel key="agents" open="agents" />;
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
  useProfileSync();
  useCalendarSync(false);
  useOpenSettingsTab((next) => void navigate({ to: "/settings", search: { tab: next }, replace: true }));
  const current = SETTINGS_TABS.find((t) => t.id === tab);
  const shown = current?.shows ?? tab;
  const groups = [...new Set(LISTED.map((t) => t.group))];

  return (
    <div className={styles.window}>
      <div className={styles.strip} data-tauri-drag-region="deep" />
      <nav className={styles.sidebar} aria-label="Settings">
        {groups.map((group) => (
          <div key={group} className={styles.group}>
            {group && <p className={styles.groupLabel}>{group}</p>}
            {LISTED.filter((t) => t.group === group).map((item) => (
              <Link
                key={item.id}
                to="/settings"
                search={{ tab: item.id }}
                replace
                aria-current={item.id === shown ? "page" : undefined}
                className={item.id === shown ? `${styles.item} ${styles.active}` : styles.item}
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
