// A picture of the whole board as the person has it, on a light background, for the agent to see.
import { exportToBlob } from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import { MOST_PICTURES } from "../protocol";
import { fitted } from "./budget";
import { unitOf } from "./changes";

/** The most the long side of a picture may be, and a smaller try when that makes too much. A
 * smaller board or close-up is not blown up: what the agent reads costs by the pixel. */
const SIZES = [800, 500];

const base64 = (bytes: Uint8Array): string => {
  let binary = "";
  for (let at = 0; at < bytes.length; at += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  }
  return btoa(binary);
};

async function drawn(
  api: ExcalidrawImperativeAPI,
  only: readonly string[],
  size: number,
): Promise<string> {
  const wanted = new Set(only);
  const elements = api.getSceneElements().filter((element) => wanted.size === 0 || wanted.has(unitOf(element)));
  if (elements.length === 0) return "";
  try {
    const blob = await exportToBlob({
      elements,
      files: api.getFiles(),
      mimeType: "image/png",
      getDimensions: (width, height) => {
        const scale = Math.min(1, size / Math.max(width, height));
        return { width: width * scale, height: height * scale, scale };
      },
      exportPadding: 16,
      appState: { exportBackground: true, viewBackgroundColor: "#ffffff", exportWithDarkMode: false },
    });
    return base64(new Uint8Array(await blob.arrayBuffer()));
  } catch (error) {
    console.warn("No picture of the board could be made.", error instanceof Error ? error.name : "");
    return "";
  }
}

/** A PNG in base64 of each part, or of the whole board when no part is named. None when the board
 * is empty or they can't be made. */
export const pictures = (
  api: ExcalidrawImperativeAPI,
  parts: readonly (readonly string[])[],
): Promise<string[]> =>
  fitted(parts.length === 0 ? [[]] : parts, SIZES, MOST_PICTURES, (only, size) => drawn(api, only, size));
