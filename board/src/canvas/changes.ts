// Tells the person's edits apart from what the page itself put on the board. A shape and the label
// bound inside it are one unit: they change hands together and are reported together.

export interface Seen {
  readonly id: string;
  readonly isDeleted: boolean;
  readonly containerId?: string | null;
}

/** Fields that change without the shape looking any different. Everything else is compared. */
const BOOKKEEPING = new Set([
  "version",
  "versionNonce",
  "updated",
  // How far the line editor got, not part of the line.
  "lastCommittedPoint",
  // Whether an image's file has been saved.
  "status",
]);

// Excalidraw measures a label again when its font loads, which moves it by a hair without anyone
// touching it. Its place follows its box anyway.
const PLACED_BY_BOX = new Set(["x", "y", "width", "height"]);

interface Signature {
  /** Everything that's compared. */
  all: string;
  /** Without what others have bound to it: an arrow tied to a box doesn't take the box over. */
  own: string;
}

const signature = (element: Seen): Signature => {
  const bound = typeof element.containerId === "string";
  const fields = Object.entries(element)
    .filter(([key, value]) => value !== undefined && !BOOKKEEPING.has(key))
    .filter(([key]) => !(bound && PLACED_BY_BOX.has(key)))
    .sort(([a], [b]) => a.localeCompare(b));
  return {
    all: JSON.stringify(fields),
    own: JSON.stringify(fields.filter(([key]) => key !== "boundElements")),
  };
};

/** The shape a label belongs to, or the element itself. */
export const unitOf = (element: Seen): string => element.containerId ?? element.id;

export interface Report<T> {
  changed: T[];
  removed: string[];
}

export class Changes {
  /** How each element looked when the page or the app last had it. */
  readonly #known = new Map<string, Signature>();
  /** Elements the agent drew, and units the person has taken over. */
  readonly #mine = new Set<string>();
  readonly #theirs = new Set<string>();

  /** The page itself put `element` on the board, on the agent's or the app's word. */
  wrote(element: Seen, by: "agent" | "app"): void {
    this.#known.set(element.id, signature(element));
    if (by === "agent") this.#mine.add(element.id);
  }

  /** True once the person has changed any part of a unit. It's theirs from then on. */
  isTheirs(members: readonly Seen[]): boolean {
    const [first] = members;
    if (first === undefined) return false;
    const unit = unitOf(first);
    const known = members.map((member) => this.#known.get(member.id));
    const edited = members.some((member, i) => {
      const before = known[i];
      // A label the person typed into the agent's box counts, too.
      if (before === undefined) return known.some((other) => other !== undefined);
      return before.own !== signature(member).own;
    });
    if (edited) this.#theirs.add(unit);
    return this.#theirs.has(unit);
  }

  /** The elements that look as they did when last recorded. */
  clean(elements: readonly Seen[]): Set<string> {
    return new Set(
      elements
        .filter((element) => this.#known.get(element.id)?.all === signature(element).all)
        .map((element) => element.id),
    );
  }

  /** Excalidraw may renumber neighbours when the page writes. That is not the person's doing. */
  absorb(elements: readonly Seen[], clean: ReadonlySet<string>): void {
    for (const element of elements) {
      if (clean.has(element.id)) this.#known.set(element.id, signature(element));
    }
  }

  /** What the person changed since the last report that went out. `busy` names units to leave. */
  collect<T extends Seen>(elements: readonly T[], busy: ReadonlySet<string>): Report<T> {
    const units = new Map<string, T[]>();
    for (const element of elements) {
      const members = units.get(unitOf(element));
      if (members === undefined) units.set(unitOf(element), [element]);
      else members.push(element);
    }
    const report: Report<T> = { changed: [], removed: [] };
    for (const [unit, members] of units) {
      if (busy.has(unit)) continue;
      const dirty = new Set(
        members.filter((m) => this.#known.get(m.id)?.all !== signature(m).all).map((m) => m.id),
      );
      // Something drawn and thrown away before the app ever saw it is nothing to report.
      const news = members.some((m) => dirty.has(m.id) && (!m.isDeleted || this.#known.has(m.id)));
      if (!news) continue;
      for (const member of members) {
        if (!member.isDeleted) report.changed.push(member);
        else if (dirty.has(member.id) && this.#known.has(member.id)) report.removed.push(member.id);
      }
    }
    // Opening another file takes elements off the board without marking them deleted.
    const present = new Set(elements.map((element) => element.id));
    for (const id of this.#known.keys()) {
      if (!present.has(id) && !busy.has(id)) report.removed.push(id);
    }
    return report;
  }

  /** The report went out. */
  sent<T extends Seen>(elements: readonly T[], report: Report<T>): void {
    const ids = new Set([...report.removed, ...report.changed.map((element) => element.id)]);
    for (const element of elements) {
      if (!ids.delete(element.id)) continue;
      this.#known.set(element.id, signature(element));
      this.#theirs.add(unitOf(element));
    }
    // What's left is gone from the board altogether.
    for (const id of ids) this.#known.delete(id);
  }

  /** The app's copy is out of date: report this one again, whatever it looks like. */
  stale(id: string): void {
    const known = this.#known.get(id);
    this.#known.set(id, { all: "", own: known?.own ?? "" });
  }

  /** The app said what it has. What it lacks of the person's has to be reported again. */
  appHas(ids: ReadonlySet<string>): void {
    for (const id of this.#known.keys()) {
      if (!ids.has(id) && (!this.#mine.has(id) || this.#theirs.has(id))) this.stale(id);
    }
  }
}
