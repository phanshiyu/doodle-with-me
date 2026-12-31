// What ELK's file finds around it: it was made for a browser's worker, and `jsc` has no timers.
const later = [];
const setTimeout = (run) => later.push(run);
const clearTimeout = () => undefined;
const world = Object.assign(Object.create(globalThis), {
  setTimeout, clearTimeout, Map, Set, Math, Date, Array, Object, Error, JSON,
});
const module = { exports: {} };
(function (module, exports, self, window, global) {
