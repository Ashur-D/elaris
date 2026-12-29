import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { gameStore } from "./game-store.mjs";
import { terms, words } from "./words.mjs";

const repo = "https://github.com/obliqueco/elaris";
const names = ["install", "configuration", "browser-import", "arc-migration", "content-blocking",
  "private-browsing", "downloads", "internal-pages"];

// The release guide.md describes, read from its first lines.
export const guideVersion = () =>
  readFileSync(new URL("guide.md", import.meta.url), "utf8").match(/released version, (\d+(?:\.\d+)+)/)[1];

function split(version, pages) {
  return pages.flatMap(({ name, text }) => text.split(/(?=^#{1,3} )/m).flatMap(section => {
    const heading = section.split("\n")[0];
    const title = words(`${name} ${heading}`);
    return section.match(/[\s\S]{1,1400}(?:\n|$)/g)?.map(chunk => ({
      title, body: words(chunk), text: `${repo}/blob/v${version}/docs/${name}.md\n${heading}\n${chunk}`,
    })) ?? [];
  }));
}

// Members run the release, so answer from its docs. Shallow clones have no tags and use the checkout.
function local(version, name) {
  try {
    return execFileSync("git", ["show", `v${version}:docs/${name}.md`], {
      cwd: new URL(".", import.meta.url), encoding: "utf8", stdio: ["ignore", "pipe", "ignore"],
    });
  } catch {
    return readFileSync(new URL(`../../docs/${name}.md`, import.meta.url), "utf8");
  }
}

export function docs(request = fetch, file) {
  let version = guideVersion();
  const store = file && gameStore(file);
  const saved = store?.read();
  let sections = split(version, saved?.version === version ? saved.pages : names.map(name => ({ name, text: local(version, name) })));

  return {
    version: () => version,
    search(query) {
      const wanted = terms(query);
      return sections.map(section => ({
        text: section.text,
        score: wanted.reduce((score, term) =>
          score + (section.title.has(term) ? 4 : 0) + Number(section.body.has(term)), 0),
      })).filter(result => result.score > 0).sort((a, b) => b.score - a.score)
        .slice(0, 3).map(result => result.text).join("\n\n");
    },
    // Switches to a new release's docs. A page that was removed is skipped, and any other failure keeps the old docs.
    async update(newest, { force = false } = {}) {
      if (!newest || !force && newest === version) return;
      const pages = await Promise.all(names.map(async name => {
        const response = await request(`https://raw.githubusercontent.com/obliqueco/elaris/v${newest}/docs/${name}.md`, {
          signal: AbortSignal.timeout(15_000),
        });
        if (response.status === 404) return null;
        if (!response.ok) throw new Error(`The ${newest} docs returned ${response.status}`);
        return { name, text: await response.text() };
      }));
      if (!pages.some(Boolean)) throw new Error(`The ${newest} docs are missing`);
      const available = pages.filter(Boolean);
      store?.save({ version: newest, pages: available });
      sections = split(newest, available);
      version = newest;
    },
  };
}
