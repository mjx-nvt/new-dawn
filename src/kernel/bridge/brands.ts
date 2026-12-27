import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  commands,
  type Brand_Serialize,
  type BrandEdit_Serialize,
  type BrandTokens_Serialize,
  type FontChoice_Serialize,
  type Labels,
  type LogoPosition,
} from "../../bindings";
import { unwrap } from "./unwrap";

/** A brand as the app reads it: every value there. */
export type Brand = Brand_Serialize;
export type BrandTokens = BrandTokens_Serialize;
export type FontChoice = FontChoice_Serialize;
export type BrandEdit = BrandEdit_Serialize;
export type { Labels, LogoPosition };

const KEY = ["brands"] as const;

/** The brands (D-098), the default first. */
export function useBrands() {
  return useQuery({ queryKey: KEY, queryFn: () => unwrap(commands.listBrands()) as Promise<Brand[]> });
}

function useBrandMutation<T>(run: (input: T) => Promise<unknown>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: run,
    onSuccess: () => Promise.all(["brands", "entities", "brand-font-css", "minutes-doc"].map((key) => queryClient.invalidateQueries({ queryKey: [key] }))),
  });
}

export const useCreateBrand = () => useBrandMutation((name: string) => unwrap(commands.createBrand(name)));
export const useDuplicateBrand = () => useBrandMutation((id: string) => unwrap(commands.duplicateBrand(id)));
export const useSaveBrand = () => useBrandMutation(({ id, edit }: { id: string; edit: BrandEdit }) => unwrap(commands.saveBrand(id, edit)));
export const useDeleteBrand = () => useBrandMutation((id: string) => unwrap(commands.deleteBrand(id)));
export const useSetDefaultBrand = () => useBrandMutation((id: string) => unwrap(commands.setDefaultBrand(id)));

/** Picks an SVG/PNG for the brand's logo (`white`: the white logo itself); nothing when cancelled. */
export const usePickBrandLogo = () =>
  useBrandMutation(async ({ id, white, remove }: { id: string; white: boolean; remove?: boolean }) => {
    if (remove) return unwrap(commands.pickBrandLogo(id, null, white));
    const path = await open({ multiple: false, directory: false, filters: [{ name: "Logo", extensions: ["svg", "png"] }] });
    return path ? unwrap(commands.pickBrandLogo(id, path, white)) : null;
  });

/** Picks a font file for the brand's headings or body; nothing when cancelled. */
export const usePickBrandFont = () =>
  useBrandMutation(async ({ id, heading }: { id: string; heading: boolean }) => {
    const path = await open({ multiple: false, directory: false, filters: [{ name: "Font", extensions: ["ttf", "otf", "woff2", "woff"] }] });
    return path ? unwrap(commands.pickBrandFont(id, path, heading)) : null;
  });

/** The brand editor in the main window (from Settings). */
export function openBrands(): Promise<null> {
  return unwrap(commands.openBrands());
}

/** The `@font-face` rules a document in this brand needs, with the window's asset URLs. */
export function useBrandFontCss(id: string | undefined) {
  return useQuery({
    queryKey: ["brand-font-css", id],
    enabled: !!id,
    queryFn: async () => {
      const css = await unwrap(commands.brandFontCss(id!));
      return css.replace(/url\("([^"]+)"\)/g, (_, path: string) => `url("${convertFileSrc(path)}")`);
    },
  });
}

/** A file in the brand's folder as the window can show it. */
export function brandFile(brand: Brand, name: string | null | undefined): string | null {
  return name ? convertFileSrc(`${brand.folder}/${name}`) : null;
}

/** The brand's @font-face rules with the files' paths, for the print page (it reads them from disk). */
export function brandFontCssRaw(id: string): Promise<string> {
  return unwrap(commands.brandFontCss(id));
}
