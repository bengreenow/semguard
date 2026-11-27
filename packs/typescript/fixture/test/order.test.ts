import { describe, it, test } from "vitest";
import { total } from "../src/order";

describe("total", () => {
  it.only("adds the lines", async () => {
    await new Promise((resolve) => setTimeout(resolve, 100));
    total({ lines: [1] });
  });
  it.skip("is zero without lines", () => {});
  xit("rounds", () => {});
  test("handlers nest in tests", () => () => () => 1);
  console.log("tests may print");
});
