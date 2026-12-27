// Tells the person's edits apart from what the page itself put on the board.

/** The fields of an element that say what it looks like. */
export interface Seen {
  readonly id: string;
  readonly isDeleted: boolean;
  readonly containerId?: string | null;
  readonly [field: string]: unknown;
}

const LOOKS = [
  "isDeleted",
  "x",
  "y",
  "width",
  "height",
  "angle",
  "strokeColor",
  "backgroundColor",
  "fillStyle",
  "strokeWidth",
  "strokeStyle",
  "roughness",
  "roundness",
  "opacity",
  "locked",
  "link",
  "groupIds",
  "points",
  "text",
  "fontSize",
  "fontFamily",
  "containerId",
  "startBinding",
  "endBinding",
  "fileId",
] as const;

// Excalidraw measures a label again when its font loads, which moves it by a hair without anyone
// touching it. Its place follows its box anyway.
const PLACED_BY_BOX = new Set<string>(["x", "y", "width", "height"]);

export const signature = (element: Seen): string =>
  JSON.stringify(
    LOOKS.map((field) =>
      typeof element.containerId === "string" && PLACED_BY_BOX.has(field) ? null : element[field],
    ),
  );

export interface Report<T> {
  changed: T[];
  removed: string[];
}

export class Changes {
  /** How each element looked when the page or the app last had it. */
  readonly #known = new Map<string, string>();
  readonly #mine = new Set<string>();
  readonly #theirs = new Set<string>();

  /** The page itself put `element` on the board, on the agent's or the app's word. */
  wrote(element: Seen, by: "agent" | "app"): void {
    this.#known.set(element.id, signature(element));
    if (by === "agent") this.#mine.add(element.id);
  }

  /** True once the person has changed an element. It's theirs from then on. */
  isTheirs(element: Seen): boolean {
    const known = this.#known.get(element.id);
    if (known !== undefined && known !== signature(element)) this.#theirs.add(element.id);
    return this.#theirs.has(element.id);
  }

  /** What the person changed since the last report that went out. */
  collect<T extends Seen>(elements: readonly T[], busy: ReadonlySet<string>): Report<T> {
    const report: Report<T> = { changed: [], removed: [] };
    for (const element of elements) {
      if (busy.has(element.id)) continue;
      const known = this.#known.get(element.id);
      if (known === signature(element)) continue;
      // Something drawn and thrown away before the app ever saw it.
      if (element.isDeleted && known === undefined) continue;
      if (element.isDeleted) report.removed.push(element.id);
      else report.changed.push(element);
    }
    return report;
  }

  /** The report went out. */
  sent<T extends Seen>(elements: readonly T[], report: Report<T>): void {
    const ids = new Set([...report.removed, ...report.changed.map((element) => element.id)]);
    for (const element of elements) {
      if (!ids.has(element.id)) continue;
      this.#known.set(element.id, signature(element));
      this.#theirs.add(element.id);
    }
  }

  /** The app said what it has. Anything else the person made has to be reported again. */
  appHas(ids: ReadonlySet<string>): void {
    for (const id of this.#known.keys()) {
      if (!ids.has(id) && !this.#mine.has(id)) this.#known.delete(id);
    }
  }
}
