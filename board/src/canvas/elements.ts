// The agent's marks and received shapes as Excalidraw elements. Everything is an ordinary element
// the person can select, change and keep.
import { convertToExcalidrawElements, FONT_FAMILY, restoreElements } from "@excalidraw/excalidraw";
import { partly, type Point, type Pose } from "../player/pen";
import type { Colour, Head, Mark, WireElement } from "../protocol";
import { build, LID, type Art } from "./forms";
import { isSound, scrubbed } from "./received";

export type Element = ReturnType<typeof convertToExcalidrawElements>[number];
export type Linear = Extract<Element, { type: "arrow" | "line" }>;

export const FILL: Record<Colour, string> = {
  blue: "#a5d8ff",
  green: "#b2f2bb",
  yellow: "#ffec99",
  red: "#ffc9c9",
  plain: "transparent",
};
/** The colour of lines and loose words, readable on light and dark. */
export const LINE: Record<Colour, string> = {
  blue: "#1971c2",
  green: "#2f9e44",
  yellow: "#e8590c",
  red: "#e03131",
  plain: "#1e1e1e",
};
const INK = "#1e1e1e";
/** The size of loose words, and of the words on an arrow. */
const LOOSE = 24;
const ON_ARROW = 20;
/** How far below the top of a container its words sit. */
const TITLE = 12;
/** The lines of a table. */
const ROWS = 16;
type Arrowhead = Extract<Linear, { type: "arrow" }>["endArrowhead"];
const ARROWHEADS: Record<Head, Arrowhead> = {
  none: null,
  arrow: "arrow",
  dot: "dot",
  bar: "bar",
  one: "crowfoot_one",
  one_or_many: "crowfoot_one_or_many",
  many: "crowfoot_many",
};

const seed = (id: string): number =>
  Array.from(id).reduce((hash, char) => (hash * 31 + (char.codePointAt(0) ?? 0)) % 2_147_483_647, 7);

export const labelId = (shape: string): string => `${shape}-label`;

const textElement = (
  text: string,
  fontSize: number,
  containerId?: string,
  more: { id?: string; textAlign?: "left" | "center"; verticalAlign?: "top" | "middle" | "bottom"; strokeColor?: string } = {},
): Element | undefined => {
  const id = more.id ?? labelId(containerId ?? "");
  return convertToExcalidrawElements(
    [
      {
        type: "text",
        id,
        x: 0,
        y: 0,
        text,
        fontSize,
        fontFamily: FONT_FAMILY.Excalifont,
        textAlign: more.textAlign ?? "center",
        verticalAlign: more.verticalAlign ?? "middle",
        strokeColor: more.strokeColor ?? INK,
        ...(containerId === undefined ? {} : { containerId }),
        seed: seed(id),
      },
    ],
    { regenerateIds: false },
  )[0];
};

export const measureLabel = (text: string, fontSize: number): number =>
  textElement(text, fontSize)?.width ?? 0;

/** The room a mark has for its words: an ellipse and a diamond have less than they look. */
export const roomFor = (mark: Mark): number => {
  switch (mark.kind) {
    case "circle":
      return mark.width * Math.SQRT1_2 - 10;
    case "diamond":
      return mark.width / 2 - 10;
    case "arrow":
    case "line":
    case "text":
      return Number.POSITIVE_INFINITY;
    case "box":
    case "ring":
    case "path":
      return mark.form === "person" ? mark.width : mark.width - 12;
  }
};

/** An element's points as plain pairs. Excalidraw's own type for them does not resolve. */
export const pointsOf = (element: { points: unknown }): Point[] => {
  const points: readonly unknown[] = Array.isArray(element.points) ? element.points : [];
  return points.map((point) => (Array.isArray(point) ? [Number(point[0]), Number(point[1])] : [0, 0]));
};

/** An arrow or line along `points`, which start where the element does. */
export function linear(
  type: "arrow" | "line",
  id: string,
  x: number,
  y: number,
  points: readonly Point[],
  style: { stroke: string; smooth: boolean },
): Linear | undefined {
  const drawn: Point[] = points.length >= 2 ? [...points] : [[0, 0], [0.5, 0.5]];
  const [element] = convertToExcalidrawElements(
    [{ type: "line", id, x, y, strokeColor: style.stroke, seed: seed(id) }],
    { regenerateIds: false },
  );
  if (element?.type !== "line") return undefined;
  const roundness: Element["roundness"] = style.smooth ? { type: 2 } : null;
  const xs = drawn.map(([px]) => px);
  const ys = drawn.map(([, py]) => py);
  const shaped = {
    ...element,
    points: drawn,
    width: Math.max(...xs) - Math.min(...xs),
    height: Math.max(...ys) - Math.min(...ys),
    roundness,
  };
  if (type === "line") return shaped;
  return { ...shaped, type, startArrowhead: null, endArrowhead: "arrow", startBinding: null, endBinding: null, elbowed: false };
}

/** How an end is tied to a shape. */
const tie = (elementId: string) => ({ elementId, focus: 0, gap: 6 });

function joined(mark: Mark, shown: Omit<Pose, "visible">, whole: boolean): Element[] {
  const type = mark.kind === "arrow" ? "arrow" : "line";
  const line = linear(type, mark.shape, mark.x, mark.y, shown.points, {
    stroke: LINE[mark.colour],
    smooth: mark.kind === "path" || (mark.kind === "ring" && (mark.points ?? []).length === 0),
  });
  if (line === undefined) return [];
  const styled =
    line.type === "arrow"
      ? {
          ...line,
          startArrowhead: ARROWHEADS[mark.tail ?? "none"],
          // The head arrives with the line.
          endArrowhead: ARROWHEADS[mark.head ?? "arrow"],
        }
      : line;
  // Over an arrow, thick enough to be seen as pointing it out.
  const thick = mark.kind === "ring" && (mark.points ?? []).length > 0 ? { ...styled, strokeWidth: 5, opacity: 70 } : styled;
  const dashed = mark.dashed === true ? { ...thick, strokeStyle: "dashed" as const } : thick;
  // Tied only once it gets there.
  const tied =
    whole && (mark.kind === "arrow" || mark.kind === "line") && dashed.type === "arrow"
      ? {
          ...dashed,
          startBinding: mark.from === undefined ? null : tie(mark.from),
          endBinding: mark.to === undefined ? null : tie(mark.to),
        }
      : dashed;
  if (shown.label === "") return [tied];
  const text = textElement(shown.label, mark.font ?? ON_ARROW, mark.shape);
  if (text === undefined) return [tied];
  const middle = midway(shown.points);
  return [
    { ...tied, boundElements: [{ type: "text", id: text.id }] },
    { ...text, x: mark.x + middle[0] - text.width / 2, y: mark.y + middle[1] - text.height / 2 },
  ];
}

const midway = (points: readonly Point[]): Point => {
  const first = points[Math.floor((points.length - 1) / 2)] ?? [0, 0];
  const second = points[Math.ceil((points.length - 1) / 2)] ?? first;
  return [(first[0] + second[0]) / 2, (first[1] + second[1]) / 2];
};

/** The elements of a mark as far as it is shown, with what is drawn along with it. `whole` once
 * the pen has finished it. All of one thing is one group. */
export function markElements(mark: Mark, shown: Omit<Pose, "visible">, fontSize: number, whole: boolean): Element[] {
  const own = plain(mark, shown, fontSize, whole);
  const along = mark.with ?? [];
  // What comes along shows once there is something for it to come along with.
  const begun = whole || shown.width >= mark.width * 0.9;
  const others = begun
    ? along.flatMap((other) => plain(other, partly(other, 1), other.font ?? fontSize, true))
    : [];
  const stack = mark.count === undefined || own.length === 0 ? [] : copies(mark, shown);
  const badge = mark.count === undefined || !whole ? [] : counted(mark, mark.count);
  // The copies go underneath, the count on top.
  const all = [...stack, ...own, ...others, ...badge];
  if (along.length === 0 && mark.form === undefined && mark.rows === undefined && mark.count === undefined) return all;
  return all.map((element) => ({ ...element, groupIds: [mark.shape] }));
}

/** How far each copy of a stack stands behind the one before. */
const BEHIND = 8;

/** The outlines of the others of a stack, up and to the right of the one in front. */
function copies(mark: Mark, shown: Omit<Pose, "visible">): Element[] {
  const behind = mark.count === "2" ? [1] : [2, 1];
  return behind.flatMap((n) => {
    const at = { ...mark, x: mark.x + n * BEHIND, y: mark.y - n * BEHIND, label: "", rows: [] };
    return boxed(at, { ...shown, label: "" }, ROWS, false).map((element, i) => ({
      ...element,
      // Ids of their own, or they would take the place of the one in front.
      id: `${mark.shape}~s${String(n)}-${String(i)}`,
      boundElements: null,
    }));
  });
}

/** "×3" above the top right corner. */
function counted(mark: Mark, count: string): Element[] {
  const text = textElement(`×${count}`, mark.font ?? LOOSE, undefined, { id: `${mark.shape}~count` });
  if (text === undefined) return [];
  return [{ ...text, x: mark.x + mark.width - text.width / 2 + 2 * BEHIND, y: mark.y - text.height - 2 * BEHIND }];
}

function plain(mark: Mark, shown: Omit<Pose, "visible">, fontSize: number, whole: boolean): Element[] {
  switch (mark.kind) {
    case "arrow":
    case "line":
    case "ring":
    case "path":
      return joined(mark, shown, whole);
    case "text": {
      if (shown.label === "") return [];
      const text = textElement(shown.label, mark.font ?? LOOSE, undefined, {
        id: mark.shape,
        textAlign: "left",
        strokeColor: LINE[mark.colour],
      });
      return text === undefined ? [] : [{ ...text, x: mark.x, y: mark.y }];
    }
    case "box":
    case "circle":
    case "diamond":
      return boxed(mark, shown, fontSize, whole);
  }
}

/** One part of a form, filled with the mark's colour. */
function part(art: Art, id: string, colour: Colour): Element | undefined {
  const fill = colour === "plain" ? "#ffffff00" : FILL[colour];
  if (art.type === "line") {
    const [first] = art.points;
    if (first === undefined) return undefined;
    const points = art.points.map(([x, y]): Point => [x - first[0], y - first[1]]);
    const line = linear("line", id, first[0], first[1], points, { stroke: INK, smooth: art.smooth });
    if (line === undefined) return undefined;
    return art.filled ? { ...line, backgroundColor: fill, fillStyle: "solid" } : line;
  }
  const [element] = convertToExcalidrawElements(
    [
      {
        type: art.type,
        id,
        ...art.room,
        strokeColor: INK,
        backgroundColor: art.ink ? INK : art.filled ? fill : "transparent",
        fillStyle: "solid",
        seed: seed(id),
      },
    ],
    { regenerateIds: false },
  );
  return element;
}

/** The lines of a table: a rule under its title, then the lines. */
function table(mark: Mark): Element[] {
  const top = mark.y + 44;
  const rule = linear("line", `${mark.shape}~rule`, mark.x, top, [[0, 0], [mark.width, 0]], {
    stroke: INK,
    smooth: false,
  });
  const rows = mark.rows ?? [];
  // A line of a list that begins with `~` is struck out.
  const words = rows.map((row) => row.replace(/^~/, ""));
  const text = textElement(words.join("\n"), ROWS, undefined, {
    id: `${mark.shape}~rows`,
    textAlign: "left",
  });
  if (text === undefined) return rule === undefined ? [] : [rule];
  // A long line comes wrapped, so one row may take several lines of the text.
  const lines = words.map((word) => word.split("\n"));
  const high = text.height / Math.max(1, lines.flat().length);
  let above = 0;
  const strikes = rows.flatMap((row, i) => {
    const first = above;
    const own = lines[i] ?? [];
    above += own.length;
    if (!row.startsWith("~")) return [];
    return own.flatMap((part, j) => {
      const wide = textElement(part, ROWS)?.width ?? 0;
      const y = top + 6 + high * (first + j + 0.5);
      const id = `${mark.shape}~strike${String(i)}${j === 0 ? "" : `-${String(j)}`}`;
      return linear("line", id, mark.x + 12, y, [[0, 0], [wide, 0]], { stroke: INK, smooth: false }) ?? [];
    });
  });
  return [...(rule === undefined ? [] : [rule]), { ...text, x: mark.x + 12, y: top + 6 }, ...strikes];
}

/** Where the words of a box sit, and which way they are held. */
function words(mark: Mark, height: number, textHeight: number): { y: number; align: "top" | "middle" | "bottom" } {
  if (mark.titled === true) return { y: mark.y + TITLE, align: "top" };
  if (mark.form === "person") return { y: mark.y + height - textHeight - 4, align: "bottom" };
  // Under the lid or the bar, the middle is a little lower.
  const lower = mark.form === "database" || mark.form === "storage" ? LID / 3 : mark.form === "browser" ? 14 : 0;
  return { y: mark.y + (height - textHeight) / 2 + lower, align: "middle" };
}

/** The shape and, once a letter is typed, its label. */
function boxed(mark: Mark, shown: Omit<Pose, "visible">, fontSize: number, whole: boolean): Element[] {
  const type = mark.kind === "circle" ? "ellipse" : mark.kind === "diamond" ? "diamond" : "rectangle";
  const room = { x: mark.x, y: mark.y, width: shown.width, height: shown.height };
  const built = mark.form === undefined ? undefined : build(mark.form, room);
  const hidden = built?.hidden === true;
  // An area is a frame round things: its edge is lighter, and nothing fills it.
  const corner = type === "rectangle" ? { type: 3 as const } : type === "diamond" ? { type: 2 as const } : null;
  const [shape] = convertToExcalidrawElements(
    [
      {
        type,
        id: mark.shape,
        x: mark.x,
        y: mark.y,
        width: shown.width,
        height: shown.height,
        strokeColor: hidden ? "transparent" : INK,
        backgroundColor: hidden ? "transparent" : mark.form === "start" ? INK : FILL[mark.colour],
        fillStyle: "solid",
        ...(mark.dashed === true ? { strokeStyle: "dashed" as const } : {}),
        roundness: mark.form === "cell" ? null : corner,
        seed: seed(mark.shape),
        ...(shown.label === "" ? {} : { boundElements: [{ type: "text", id: labelId(mark.shape) }] }),
      },
    ],
    { regenerateIds: false },
  );
  if (shape === undefined) return [];
  const art = (built?.art ?? []).flatMap((each, i) => part(each, `${mark.shape}~a${String(i)}`, mark.colour) ?? []);
  const rows = mark.rows !== undefined && whole ? table(mark) : [];
  // Excalidraw paints a shape's words straight after the shape, wherever they stand in the list. So
  // where the art covers the whole shape, the unseen shape has to come after it.
  const under = hidden ? [...art, shape, ...rows] : [shape, ...art, ...rows];
  if (shown.label === "") return under;
  const measured = textElement(shown.label, fontSize, mark.shape);
  if (measured === undefined) return under;
  const { y, align } = words(mark, shown.height, measured.height);
  const text = textElement(shown.label, fontSize, mark.shape, { verticalAlign: align });
  if (text === undefined) return under;
  return [...under, { ...text, x: mark.x + (shown.width - text.width) / 2, y }];
}

// `isSound` checks what each type can't do without. `restoreElements` fills in and mends the rest.
const isElement = (value: WireElement): value is WireElement & Element => isSound(value);

export function receivedElements(shapes: readonly WireElement[]): {
  elements: Element[];
  skipped: number;
} {
  const elements: Element[] = [];
  let skipped = 0;
  for (const shape of shapes.map(scrubbed)) {
    if (!isElement(shape)) {
      skipped++;
      continue;
    }
    try {
      elements.push(...restoreElements([shape], null));
    } catch {
      skipped++;
    }
  }
  return { elements, skipped };
}
