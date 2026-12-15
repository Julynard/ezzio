import { convertFileSrc } from "@tauri-apps/api/core";
import { api } from "../api";
import { act, notify } from "../ui/notify";
import { isText, type FileRow } from "./model";

// The saved photo, served by Ezzio itself (files_cmds.rs).
export const photoUrl = (id: number) => convertFileSrc(String(id), "ezzio-file");

export async function openFile(f: FileRow, inFolder = false) {
  try {
    if (!(await api.openFile(f.id, inFolder))) notify("Shown in its folder: Ezzio doesn't open scripts or programs");
  } catch (e) {
    notify(String(e), "error");
  }
}

export const canCopy = (f: FileRow) => f.kind === "photo" || isText(f);

// Copies the picture or the whole text.
export function copyFile(f: FileRow) {
  return act(async () => {
    const bytes = await api.fileBytes(f.id);
    if (f.kind !== "photo") return navigator.clipboard.writeText(new TextDecoder().decode(bytes));
    // The clipboard only takes PNG.
    const picture = await createImageBitmap(new Blob([bytes]));
    const canvas = new OffscreenCanvas(picture.width, picture.height);
    canvas.getContext("2d")!.drawImage(picture, 0, 0);
    await navigator.clipboard.write([new ClipboardItem({ "image/png": canvas.convertToBlob({ type: "image/png" }) })]);
  }, f.kind === "photo" ? "Photo copied" : "Text copied");
}

export const openLink = (url: string) => api.openLink(url).catch((e) => notify(String(e), "error"));
export const copyLink = (url: string) => act(() => navigator.clipboard.writeText(url), "Link copied");
