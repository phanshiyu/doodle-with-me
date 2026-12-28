// The size of a box's label, chosen once from the whole label so it can't change while it's typed.
const FULL = 28;
const SMALLEST = 8;

export class LabelSizes {
  readonly #sizes = new Map<string, number>();
  /** The width of `text` at `size`. */
  readonly #measure: (text: string, size: number) => number;

  constructor(measure: (text: string, size: number) => number) {
    this.#measure = measure;
  }

  /** The size at which `label` fits in `room`. */
  of(box: { shape: string; label: string; room: number; full?: number }): number {
    const full = box.full ?? FULL;
    const key = `${box.shape} ${String(box.room)}`;
    const known = this.#sizes.get(key);
    if (known !== undefined) return known;
    const wide = this.#measure(box.label, full);
    const size = wide > box.room ? Math.max(SMALLEST, Math.floor((full * box.room) / wide)) : full;
    this.#sizes.set(key, size);
    return size;
  }
}
