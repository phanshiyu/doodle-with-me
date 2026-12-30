// Reading JSON that arrives as `unknown`, without casts.

export type Obj = Readonly<Record<string, unknown>>;

export const isObj = (value: unknown): value is Obj =>
  typeof value === "object" && value !== null && !Array.isArray(value);

/** The value as an object, or an empty one. */
export const obj = (value: unknown): Obj => (isObj(value) ? value : {});

export const list = (value: unknown): readonly unknown[] => (Array.isArray(value) ? value : []);

export const text = (value: unknown, fallback = ""): string => (typeof value === "string" ? value : fallback);

export const num = (value: unknown, fallback = 0): number =>
  typeof value === "number" && Number.isFinite(value) ? value : fallback;

export const flag = (value: unknown): boolean => value === true;

/** The field of an object, whatever the object is. */
export const field = (value: unknown, name: string): unknown => obj(value)[name];

export const parse = (source: string): unknown => {
  try {
    const value: unknown = JSON.parse(source);
    return value;
  } catch {
    return undefined;
  }
};
