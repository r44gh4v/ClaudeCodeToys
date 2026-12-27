import { describe, expect, it } from "vitest";
import { ASSESS_LIMIT, assessInBatches } from "./assess";

describe("assessing hook commands", () => {
  it("asks about every text, however many there are", async () => {
    const texts = Array.from({ length: ASSESS_LIMIT * 2 + 1 }, (_, index) => `echo ${index}`);
    const sizes: number[] = [];
    const answers = await assessInBatches(texts, async (batch) => {
      sizes.push(batch.length);
      return batch;
    });
    expect(sizes).toEqual([ASSESS_LIMIT, ASSESS_LIMIT, 1]);
    expect(answers).toEqual(texts);
  });
});
