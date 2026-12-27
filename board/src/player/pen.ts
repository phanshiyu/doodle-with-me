// How a box looks part way through: dragged out from its corner, then labelled letter by letter.
import type { Stroke } from "../protocol";

const DRAG_MS = 550;
const PAUSE_MS = 100;
const LETTER_MS = 70;

export interface Pose {
  /** False before the pen touches the board. */
  visible: boolean;
  width: number;
  height: number;
  label: string;
}

const ease = (x: number): number => (x < 0.5 ? 4 * x ** 3 : 1 - (-2 * x + 2) ** 3 / 2);
const clamp = (x: number): number => Math.min(1, Math.max(0, x));

export function poseAt(stroke: Stroke, pen: number): Pose {
  const letters = Array.from(stroke.label);
  const span = Math.max(1, stroke.end_ms - stroke.start_ms);
  const typing = letters.length === 0 ? 0 : PAUSE_MS + LETTER_MS * letters.length;
  const drag = (span * DRAG_MS) / (DRAG_MS + typing);
  const into = pen - stroke.start_ms;
  const grown = ease(clamp(into / drag));
  const pause = typing === 0 ? 0 : ((span - drag) * PAUSE_MS) / typing;
  const written = clamp((into - drag - pause) / Math.max(1, span - drag - pause));
  return {
    visible: into >= 0 && pen > 0,
    width: Math.max(4, stroke.width * grown),
    height: Math.max(4, stroke.height * grown),
    label: letters.slice(0, Math.floor(written * letters.length)).join(""),
  };
}
