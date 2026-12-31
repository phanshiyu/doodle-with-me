
})(module, module.exports, undefined, world, world);
// The question is JSON in the first argument, the answer JSON on one line. See `domain/arrange.rs`.
const asked = JSON.parse(arguments[0]);
const ROOM = 60;
const APART = 32;

const way = (across) => (across ? (asked.backwards ? "LEFT" : "RIGHT") : asked.backwards ? "UP" : "DOWN");
const across = (area) => (area === null ? asked.across : (asked.areas[area].across ?? asked.across));
const options = (own) => ({
  "elk.algorithm": "layered",
  "elk.direction": way(own),
  "elk.edgeRouting": "ORTHOGONAL",
  "elk.hierarchyHandling": "INCLUDE_CHILDREN",
  "elk.layered.nodePlacement.strategy": "NETWORK_SIMPLEX",
  "elk.layered.thoroughness": "20",
  "elk.randomSeed": "1",
  "elk.spacing.nodeNode": String(ROOM),
  "elk.layered.spacing.nodeNodeBetweenLayers": String(ROOM),
  "elk.spacing.edgeEdge": String(APART),
  "elk.layered.spacing.edgeEdgeBetweenLayers": String(APART),
  "elk.spacing.edgeNode": String(asked.clear),
  "elk.layered.spacing.edgeNodeBetweenLayers": String(asked.clear),
  "elk.spacing.edgeLabel": "8",
  "elk.padding": `[top=${asked.heading},left=${asked.padding},bottom=${asked.padding},right=${asked.padding}]`,
  "elk.json.edgeCoords": "ROOT",
});

// A side is long enough for its arrows to stand apart.
const leaving = new Map();
const arriving = new Map();
for (const { from, to } of asked.links) {
  if (from === to) continue;
  leaving.set(from, (leaving.get(from) ?? 0) + 1);
  arriving.set(to, (arriving.get(to) ?? 0) + 1);
}
const part = ({ width, height, area, still }, i) => {
  const id = `p${i}`;
  if (still) return { id, width, height };
  const need = (Math.max(leaving.get(id) ?? 0, arriving.get(id) ?? 0) + 1) * APART;
  const flat = across(area);
  return { id, width: flat ? width : Math.max(width, need), height: flat ? Math.max(height, need) : height };
};
const inside = (holder) => [
  ...asked.parts.flatMap((one, i) => (one.area === holder ? [part(one, i)] : [])),
  ...asked.areas.flatMap((one, i) =>
    one.parent === holder
      ? [{
          id: `a${i}`,
          children: inside(i),
          layoutOptions: {
            ...options(across(i)),
            "elk.nodeSize.constraints": "MINIMUM_SIZE",
            "elk.nodeSize.minimum": `(${one.title + 2 * asked.padding},${asked.heading + 40})`,
          },
        }]
      : []),
];
const graph = {
  id: "all",
  layoutOptions: options(asked.across),
  children: inside(null),
  edges: asked.links.flatMap(({ from, to, words }, i) =>
    from === to
      ? []
      : [{
          id: `l${i}`,
          sources: [from],
          targets: [to],
          labels: words[0] > 0
            ? [{ text: "words", width: words[0], height: words[1], layoutOptions: { "elk.edgeLabels.placement": "CENTER", "elk.edgeLabels.inline": "true" } }]
            : [],
        }]),
};

const Elk = module.exports.Worker ?? module.exports.default ?? module.exports;
const elk = new Elk("");
let said;
elk.onmessage = (message) => { said = message.data; };
const send = (message) => {
  elk.postMessage(message);
  while (later.length > 0) later.shift()();
};
send({ id: 0, cmd: "register", algorithms: ["layered"] });
send({ id: 1, cmd: "layout", graph, layoutOptions: {}, options: {} });

if (said?.data?.children === undefined) {
  print("null");
} else {
  const at = new Map();
  const read = (node, x, y) => {
    for (const child of node.children ?? []) {
      const [left, top] = [x + child.x, y + child.y];
      at.set(child.id, [left, top, child.width, child.height]);
      read(child, left, top);
    }
  };
  read(said.data, 0, 0);
  const ways = asked.links.map(() => []);
  const words = asked.links.map(() => null);
  for (const { id, sections, labels } of said.data.edges) {
    const i = Number(id.slice(1));
    ways[i] = (sections ?? []).flatMap(({ startPoint, bendPoints, endPoint }) =>
      [startPoint, ...(bendPoints ?? []), endPoint].map(({ x, y }) => [x, y]));
    const [label] = labels ?? [];
    if (label) words[i] = [label.x + label.width / 2, label.y + label.height / 2];
  }
  print(JSON.stringify({
    parts: asked.parts.map((_, i) => at.get(`p${i}`)),
    areas: asked.areas.map((_, i) => at.get(`a${i}`)),
    ways,
    words,
  }));
}
