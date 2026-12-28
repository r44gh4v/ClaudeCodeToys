// A trial: a test with its own time limit. The limit on the command line covers
// a whole file, so it cannot say which trial hangs.
import { test } from "node:test";

export const trial = (name, options, run) => test(name, { timeout: 180_000, ...(run ? options : {}) }, run ?? options);
