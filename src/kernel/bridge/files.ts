import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { commands } from "../../bindings";
import { unwrap } from "./unwrap";

/** A record's files (0.10.6): copied into the library's files folder, kept as attachment
 *  records, so every object has them. */
function useRefresh(object: string | undefined, id: string | undefined) {
  const queryClient = useQueryClient();
  return () => {
    void queryClient.invalidateQueries({ queryKey: ["attachments", object ?? "", id ?? ""] });
    void queryClient.invalidateQueries({ queryKey: ["timeline"] });
  };
}

/** Adds files picked in the dialog or dropped on the widget. */
export function useAddAttachments(object: string | undefined, id: string | undefined) {
  const refresh = useRefresh(object, id);
  return useMutation({
    mutationFn: async (paths: string[]) => {
      for (const path of paths) await unwrap(commands.addAttachment(object ?? "", id ?? "", path));
    },
    onSuccess: refresh,
  });
}

/** A picture that only exists in memory (pasted or dropped into the editor). */
export function useAddAttachmentBytes(object: string | undefined, id: string | undefined) {
  const refresh = useRefresh(object, id);
  return useMutation({
    mutationFn: ({ name, bytes }: { name: string; bytes: Uint8Array }) => unwrap(commands.addAttachmentBytes(object ?? "", id ?? "", name, Array.from(bytes))),
    onSuccess: refresh,
  });
}

/** What the editor needs of a new attachment: its file (for `convertFileSrc`) and its name. */
export interface Attached {
  path: string;
  name: string;
}

function asAttached(value: unknown): Attached | null {
  if (!value || typeof value !== "object") return null;
  const r = value as { fullPath?: unknown; name?: unknown };
  return typeof r.fullPath === "string" && r.fullPath ? { path: r.fullPath, name: typeof r.name === "string" ? r.name : "" } : null;
}

/** One file, attached to the record (the editor's pictures). */
export async function addAttachment(object: string, id: string, path: string): Promise<Attached | null> {
  return asAttached(await unwrap(commands.addAttachment(object, id, path)));
}

export async function addAttachmentBytes(object: string, id: string, name: string, bytes: Uint8Array): Promise<Attached | null> {
  return asAttached(await unwrap(commands.addAttachmentBytes(object, id, name, Array.from(bytes))));
}

export function useDeleteAttachment(object: string | undefined, id: string | undefined) {
  const refresh = useRefresh(object, id);
  return useMutation({ mutationFn: (attachmentId: string) => unwrap(commands.deleteAttachment(attachmentId)), onSuccess: refresh });
}

/** The file dialog, several files at once; null when cancelled. */
export async function pickFiles(images = false): Promise<string[]> {
  const picked = await open({ multiple: true, directory: false, ...(images ? { filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg", "gif", "webp", "heic"] }] } : {}) });
  return Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
}

/** Save as…: the save dialog, then a copy of the file. */
export async function saveAttachmentAs(attachmentId: string, name: string): Promise<boolean> {
  const to = await save({ defaultPath: name });
  if (!to) return false;
  await unwrap(commands.saveAttachment(attachmentId, to));
  return true;
}

export async function openAttachment(attachmentId: string): Promise<void> {
  await openPath(await unwrap(commands.attachmentPath(attachmentId)));
}

export async function revealAttachment(attachmentId: string): Promise<void> {
  await revealItemInDir(await unwrap(commands.attachmentPath(attachmentId)));
}

const IMAGE_TYPES = ["png", "jpg", "jpeg", "gif", "webp", "heic", "bmp", "svg"];

export function isImage(type: string): boolean {
  return IMAGE_TYPES.includes(type.toLowerCase());
}
