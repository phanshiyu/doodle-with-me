// Fits the pictures of one answer into what one message may carry.

/** One picture of each part at the largest of `sizes` where all of them together fit `most`
 * characters; none when no size does, or a part can't be drawn. */
export async function fitted<Part>(
  parts: readonly Part[],
  sizes: readonly number[],
  most: number,
  make: (part: Part, size: number) => Promise<string>,
): Promise<string[]> {
  for (const size of sizes) {
    const made: string[] = [];
    for (const part of parts) made.push(await make(part, size));
    if (made.includes("")) return [];
    if (made.reduce((sum, png) => sum + png.length, 0) <= most) return made;
  }
  return [];
}
