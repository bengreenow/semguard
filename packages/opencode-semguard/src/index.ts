// opencode-semguard: when a prompt comes in, records the project's semguard violations; when the
// session is about to go idle, checks again and has the agent fix the violations its turn
// introduced, at most three times a turn. `semguard hook opencode` does the work; this plugin
// tells opencode what it answered.

import { Plugin } from "@opencode/plugin";

import { Turns } from "./hook.ts";

// The binary; SEMGUARD_BIN points at a build that isn't on PATH.
const bin = process.env.SEMGUARD_BIN ?? "semguard";

export default Plugin.define({
  id: "semguard",
  async setup(ctx) {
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
          // Admitted here, the message runs in this execution instead of the session going
          // idle; `semguard hook` bounds how many times.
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
