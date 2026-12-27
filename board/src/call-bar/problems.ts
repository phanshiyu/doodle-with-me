import type { State } from "../store/store";

/** What's wrong with the microphone and what to do. `again` is the button that retries. */
export function problem(microphone: State["microphone"], again: string): string | undefined {
  switch (microphone) {
    case "refused":
      return `No microphone, no call. Click the icon at the left of the address bar, allow the microphone, then press ${again} again.`;
    case "missing":
      return `Your computer isn't offering a microphone. Plug one in, or pick one in the system's sound settings, then press ${again} again.`;
    case "failed":
      return `The microphone didn't start. Another app may be holding it. Close that one, then press ${again} again.`;
    case "lost":
      return `Your microphone wandered off. Plug it back in, then press ${again}.`;
    case "off":
    case "asking":
    case "on":
      return undefined;
  }
}
