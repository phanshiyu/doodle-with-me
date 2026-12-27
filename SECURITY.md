# Security

## Found a hole?

Please [report it privately](https://github.com/phanshiyu/doodle-with-me/security/advisories/new), not in a public issue. We'll answer within a week. This is a small project and there's no reward, but you'll be thanked by name if you like.

## What we protect

The page can hear your microphone and see your board, so we care most about what gets into it and what can get out.

- **Out.** The page can't load anything from elsewhere or send anything elsewhere. The browser enforces it, so even a bad package inside the page couldn't pass on what it hears by any ordinary request.
- **In.** Every package has one exact version and a fingerprint. Nothing younger than 7 days gets in, unless it closes a known hole. No package may run a script while it's installed. Each one comes from the official registry or not at all.
- **Known holes.** We check every package for them on every change and every morning. A fix is proposed the day it's known.
- **Building.** Every tool our builds use is fixed to one exact version, and builds have no access to secrets.
- **Speech models** come from fixed addresses, and each file is checked before it's used.

The same rules are checked by `scripts/check-npm-rules.mjs`, `scripts/check-cargo-rules.py` and `cargo deny check`, so you can run them yourself.
