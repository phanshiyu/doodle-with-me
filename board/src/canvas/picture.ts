// A picture of the whole board as the person has it, on a light background, for the agent to see.
import { exportToBlob } from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import { unitOf } from "./changes";

/** The long side of a picture, and a smaller try when that makes too much. */
const SIZES = [1000, 600];
/** The most base64 characters the app takes. */
const MOST = 2 * 1024 * 1024;

const base64 = (bytes: Uint8Array): string => {
  let binary = "";
  for (let at = 0; at < bytes.length; at += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  }
  return btoa(binary);
};

/** A PNG in base64, or nothing when the board is empty or no picture can be made. `only` names
 * the shapes of a close-up. */
export async function picture(api: ExcalidrawImperativeAPI, only: readonly string[] = []): Promise<string> {
  const wanted = new Set(only);
  const elements = api.getSceneElements().filter((element) => wanted.size === 0 || wanted.has(unitOf(element)));
  if (elements.length === 0) return "";
  try {
    for (const size of SIZES) {
      const blob = await exportToBlob({
        elements,
        files: api.getFiles(),
        mimeType: "image/png",
        maxWidthOrHeight: size,
        exportPadding: 16,
        appState: { exportBackground: true, viewBackgroundColor: "#ffffff", exportWithDarkMode: false },
      });
      const png = base64(new Uint8Array(await blob.arrayBuffer()));
      if (png.length <= MOST) return png;
    }
  } catch (error) {
    console.warn("No picture of the board could be made.", error instanceof Error ? error.name : "");
  }
  return "";
}
