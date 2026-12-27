// Boxes and received shapes as Excalidraw elements.
import { convertToExcalidrawElements, FONT_FAMILY, restoreElements } from "@excalidraw/excalidraw";
import type { Box, Colour, WireElement } from "../protocol";

export type Element = ReturnType<typeof convertToExcalidrawElements>[number];

const FILL: Record<Colour, string> = {
  blue: "#a5d8ff",
  green: "#b2f2bb",
  yellow: "#ffec99",
  red: "#ffc9c9",
  plain: "transparent",
};
const INK = "#1e1e1e";
const LABEL_SIZE = 28;
const PADDING = 12;

export interface Shown {
  width: number;
  height: number;
  label: string;
}

const seed = (id: string): number =>
  Array.from(id).reduce((hash, char) => (hash * 31 + (char.codePointAt(0) ?? 0)) % 2_147_483_647, 7);

export const labelId = (shape: string): string => `${shape}-label`;

/** The rectangle of a box and, once a letter is typed, its label. */
export function boxElements(box: Box, shown: Shown = box): Element[] {
  const label = labelId(box.shape);
  const skeleton: Parameters<typeof convertToExcalidrawElements>[0] = [
    {
      type: "rectangle",
      id: box.shape,
      x: box.x,
      y: box.y,
      width: shown.width,
      height: shown.height,
      strokeColor: INK,
      backgroundColor: FILL[box.colour],
      fillStyle: "solid",
      roundness: { type: 3 },
      seed: seed(box.shape),
      ...(shown.label === "" ? {} : { boundElements: [{ type: "text", id: label }] }),
    },
  ];
  const [rectangle] = convertToExcalidrawElements(skeleton, { regenerateIds: false });
  if (rectangle === undefined) return [];
  if (shown.label === "") return [rectangle];

  const write = (fontSize: number): Element | undefined =>
    convertToExcalidrawElements(
      [
        {
          type: "text",
          id: label,
          x: 0,
          y: 0,
          text: shown.label,
          fontSize,
          fontFamily: FONT_FAMILY.Excalifont,
          textAlign: "center",
          verticalAlign: "middle",
          strokeColor: INK,
          containerId: box.shape,
          seed: seed(label),
        },
      ],
      { regenerateIds: false },
    )[0];
  let text = write(LABEL_SIZE);
  // Sized from the whole label, so the letters don't shrink while they're typed.
  const room = box.width - PADDING;
  const widest = text === undefined ? 0 : (text.width / shown.label.length) * box.label.length;
  if (widest > room) text = write(Math.max(8, Math.floor((LABEL_SIZE * room) / widest)));
  if (text === undefined) return [rectangle];
  return [
    rectangle,
    { ...text, x: box.x + (shown.width - text.width) / 2, y: box.y + (shown.height - text.height) / 2 },
  ];
}

const TYPES = new Set([
  "rectangle",
  "diamond",
  "ellipse",
  "arrow",
  "line",
  "freedraw",
  "text",
  "image",
  "frame",
  "magicframe",
  "embeddable",
  "iframe",
]);

// Enough to know it's an element. `restoreElements` fills in and mends the other fields.
const isElement = (value: WireElement): value is WireElement & Element =>
  TYPES.has(value.type) &&
  ["x", "y", "width", "height"].every((field) => Number.isFinite(value[field]));

export function receivedElements(shapes: readonly WireElement[]): Element[] {
  return restoreElements(shapes.filter(isElement), null);
}
