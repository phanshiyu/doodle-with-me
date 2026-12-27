// The agent's marks and received shapes as Excalidraw elements. Everything is an ordinary element
// the person can select, change and keep.
import { convertToExcalidrawElements, FONT_FAMILY, restoreElements } from "@excalidraw/excalidraw";
import type { Point, Pose } from "../player/pen";
import type { Colour, Mark, WireElement } from "../protocol";
import { isSound, scrubbed } from "./received";

export type Element = ReturnType<typeof convertToExcalidrawElements>[number];
export type Linear = Extract<Element, { type: "arrow" | "line" }>;

const FILL: Record<Colour, string> = {
  blue: "#a5d8ff",
  green: "#b2f2bb",
  yellow: "#ffec99",
  red: "#ffc9c9",
  plain: "transparent",
};
/** The colour of lines and loose words, readable on light and dark. */
const LINE: Record<Colour, string> = {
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

const seed = (id: string): number =>
  Array.from(id).reduce((hash, char) => (hash * 31 + (char.codePointAt(0) ?? 0)) % 2_147_483_647, 7);

export const labelId = (shape: string): string => `${shape}-label`;

const textElement = (
  text: string,
  fontSize: number,
  containerId?: string,
  more: { id?: string; textAlign?: "left" | "center"; verticalAlign?: "top" | "middle"; strokeColor?: string } = {},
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
      return mark.width - 12;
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
    smooth: mark.kind === "path" || mark.kind === "ring",
  });
  if (line === undefined) return [];
  // Tied only once it gets there.
  const tied =
    whole && (mark.kind === "arrow" || mark.kind === "line")
      ? {
          ...line,
          startBinding: mark.from === undefined ? null : tie(mark.from),
          endBinding: mark.to === undefined ? null : tie(mark.to),
        }
      : line;
  if (shown.label === "") return [tied];
  const text = textElement(shown.label, ON_ARROW, mark.shape);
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

/** The elements of a mark as far as it is shown. `whole` once the pen has finished it. */
export function markElements(mark: Mark, shown: Omit<Pose, "visible">, fontSize: number, whole: boolean): Element[] {
  switch (mark.kind) {
    case "arrow":
    case "line":
    case "ring":
    case "path":
      return joined(mark, shown, whole);
    case "text": {
      if (shown.label === "") return [];
      const text = textElement(shown.label, LOOSE, undefined, {
        id: mark.shape,
        textAlign: "left",
        strokeColor: LINE[mark.colour],
      });
      return text === undefined ? [] : [{ ...text, x: mark.x, y: mark.y }];
    }
    case "box":
    case "circle":
    case "diamond":
      return boxed(mark, shown, fontSize);
  }
}

/** The shape and, once a letter is typed, its label. */
function boxed(mark: Mark, shown: Omit<Pose, "visible">, fontSize: number): Element[] {
  const type = mark.kind === "circle" ? "ellipse" : mark.kind === "diamond" ? "diamond" : "rectangle";
  const [shape] = convertToExcalidrawElements(
    [
      {
        type,
        id: mark.shape,
        x: mark.x,
        y: mark.y,
        width: shown.width,
        height: shown.height,
        strokeColor: INK,
        backgroundColor: FILL[mark.colour],
        fillStyle: "solid",
        roundness: type === "rectangle" ? { type: 3 } : type === "diamond" ? { type: 2 } : null,
        seed: seed(mark.shape),
        ...(shown.label === "" ? {} : { boundElements: [{ type: "text", id: labelId(mark.shape) }] }),
      },
    ],
    { regenerateIds: false },
  );
  if (shape === undefined) return [];
  const titled = mark.titled === true;
  const text =
    shown.label === ""
      ? undefined
      : textElement(shown.label, fontSize, mark.shape, titled ? { verticalAlign: "top" } : {});
  if (text === undefined) return [shape];
  const y = titled ? mark.y + TITLE : mark.y + (shown.height - text.height) / 2;
  return [shape, { ...text, x: mark.x + (shown.width - text.width) / 2, y }];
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
