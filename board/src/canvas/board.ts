// Everything the page writes on the board goes through here, merged into what's already on it.
import {
  CaptureUpdateAction,
  isInvisiblySmallElement,
  mutateElement,
  newElementWith,
} from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import type { Link } from "../link/link";
import { ease, partly, pathOf, spread, through, type Point, type Pose } from "../player/pen";
import type { Pen } from "../player/player";
import { strokeId, type Change, type Mark, type Stroke, type ToPage } from "../protocol";
import { changed, labelled, scaled, unframe } from "./adjust";
import { Changes, unitOf } from "./changes";
import { markElements, measureLabel, pointsOf, receivedElements, roomFor, type Element, type Linear } from "./elements";
import { Images } from "./images";
import { LabelSizes } from "./label-size";
import { pictures } from "./picture";
import { rerouted, type Moved } from "./reroute";
import type { Area } from "./view";

export interface Spot {
  x: number;
  y: number;
}

const REPORT_AFTER_MS = 200;
/** The room the cursor and its name take, in board units at full size. */
const TAG = { width: 90, height: 45 };
/** Where the agent's cursor rests before it has drawn anything. */
const REST: Spot = { x: 760, y: 560 };

type Move = Extract<Stroke, { act: "move" }>;
type Erase = Extract<Stroke, { act: "erase" }>;
type Adjust = Extract<Stroke, { act: "adjust" }>;

/** A change to the person's things that is under way: how they were, and which of them the person
 * has since taken hold of. */
interface Step {
  before: Map<string, Element>;
  left: Set<string>;
}

const isLinear = (element: Element): element is Linear => element.type === "arrow" || element.type === "line";

/** The room all of these take, or none of none. */
const together = (areas: readonly Area[]): Area | undefined => {
  if (areas.length === 0) return undefined;
  const x = Math.min(...areas.map((area) => area.x));
  const y = Math.min(...areas.map((area) => area.y));
  return {
    x,
    y,
    width: Math.max(...areas.map((area) => area.x + area.width)) - x,
    height: Math.max(...areas.map((area) => area.y + area.height)) - y,
  };
};

/** The room a mark takes, with what is drawn with it. */
const areaOf = (mark: Mark): Area => {
  const own = roomOf(mark);
  return together([own, ...(mark.with ?? []).map(roomOf)]) ?? own;
};

const roomOf = (mark: Mark): Area => {
  const points = mark.points ?? [];
  if (points.length === 0) return { x: mark.x, y: mark.y, width: mark.width, height: mark.height };
  const xs = points.map(([x]) => mark.x + x);
  const ys = points.map(([, y]) => mark.y + y);
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  return { x, y, width: Math.max(...xs) - x, height: Math.max(...ys) - y };
};

const mix = (from: number, to: number, k: number): number => from + (to - from) * k;

/** Where everything a change touches will be, the agent's part included. */
const changeArea = (stroke: Adjust, step: Step): Area | undefined =>
  together([
    ...stroke.changes.flatMap((change) => {
      const old = step.before.get(change.id);
      if (old === undefined || step.left.has(change.id)) return [];
      const [x, y] = change.at ?? [old.x, old.y];
      const [width, height] = change.size ?? [old.width, old.height];
      return [{ x, y, width, height }];
    }),
    ...stroke.also.map(areaOf),
  ]);


/** What is drawn with a mark, shifted with it. */
const shifted = (mark: Mark, dx: number, dy: number): Mark => ({ ...mark, x: mark.x + dx, y: mark.y + dy });

/** A mark part of the way from where an element is now to where it is going. */
function between(from: Element, to: Mark, k: number): Mark {
  if (k >= 1) return to;
  if (to.with !== undefined) {
    // What comes along keeps its place beside the thing while it glides.
    const [dx, dy] = [mix(from.x, to.x, k) - to.x, mix(from.y, to.y, k) - to.y];
    const { with: along, ...alone } = to;
    return { ...between(from, alone, k), with: along.map((other) => shifted(other, dx, dy)) };
  }
  if (isLinear(from) && to.points !== undefined) {
    const count = Math.max(from.points.length, to.points.length);
    const was = spread(pointsOf(from).map(([x, y]) => [from.x + x, from.y + y]), count);
    const will = spread(to.points.map(([x, y]) => [to.x + x, to.y + y]), count);
    const path = was.map(([x, y], i): Point => {
      const [tx, ty] = will[i] ?? [x, y];
      return [mix(x, tx, k), mix(y, ty, k)];
    });
    const [[x, y] = [to.x, to.y]] = path;
    return { ...to, x, y, points: path.map(([px, py]) => [px - x, py - y]) };
  }
  return {
    ...to,
    x: mix(from.x, to.x, k),
    y: mix(from.y, to.y, k),
    width: mix(from.width, to.width, k),
    height: mix(from.height, to.height, k),
  };
}

export class Board {
  readonly #api: ExcalidrawImperativeAPI;
  readonly #link: Link;
  readonly #changes = new Changes();
  readonly #sizes = new LabelSizes(measureLabel);
  readonly #images: Images;
  readonly #aimed: (point: Spot, holding: boolean) => void;
  /** Things the pen is in the middle of. */
  readonly #drawing = new Set<string>();
  /** How things were before a move or an erase that isn't finished, by stroke. */
  readonly #before = new Map<string, Element[]>();
  /** The person's arrows a move no longer drags along, because they have taken hold of them. */
  readonly #letGo = new Map<string, Set<string>>();
  readonly #steps = new Map<string, Step>();
  /** The arrows of each change that can be undone, exactly as they were before and after. */
  readonly #arrows = new Map<string, { back: Linear[]; forth: Linear[] }>();
  #report: ReturnType<typeof setTimeout> | undefined;
  #disposed = false;

  constructor(
    api: ExcalidrawImperativeAPI,
    link: Link,
    aimed: (point: Spot, holding: boolean) => void,
  ) {
    this.#api = api;
    this.#link = link;
    this.#images = new Images(api, link);
    this.#aimed = aimed;
    aimed(REST, false);
  }

  /** Does what the pen says, and returns the room it is working in, if it is working. */
  draw(pen: Pen): Area | undefined {
    const { stroke } = pen;
    const id = strokeId(stroke);
    if (pen.type === "drop") {
      this.#drop(stroke);
      return undefined;
    }
    if (pen.type === "draw" && (pen.pen < stroke.start_ms || pen.pen <= 0)) return undefined;
    const share = pen.type === "finish" ? 1 : through(stroke, pen.pen);
    switch (stroke.act) {
      case "draw": {
        const { mark } = stroke;
        const shown = partly(mark, share);
        if (share < 1) this.#drawing.add(mark.shape);
        else this.#drawing.delete(mark.shape);
        this.#mark(mark, shown, share >= 1);
        this.#point(mark, shown, share);
        if (share >= 1) {
          this.#tie(mark);
          this.#confirm([mark.shape]);
          this.#restBy(areaOf(mark));
        }
        return areaOf(mark);
      }
      case "move":
        this.#move(stroke, id, share);
        return areaOf(stroke.mark);
      case "erase":
        return this.#erase(stroke, id, share);
      case "adjust":
        return this.#adjust(stroke, id, share);
    }
  }

  /** The app's copy of the board. The newer version of each shape wins. */
  load({ shapes, skipped = 0 }: Extract<ToPage, { type: "board" }>): Area | undefined {
    const marks = shapes.filter((shape): shape is Mark => "kind" in shape);
    const received = receivedElements(shapes.flatMap((shape) => ("kind" in shape ? [] : [shape])));
    const left = skipped + received.skipped;
    // The content stays out of the log.
    if (left > 0) console.warn(`Left out ${String(left)} shapes the page can't read.`);

    const local = new Map(this.#scene().map((element) => [element.id, element]));
    this.#changes.appHas(
      new Set([
        ...received.elements.map((element) => element.id),
        ...marks.flatMap((mark) => [mark.shape, ...this.#unit(mark.shape).map((element) => element.id)]),
      ]),
    );
    const newer: Element[] = [];
    for (const element of received.elements) {
      const mine = local.get(element.id);
      if (mine === undefined || mine.version <= element.version) newer.push(element);
      // The page is ahead: something sent into a dying line never arrived.
      else this.#changes.stale(element.id);
    }
    const drawn: string[] = [];
    for (const mark of marks) {
      if (mark.placed === true) this.#changes.place(mark.shape);
      const members = this.#unit(mark.shape);
      if (this.#changes.isTheirs(members)) {
        // The app still has the agent's version of a thing the person has changed.
        for (const member of members) this.#changes.stale(member.id);
        continue;
      }
      this.#mark(mark, partly(mark, 1), true);
      drawn.push(mark.shape);
    }
    // After the agent's, so that what the person put on top of them stays on top.
    this.#write(newer, "app");
    for (const mark of marks) this.#tie(mark);
    this.#confirm(drawn);
    this.report();
    return marks[0] === undefined ? undefined : areaOf(marks[0]);
  }

  image(id: string, data: string): void {
    this.#images.receive(id, data);
  }

  /** The app asks for a picture. */
  async look(id: number, parts: readonly (readonly string[])[] = []): Promise<void> {
    this.#flush();
    const pngs = await pictures(this.#api, parts);
    if (!this.#disposed) this.#link.send({ type: "picture", id, pngs });
  }

  /** Something on the board may have changed. Reports go out once the person lets go. */
  report(): void {
    this.#report ??= setTimeout(() => {
      this.#report = undefined;
      this.#flush();
    }, REPORT_AFTER_MS);
  }

  dispose(): void {
    this.#disposed = true;
    clearTimeout(this.#report);
  }

  #flush(): void {
    const state = this.#api.getAppState();
    if (state.cursorButton === "down") {
      this.report();
      return;
    }
    const busy = new Set(
      [state.newElement, state.multiElement, state.editingTextElement].flatMap((element) =>
        element === null ? [] : [unitOf(element)],
      ),
    );
    // A half-drawn thing is nobody's news yet, unless the person has taken it.
    for (const shape of this.#drawing) {
      if (!this.#changes.isTheirs(this.#unit(shape))) busy.add(shape);
    }
    const turned = this.#changes.stepped(this.#scene().filter((element) => this.#changes.edited(element)));
    for (const turn of turned) this.#straighten(turn);
    const scene = this.#scene()
      .filter((element) => element.isDeleted || !isInvisiblySmallElement(element))
      .map((element) => ({ ...element }));
    const report = this.#changes.collect(scene, busy);
    const { changed, removed, followed } = report;
    if (followed.length > 0) {
      const drawn = { type: "drawn" as const, changed: followed, removed: [], ...(turned.length > 0 ? { stepped: turned } : {}) };
      if (!this.#link.send(drawn)) return;
    }
    if (changed.length === 0 && removed.length === 0) {
      this.#changes.sent(scene, report);
      return;
    }
    this.#images.send(changed);
    if (!this.#link.send({ type: "shapes", changed, removed })) return;
    this.#changes.sent(scene, report);
  }

  /** After an undo or a redo Excalidraw draws tied arrows its own way, which is a little off from
   * how they were. They are put exactly back. */
  #straighten({ step, back }: { step: string; back: boolean }): void {
    const arrows = this.#arrows.get(step);
    if (arrows === undefined) return;
    const now = new Map(this.#scene().map((element) => [element.id, element]));
    const next = new Map<string, Element>();
    for (const was of back ? arrows.back : arrows.forth) {
      const current = now.get(was.id);
      if (current === undefined || !isLinear(current) || current.isDeleted) continue;
      const { x, y, width, height } = was;
      next.set(was.id, { ...newElementWith(current, { x, y, width, height }), points: was.points, version: current.version + 1 });
    }
    this.#apply(next);
  }

  /** Tells the app how these things of the agent's really are now. */
  #confirm(shapes: readonly string[], extra: readonly string[] = []): void {
    const wanted = new Set(shapes.filter((shape) => !this.#changes.isTheirs(this.#unit(shape))));
    const also = new Set(extra);
    const members = this.#scene().filter((element) => wanted.has(unitOf(element)) || also.has(element.id));
    const changed = members.filter((element) => !element.isDeleted);
    const removed = members.filter((element) => element.isDeleted).map((element) => element.id);
    if (changed.length > 0 || removed.length > 0) this.#link.send({ type: "drawn", changed, removed });
  }

  #scene(): readonly Element[] {
    return this.#api.getSceneElementsIncludingDeleted();
  }

  #unit(shape: string): Element[] {
    return this.#scene().filter((element) => unitOf(element) === unitOf({ id: shape, isDeleted: false }));
  }

  /** `replacing`: the thing is being changed, so parts it no longer has go. */
  #mark(mark: Mark, shown: Omit<Pose, "visible">, whole: boolean, replacing = false): void {
    // A thing the person has touched is theirs: the pen leaves all of it alone, unless they only
    // moved it, and then it goes on drawing what is written on it, where they put it.
    if (mark.placed === true) this.#changes.place(mark.shape);
    const members = this.#unit(mark.shape);
    if (this.#changes.isTheirs(members)) return;
    const full = mark.font === undefined ? {} : { full: mark.font };
    const size = this.#sizes.of({ shape: mark.shape, label: mark.label, room: roomFor(mark), ...full });
    const made = markElements(mark, shown, size, whole);
    const kept = new Set(made.map((element) => element.id));
    const gone = replacing
      ? members.filter((element) => !element.isDeleted && !kept.has(element.id))
      : [];
    // A part the thing didn't have would land on top, over its words: order them all again.
    const had = new Set(members.filter((element) => !element.isDeleted).map((element) => element.id));
    const grown = had.size > 0 && made.some((element) => !had.has(element.id));
    const together = made.length > 1 && (replacing || grown);
    this.#write([...made, ...gone.map((element) => newElementWith(element, { isDeleted: true }))], "agent", together);
  }

  /** The cursor goes where the pen is. */
  #point(mark: Mark, shown: Omit<Pose, "visible">, share: number): void {
    const tip = shown.points.at(-1);
    if (tip !== undefined && mark.kind !== "box" && mark.kind !== "circle" && mark.kind !== "diamond") {
      this.#aimed({ x: mark.x + tip[0], y: mark.y + tip[1] }, share < 1);
    } else {
      const width = mark.kind === "text" ? (mark.width * shown.label.length) / Math.max(1, mark.label.length) : shown.width;
      this.#aimed({ x: mark.x + width, y: mark.y + shown.height }, share < 1 && shown.width < mark.width);
    }
  }

  /** Takes the cursor off what it has just done, to free ground beside it. */
  #restBy({ x, y, width, height }: Area): void {
    const taken = this.#api.getSceneElements();
    const free = (at: Spot): boolean =>
      !taken.some(
        (element) =>
          at.x < element.x + element.width &&
          element.x < at.x + TAG.width &&
          at.y < element.y + element.height &&
          element.y < at.y + TAG.height,
      );
    const spots = [
      { x: x + width + 8, y: y + height + 8 },
      { x: x + width + 12, y: y + height / 2 },
      { x: x + width / 2, y: y + height + 10 },
      { x: x - TAG.width - 8, y: y + height / 2 },
      { x: x + width / 2, y: y - TAG.height - 8 },
    ];
    const spot = spots.find(free) ?? spots[0];
    if (spot !== undefined) this.#aimed(spot, false);
  }

  /** Puts each end of an arrow into the list of the shape it is tied to, so that it follows. */
  #tie(mark: Mark): void {
    if (mark.kind !== "arrow" && mark.kind !== "line") return;
    if (this.#changes.isTheirs(this.#unit(mark.shape))) return;
    const next = new Map<string, Element>();
    for (const end of [mark.from, mark.to]) {
      const shape = this.#scene().find((element) => element.id === end && !element.isDeleted);
      if (shape === undefined || shape.boundElements?.some((bound) => bound.id === mark.shape) === true) continue;
      next.set(shape.id, newElementWith(shape, { boundElements: [...(shape.boundElements ?? []), { id: mark.shape, type: "arrow" }] }));
    }
    this.#put(next);
  }

  /** Writes elements that are not the pen's own drawing, and tells the app. One with a change of
   * the person's that hasn't been reported yet stays unrecorded, so that the report still goes. */
  #put(next: ReadonlyMap<string, Element>): void {
    if (next.size === 0) return;
    const edited = new Set(
      this.#scene()
        .filter((element) => next.has(element.id) && this.#changes.edited(element))
        .map((element) => element.id),
    );
    this.#apply(next);
    for (const element of this.#scene()) {
      if (next.has(element.id) && !edited.has(element.id)) this.#changes.wrote(element, "app");
    }
    const changed = [...next.values()].filter((element) => !element.isDeleted && !edited.has(element.id));
    if (changed.length > 0) this.#link.send({ type: "drawn", changed, removed: [] });
    if (edited.size > 0) this.report();
  }

  /** The person's arrows tied to any of these, which have to keep up with them. */
  #theirArrows(shapes: ReadonlySet<string>): Linear[] {
    return this.#scene().filter(
      (element): element is Linear =>
        isLinear(element) &&
        !element.isDeleted &&
        !shapes.has(element.id) &&
        [element.startBinding, element.endBinding].some((end) => end !== null && shapes.has(end.elementId)),
    );
  }

  /** A thing the person is pressing on is not moved or wiped from under their hand. */
  #takeHeld(shapes: ReadonlySet<string>): void {
    const { selectedElementIds, cursorButton } = this.#api.getAppState();
    if (cursorButton !== "down") return;
    const held = this.#scene().filter((element) => element.id in selectedElementIds && shapes.has(unitOf(element)));
    for (const element of held) {
      const unit = this.#unit(unitOf(element));
      if (this.#changes.isTheirs(unit)) continue;
      this.#changes.take(unit);
      this.report();
    }
  }

  #move(stroke: Move, id: string, share: number): void {
    const marks = [stroke.mark, ...stroke.also];
    const shapes = new Set(marks.map((mark) => mark.shape));
    this.#takeHeld(shapes);
    let before = this.#before.get(id);
    if (before === undefined) {
      // What the person has just done goes out before the pen changes anything.
      this.#flush();
      const arrows = this.#theirArrows(shapes);
      before = [...this.#scene().filter((element) => shapes.has(unitOf(element))), ...arrows].map((element) => ({ ...element }));
      this.#before.set(id, before);
    }
    const k = ease(share);
    const was = new Map(before.map((element) => [element.id, element]));
    for (const mark of marks) {
      const from = was.get(mark.shape);
      if (from === undefined) continue;
      if (share < 1) this.#drawing.add(mark.shape);
      else this.#drawing.delete(mark.shape);
      const now = between(from, mark, k);
      this.#mark(now, { ...partly(now, 1), points: pathOf(now) }, share >= 1, share >= 1);
    }
    this.#follow(before, shapes, this.#released(id, before));
    const lead = was.get(stroke.mark.shape);
    if (lead !== undefined) {
      // By the corner, clear of its words.
      this.#aimed({ x: mix(lead.x, stroke.mark.x, k) + stroke.mark.width, y: mix(lead.y, stroke.mark.y, k) + stroke.mark.height }, share < 1);
    }
    if (share >= 1) {
      this.#before.delete(id);
      this.#letGo.delete(id);
      for (const mark of marks) this.#tie(mark);
      this.#confirm([...shapes]);
      this.#restBy(areaOf(stroke.mark));
    }
  }

  /** The arrows of the person's, among what a move started with, that they have since touched. */
  #released(id: string, before: readonly Element[]): ReadonlySet<string> {
    const released = this.#letGo.get(id) ?? new Set<string>();
    this.#letGo.set(id, released);
    const { selectedElementIds, cursorButton } = this.#api.getAppState();
    const held = new Set(cursorButton === "down" ? Object.keys(selectedElementIds) : []);
    const now = new Map(this.#scene().map((element) => [element.id, element]));
    for (const element of before) {
      const current = now.get(element.id);
      if (current === undefined || !isLinear(current)) continue;
      if (held.has(element.id) || this.#changes.edited(current)) released.add(element.id);
    }
    return released;
  }

  /** Takes the person's arrows along with what they are tied to. */
  #follow(before: readonly Element[], shapes: ReadonlySet<string>, released: ReadonlySet<string>): void {
    const was = new Map(before.map((element) => [element.id, element]));
    const now = new Map(this.#scene().map((element) => [element.id, element]));
    const tiedTo = (end: { elementId: string } | null): Moved | undefined => {
      const old = end === null ? undefined : was.get(end.elementId);
      const new_ = end === null ? undefined : now.get(end.elementId);
      if (old === undefined || new_ === undefined || new_.isDeleted) return undefined;
      return shapes.has(old.id) ? { was: old, is: new_ } : { was: new_, is: new_ };
    };
    const next = new Map<string, Element>();
    for (const arrow of before) {
      const current = now.get(arrow.id);
      // The lines a moving thing is made of are its own, and move with it.
      if (!isLinear(arrow) || shapes.has(unitOf(arrow)) || current === undefined || !isLinear(current)) continue;
      if (released.has(arrow.id) || current.isDeleted) continue;
      const way = rerouted(arrow, current, tiedTo(arrow.startBinding), tiedTo(arrow.endBinding));
      if (way !== undefined) next.set(arrow.id, way);
    }
    this.#put(next);
  }

  #erase(stroke: Erase, id: string, share: number): Area | undefined {
    const shapes = new Set(stroke.targets);
    this.#takeHeld(shapes);
    let before = this.#before.get(id);
    if (before === undefined) {
      before = this.#scene().filter((element) => !element.isDeleted && shapes.has(unitOf(element))).map((element) => ({ ...element }));
      this.#before.set(id, before);
    }
    const next = new Map<string, Element>();
    for (const old of before) {
      const current = this.#scene().find((element) => element.id === old.id);
      if (current === undefined) continue;
      if (this.#changes.isTheirs(this.#unit(unitOf(current)))) {
        this.#unfade(current, old);
        continue;
      }
      next.set(old.id, newElementWith(current, share >= 1 ? { isDeleted: true } : { opacity: old.opacity * (1 - share) }));
    }
    const [first] = before;
    const area = first === undefined ? undefined : { x: first.x, y: first.y, width: first.width, height: first.height };
    if (first !== undefined) {
      // The rubber goes to and fro across what it wipes.
      const across = Math.abs(((share * 3) % 2) - 1);
      this.#aimed({ x: first.x + first.width * across, y: first.y + first.height * share }, share < 1);
    }
    if (share < 1) {
      for (const shape of shapes) this.#drawing.add(shape);
      this.#write([...next.values()], "agent");
      return area;
    }
    this.#before.delete(id);
    for (const shape of shapes) this.#drawing.delete(shape);
    this.#unbind(new Set(next.keys()));
    this.#write([...next.values()], "agent");
    this.#link.send({ type: "drawn", changed: [], removed: [...next.keys()] });
    this.report();
    return area;
  }

  /** The person's things change on their say, and the agent's that go with them. While it runs
   * nothing of it can be undone; when it is done the whole of it is one step, from how
   * everything was to how it is. */
  #adjust(stroke: Adjust, id: string, share: number): Area | undefined {
    let step = this.#steps.get(id);
    if (step === undefined) {
      this.#flush();
      step = this.#begin(stroke);
      this.#steps.set(id, step);
    }
    const own = new Set(stroke.also.map((mark) => mark.shape));
    this.#takeHeld(own);
    const released = this.#released(id, [...step.before.values()]);
    this.#taken(stroke.changes, step);
    const k = ease(share);
    const next = this.#changedBy(stroke.changes, step, k);
    this.#apply(next);
    for (const element of this.#scene()) {
      if (next.has(element.id)) this.#changes.wrote(element, "app");
    }
    for (const mark of stroke.also) this.#glide(mark, step.before.get(mark.shape), k, share >= 1);
    const moving = new Set(stroke.changes.filter((c) => !step.left.has(c.id) && c.points === undefined).map((c) => c.id));
    // An arrow that is given a way of its own, or is the agent's to draw, is not also dragged.
    const given = [...stroke.changes.filter((c) => c.points !== undefined).map((c) => c.id), ...own];
    this.#follow([...step.before.values()], new Set([...moving, ...own]), new Set([...released, ...given]));
    const lead = [...next.values()][0];
    if (lead !== undefined) this.#aimed({ x: lead.x + lead.width, y: lead.y + lead.height }, share < 1);
    const area = changeArea(stroke, step);
    if (share >= 1) {
      this.#steps.delete(id);
      this.#letGo.delete(id);
      for (const shape of own) this.#drawing.delete(shape);
      this.#commit(stroke, step);
    } else {
      for (const shape of own) this.#drawing.add(shape);
    }
    return area;
  }

  /** One of the agent's marks, `k` of the way from where it was. */
  #glide(mark: Mark, from: Element | undefined, k: number, done: boolean): void {
    if (from === undefined) return;
    const now = between(from, mark, k);
    this.#mark(now, { ...partly(now, 1), points: pathOf(now) }, done, done);
  }

  /** How everything a change may touch is before it starts. */
  #begin(stroke: Adjust): Step {
    const theirs = new Set(stroke.changes.map((change) => change.id));
    const own = new Set(stroke.also.map((mark) => mark.shape));
    // What the agent's arrows are to be tied to lists them.
    const ends = new Set(stroke.also.flatMap((mark) => [mark.from ?? [], mark.to ?? []].flat()));
    const touched = [
      ...this.#scene().filter((element) => !element.isDeleted && (theirs.has(element.id) || ends.has(element.id) || theirs.has(unitOf(element)) || own.has(unitOf(element)))),
      ...this.#theirArrows(new Set([...theirs, ...own])),
    ];
    return { before: new Map(touched.map((element) => [element.id, { ...element }])), left: new Set() };
  }

  /** What the person has their hand on, or has changed since it was last written, stays theirs. */
  #taken(changes: readonly Change[], step: Step): void {
    const { selectedElementIds, cursorButton, editingTextElement, newElement, multiElement } = this.#api.getAppState();
    // Being written in, or still being drawn.
    const busy = new Set([editingTextElement, newElement, multiElement].flatMap((element) => (element === null ? [] : [unitOf(element)])));
    for (const change of changes) {
      if (step.left.has(change.id)) continue;
      const members = this.#scene().filter((element) => unitOf(element) === change.id && step.before.has(element.id));
      const held = cursorButton === "down" && change.id in selectedElementIds;
      if (held || busy.has(change.id) || members.some((m) => m.isDeleted || this.#changes.edited(m))) {
        step.left.add(change.id);
        for (const member of members) this.#changes.stale(member.id);
        this.report();
      }
    }
  }

  /** The shapes of a change that isn't left alone, `k` of the way. */
  #changedBy(changes: readonly Change[], step: Step, k: number): Map<string, Element> {
    const now = new Map(this.#scene().map((element) => [element.id, element]));
    const next = new Map<string, Element>();
    for (const change of changes) {
      const old = step.before.get(change.id);
      const current = now.get(change.id);
      if (step.left.has(change.id) || old === undefined || current === undefined) continue;
      const to = scaled(old, changed(old, change, k));
      // What Excalidraw keeps count of stays as it is now.
      next.set(to.id, { ...to, version: current.version + 1, index: current.index, boundElements: current.boundElements });
      for (const label of step.before.values()) {
        const latest = now.get(label.id);
        if (label.id === old.id || unitOf(label) !== old.id || latest === undefined) continue;
        const made = labelled(label, old, to, change, k >= 1);
        next.set(made.id, { ...made, version: latest.version + 1, index: latest.index });
      }
    }
    // An arrow tied to what is wiped is let go of, and a shape taken out of its frame leaves it.
    if (k >= 1) {
      this.#untie(changes, step, next);
      unframe(next, now);
    }
    return next;
  }

  #untie(changes: readonly Change[], step: Step, next: Map<string, Element>): void {
    const wiped = new Set(changes.filter((c) => c.erase === true && !step.left.has(c.id)).map((c) => c.id));
    for (const element of this.#scene()) {
      const current = next.get(element.id) ?? element;
      if (!isLinear(current) || current.type !== "arrow" || wiped.has(current.id)) continue;
      const start = current.startBinding !== null && wiped.has(current.startBinding.elementId);
      const end = current.endBinding !== null && wiped.has(current.endBinding.elementId);
      if (!start && !end) continue;
      if (!step.before.has(current.id)) step.before.set(current.id, { ...element });
      next.set(current.id, newElementWith(current, { ...(start ? { startBinding: null } : {}), ...(end ? { endBinding: null } : {}) }));
    }
  }

  /** Ties go into the lists of the shapes too, so that the arrows follow them from now on. */
  #listed(changes: readonly Change[], step: Step, final: Map<string, Element>): void {
    for (const change of changes) {
      if (change.ends === undefined || step.left.has(change.id)) continue;
      for (const end of change.ends) {
        const shape = final.get(end) ?? this.#scene().find((element) => element.id === end);
        if (shape === undefined || shape.boundElements?.some((bound) => bound.id === change.id) === true) continue;
        if (!step.before.has(end)) step.before.set(end, { ...shape });
        final.set(end, newElementWith(shape, { boundElements: [...(shape.boundElements ?? []), { id: change.id, type: "arrow" }] }));
      }
    }
  }

  /** Makes the finished change one step of undo: back to how things were without a trace, then to
   * how they are now as an edit. */
  #commit(stroke: Adjust, step: Step): void {
    // The agent's arrows are tied as part of it.
    for (const mark of stroke.also) this.#tie(mark);
    const left = [...step.left];
    const own = new Set(stroke.also.map((mark) => mark.shape));
    // A part one of the agent's marks didn't have before was not there before.
    for (const element of this.#scene()) {
      if (own.has(unitOf(element)) && !element.isDeleted && !step.before.has(element.id)) step.before.set(element.id, { ...element, isDeleted: true });
    }
    const touched = (element: Element): boolean => step.before.has(element.id) && !step.left.has(unitOf(element)) && !(own.has(unitOf(element)) && this.#changes.isTheirs(this.#unit(unitOf(element))));
    const final = new Map(this.#scene().filter(touched).map((element) => [element.id, { ...element }]));
    this.#listed(stroke.changes, step, final);
    const stamp = (element: Element, version: number): Element => ({ ...element, version, versionNonce: Math.floor(Math.random() * 2 ** 31) });
    const back = new Map<string, Element>();
    const forth = new Map<string, Element>();
    for (const [id, now] of final) {
      const old = step.before.get(id);
      if (old === undefined) continue;
      back.set(id, stamp({ ...old, index: now.index }, now.version + 1));
      forth.set(id, stamp(now, now.version + 2));
    }
    this.#apply(back);
    this.#apply(forth, false, CaptureUpdateAction.IMMEDIATELY);
    const written = this.#scene().filter((element) => forth.has(element.id));
    for (const element of written) this.#changes.wrote(element, "app");
    this.#changes.remember(stroke.shape, [...back.values()], written);
    this.#arrows.set(stroke.shape, { back: [...back.values()].filter(isLinear), forth: written.filter(isLinear).map((arrow) => ({ ...arrow })) });
    this.#link.send({
      type: "drawn",
      changed: written.filter((element) => !element.isDeleted),
      removed: written.filter((element) => element.isDeleted).map((element) => element.id),
      ...(left.length > 0 ? { left } : {}),
    });
  }

  /** A change cut off halfway goes back as if it had never begun. */
  #abandon(step: Step): void {
    const now = new Map(this.#scene().map((element) => [element.id, element]));
    const back = new Map<string, Element>();
    for (const [id, old] of step.before) {
      const current = now.get(id);
      if (current === undefined || step.left.has(unitOf(old)) || this.#changes.edited(current)) continue;
      back.set(id, { ...old, version: current.version + 1, index: current.index });
    }
    this.#apply(back);
    const written = this.#scene().filter((element) => back.has(element.id));
    for (const element of written) this.#changes.wrote(element, "app");
    this.#link.send({ type: "drawn", changed: written.filter((element) => !element.isDeleted), removed: [] });
    this.report();
  }

  /** A thing the person took while it was fading keeps their change, as solid as it was. */
  #unfade(current: Element, old: Element): void {
    if (current.opacity === old.opacity) return;
    // Not recorded, so that it goes out with the rest of what they did to it.
    this.#apply(new Map([[current.id, newElementWith(current, { opacity: old.opacity })]]));
    this.report();
  }

  /** Takes back a stroke the pen didn't finish. */
  #drop(stroke: Stroke): void {
    const id = strokeId(stroke);
    if (stroke.act === "draw") {
      this.#drawing.delete(stroke.mark.shape);
      this.#remove(stroke.mark.shape);
      return;
    }
    if (stroke.act === "adjust") {
      const step = this.#steps.get(id);
      this.#steps.delete(id);
      this.#letGo.delete(id);
      for (const mark of stroke.also) this.#drawing.delete(mark.shape);
      if (step !== undefined) this.#abandon(step);
      return;
    }
    const before = this.#before.get(id);
    this.#before.delete(id);
    if (before === undefined) return;
    const released = this.#released(id, before);
    this.#letGo.delete(id);
    const moved =
      stroke.act === "move"
        ? new Set([stroke.mark.shape, ...stroke.also.map((mark) => mark.shape)])
        : new Set(stroke.targets);
    for (const shape of moved) this.#drawing.delete(shape);
    const current = new Map(this.#scene().map((element) => [element.id, element]));
    // The person's arrows that were dragged along go back, unless they have since taken hold.
    const arrows = before.filter((element) => !moved.has(unitOf(element)) && !released.has(element.id));
    this.#put(
      new Map(
        arrows.flatMap((old) => {
          const now = current.get(old.id);
          return now === undefined || now.isDeleted || !isLinear(old)
            ? []
            : [[old.id, { ...newElementWith(now, { x: old.x, y: old.y }), points: old.points }] as const];
        }),
      ),
    );
    const own = before.filter((element) => moved.has(unitOf(element)));
    // A thing the person took hold of meanwhile stays as they have it.
    const back: Element[] = [];
    for (const old of own) {
      const now = current.get(old.id);
      if (!this.#changes.isTheirs(this.#unit(unitOf(old)))) back.push(old);
      else if (now !== undefined && stroke.act === "erase") this.#unfade(now, old);
    }
    // A label that has since appeared goes.
    const gone =
      stroke.act === "move"
        ? [...current.values()].filter(
            (element) => moved.has(unitOf(element)) && !own.some((old) => old.id === element.id),
          )
        : [];
    this.#write([...back, ...gone.map((element) => newElementWith(element, { isDeleted: true }))], "agent");
    this.#confirm([...moved]);
    this.report();
  }

  /** Unties the person's arrows from what is about to go. */
  #unbind(shapes: ReadonlySet<string>): void {
    for (const element of this.#scene()) {
      if (!isLinear(element) || element.type !== "arrow" || shapes.has(element.id)) continue;
      // In place, so that an arrow still being drawn stays the one under the pointer.
      if (element.startBinding !== null && shapes.has(element.startBinding.elementId)) {
        mutateElement(element, { startBinding: null }, false);
      }
      if (element.endBinding !== null && shapes.has(element.endBinding.elementId)) {
        mutateElement(element, { endBinding: null }, false);
      }
    }
  }

  /** `by` the agent: what the pen draws. By the app: what it already has. */
  #write(elements: readonly Element[], by: "agent" | "app", together = false): void {
    if (elements.length === 0) return;
    const local = new Map(this.#scene().map((element) => [element.id, element]));
    const next = new Map<string, Element>();
    /** What we meant to bind, where we also carried over what the person tied on. */
    const meant = new Map<string, Element["boundElements"]>();
    for (const element of elements) {
      const mine = local.get(element.id);
      let written = {
        ...element,
        version: by === "app" ? element.version : (mine?.version ?? 0) + 1,
        index: mine?.index ?? element.index,
      };
      const ours = new Set((element.boundElements ?? []).map((bound) => bound.id));
      const tied = by === "agent" ? (mine?.boundElements ?? []).filter((b) => b.type !== "text" && !ours.has(b.id)) : [];
      if (tied.length > 0) {
        meant.set(element.id, element.boundElements);
        written = { ...written, boundElements: [...(element.boundElements ?? []), ...tied] };
      }
      next.set(element.id, written);
    }
    this.#apply(next, together);
    // Excalidraw may number new elements as it takes them in, so remember what it kept.
    for (const element of this.#scene()) {
      if (!next.has(element.id)) continue;
      const bound = meant.get(element.id);
      this.#changes.wrote(bound === undefined ? element : { ...element, boundElements: bound }, by);
    }
  }

  /** Takes a half-drawn thing away. The person's arrows tied to it stay, untied. */
  #remove(shape: string): void {
    const members = this.#unit(shape);
    if (members.length === 0 || this.#changes.isTheirs(members)) return;
    this.#unbind(new Set([shape]));
    const next = new Map<string, Element>();
    for (const element of members) {
      const text = element.boundElements?.filter((bound) => bound.type === "text") ?? null;
      next.set(element.id, newElementWith(element, { isDeleted: true, boundElements: text }));
    }
    this.#apply(next);
    for (const element of next.values()) this.#changes.wrote(element, "agent");
    this.report();
  }

  /** Hands the numbers these have out again, in the order given, so that they lie in that order:
   * a number is what says which is on top, and an element keeps the one it first got. */
  #stack(ids: readonly string[]): void {
    const scene = this.#scene();
    const byId = new Map(scene.map((element) => [element.id, element]));
    const parts = ids.flatMap((id) => byId.get(id) ?? []);
    const numbers = parts.map((element) => element.index).toSorted((a, b) => (a < b ? -1 : 1));
    const renumbered = new Map(
      parts.map((element, i) => [element.id, newElementWith(element, { index: numbers[i] ?? element.index })]),
    );
    this.#api.updateScene({
      elements: scene
        .map((element) => renumbered.get(element.id) ?? element)
        .toSorted((a, b) => (a.index < b.index ? -1 : 1)),
      captureUpdate: CaptureUpdateAction.NEVER,
    });
  }

  /** Swaps in `next` by id and keeps everything else, the person's half-drawn shape included.
   * `together`: these are the parts of one thing, to be stacked in the order given. A part added
   * to a thing that is there would otherwise land on top, over its words. */
  #apply(
    next: ReadonlyMap<string, Element>,
    together = false,
    capture: (typeof CaptureUpdateAction)[keyof typeof CaptureUpdateAction] = CaptureUpdateAction.NEVER,
  ): void {
    const scene = this.#scene();
    const clean = this.#changes.clean(scene.filter((element) => !next.has(element.id)));
    const rest = new Map(next);
    const elements = scene.map((element) => {
      rest.delete(element.id);
      return next.get(element.id) ?? element;
    });
    let all = [...elements, ...rest.values()];
    if (together) {
      const first = all.findIndex((element) => next.has(element.id));
      const others = all.filter((element) => !next.has(element.id));
      // Excalidraw numbers again whatever is out of the order it is given.
      all = [...others.slice(0, first), ...next.values(), ...others.slice(first)];
    }
    this.#api.updateScene({
      elements: all,
      captureUpdate: capture,
    });
    if (together) this.#stack([...next.keys()]);
    this.#changes.absorb(this.#scene(), clean);
  }
}
