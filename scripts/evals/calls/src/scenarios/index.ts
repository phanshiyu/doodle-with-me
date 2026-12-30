import type { Scenario } from "../scenario.ts";
import { heap } from "./heap.ts";
import { mumble } from "./mumble.ts";
import { cough, listDragged, nod, noises, polite, putBack, talkAfter, tinyDrag } from "./others.ts";
import { crowdedArrow, crowdedPutBack, crowdedReplan } from "./crowded.ts";
import { legalTrap, reasonMissing, reasonNeeded } from "./hard.ts";
import { arrows, replan, reuse, stale } from "./plans.ts";

export const scenarios: readonly Scenario[] = [
  polite,
  mumble,
  replan,
  putBack,
  arrows,
  heap,
  listDragged,
  stale,
  reuse,
  crowdedReplan,
  crowdedPutBack,
  crowdedArrow,
  reasonNeeded,
  reasonMissing,
  legalTrap,
  cough,
  nod,
  tinyDrag,
  talkAfter,
  noises,
];
