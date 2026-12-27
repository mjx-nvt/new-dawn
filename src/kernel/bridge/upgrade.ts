import { useMutation, useQuery } from "@tanstack/react-query";
import { exit } from "@tauri-apps/plugin-process";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import { commands, events, type FoundWorkspace, type UpgradeReport, type UpgradeStatus } from "../../bindings";
import { unwrap } from "./unwrap";

export type { FoundWorkspace, UpgradeReport, UpgradeStatus };

/** Whether the library still has to be made from the workspaces (plan v6, D-100). */
export function getUpgradeStatus(): Promise<UpgradeStatus> {
  return unwrap(commands.upgradeStatus());
}

export function useUpgradeStatus() {
  return useQuery({ queryKey: ["upgrade-status"], queryFn: getUpgradeStatus });
}

/** Makes the library; it opens as a launch would once done. */
export function useRunUpgrade() {
  return useMutation({ mutationFn: () => unwrap(commands.runUpgrade()) });
}

/** The steps reached so far while the upgrade runs (safety, library, entities, people, checks, done). */
export function useUpgradeSteps(): string[] {
  const [steps, setSteps] = useState<string[]>([]);
  useEffect(() => {
    const unlisten = events.upgradeProgress.listen(({ payload }) => setSteps((s) => (s.includes(payload.step) ? s : [...s, payload.step])));
    return () => void unlisten.then((stop) => stop());
  }, []);
  return steps;
}

export function revealSafetyCopy(path: string): Promise<void> {
  return revealItemInDir(path);
}

/** Leaves New Dawn without upgrading (the old version can still be used meanwhile). */
export function quitNewDawn(): Promise<void> {
  return exit(0);
}
