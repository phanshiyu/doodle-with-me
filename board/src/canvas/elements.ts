// Boxes and received shapes as Excalidraw elements.
import { convertToExcalidrawElements, FONT_FAMILY, restoreElements } from "@excalidraw/excalidraw";
import type { Box, Colour, WireElement } from "../protocol";
import { isSound, scrubbed } from "./received";

export type Element = ReturnType<typeof convertToExcalidrawElements>[number];

const FILL: Record<Colour, string> = {
  blue: "#a5d8ff",
  green: "#b2f2bb",
  yellow: "#ffec99",
  red: "#ffc9c9",
  plain: "transparent",
};
const INK = "#1e1e1e";

export interface Shown {
  width: number;
  height: number;
  label: string;
}

const seed = (id: string): number =>
  Array.from(id).reduce((hash, char) => (hash * 31 + (char.codePointAt(0) ?? 0)) % 2_147_483_647, 7);

export const labelId = (shape: string): string => `${shape}-label`;

const textElement = (text: string, fontSize: number, containerId?: string): Element | undefined => {
  const id = labelId(containerId ?? "");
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
        textAlign: "center",
        verticalAlign: "middle",
        strokeColor: INK,
        ...(containerId === undefined ? {} : { containerId }),
        seed: seed(id),
      },
    ],
    { regenerateIds: false },
  )[0];
};

export const measureLabel = (text: string, fontSize: number): number =>
  textElement(text, fontSize)?.width ?? 0;

/** The rectangle of a box and, once a letter is typed, its label. */
export function boxElements(box: Box, shown: Shown, fontSize: number): Element[] {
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
      ...(shown.label === "" ? {} : { boundElements: [{ type: "text", id: labelId(box.shape) }] }),
    },
  ];
  const [rectangle] = convertToExcalidrawElements(skeleton, { regenerateIds: false });
  if (rectangle === undefined) return [];
  const text = shown.label === "" ? undefined : textElement(shown.label, fontSize, box.shape);
  if (text === undefined) return [rectangle];
  return [
    rectangle,
    { ...text, x: box.x + (shown.width - text.width) / 2, y: box.y + (shown.height - text.height) / 2 },
  ];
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
