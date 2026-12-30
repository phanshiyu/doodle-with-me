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
  /** As `own`, and with no place or size: for a thing the person only moved. */
  still: string;
  /** Without what others have bound to it: an arrow tied to a box doesn't take the box over. */
  own: string;
}

/** An arrow or line tied to something: Excalidraw moves it when that moves. */
const tied = (element: Seen): boolean =>
  ("startBinding" in element && element.startBinding !== null && element.startBinding !== undefined) ||
  ("endBinding" in element && element.endBinding !== null && element.endBinding !== undefined);

/** What a tied arrow's owner decides: what it is tied to and how many corners it has, not where. */
const owned = ([key, value]: [string, unknown]): [string, unknown] | [] => {
  if (PLACED_BY_BOX.has(key)) return [];
  if (key === "points" && Array.isArray(value)) return [key, value.length];
  if ((key === "startBinding" || key === "endBinding") && typeof value === "object" && value !== null) {
    return [key, "elementId" in value ? value.elementId : null];
  }
  return [key, value];
};

const signature = (element: Seen): Signature => {
  const bound = typeof element.containerId === "string";
  const fields = Object.entries(element)
    .filter(([key, value]) => value !== undefined && !BOOKKEEPING.has(key))
    .filter(([key]) => !(bound && PLACED_BY_BOX.has(key)))
    .sort(([a], [b]) => a.localeCompare(b));
  const own = fields.filter(([key]) => key !== "boundElements").map((field) => (tied(element) ? owned(field) : field));
  return {
    all: JSON.stringify(fields),
    own: JSON.stringify(own),
    still: JSON.stringify(own.filter(([key]) => key === undefined || !PLACED_BY_BOX.has(key))),
  };
};

/** The shape a label or a part belongs to, or the element itself. The parts of one thing are
 * named after it, `shape~1` and so on. */
export const unitOf = (element: Seen): string => {
  const id = element.containerId ?? element.id;
  const part = id.indexOf("~");
  return part < 0 ? id : id.slice(0, part);
};

export interface Report<T> {
  changed: T[];
  removed: string[];
  /** The agent's own, moved by Excalidraw to keep up with something the person moved. */
  followed: T[];
}

/** A change the person can undo: how everything it touched looked before and after it. */
interface Past {
  step: string;
  before: Map<string, string>;
  after: Map<string, string>;
}

/** The most changes remembered for undo. */
const MOST_PAST = 100;

/** Where an element is, to the pixel. */
const place = (element: Seen): string =>
  "x" in element && "y" in element ? `${String(Math.round(Number(element.x)))} ${String(Math.round(Number(element.y)))}` : "";

export class Changes {
  readonly #places = new Map<string, string>();
  /** The changes that can be undone, the newest last. */
  readonly #past: Past[] = [];
  /** How each element looked when the page or the app last had it. */
  readonly #known = new Map<string, Signature>();
  /** Elements the agent drew, and units the person has taken over. */
  readonly #mine = new Set<string>();
  readonly #theirs = new Set<string>();
  /** Units the person only moved or resized, which stay the agent's. */
  readonly #placed = new Set<string>();

  /** The app says the person only moved or resized this unit: where it is is theirs, its words are not. */
  place(unit: string): void {
    this.#placed.add(unit);
    this.#theirs.delete(unit);
  }

  /** The page itself put `element` on the board, on the agent's or the app's word. */
  wrote(element: Seen, by: "agent" | "app"): void {
    this.#known.set(element.id, signature(element));
    this.#places.set(element.id, place(element));
    if (by === "agent") this.#mine.add(element.id);
  }

  /** True once the person has changed any part of a unit. It's theirs from then on. */
  isTheirs(members: readonly Seen[]): boolean {
    const [first] = members;
    if (first === undefined) return false;
    const unit = unitOf(first);
    const known = members.map((member) => this.#known.get(member.id));
    // Where a thing the person only moved is, is not an edit of it.
    const still = this.#placed.has(unit);
    const edited = members.some((member, i) => {
      const before = known[i];
      // A label the person typed into the agent's box counts, too.
      if (before === undefined) return known.some((other) => other !== undefined);
      const seen = signature(member);
      if (still) return before.still !== seen.still && !this.#was(member.id, seen.own);
      const own = seen.own;
      // Undo and redo bring back what the page itself had there.
      return before.own !== own && !this.#was(member.id, own);
    });
    if (edited) this.#theirs.add(unit);
    return this.#theirs.has(unit);
  }

  /** The person has hold of these: theirs from now on, and said so even before they move. */
  take(members: readonly Seen[]): void {
    for (const member of members) {
      this.#theirs.add(unitOf(member));
      this.stale(member.id);
    }
  }

  /** Whether words in a shape are somewhere else than last recorded, which signatures leave out. */
  #moved(label: Seen): boolean {
    return this.#places.get(label.id) !== place(label);
  }

  /** A change that is one step of undo: what it touched, before and after. */
  remember(step: string, before: readonly Seen[], after: readonly Seen[]): void {
    const looks = (elements: readonly Seen[]) => new Map(elements.map((element) => [element.id, signature(element).own]));
    this.#past.push({ step, before: looks(before), after: looks(after) });
    if (this.#past.length > MOST_PAST) this.#past.shift();
  }

  #was(id: string, own: string): boolean {
    return this.#past.some((past) => past.before.get(id) === own || past.after.get(id) === own);
  }

  /** Which changes these elements show to have been undone or done again. A tied arrow looks
   * the same both ways, so it says nothing. */
  stepped(elements: readonly Seen[]): { step: string; back: boolean }[] {
    const found = new Map<string, boolean>();
    for (const element of elements) {
      if (tied(element)) continue;
      const own = signature(element).own;
      const past = this.#past.findLast((each) => each.before.get(element.id) !== each.after.get(element.id) && (each.before.get(element.id) === own || each.after.get(element.id) === own));
      if (past !== undefined) found.set(past.step, past.before.get(element.id) === own);
    }
    return [...found].map(([step, back]) => ({ step, back }));
  }

  /** Whether someone has changed `element` since the page or the app last had it. */
  edited(element: Seen): boolean {
    const known = this.#known.get(element.id);
    return known !== undefined && known.all !== signature(element).all;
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
    const report: Report<T> = { changed: [], removed: [], followed: [] };
    for (const [unit, members] of units) {
      if (busy.has(unit)) continue;
      const dirty = new Set(
        members.filter((m) => this.#known.get(m.id)?.all !== signature(m).all).map((m) => m.id),
      );
      // Something drawn and thrown away before the app ever saw it is nothing to report.
      const news = members.some((m) => dirty.has(m.id) && (!m.isDeleted || this.#known.has(m.id)));
      if (!news) continue;
      // What the person only moved goes to the app as it is, and stays the agent's.
      const moved = this.#placed.has(unit) && !this.isTheirs(members) && members.some((m) => dirty.has(m.id) && !m.isDeleted);
      if (!moved && members.some((m) => this.#mine.has(m.id)) && !this.isTheirs(members)) {
        // Words move with their shape without that counting as a change to them, so they go with it.
        const inMoved = (m: Seen) => typeof m.containerId === "string" && dirty.has(m.containerId) && this.#moved(m);
        report.followed.push(...members.filter((m) => !m.isDeleted && (dirty.has(m.id) || inMoved(m))));
        continue;
      }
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
    const followed = new Set(report.followed.map((element) => element.id));
    for (const element of elements) {
      if (!followed.has(element.id)) continue;
      this.#known.set(element.id, signature(element));
      this.#places.set(element.id, place(element));
    }
    const ids = new Set([...report.removed, ...report.changed.map((element) => element.id)]);
    for (const element of elements) {
      if (!ids.delete(element.id)) continue;
      this.#known.set(element.id, signature(element));
      if (!this.#placed.has(unitOf(element))) this.#theirs.add(unitOf(element));
    }
    // What's left is gone from the board altogether.
    for (const id of ids) this.#known.delete(id);
  }

  /** The app's copy is out of date: report this one again, whatever it looks like. */
  stale(id: string): void {
    const known = this.#known.get(id);
    this.#known.set(id, { all: "", own: known?.own ?? "", still: known?.still ?? "" });
  }

  /** The app said what it has. What it lacks of the person's has to be reported again. */
  appHas(ids: ReadonlySet<string>): void {
    for (const id of this.#known.keys()) {
      if (!ids.has(id) && (!this.#mine.has(id) || this.#theirs.has(id))) this.stale(id);
    }
  }
}
