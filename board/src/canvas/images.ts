// Pasted images: their files go to the app, which hands them back after a reload.
import type { BinaryFileData, DataURL, ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import type { Link } from "../link/link";
import type { Element } from "./elements";

/** The longest data URL the app takes. */
const MOST = 3 * 1024 * 1024;
const TYPES = ["image/png", "image/jpeg", "image/svg+xml", "image/gif", "image/webp", "image/avif"] as const;
type FileId = BinaryFileData["id"];

const isFileId = (id: string): id is FileId => id.length > 0;
const isDataUrl = (data: string): data is DataURL => data.startsWith("data:image/");

export class Images {
  readonly #api: ExcalidrawImperativeAPI;
  readonly #link: Link;
  /** The files the app has. */
  readonly #sent = new Set<string>();

  constructor(api: ExcalidrawImperativeAPI, link: Link) {
    this.#api = api;
    this.#link = link;
  }

  /** Sends the files of these images that the app doesn't have yet. */
  send(elements: readonly Element[]): void {
    const files = this.#api.getFiles();
    for (const element of elements) {
      if (element.type !== "image" || element.fileId === null || this.#sent.has(element.fileId)) continue;
      const file = files[element.fileId];
      if (file === undefined) continue;
      if (file.dataURL.length > MOST) console.warn("A pasted image is too large to keep.");
      else if (!this.#link.send({ type: "image", id: element.fileId, data: file.dataURL })) continue;
      this.#sent.add(element.fileId);
    }
  }

  /** A file from the app. */
  receive(id: string, data: string): void {
    const mimeType = TYPES.find((type) => data.startsWith(`data:${type};`));
    if (mimeType === undefined || !isFileId(id) || !isDataUrl(data)) return;
    this.#sent.add(id);
    this.#api.addFiles([{ id, dataURL: data, mimeType, created: Date.now() }]);
  }
}
