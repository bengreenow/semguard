// opencode-semguard: when a prompt comes in, records the project's semguard violations; when the
// session is about to go idle, checks once and has the agent fix the violations its turn
// introduced. `semguard hook opencode` does the work; this plugin
// tells opencode what it answered.

import { Plugin } from "@opencode/plugin";

import { supportsReview, Turns } from "./hook.ts";

// The binary; SEMGUARD_BIN points at a build that isn't on PATH.
const bin = process.env.SEMGUARD_BIN ?? "semguard";

export default Plugin.define({
  id: "semguard",
  async setup(ctx) {
    // Older hosts accept a prompt hook but never emit experimental.idle. Don't
    // put a checker on every prompt when we can't deliver its result.
    if (!supportsReview(ctx.app?.version)) {
      console.warn("semguard: automatic review requires OpenCode 2.3 or later; leaving turns unchecked");
      return;
    }
    const cwd = ctx.location.directory;
    const turns = new Turns();
    // A failed hook fails the session's execution, and semguard missing or broken isn't a
    // reason to stop the agent: it's logged, and the turn goes on unchecked.
    const failed = (err: unknown) => console.error(`semguard: ${(err as Error).message}`);

    await ctx.session.hook("prompt", async (event) => {
      try {
        const answer = await turns.run(bin, "UserPromptSubmit", event.sessionID, cwd);
        if (answer.kind === "tell") console.warn(answer.message);
      } catch (err) {
        failed(err);
      }
    });

    await ctx.session.hook("experimental.idle", async (event) => {
      // Work the session started is still running: the hook runs again when it ends.
      if (event.background.some((work) => work.sessionID === event.sessionID)) return;
      try {
        const answer = await turns.run(bin, "Stop", event.sessionID, cwd);
        if (answer.kind === "continue") {
          // Admitted here, the corrective message runs in this execution before it goes idle.
          await ctx.session.synthetic({ sessionID: event.sessionID, text: answer.reason });
        } else if (answer.kind === "tell") {
          console.warn(answer.message);
        }
      } catch (err) {
        failed(err);
      }
    });
  },
});
