import assert from "node:assert/strict";
import { blocks, MIN_TILE_AREA } from "../src/lib/utils/treemap.js";

const folder = {
  n: "f",
  s: 1000,
  f: 5,
  d: true,
  o: 10,
  oc: 7,
  c: [
    { n: "big", s: 700, f: 1 },
    { n: "mid", s: 200, f: 1, d: true },
    { n: "small", s: 60, f: 1 },
    { n: "tiny", s: 30, f: 1 },
  ],
};
// 100 x 100 px: tiny = 3 % = 300 px² < 600, small = 6 % = 600 px².
let b = blocks(folder, { area: 10_000 });
assert.deepEqual(
  b.filter((x) => x.node).map((x) => x.node.n),
  ["big", "mid", "small"],
);
let rest = b.at(-1);
assert.equal(rest.node, null);
assert.equal(rest.size, 40, "folded bytes + merged items");
assert.equal(rest.count, 8, "scan-folded count + merged items");
assert.deepEqual(
  rest.merged.map((m) => m.n),
  ["tiny"],
);
// A smaller map merges more: 50 x 50 px (mid = 500 px²).
b = blocks(folder, { area: 2_500 });
assert.deepEqual(
  b.at(-1).merged.map((m) => m.n),
  ["mid", "small", "tiny"],
);
assert.equal(MIN_TILE_AREA, 600);
assert.equal(
  b.reduce((s, x) => s + x.size, 0),
  1000,
  "blocks cover the folder",
);
console.log("PASS: treemap merges by pixel area; other block keeps its items");

{
  const { squarify } = await import("../src/lib/utils/treemap.js");
  const rect = { x: 0, y: 0, w: 400, h: 300 };
  const items = [
    { node: null, size: 600 },
    ...[200, 120, 80, 50, 30].map((size, i) => ({
      node: { n: `k${i}` },
      size,
    })),
  ];
  for (const r of [rect, { x: 0, y: 0, w: 300, h: 400 }]) {
    const out = squarify(items, (b) => b.size, r, { last: (b) => !b.node });
    const other = out.at(-1);
    assert.equal(other.item.node, null, "other is laid out last");
    const close = (a, b) => Math.abs(a - b) < 1e-6;
    assert.ok(
      close(other.x + other.w, r.w) && close(other.y + other.h, r.h),
      "other touches the bottom-right corner",
    );
    const total = items.reduce((s, b) => s + b.size, 0);
    for (const t of out)
      assert.ok(
        close(t.w * t.h, (t.item.size / total) * r.w * r.h),
        "areas stay proportional",
      );
  }
  const plain = squarify(items, (b) => b.size, rect);
  assert.equal(
    plain[0].item.node,
    null,
    "without the option the largest still goes first",
  );
  console.log(
    "PASS: the other block goes last, to the bottom-right, areas kept",
  );
}

{
  // Extreme long tail: two dominant folders plus 28 needle-thin leftovers.
  const { readableLayout } = await import("../src/lib/utils/treemap.js");
  const sizes = [
    520, 300, 90, 24, 18, 12, 9, 6, 4, 3, 2, 1.5, 1, 1, 0.8, 0.6, 0.5, 0.4, 0.3,
    0.25, 0.2, 0.15, 0.12, 0.1, 0.08, 0.06, 0.05, 0.04, 0.03, 0.02,
  ];
  const kids = sizes.map((s, i) => ({ n: `k${i}`, s, f: 1 }));
  const total = kids.reduce((sum, k) => sum + k.s, 0);
  const folder = {
    n: "root",
    s: total,
    f: kids.length,
    d: true,
    o: 0,
    oc: 0,
    c: kids,
  };
  const rect = { x: 0, y: 0, w: 866, h: 503 };
  const laid = readableLayout(folder, rect, {
    minW: 84,
    minH: 58,
    maxAspect: 5.5,
    maxItems: 18,
    keep: 2,
  });
  const drawn = laid.filter((r) => r.item.node);
  const topTwo = new Set(["k0", "k1"]);
  for (const r of drawn) {
    const aspect = Math.max(r.w, r.h) / Math.min(Math.max(r.w, 0.001), r.h);
    assert.ok(
      (r.w >= 84 && r.h >= 58 && aspect <= 5.5) || topTwo.has(r.item.node.n),
      `${r.item.node.n} is a readable card (${r.w}x${r.h}, aspect ${aspect.toFixed(2)})`,
    );
  }
  assert.ok(
    Math.abs(laid.reduce((s, r) => s + r.item.size, 0) - total) < 1e-6,
    "folded bytes stay in the map",
  );
  const restBlock = laid.find((r) => !r.item.node);
  assert.ok(restBlock, "the folded tail lands in the other block");
  assert.ok(
    Math.abs(
      restBlock.item.size + drawn.reduce((s, r) => s + r.item.size, 0) - total,
    ) < 1e-6,
  );
  assert.ok(
    restBlock.item.merged.some((m) => m.n === "k29"),
    "the tiniest folder is reachable through the other block",
  );
  // Tiny container: never fold the two largest; everything else goes to other.
  const tiny = readableLayout(
    folder,
    { x: 0, y: 0, w: 140, h: 100 },
    {
      minW: 84,
      minH: 58,
      maxAspect: 5.5,
      maxItems: 18,
      keep: 2,
    },
  );
  const tinyDrawn = tiny
    .filter((r) => r.item.node)
    .map((r) => r.item.node.n)
    .sort();
  assert.deepEqual(
    tinyDrawn,
    ["k0", "k1"],
    "a 140x100 map keeps only the two largest",
  );
  assert.ok(
    Math.abs(tiny.reduce((s, r) => s + r.item.size, 0) - total) < 1e-6,
    "tiny map keeps every byte",
  );
  console.log(
    "PASS: readableLayout folds needles into other, keeps the top two",
  );
}
