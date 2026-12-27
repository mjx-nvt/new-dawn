import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type Favorite, type FavoriteFolder, type FavoriteTarget, type Favorites, type NavItem, type NavItemInput, type Recent, type ViewEntry } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Favorite, FavoriteFolder, FavoriteTarget, Favorites, NavItem, NavItemInput, Recent, ViewEntry };

/** The sidebar's CRM section and ⌘K (D-064, 0.10.7): favorites in folders, the Data *  section's objects, every view, the records opened lately. */
export function useFavorites() {
  return useQuery({ queryKey: ["favorites"], queryFn: () => unwrap(commands.listFavorites()) });
}

function useRefreshFavorites() {
  const queryClient = useQueryClient();
  return () => {
    void queryClient.invalidateQueries({ queryKey: ["favorites"] });
    // A Projects view's, cycle's or module's ★ reads the favorites too (D-077, D-079).
    for (const key of ["pm-views", "pm-cycles", "pm-modules"]) void queryClient.invalidateQueries({ queryKey: [key] });
  };
}

export function useAddFavorite() {
  const refresh = useRefreshFavorites();
  return useMutation({ mutationFn: (target: FavoriteTarget) => unwrap(commands.addFavorite(target)), onSuccess: refresh });
}

export function useRemoveFavorite() {
  const refresh = useRefreshFavorites();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.removeFavorite(id)), onSuccess: refresh });
}

export function useMoveFavorite() {
  const refresh = useRefreshFavorites();
  return useMutation({
    mutationFn: ({ id, folderId, position }: { id: string; folderId: string | null; position: number }) => unwrap(commands.moveFavorite(id, folderId, position)),
    onSuccess: refresh,
  });
}

export function useCreateFavoriteFolder() {
  const refresh = useRefreshFavorites();
  return useMutation({ mutationFn: (name: string) => unwrap(commands.createFavoriteFolder(name)), onSuccess: refresh });
}

export function useRenameFavoriteFolder() {
  const refresh = useRefreshFavorites();
  return useMutation({ mutationFn: ({ id, name }: { id: string; name: string }) => unwrap(commands.renameFavoriteFolder(id, name)), onSuccess: refresh });
}

export function useDeleteFavoriteFolder() {
  const refresh = useRefreshFavorites();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.deleteFavoriteFolder(id)), onSuccess: refresh });
}

/** The Data section: every record object, hidden ones included (the sidebar skips them). */
export function useNavigation() {
  return useQuery({ queryKey: ["navigation"], queryFn: () => unwrap(commands.listNavigation()) });
}

export function useSetNavigation() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (items: NavItemInput[]) => unwrap(commands.setNavigation(items)),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["navigation"] }),
  });
}

/** Every view of every record object, for ⌘K's "go to". */
export function useAllViews(enabled = true) {
  return useQuery({ queryKey: ["all-views"], queryFn: () => unwrap(commands.listAllViews()), enabled: enabled, placeholderData: keepPreviousData });
}

export function useRecents(enabled = true) {
  return useQuery({ queryKey: ["recents"], queryFn: () => unwrap(commands.listRecents(8)), enabled: enabled });
}

/** A record page was opened. */
export async function noteVisit(object: string, id: string): Promise<void> {
  await unwrap(commands.noteVisit(object, id));
}
