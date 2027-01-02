import type { Scenario } from "../scenario.ts";
import { sentTogether } from "./batch.ts";
import { heap, heapListened } from "./heap.ts";
import { objectionRightAfterACutoff, remarkIsNoObjection } from "./kept.ts";
import { mumble } from "./mumble.ts";
import { cough, listDragged, nod, noises, polite, putBack, talkAfter, tinyDrag } from "./others.ts";
import { crowdedArrow, crowdedPutBack, crowdedReplan } from "./crowded.ts";
import { legalTrap, reasonMissing, reasonNeeded } from "./hard.ts";
import { lineMended, lineReason } from "./lines.ts";
import { copy, crossing, flipped, growing, scraps, several } from "./slice3.ts";
import { arrows, replan, reuse, second, stale } from "./plans.ts";
import { nothingHeardIsSaid, speechLoadsSlowly } from "./turn.ts";

export const scenarios: readonly Scenario[] = [
  polite,
  mumble,
  sentTogether,
  flipped,
  growing,
  crossing,
  scraps,
  several,
  copy,
  remarkIsNoObjection,
  objectionRightAfterACutoff,
  replan,
  putBack,
  arrows,
  heap,
  heapListened,
  listDragged,
  stale,
  reuse,
  second,
  crowdedReplan,
  crowdedPutBack,
  crowdedArrow,
  reasonNeeded,
  reasonMissing,
  legalTrap,
  lineMended,
  lineReason,
  cough,
  nod,
  tinyDrag,
  talkAfter,
  noises,
  speechLoadsSlowly,
  nothingHeardIsSaid,
];
