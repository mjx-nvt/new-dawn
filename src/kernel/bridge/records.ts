import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type FieldMeta, type FieldType, type Hit, type Json, type ObjectDef, type ObjectMeta, type Page, type Query_Deserialize, type SelectOption } from "../../bindings";
import { unwrap } from "./unwrap";

export type { FieldMeta, FieldType, Hit, Json, ObjectDef, ObjectMeta, Page, SelectOption };
export type Query = Query_Deserialize;

/** A record as the engine returns it: its fields by name, composites as objects, a many-to-one
 *  relation as `<name>Id` and `<name>: { id, label }`. Its shape comes from the metadata, so the
 *  values are `unknown` and the cells narrow them by field type. */
export type RecordJson = Record<string, unknown>;

export function asRecord(value: unknown): RecordJson {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as RecordJson) : {};
}

export function recordId(record: RecordJson): string {
  return typeof record.id === "string" ? record.id : "";
}

/** Every object of the library's CRM, system ones included (D-060). */
export function useObjects() {
  return useQuery({ queryKey: ["objects"], queryFn: () => unwrap(commands.listObjects()) });
}

/** An object with its fields, by singular name, plural name or id. */
export function useObject(name: string | undefined) {
  return useQuery({ queryKey: ["object", name ?? ""], queryFn: () => unwrap(commands.getObject(name ?? "")), enabled: !!name });
}

/** A page of an object's records; the previous page stays while the next loads. */
export function useRecords(object: string | undefined, query: Query, enabled = true) {
  return useQuery({
    queryKey: ["records", object ?? "", query],
    queryFn: () => unwrap(commands.listRecords(object ?? "", query)),
    enabled: !!object && enabled,
    placeholderData: keepPreviousData,
  });
}

export function useRecord(object: string | undefined, id: string | undefined) {
  return useQuery({
    queryKey: ["record", object ?? "", id ?? ""],
    queryFn: () => unwrap(commands.getRecord(object ?? "", id ?? "")),
    enabled: !!object && !!id,
  });
}

function useRefresh(object: string | undefined) {
  const queryClient = useQueryClient();
  return () => {
    void queryClient.invalidateQueries({ queryKey: ["records", object ?? ""] });
    void queryClient.invalidateQueries({ queryKey: ["record", object ?? ""] });
    void queryClient.invalidateQueries({ queryKey: ["search"] });
    // The record page's other reads (D-062).
    for (const key of ["timeline", "neighbours", "linked"]) void queryClient.invalidateQueries({ queryKey: [key] });
    // What the engine keeps beside its own columns: the people memory, Tasks, Today.
    for (const key of ["people", "people-cards", "tasks", "open-task-count", "today"]) void queryClient.invalidateQueries({ queryKey: [key] });
  };
}

export function useCreateRecord(object: string | undefined) {
  const refresh = useRefresh(object);
  return useMutation({ mutationFn: (data: RecordJson) => unwrap(commands.createRecord(object ?? "", data)), onSuccess: refresh });
}

export function useUpdateRecord(object: string | undefined) {
  const refresh = useRefresh(object);
  return useMutation({
    mutationFn: ({ id, data }: { id: string; data: RecordJson }) => unwrap(commands.updateRecord(object ?? "", id, data)),
    onSuccess: refresh,
  });
}

export function useDeleteRecord(object: string | undefined) {
  const refresh = useRefresh(object);
  return useMutation({ mutationFn: (id: string) => unwrap(commands.deleteRecord(object ?? "", id)), onSuccess: refresh });
}

export function useRestoreRecord(object: string | undefined) {
  const refresh = useRefresh(object);
  return useMutation({ mutationFn: (id: string) => unwrap(commands.restoreRecord(object ?? "", id)), onSuccess: refresh });
}

export function useDestroyRecord(object: string | undefined) {
  const refresh = useRefresh(object);
  return useMutation({ mutationFn: (id: string) => unwrap(commands.destroyRecord(object ?? "", id)), onSuccess: refresh });
}

/** Records of every object whose words match, with their labels — the editor's `@` mentions. */
export function searchRecords(text: string, limit = 8): Promise<Hit[]> {
  return text.trim() ? unwrap(commands.searchRecords(text, limit)) : Promise.resolve([]);
}

/** Records of every object whose words match (`/`). */
export function useSearchRecords(text: string) {
  return useQuery({
    queryKey: ["search", text],
    queryFn: () => unwrap(commands.searchRecords(text, 40)),
    enabled: text.trim().length > 0,
    placeholderData: keepPreviousData,
  });
}

/** A field that occupies columns (not a one-to-many relation). */
export function hasColumns(field: FieldMeta): boolean {
  return field.type !== "RELATION" || field.options.relation?.kind === "MANY_TO_ONE";
}

/** The fields a table shows, in order: the label identifier first, then by position; never the
 *  system ones, the position, or a one-to-many relation. */
export function tableFields(object: ObjectDef): FieldMeta[] {
  const fields = object.fields.filter((f) => f.is_active && !f.is_system && f.type !== "POSITION" && hasColumns(f));
  const label = fields.find((f) => f.id === object.meta.label_identifier_field_id);
  const rest = fields.filter((f) => f !== label);
  // Who made a record reads last.
  const actor = rest.filter((f) => f.type === "ACTOR");
  return [...(label ? [label] : []), ...rest.filter((f) => f.type !== "ACTOR"), ...actor];
}

export function selectOptions(field: FieldMeta): SelectOption[] {
  return field.options.select ?? [];
}

/** The text that names a record: its label identifier, rendered. */
export function recordLabel(object: ObjectDef, record: RecordJson): string {
  const field = object.fields.find((f) => f.id === object.meta.label_identifier_field_id);
  if (!field) return "";
  const value = record[field.name];
  if (field.type === "FULL_NAME") {
    const v = asRecord(value);
    return `${String(v.firstName ?? "")} ${String(v.lastName ?? "")}`.trim();
  }
  return typeof value === "string" ? value : "";
}

/** A new record from what the owner typed in the Add row: the label identifier, split for a
 *  full name at its last space (the engine's rule). */
export function labelInput(object: ObjectDef, text: string): RecordJson {
  const field = object.fields.find((f) => f.id === object.meta.label_identifier_field_id);
  if (!field) return {};
  const trimmed = text.trim();
  if (field.type === "FULL_NAME") {
    const at = trimmed.lastIndexOf(" ");
    return at > 0 ? { [field.name]: { firstName: trimmed.slice(0, at).trim(), lastName: trimmed.slice(at + 1).trim() } } : { [field.name]: { firstName: trimmed, lastName: "" } };
  }
  return { [field.name]: trimmed };
}
