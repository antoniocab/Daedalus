import test from "node:test";
import assert from "node:assert/strict";
import { goalFiles } from "../src/goalFiles.ts";

test("goal scope retains explicit test and creation permissions", () => {
  assert.deepEqual(
    goalFiles(" src/a.ts\r\n+src/b.ts\ntest:tests/ui.test.ts\n src/a.ts "),
    ["src/a.ts", "+src/b.ts", "test:tests/ui.test.ts"],
  );
  assert.deepEqual(goalFiles("  \n"), []);
});
