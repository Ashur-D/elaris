const hour = 60 * 60_000;
const signIn = `On the computer I run on, sign in with the account meant for me:
\`CODEX_HOME=${process.env.ARIS_CODEX_HOME || "~/.codex-aris"} codex login\``;
const reasons = {
  login: `I’ve lost my ChatGPT sign-in, so I can’t answer anyone. ${signIn}`,
  limit: "I’ve used up my Codex limit, so I can’t answer anyone until it resets.",
  errors: `Codex keeps failing, so I can’t answer anyone. If it doesn’t recover, I may be signed out. ${signIn}`,
};

// Notices when Codex stops working, tells the staff once, and works out when it's back.
export function health(alert, now = Date.now) {
  let failures = 0;
  let missedChecks = 0;
  let down;
  let alerted = -Infinity;

  function stop(reason) {
    if (down) return;
    // The message that revealed it was sent a little earlier.
    down = { reason, since: now() - 60_000, told: now() - alerted > hour };
    if (!down.told) return;
    alerted = now();
    alert(`⚠️ ${reasons[reason]}\nI check every two minutes and start again by myself.`, true);
  }

  return {
    down: () => !!down,
    answered() { failures = 0; },
    failed({ message }) {
      failures++;
      if (message.includes("unauthorized")) stop("login");
      else if (message.includes("usageLimitExceeded")) stop("limit");
      else if (failures >= 3) stop("errors");
    },
    // Reading the limits needs a working sign-in but doesn't use any of them.
    unchecked() {
      if (++missedChecks >= 3) stop("errors");
    },
    // Returns when the trouble started, once it's over.
    checked(percent) {
      missedChecks = 0;
      if (!down || (down.reason === "limit" && percent >= 100)) return undefined;
      const { since, told } = down;
      down = undefined;
      failures = 0;
      if (told) alert("✅ I’m answering again.");
      return since;
    },
  };
}
