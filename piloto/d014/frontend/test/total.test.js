import test from "node:test";
import assert from "node:assert/strict";
import { etiqueta } from "../src/total.js";

test("vacío", () => assert.equal(etiqueta({total: 0}), "0.00 €"));
test("céntimos", () => assert.equal(etiqueta({total: 125}), "1.25 €"));
