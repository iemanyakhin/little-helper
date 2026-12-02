// Hash routes from the new UI shell (spec: design-system, Desktop app serves the new UI). Run: `node --test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { parseHash } from "../../public/legacy/route.js";

test("open_a_thread_from_quick_ask", () => {
  assert.deepEqual(parseHash("#thread=th%201"), { kind: "thread", id: "th 1" });
  assert.equal(parseHash("#thread="), null);
});

test("legacy_screens_by_hash", () => {
  assert.deepEqual(parseHash("#memory"), { kind: "memory" });
  assert.deepEqual(parseHash("#new-thread"), { kind: "new-thread" });
  assert.deepEqual(parseHash("#choose-model"), { kind: "choose-model" });
  assert.equal(parseHash(""), null);
  assert.equal(parseHash("#unknown"), null);
});
