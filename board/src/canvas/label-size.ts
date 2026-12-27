// The size of a box's label, chosen once from the whole label so it can't change while it's typed.
const FULL = 28;
const SMALLEST = 8;
const PADDING = 12;

export class LabelSizes {
  readonly #sizes = new Map<string, number>();
  /** The width of `text` at `size`. */
  readonly #measure: (text: string, size: number) => number;

  constructor(measure: (text: string, size: number) => number) {
    this.#measure = measure;
  }

  of(box: { shape: string; label: string; width: number }): number {
    const known = this.#sizes.get(box.shape);
    if (known !== undefined) return known;
    const room = box.width - PADDING;
    const wide = this.#measure(box.label, FULL);
    const size = wide > room ? Math.max(SMALLEST, Math.floor((FULL * room) / wide)) : FULL;
    this.#sizes.set(box.shape, size);
    return size;
  }
}
