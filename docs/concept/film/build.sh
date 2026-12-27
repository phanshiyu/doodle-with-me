#!/bin/sh
# Bundles the film into dist/. It has no packages of its own: it uses the board's, so there's one list to keep safe.
# Run `npm ci` in board/ first.
set -eu
cd "$(dirname "$0")"
[ -e node_modules ] || ln -s ../../../board/node_modules node_modules
node_modules/.bin/vite build . --outDir dist --logLevel warn
