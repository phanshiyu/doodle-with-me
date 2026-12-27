# Only listening to you

The television says real words, so the noise rules let it through. This makes the app recognise who is on the call and ignore everybody else. It's built after the noise rules in [the second build](slice-2.md).

## How it works

1. You join and say something. After about 3 seconds of clear speech the app knows what your voice is like.
2. From then on it compares every stretch of speech with yours. Somebody else's is dropped: it doesn't stop your agent, and your agent never hears about it.
3. It keeps learning from speech it is sure is yours, so it copes when you move or change microphones.
4. Your agent's own voice is known too, so when it leaks from the speakers into the microphone it is dropped the same way.

A small model does this on your computer. It's a fourth swappable part, called `who`, next to `ears`, `words` and `voice`.

## When it isn't sure

- Under about a second there is too little to tell. A short word that could be yours is kept. Losing your "no" is worse than hearing somebody else's.
- The voice drops at any speech, as always, because that has to be instant. Only stopping and handing over wait for the check, and the check may add 0.1 s at most.
- If it learned the wrong voice, "Listen to me" in the call bar starts over with whoever speaks next.
- "Let others talk" in the call bar turns it off, for when a friend joins in.

## What it can't do

If somebody talks at the same time as you, their words can still get mixed into yours. It tells people apart, it doesn't separate them.

## Your voice stays yours

What it learns is kept in memory and forgotten when the call ends. It's never saved, sent or shown to your agent.

## Proof

Count on clips with two people, a television and the agent's own voice, before and after: strangers let through, and the person's own words lost, by length. Your own words lost must stay under 1 in 100 for anything longer than a second.
