import { useSetMeetingProject } from "../../kernel/bridge/meetings";
import { useProjects } from "../../kernel/bridge/projects";

/** A meeting's one project (D-110): "No project" or an open one; a done or archived project it's
 *  already in stays listed. */
export default function ProjectPicker({ meetingId, projectId }: { meetingId: string; projectId: string | null }) {
  const projects = useProjects();
  const set = useSetMeetingProject();
  const listed = (projects.data ?? []).filter((p) => p.status !== "done" || p.id === projectId);
  return (
    <>
      <select
        className="input"
        aria-label="Project"
        value={projectId ?? ""}
        disabled={set.isPending}
        onChange={(e) => set.mutate({ meetingId, projectId: e.target.value || null })}
      >
        <option value="">No project</option>
        {projectId && projects.data && !listed.some((p) => p.id === projectId) && <option value={projectId}>An archived project</option>}
        {listed.map((p) => (
          <option key={p.id} value={p.id}>
            {p.name}
          </option>
        ))}
      </select>
      {set.error && (
        <span className="formError" role="alert">
          {set.error.message}
        </span>
      )}
    </>
  );
}
