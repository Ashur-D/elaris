import { readFileSync, writeFileSync } from "node:fs";

// Remembers who filed an issue through Aris, then tells them when it closes and when the fix is released.
export function reports(github, notify, file) {
  let watched = [];
  try {
    watched = JSON.parse(readFileSync(file, "utf8"));
  } catch {}
  const save = () => { if (file) writeFileSync(file, JSON.stringify(watched), { mode: 0o600 }); };

  function add(report) {
    watched.push(report);
    save();
  }

  async function tell(report, text) {
    try {
      await notify(report, text);
      return true;
    } catch (error) {
      console.warn(`Couldn't tell a member about #${report.number}. ${error.message}`);
      // Discord's own refusals, like closed DMs, won't change. Anything else is retried next time.
      return typeof error.code === "number";
    }
  }

  async function check() {
    const drop = report => { watched = watched.filter(other => other !== report); };
    for (const report of [...watched]) {
      const item = github.get(report.number);
      if (!item) continue;
      if (item.state === "open") {
        delete report.closed;
      } else if (!report.closed) {
        const reason = { not_planned: "closed as not planned", duplicate: "closed as a duplicate" }[item.state_reason];
        const text = reason ? `#${report.number}, which you reported, was ${reason}.` :
          `Good news: #${report.number}, which you reported, is done! I’ll tell you when it’s in a release.`;
        if (!await tell(report, text)) continue;
        report.closed = item.closed_at ?? new Date().toISOString();
        if (reason) drop(report);
      }
      save();
    }
    const waiting = watched.filter(report => report.closed);
    if (!waiting.length) return;
    const releases = await github.releases();
    for (const report of waiting) {
      const release = releases.findLast(({ built }) => built >= report.closed);
      if (release && await tell(report, `#${report.number}, which you reported, is out now in Elaris ${release.name}. Update to get it.`)) {
        drop(report);
        save();
      }
    }
  }

  return { add, check };
}
