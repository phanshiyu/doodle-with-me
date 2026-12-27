// What the app sends is checked here before Excalidraw sees it.
import type { WireElement } from "../protocol";

type Check = (value: unknown) => boolean;

const isNumber: Check = (v) => typeof v === "number" && Number.isFinite(v);
const isString: Check = (v) => typeof v === "string";
const isBoolean: Check = (v) => typeof v === "boolean";
const isPair: Check = (v) => Array.isArray(v) && v.length === 2 && v.every(isNumber);
const hasString = (value: unknown, key: string): boolean =>
  typeof value === "object" && value !== null && key in value && isString(Object.entries(value).find(([k]) => k === key)?.[1]);
const listOf =
  (check: Check): Check =>
  (v) =>
    Array.isArray(v) && v.every(check);
/** Excalidraw fills in what's missing, so a field may be left out, but not be of the wrong kind. */
const optional =
  (check: Check): Check =>
  (v) =>
    v === undefined || v === null || check(v);

const binding: Check = (v) => hasString(v, "elementId");

const ANY: Readonly<Record<string, Check>> = {
  x: isNumber,
  y: isNumber,
  width: isNumber,
  height: isNumber,
  angle: optional(isNumber),
  isDeleted: optional(isBoolean),
  opacity: optional(isNumber),
  groupIds: optional(listOf(isString)),
  frameId: optional(isString),
  index: optional(isString),
  boundElements: optional(listOf((v) => hasString(v, "id") && hasString(v, "type"))),
};
const LINEAR: Readonly<Record<string, Check>> = {
  points: listOf(isPair),
  startBinding: optional(binding),
  endBinding: optional(binding),
};
/** The types the page takes, and what each needs on top. No `iframe` or `embeddable`. */
const TYPES: Readonly<Record<string, Readonly<Record<string, Check>>>> = {
  rectangle: {},
  diamond: {},
  ellipse: {},
  frame: {},
  magicframe: {},
  image: { fileId: optional(isString), scale: optional(isPair) },
  text: { text: isString, fontSize: optional(isNumber), containerId: optional(isString) },
  line: LINEAR,
  arrow: LINEAR,
  freedraw: { points: listOf(isPair), pressures: optional(listOf(isNumber)) },
};

export function isSound(element: WireElement): boolean {
  const own = Object.hasOwn(TYPES, element.type) ? TYPES[element.type] : undefined;
  if (own === undefined) return false;
  return Object.entries({ ...ANY, ...own }).every(([field, check]) => check(element[field]));
}

const webLink = (link: unknown): string | null => {
  if (typeof link !== "string") return null;
  try {
    const { protocol } = new URL(link);
    return protocol === "http:" || protocol === "https:" ? link : null;
  } catch {
    return null;
  }
};

/** Without `customData`, and with a link only if it goes to the web. */
export function scrubbed(element: WireElement): WireElement {
  const rest = Object.fromEntries(Object.entries(element).filter(([key]) => key !== "customData"));
  return {
    ...rest,
    id: element.id,
    type: element.type,
    version: element.version,
    link: webLink(element["link"]),
  };
}
