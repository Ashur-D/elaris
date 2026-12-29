import { MessageFlags } from "discord.js";
import { guideVersion } from "./docs.mjs";
import { gameStore } from "./game-store.mjs";

const rules = `Summarize these Elaris release notes for the browser's Discord server.
Return 3 to 5 lines, each starting with "- " and under 110 characters, with the changes members will notice most.
If the notes warn about updating or losing data, add one last line starting with "⚠️ " that says who must do what.
Use plain, friendly words. Return only those lines: no title, links, mentions or em dashes. Use only facts from the notes.`;

// Posts once for each new stable release. The first run only records the current one.
export function releases(github, run, post, file, tellStaff = async () => {}) {
  const store = gameStore(file);

  async function summarize(release) {
    try {
      const text = await run({ rules, notes: "", effort: "medium", history: [], question: release.body.slice(0, 15000) });
      const lines = text.replace(/\s*—\s*/g, ", ").split("\n").map(line => line.trim()).filter(line => /^(- |⚠️)/u.test(line));
      return lines.slice(0, 6).map(line => line.slice(0, 250)).join("\n");
    } catch (error) {
      console.warn(`Couldn't summarize the release. ${error.message}`);
      return "";
    }
  }

  async function check() {
    const release = github.latest();
    const { published } = store.read();
    if (!release || published >= release.published) return;
    if (published) {
      const summary = await summarize(release);
      const sent = await post({
        content: [`## Elaris ${release.name} is out 🎉`, summary, `[Release notes and downloads](<${release.url}>)`]
          .filter(Boolean).join("\n"),
        flags: MessageFlags.SuppressEmbeds, allowedMentions: { parse: [] },
      });
      if (sent === false) return;
    }
    store.save({ name: release.name, published: release.published });
    const described = guideVersion();
    if (published && described !== release.name) {
      await tellStaff(`📦 Elaris ${release.name} is out, but \`guide.md\` still describes ${described}. I’m using the ${release.name} release notes and docs ` +
        `until it’s updated. Change the version at the top, then move what shipped out of “Coming after ${described}”.`);
    }
  }

  return { check };
}
