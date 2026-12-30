// Pasted images: their files go to the app, which hands them back after a reload.
import type { BinaryFileData, DataURL, ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import type { Link } from "../link/link";
import { MOST_IMAGE } from "../protocol";
import type { Element } from "./elements";
import { shrunk } from "./shrink";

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
      if (file.dataURL.length > MOST_IMAGE) {
        this.#sent.add(element.fileId);
        void this.#smaller(element.fileId, file.dataURL);
      } else if (this.#link.send({ type: "image", id: element.fileId, data: file.dataURL })) {
        this.#sent.add(element.fileId);
      }
    }
  }

  /** Sends a smaller copy of an image too large to send, or says that it can't be kept. */
  async #smaller(id: string, data: string): Promise<void> {
    const small = await shrunk(data, MOST_IMAGE);
    const message = small === undefined ? { type: "image_lost" as const, id } : { type: "image" as const, id, data: small };
    if (small === undefined) {
      this.#api.setToast({ message: "That image is too large to keep. It will be gone if you reload.", closable: true, duration: 10_000 });
    }
    // Not sent, so the next report tries again.
    if (!this.#link.send(message)) this.#sent.delete(id);
  }

  /** A file from the app. */
  receive(id: string, data: string): void {
    const mimeType = TYPES.find((type) => data.startsWith(`data:${type};`));
    if (mimeType === undefined || !isFileId(id) || !isDataUrl(data)) return;
    this.#sent.add(id);
    this.#api.addFiles([{ id, dataURL: data, mimeType, created: Date.now() }]);
  }
}
