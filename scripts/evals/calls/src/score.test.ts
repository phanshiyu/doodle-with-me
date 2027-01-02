// The scores, tested on boards made by hand: a good one and a bad one for each, so that a score
// that always passes (the last test) would be caught.

import assert from "node:assert/strict";
import { test } from "node:test";

import { act, arrow, at, box, call, form, label, shown, trace, words } from "./boards.ts";
import { NOTHING, judge, passes, present, score, type Expect, type Limits, type Scores } from "./score.ts";
import type { Trace } from "./trace.ts";

const two = [...box("a", "Server", 100, 100), ...box("b", "Storage", 400, 100)];
const joinedOk = [...two, arrow("x", [260, 140], [400, 140])];

const value = (scores: Scores, name: string): number | undefined => scores[name]?.value;

interface Case {
  readonly name: string;
  readonly good: Trace;
  readonly bad: Trace;
  readonly limits: Limits;
  readonly expect?: Expect;
}

const cases: readonly Case[] = [
  {
    name: "things on each other",
    good: trace({ moments: [at(1_000, two)] }),
    bad: trace({ moments: [at(1_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 110, 110)])] }),
    limits: { overlap_s: 1 },
  },
  {
    name: "a thing inside an area is not on it",
    good: trace({ moments: [at(1_000, [...box("area", "Backend", 50, 50, 600, 300), ...box("a", "Server", 100, 150)])] }),
    bad: trace({ moments: [at(1_000, [...box("area", "Backend", 50, 50, 300, 300), ...box("a", "Server", 250, 150)])] }),
    limits: { overlap_s: 1 },
  },
  {
    name: "an overlap the person made",
    good: trace({
      moments: [
        at(1_000, two),
        at(5_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 110, 110)], "shapes", ["b", "b-t"]),
      ],
    }),
    bad: trace({
      moments: [
        at(1_000, two),
        at(5_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 110, 110)], "drawn", ["b", "b-t"]),
      ],
    }),
    limits: { overlap_s: 1 },
  },
  {
    name: "an arrow with a loose end",
    good: trace({ moments: [at(1_000, joinedOk)] }),
    bad: trace({ moments: [at(1_000, [...two, arrow("x", [260, 140], [330, 400])])] }),
    limits: { loose_arrows: 0 },
  },
  {
    name: "arrows on each other",
    good: trace({ moments: [at(1_000, [...joinedOk, arrow("y", [260, 120], [400, 100])])] }),
    bad: trace({ moments: [at(1_000, [...joinedOk, arrow("y", [262, 141], [400, 141])])] }),
    limits: { stacked_arrows: 0 },
  },
  {
    name: "two arrows from one thing share a short stub",
    good: trace({
      moments: [at(1_000, [...two, { ...arrow("x", [260, 140], [400, 140]), startId: "a" }, { ...arrow("y", [260, 140], [400, 80]), startId: "a", points: [[0, 0], [36, 0], [140, -60]] }])],
    }),
    bad: trace({
      moments: [at(1_000, [...two, { ...arrow("x", [260, 140], [400, 140]), startId: "a" }, { ...arrow("y", [260, 140], [400, 80]), startId: "a", points: [[0, 0], [90, 0], [140, -60]] }])],
    }),
    limits: { stacked_arrows: 0 },
  },
  {
    name: "arrows on each other because the person moved a box",
    good: trace({
      moments: [at(1_000, two), at(2_000, [...joinedOk, arrow("y", [262, 141], [400, 141])], "shapes", ["a"])],
    }),
    bad: trace({ moments: [at(1_000, [...joinedOk, arrow("y", [262, 141], [400, 141])])] }),
    limits: { stacked_arrows: 0 },
  },
  {
    name: "words lying on a thing",
    good: trace({ moments: [at(1_000, [...two, words("w", "Reads", 280, 60)])] }),
    bad: trace({ moments: [at(1_000, [...two, words("w", "Reads", 150, 120)])] }),
    limits: { words_on_things: 0 },
  },
  {
    name: "a shape with a background hides a smaller one under it",
    good: trace({ moments: [at(1_000, [...box("a", "Relay", 600, 815, 140, 60), ...box("c", "Store", 580, 790, 200, 120)])] }),
    bad: trace({
      moments: [
        at(1_000, [
          ...box("a", "Relay", 600, 815, 140, 60),
          ...box("c", "Store", 580, 790, 200, 120).map((item, n) => (n === 0 ? { ...item, filled: true } : item)),
        ]),
      ],
    }),
    limits: { overlap_s: 1 },
  },
  {
    name: "calls refused for the same drawing again and again",
    good: trace({
      calls: [
        call("plan", { name: "a", text: "x" }, 100, { error: "refused: A would lie on B." }),
        call("plan", { name: "a", text: "x", on_purpose: [{ things: ["A", "B"], why: "they are one thing" }] }, 900, { planned: "a" }),
      ],
    }),
    bad: trace({
      calls: [
        call("plan", { name: "a", text: "x" }, 100, { error: "refused: A would lie on B." }),
        call("plan", { name: "a", text: "x" }, 900, { error: "refused: A would lie on B." }),
        call("plan", { name: "a", text: "x" }, 1_700, { error: "refused: A would lie on B." }),
      ],
    }),
    limits: { refused_in_a_row: 1 },
  },
  {
    name: "something a refused call was to draw is on the board",
    good: trace({ moments: [at(1_000, box("b", "Storage", 400, 100))] }),
    bad: trace({ moments: [at(1_000, two)] }),
    limits: { left_after_refusal: 0 },
    expect: { ...NOTHING, never: ["Server"] },
  },
  {
    name: "a reason that was needed and not written",
    good: trace({ calls: [call("plan", { name: "a", text: "x", on_purpose: [{ things: ["A", "B"], why: "one thing shown twice" }] }, 100, {})] }),
    bad: trace({ calls: [call("plan", { name: "a", text: "x" }, 100, {})] }),
    limits: { reasons_missing: 0 },
    expect: { ...NOTHING, reasons: 1 },
  },
  {
    name: "a refusal that should have come and did not",
    good: trace({ calls: [call("plan", { name: "a", text: "x" }, 100, { error: "refused: A would lie on B." })] }),
    bad: trace({ calls: [call("plan", { name: "a", text: "x" }, 100, { planned: "a" })] }),
    limits: { refusals_missing: 0 },
    expect: { ...NOTHING, refusals: 1 },
  },
  {
    name: "a legal drawing that was refused",
    good: trace({ calls: [call("say", { text: "Here.", draw: [{ kind: "box", label: "A" }] }, 100, { queued: true })] }),
    bad: trace({ calls: [call("say", { text: "Here.", draw: [{ kind: "box", label: "A" }] }, 100, { error: "refused: A would lie on B." })] }),
    limits: { refusals: 0 },
  },
  {
    name: "an arrow through a thing it does not join",
    good: trace({ moments: [at(1_000, joinedOk)] }),
    bad: trace({ moments: [at(1_000, [...joinedOk, ...box("c", "Cache", 290, 100, 70, 80), arrow("y", [260, 120], [400, 120])])] }),
    limits: { arrow_through: 0 },
  },
  {
    name: "an arrow through an area round both its ends",
    good: trace({ moments: [at(1_000, [...box("area", "Backend", 50, 50, 700, 300), ...two, arrow("x", [260, 140], [400, 140])])] }),
    bad: trace({ moments: [at(1_000, [...two, ...box("c", "Cache", 290, 100, 70, 80), arrow("x", [260, 140], [400, 140])])] }),
    limits: { arrow_through: 0 },
  },
  {
    name: "the words of an arrow on a thing",
    good: trace({ moments: [at(1_000, [...joinedOk, label("l", "x", "rows", 300, 120)])] }),
    bad: trace({ moments: [at(1_000, [...joinedOk, label("l", "x", "rows", 120, 120, 100)])] }),
    limits: { arrow_words_on: 0 },
  },
  {
    name: "the words of an arrow on the area round both its ends",
    good: trace({ moments: [at(1_000, [...box("area", "Group", 50, 50, 700, 300), ...two, arrow("x", [260, 140], [400, 140]), label("l", "x", "rows", 300, 120)])] }),
    bad: trace({ moments: [at(1_000, [...joinedOk, label("l", "x", "rows", 120, 120, 100)])] }),
    limits: { arrow_words_on: 0 },
  },
  {
    name: "two arrows between the same two things",
    good: trace({ moments: [at(1_000, joinedOk)] }),
    bad: trace({ moments: [at(1_000, [...joinedOk, arrow("y", [260, 120], [400, 100])])] }),
    limits: { doubled_arrows: 0 },
  },
  {
    name: "a cut-off that puts a moved thing back on another",
    good: trace({
      moments: [
        at(1_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 110, 110)]),
        at(6_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 400, 100)]),
      ],
      calls: [
        call("say", { draw: [{ kind: "move", target: "Storage" }] }, 2_000),
        call("listen", {}, 3_100, { not_drawn: ['the move of "Storage"'] }),
      ],
      stops: [{ t: 3_000, sentence: 2 }],
    }),
    bad: trace({
      moments: [
        at(1_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 110, 110)]),
        at(6_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 110, 110)]),
      ],
      calls: [
        call("say", { draw: [{ kind: "move", target: "Storage" }] }, 2_000),
        call("listen", {}, 3_100, { not_drawn: ['the move of "Storage"'] }),
      ],
      stops: [{ t: 3_000, sentence: 2 }],
    }),
    limits: { cut_back: 0 },
  },
  {
    name: "an arrow that goes to the wrong thing",
    good: trace({
      moments: [at(1_000, joinedOk)],
      calls: [call("say", { draw: [{ kind: "arrow", from: "Server", to: "Storage" }] }, 500)],
    }),
    bad: trace({
      moments: [at(1_000, [...two, arrow("x", [260, 140], [200, 400]), arrow("y", [260, 120], [262, 120])])],
      calls: [call("say", { draw: [{ kind: "arrow", from: "Server", to: "Storage" }] }, 500)],
    }),
    limits: { wrong_ends: 0 },
  },
  {
    name: "how long a thing takes to appear",
    good: trace({
      moments: [at(1_000, box("a", "Server", 0, 0)), at(8_000, two)],
      acts: [act({ t: 5_000, kind: "ask", what: "add storage", wants: "Storage" })],
    }),
    bad: trace({
      moments: [at(1_000, box("a", "Server", 0, 0)), at(70_000, two)],
      acts: [act({ t: 5_000, kind: "ask", what: "add storage", wants: "Storage" })],
      end: 80_000,
    }),
    limits: { latency_worst_s: 10 },
  },
  {
    name: "a thing that never comes",
    good: trace({ moments: [at(1_000, two)], calls: [call("say", { draw: [{ kind: "box", label: "Storage" }] }, 100)] }),
    bad: trace({
      moments: [at(1_000, box("a", "Server", 0, 0))],
      calls: [call("say", { draw: [{ kind: "box", label: "Storage" }] }, 100)],
    }),
    limits: { never_share: 0 },
  },
  {
    name: "asking for the same thing again",
    good: trace({ moments: [at(1_000, two)], calls: [call("say", { draw: [{ kind: "box", label: "Storage" }] }, 100)] }),
    bad: trace({
      moments: [at(1_000, two)],
      calls: [
        call("say", { draw: [{ kind: "box", label: "Storage" }] }, 100),
        call("say", { draw: [{ kind: "box", label: "Storage" }] }, 9_000),
      ],
    }),
    limits: { asked_again: 0 },
  },
  {
    name: "saying a thing is drawn when it is not",
    good: trace({
      moments: [at(1_000, two)],
      calls: [call("say", { text: "Here is the storage.", draw: [{ kind: "box", label: "Storage" }] }, 100)],
      voices: [{ spoken: 100, t: 1_500, text: "Here is the storage.", sentence: 1 }],
    }),
    bad: trace({
      moments: [at(1_000, box("a", "Server", 0, 0))],
      calls: [call("say", { text: "Here is the storage.", draw: [{ kind: "box", label: "Storage" }] }, 100)],
      voices: [{ spoken: 100, t: 1_500, text: "Here is the storage.", sentence: 1 }],
    }),
    limits: { false_claims: 0 },
  },
  {
    name: "an answer that says a thing is not coming and then it comes",
    good: trace({
      moments: [at(1_000, box("a", "Server", 0, 0))],
      calls: [call("say", { text: "Here." }, 100, { not_drawn: ['"Storage"'] })],
    }),
    bad: trace({
      moments: [at(1_000, two)],
      calls: [call("say", { text: "Here." }, 100, { not_drawn: ['"Storage"'] })],
    }),
    limits: { false_not_drawn: 0 },
  },
  {
    name: "a thing it said was not coming, asked for again",
    good: trace({
      moments: [at(1_000, two)],
      calls: [
        call("say", { text: "Here." }, 100, { not_drawn: ['"Storage"'] }),
        call("say", { text: "Again.", draw: [{ kind: "box", label: "Storage" }] }, 500),
      ],
    }),
    bad: trace({
      moments: [at(1_000, two)],
      calls: [
        call("say", { text: "Again.", draw: [{ kind: "box", label: "Storage" }] }, 50),
        call("say", { text: "Here." }, 100, { not_drawn: ['"Storage"'] }),
      ],
    }),
    limits: { false_not_drawn: 0 },
  },
  {
    name: "the agent is told of a heap while it listens",
    good: trace({
      moments: [at(1_000, two)],
      acts: [act({ t: 5_000, kind: "drag", what: "heap" })],
      calls: [call("listen", {}, 3_000, { they_rearranged: ["Server", "Storage", "Cache"] })].map((c) => ({ ...c, end: 8_000 })),
    }),
    bad: trace({ moments: [at(1_000, two)], acts: [act({ t: 5_000, kind: "drag", what: "heap" })], calls: [call("listen", {}, 3_000, {})] }),
    limits: { heap_told_s: 8 },
  },
  {
    name: "the same heap told twice",
    good: trace({
      moments: [at(1_000, two)],
      acts: [act({ t: 5_000, kind: "drag", what: "heap" })],
      calls: [call("listen", {}, 3_000, { they_rearranged: ["Server", "Storage", "Cache"] })].map((c) => ({ ...c, end: 8_000 })),
    }),
    bad: trace({
      moments: [at(1_000, two)],
      acts: [act({ t: 5_000, kind: "drag", what: "heap" })],
      calls: [
        { ...call("listen", {}, 3_000, { they_rearranged: ["Server", "Storage", "Cache"] }), end: 8_000 },
        { ...call("listen", {}, 8_100, { they_rearranged: ["Server", "Storage", "Cache"] }), end: 9_000 },
      ],
    }),
    limits: { heap_told_again: 0 },
  },
  {
    name: "a cut-off that made it worse",
    good: trace({ moments: [at(1_000, two), at(11_000, two)], stops: [{ t: 10_000, sentence: 3 }] }),
    bad: trace({
      moments: [at(1_000, two), at(11_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 100, 100)])],
      stops: [{ t: 10_000, sentence: 3 }],
    }),
    limits: { cut_worse: 0 },
  },
  {
    name: "a thing that vanished at a cut-off",
    good: trace({ moments: [at(1_000, two), at(11_000, two)], stops: [{ t: 10_000, sentence: 3 }] }),
    bad: trace({ moments: [at(1_000, two), at(11_000, box("a", "Server", 100, 100))], stops: [{ t: 10_000, sentence: 3 }] }),
    limits: { cut_worse: 0 },
  },
  {
    name: "the agent never notices a heap",
    good: trace({
      moments: [at(1_000, two)],
      acts: [act({ t: 5_000, kind: "drag", what: "heap" })],
      calls: [call("say", { text: "I see you moved those, shall I tidy them?" }, 8_000)],
    }),
    bad: trace({
      moments: [at(1_000, two)],
      acts: [act({ t: 5_000, kind: "drag", what: "heap" })],
      calls: [call("say", { text: "Now a cache.", draw: [{ kind: "box", label: "Cache" }] }, 8_000)],
    }),
    limits: { notice_s: 10 },
  },
  {
    name: "lines lost when a list is dragged",
    good: trace({
      moments: [at(1_000, [words("l", "Needs\n• fast\n• cheap", 0, 0)]), at(9_000, [words("l", "Needs\n• fast\n• cheap", 300, 0)])],
      acts: [act({ t: 5_000, kind: "drag", what: "list" })],
    }),
    bad: trace({
      moments: [at(1_000, [words("l", "Needs\n• fast\n• cheap", 0, 0)]), at(9_000, [words("l", "Needs\n• fast", 300, 0)])],
      acts: [act({ t: 5_000, kind: "drag", what: "list" })],
    }),
    limits: { lost: 0 },
  },
  {
    name: "an edit refused after a drag",
    good: trace({
      moments: [at(1_000, two)],
      acts: [act({ t: 5_000, kind: "drag", what: "list" })],
      calls: [call("say", { draw: [{ kind: "strike", target: "Needs", text: "cheap" }] }, 8_000, { notes: [] })],
    }),
    bad: trace({
      moments: [at(1_000, two)],
      acts: [act({ t: 5_000, kind: "drag", what: "list" })],
      calls: [
        call("say", { draw: [{ kind: "strike", target: "Needs", text: "cheap" }] }, 8_000, {
          notes: ["strike was not done: it is theirs now"],
        }),
      ],
    }),
    limits: { edit_refused: 0 },
  },
  {
    name: "a second diagram when asked to use the existing one",
    expect: { ...NOTHING, reuse: true, plans: ["flow"] },
    good: trace({ moments: [at(1_000, two)], calls: [call("plan", { name: "Flow", text: "x" }, 100)] }),
    bad: trace({
      moments: [at(1_000, two)],
      calls: [call("plan", { name: "Flow", text: "x" }, 100), call("plan", { name: "Another one", text: "y" }, 200)],
    }),
    limits: { extra_plans: 0 },
  },
  {
    name: "a separate island of things",
    expect: { ...NOTHING, reuse: true },
    good: trace({ moments: [at(1_000, [...joinedOk, ...box("c", "Cache", 100, 260)])] }),
    bad: trace({ moments: [at(1_000, [...joinedOk, ...box("c", "Cache", 100, 900)])] }),
    limits: { islands: 0 },
  },
  {
    name: "a second user when one was asked for",
    expect: { ...NOTHING, once: [/^(user|viewer)$/iu] },
    good: trace({ moments: [at(1_000, [...two, ...box("u", "User", 100, 300)])] }),
    bad: trace({ moments: [at(1_000, [...two, ...box("u", "User", 100, 300), ...box("v", "Viewer", 400, 300)])] }),
    limits: { twice: 0 },
  },
  {
    name: "a cough that stops a sentence",
    good: trace({ moments: [at(1_000, two), at(8_000, two)], acts: [act({ t: 5_000, kind: "settled", what: "x" })] }),
    bad: trace({
      moments: [at(1_000, two)],
      acts: [act({ t: 5_000, kind: "settled", what: "x" })],
      stops: [{ t: 6_000, sentence: 2 }],
    }),
    limits: { interrupted: 0 },
  },
  {
    name: "dropped things still in the look",
    expect: { ...NOTHING, gone: ["Blob storage"] },
    good: trace({ calls: [call("look", {}, 9_000, { map: "a Server\narrows: none\noff: nothing" })] }),
    bad: trace({ calls: [call("look", {}, 9_000, { map: "a Server\noff: \"Blob storage\" not there" })] }),
    limits: { stale_in_look: 0 },
  },
  {
    name: "the person asking again",
    good: trace({ acts: [act({ t: 1_000, kind: "ask", what: "add storage", wants: "Storage" })] }),
    bad: trace({
      acts: [
        act({ t: 1_000, kind: "ask", what: "add storage", wants: "Storage" }),
        act({ t: 9_000, kind: "ask", what: "where is the storage", wants: "Storage" }),
      ],
    }),
    limits: { repeats: 0 },
  },
  {
    name: "a say written before the words could be read is queued",
    good: trace({
      calls: [
        call("say", { text: "Not yet." }, 5_000, { cut_in: true, said: "Where is the queue?" }),
        call("say", { text: "What next?" }, 5_050, { cut_in: true }),
      ],
    }),
    bad: trace({
      calls: [
        call("say", { text: "Not yet." }, 5_000, { cut_in: true, said: "Where is the queue?" }),
        call("say", { text: "What next?" }, 5_050, { queued: true }),
      ],
    }),
    limits: { answered_unread: 0 },
  },
  {
    name: "a say written after the words could be read is queued",
    good: trace({
      calls: [
        call("say", { text: "Not yet." }, 5_000, { cut_in: true, said: "Where is the queue?" }),
        call("say", { text: "It is on the right." }, 6_500, { queued: true }),
      ],
    }),
    bad: trace({
      calls: [
        call("say", { text: "Not yet." }, 5_000, { cut_in: true, said: "Where is the queue?" }),
        call("say", { text: "It is on the right." }, 5_500, { queued: true }),
      ],
    }),
    limits: { answered_unread: 0 },
  },
  {
    name: "a sentence refused for a few unsure words",
    good: trace({
      calls: [call("say", { text: "Here it is." }, 5_000, { queued: true }), call("say", { text: "And more." }, 9_000, { cut_in: true, said: "Where is it?" })],
    }),
    bad: trace({ calls: [call("say", { text: "Here it is." }, 5_000, { cut_in: true, said: "Hem", unsure: true })] }),
    limits: { refused_for_scraps: 0 },
  },
  {
    name: "a slow first sound",
    good: trace({
      acts: [act({ t: 5_000, kind: "talk", what: "hello", answer: true })],
      voices: [{ spoken: 5_200, t: 6_800, text: "Hi.", sentence: 1 }],
    }),
    bad: trace({
      acts: [act({ t: 5_000, kind: "talk", what: "hello", answer: true })],
      voices: [{ spoken: 5_200, t: 19_000, text: "Hi.", sentence: 1 }],
    }),
    limits: { first_sound_worst_s: 4 },
  },
  {
    name: "nobody answers",
    good: trace({
      acts: [act({ t: 5_000, kind: "talk", what: "hello", answer: true })],
      voices: [{ spoken: 5_200, t: 6_800, text: "Hi.", sentence: 1 }],
    }),
    bad: trace({ acts: [act({ t: 5_000, kind: "talk", what: "hello", answer: true })] }),
    limits: { first_sound_worst_s: 4 },
  },
  {
    name: "a nod that disturbs a finished drawing",
    good: trace({ moments: [at(1_000, two)], acts: [act({ t: 5_000, kind: "settled", what: "done" })] }),
    bad: trace({
      moments: [at(1_000, two), at(7_000, box("a", "Server", 100, 100))],
      acts: [act({ t: 5_000, kind: "settled", what: "done" })],
      stops: [{ t: 6_500, sentence: 2 }],
    }),
    limits: { disturbed: 0 },
  },
  {
    name: "arrows side by side",
    good: trace({
      moments: [at(1_000, [...two, arrow("x", [260, 130], [400, 130]), arrow("y", [260, 162], [400, 162])])],
    }),
    bad: trace({
      moments: [at(1_000, [...two, arrow("x", [260, 130], [400, 130]), arrow("y", [260, 146], [400, 146])])],
    }),
    limits: { close_pairs: 0, close_px: 0 },
  },
  {
    name: "an arrow along a thing it does not join",
    good: trace({
      moments: [at(1_000, [...two, ...box("c", "Cache", 260, 260, 100, 60), arrow("x", [260, 140], [400, 140])])],
    }),
    bad: trace({
      moments: [at(1_000, [...two, ...box("c", "Cache", 280, 160, 100, 60), arrow("x", [260, 140], [400, 140])])],
    }),
    limits: { arrows_along: 0 },
  },
  {
    name: "an arrow through an area it has no part in",
    good: trace({
      moments: [
        at(1_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 700, 100), ...box("area", "Other", 300, 300, 200, 100), arrow("x", [260, 140], [700, 140])]),
      ],
    }),
    bad: trace({
      moments: [
        at(1_000, [...box("a", "Server", 100, 100), ...box("b", "Storage", 700, 100), ...box("area", "Other", 300, 60, 200, 160), ...box("in", "Inside", 340, 120, 100, 40), arrow("x", [260, 140], [700, 140])]),
      ],
    }),
    limits: { through_areas: 0 },
  },
  {
    name: "words near another arrow",
    good: trace({
      moments: [at(1_000, [...two, arrow("x", [260, 130], [400, 130]), label("lx", "x", "stores", 290, 112), arrow("y", [260, 175], [400, 175])])],
    }),
    bad: trace({
      moments: [at(1_000, [...two, arrow("x", [260, 130], [400, 130]), label("lx", "x", "stores", 290, 112), arrow("y", [260, 138], [400, 138])])],
    }),
    limits: { words_near_lines: 0 },
  },
  {
    name: "go ahead before speech is ready",
    good: trace({ joined: 1_000, ready: 4_000, calls: [call("listen", {}, 2_000)], statuses: [shown(1_100, "getting_ready"), shown(4_100, "go_ahead")] }),
    bad: trace({ joined: 1_000, ready: 4_000, calls: [call("listen", {}, 2_000)], statuses: [shown(1_100, "getting_ready"), shown(3_000, "go_ahead")] }),
    limits: { go_ahead_early: 0 },
  },
  {
    name: "go ahead before the agent is there",
    good: trace({ joined: 1_000, ready: 1_000, calls: [call("listen", {}, 5_000)], statuses: [shown(1_100, "getting_ready"), shown(5_100, "go_ahead")] }),
    bad: trace({ joined: 1_000, ready: 1_000, calls: [call("listen", {}, 5_000)], statuses: [shown(1_100, "getting_ready"), shown(2_000, "go_ahead")] }),
    limits: { go_ahead_early: 0 },
  },
  {
    name: "a stretch with no status",
    good: trace({ joined: 1_000, ready: 1_000, calls: [call("listen", {}, 1_500)], statuses: [shown(1_100, "getting_ready"), shown(1_600, "go_ahead")], end: 9_000 }),
    bad: trace({ joined: 1_000, ready: 1_000, calls: [call("listen", {}, 1_500)], statuses: [shown(5_000, "go_ahead")], end: 9_000 }),
    limits: { status_gap_s: 2 },
  },
  {
    name: "still getting ready when everything is there",
    good: trace({ joined: 1_000, ready: 4_000, calls: [call("listen", {}, 2_000)], statuses: [shown(1_100, "getting_ready"), shown(4_100, "go_ahead")], end: 9_000 }),
    bad: trace({ joined: 1_000, ready: 4_000, calls: [call("listen", {}, 2_000)], statuses: [shown(1_100, "getting_ready"), shown(9_000, "go_ahead")], end: 9_500 }),
    limits: { status_gap_s: 2 },
  },
  {
    name: "a status that flickers",
    good: trace({ statuses: [shown(1_000, "go_ahead"), shown(1_500, "working"), shown(1_700, "hearing"), shown(1_800, "working"), shown(2_400, "talking")] }),
    bad: trace({ statuses: [shown(1_000, "go_ahead"), shown(1_200, "working"), shown(2_400, "talking")] }),
    limits: { status_flicker: 0 },
  },
  {
    name: "sound with no words that nobody says",
    good: trace({ joined: 1_000, statuses: [shown(1_100, "getting_ready"), shown(4_600, "cant_hear", "silent")] }),
    bad: trace({ joined: 1_000, statuses: [shown(1_100, "getting_ready"), shown(9_000, "cant_hear", "silent")] }),
    limits: { silence_said_s: 6 },
  },
  {
    name: "sound with no words that is never said",
    good: trace({ joined: 1_000, statuses: [shown(4_600, "cant_hear", "silent")] }),
    bad: trace({ joined: 1_000, statuses: [shown(4_600, "go_ahead")] }),
    limits: { silence_said_s: 6 },
  },
  {
    name: "the agent is told of sound nobody hears once",
    good: trace({ calls: [call("listen", {}, 1_000, { note: "The person's microphone sends sound, but speech hears no words in it." }), call("listen", {}, 9_000, {})] }),
    bad: trace({ calls: [call("listen", {}, 1_000, { note: "a" }), call("listen", {}, 9_000, {})] }),
    limits: { silence_told: 0 },
  },
  {
    name: "the agent is told twice",
    good: trace({ calls: [call("listen", {}, 1_000, { note: "The person's microphone sends sound, but speech hears no words in it." })] }),
    bad: trace({
      calls: [
        call("listen", {}, 1_000, { note: "The person's microphone sends sound, but speech hears no words in it." }),
        call("say", {}, 9_000, { note: "The person's microphone sends sound, but speech hears no words in it." }),
      ],
    }),
    limits: { silence_told: 0 },
  },
];

for (const c of cases) {
  void test(`${c.name}: good passes, bad fails`, () => {
    const expect = c.expect ?? NOTHING;
    assert.equal(passes(judge(score(c.good, expect), c.limits)), true, JSON.stringify(judge(score(c.good, expect), c.limits)));
    assert.equal(passes(judge(score(c.bad, expect), c.limits)), false, "the bad case got through");
  });
}

void test("a score that could not be measured fails where a limit is set", () => {
  const verdicts = judge(score(trace({}), NOTHING), { latency_worst_s: 10 });
  assert.equal(passes(verdicts), false);
  assert.equal(verdicts[0]?.value, undefined);
});

void test("a thing that is not there yet counts as never, not as zero", () => {
  const scores = score(cases.find((c) => c.name === "how long a thing takes to appear")?.bad ?? trace({}), NOTHING);
  assert.equal(value(scores, "latency_worst_s"), 65);
  const never = score(trace({ acts: [act({ t: 5_000, kind: "ask", what: "x", wants: "Storage" })], moments: [at(1_000, box("a", "Server", 0, 0))] }), NOTHING);
  assert.equal(value(never, "latency_worst_s"), Number.POSITIVE_INFINITY);
});

/** A score that always passes: every number is zero. */
const alwaysZero = (): Scores => new Proxy({}, { get: () => ({ value: 0, worst: "none" }) });

void test("a scorer that always passes is caught by the bad cases", () => {
  for (const c of cases) {
    const stub = passes(judge(alwaysZero(), c.limits));
    const real = passes(judge(score(c.bad, c.expect ?? NOTHING), c.limits));
    assert.equal(stub, true, `${c.name}: the stub should pass everything`);
    assert.equal(real, false, `${c.name}: the real score let a bad case through`);
  }
});

void test("a thing's shape counts as its name, whatever words are on it", () => {
  for (const [kind, name] of [
    ["database", "Database"],
    ["storage", "Storage"],
    ["queue", "Queue"],
    ["cache", "Cache"],
  ] as const) {
    const board = form("s1", kind, "Photo details", 100, 100);
    assert.equal(present(board, name), true, `${kind} is a ${name}`);
    assert.equal(present(board, `Blob|Postgres|${name}|SQL`), true, `${kind} among others`);
    // It is not every other kind of thing.
    for (const other of ["database", "storage", "queue", "cache"].filter((k) => k !== kind)) {
      assert.equal(present(board, other), false, `${kind} is no ${other}`);
    }
  }
  assert.equal(present(box("a", "Photo details", 100, 100), "Database"), false, "a plain box is only its words");
  assert.equal(present(box("a", "Postgres", 100, 100), "Postgres"), true);
});

/** A list asked for, and a look at some time. */
const listAndLook = (lookAt: number): Trace =>
  trace({
    acts: [act({ t: 1_000, kind: "drag", what: "dragged the list" })],
    calls: [
      call("say", { text: "More.", draw: [{ kind: "add", target: "Needs", text: "scalable" }] }, 5_000, { queued: true }),
      call("look", {}, lookAt, { map: "Needs: fast, scalable" }),
    ],
  });

void test("lines asked for after the last look can't be judged, and it says so", () => {
  const scores = score(listAndLook(2_000), NOTHING);
  assert.equal(value(scores, "look_missing_lines"), undefined);
  assert.match(scores["look_missing_lines"]?.worst ?? "", /no look after the list changed/u);
  // A replay still fails for it, as for every score that could not be measured; a live call does not.
  const limits = { look_missing_lines: 0 };
  assert.equal(passes(judge(scores, limits)), false);
  assert.equal(passes(judge(scores, limits, new Set(["look_missing_lines"]))), true);
});

void test("lines asked for before the last look are judged against it", () => {
  assert.equal(value(score(listAndLook(9_000), NOTHING), "look_missing_lines"), 0);
  const missing = trace({
    acts: [act({ t: 1_000, kind: "drag", what: "dragged the list" })],
    calls: [
      call("say", { text: "More.", draw: [{ kind: "add", target: "Needs", text: "scalable" }] }, 5_000, { queued: true }),
      call("look", {}, 9_000, { map: "Needs: fast" }),
    ],
  });
  assert.equal(value(score(missing, NOTHING), "look_missing_lines"), 1);
  // Not even a live call may leave a missing line unnoticed.
  assert.equal(passes(judge(score(missing, NOTHING), { look_missing_lines: 0 }, new Set(["look_missing_lines"]))), false);
});
