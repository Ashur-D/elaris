import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { terms } from "./words.mjs";

const folders = ["src", "crates", "bridge", "services", "docs", "scripts", "tools", "packaging", "build.rs", "elaris",
  ":(top,glob)*.md", ":(exclude)THIRD_PARTY_NOTICES.md", ":(exclude,glob)**/CHANGELOG.md"];
const common = new Set(("about after all and any because been before being but code could decide did doing done each elaris file files function get " +
  "gets give going had has have here how implement implemented into its just know like look make makes many might more most much need " +
  "not now one only other our out over please put should show some something sure tell than that the their them then there these they thing " +
  "think use used uses using very want was way were when where which while who why will work works would write you your").split(" "));
const run = promisify(execFile);

// Finds the parts of Elaris's public source that best match a question, straight from Git, so no local edits or secrets are read.
export function source({ cwd = new URL("../..", import.meta.url), ref = "origin/main", from = "https://github.com/obliqueco/elaris.git", most = 14_000 } = {}) {
  const git = async (...args) => (await run("git", args, { cwd, maxBuffer: 32 * 1024 * 1024, timeout: 5000 })).stdout;
  let rules;
  let updated = 0;
  let updating;

  async function matching(word) {
    try {
      const found = await git("grep", "--threads=2", "-l", "-i", "-I", "-F", "-e", word, ref, "--", ...folders);
      return found.trim().split("\n").map(line => line.slice(ref.length + 1));
    } catch (error) {
      // Git exits with 1 when nothing matches, and is stopped when the computer is too busy. The other words are enough then.
      if (error.code === 1 || error.killed) return [];
      throw error;
    }
  }

  function excerpt(path, text, weights) {
    const lines = text.split("\n");
    const hits = lines.map(line => {
      const lower = line.toLowerCase();
      return weights.filter(([word]) => lower.includes(word));
    });
    const size = 45;
    let best = { score: -1, start: 0 };
    for (let start = 0; start < lines.length; start += 10) {
      const near = hits.slice(start, start + size).flat();
      const score = [...new Set(near)].reduce((sum, [, weight]) => sum + weight, 0) + near.length / 100;
      if (score > best.score) best = { score, start };
    }
    // A match in the file's own name says more than one in its text, and tests and docs matter less than the code.
    const name = weights.reduce((sum, [word, weight]) => sum + (path.toLowerCase().includes(word) ? weight : 0), 0);
    const factor = /test|benchmark/.test(path) ? 0.5 : /\.md$/.test(path) ? 0.7 : 1;
    return {
      path, score: (best.score + name) * factor,
      text: `## ${path}, line ${best.start + 1}\n${lines.slice(best.start, best.start + size).join("\n").slice(0, 4000)}`,
    };
  }

  async function search(query) {
    const names = (query.match(/[\w./-]*(?:_|\.|\/|[a-z][A-Z])[\w./-]*\w/g) ?? []).map(name => name.toLowerCase());
    const wanted = [...new Set([...names, ...terms(query).filter(word => !common.has(word))])].slice(0, 16);
    const found = await Promise.all(wanted.map(async word => [word, await matching(word)]));
    const total = 4000;
    const weights = found.filter(([, files]) => files.length).map(([word, files]) => [word, Math.log(total / files.length)]);
    const scores = new Map();
    for (const [word, files] of found) {
      const weight = weights.find(([other]) => other === word)?.[1];
      for (const file of files) {
        scores.set(file, (scores.get(file) ?? 0) + weight * (file.toLowerCase().includes(word) ? 2 : 1));
      }
    }
    const asked = await named(names);
    const likely = [...scores].sort((a, b) => b[1] - a[1]).slice(0, 25).map(([file]) => file);
    const parts = await Promise.all([...new Set([...asked, ...likely])].map(async file =>
      excerpt(file, await git("show", `${ref}:${file}`), weights)));
    const rank = ({ path, score }) => score + (asked.includes(path) ? 1000 : 0);
    return parts.sort((a, b) => rank(b) - rank(a)).slice(0, 5).map(({ text }) => text).join("\n\n").slice(0, most);
  }

  // Fetches main into a ref of Aris's own, so branches, files and other Git work in this checkout stay as they are.
  function update() {
    updating ??= download().finally(() => { updating = undefined; });
    return updating;
  }

  const refresh = async () => { if (Date.now() - updated >= 60_000) await update(); };

  async function download() {
    const own = "refs/aris/main";
    await run("git", ["-c", "credential.helper=", "fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "--no-auto-maintenance",
      "--refmap=", from, `+main:${own}`, "+refs/tags/v*:refs/aris/tags/v*"], { cwd, timeout: 60_000, env: { ...process.env, GIT_TERMINAL_PROMPT: "0" } });
    ref = own;
    rules = undefined;
    updated = Date.now();
  }

  // What's on main but not in a release yet, newest first. Many fixes are pushed without a pull request.
  async function commits(version) {
    if (ref !== "refs/aris/main") return "";
    const midnight = new Date().toISOString().slice(0, 10) + "T00:00:00Z";
    const [log, total] = await Promise.all([
      git("log", "--no-merges", "--format=%cs %an: %s", `refs/aris/tags/v${version}..${ref}`),
      git("rev-list", "--count", `--since=${midnight}`, ref),
    ]);
    const list = log.trim().split("\n").filter(Boolean);
    return [`${total.trim()} commits on main since midnight UTC today (including merges, across releases).`,
      `${list.length} non-merge commits since ${version}${list.length > 80 ? ", newest 80 listed" : ""}`,
      ...list.slice(0, 80).map(line => line.slice(0, 200))].join("\n");
  }

  // The project's own instructions for contributors.
  async function project() {
    rules ??= Promise.all(["AGENTS.md", "CONTRIBUTING.md"].map(file => git("show", `${ref}:${file}`))).then(files => files.join("\n\n"));
    return rules.catch(error => { rules = undefined; throw error; });
  }

  // Files someone named outright, like sidebar.rs or src/ui/sidebar.rs.
  async function named(names) {
    const paths = names.filter(name => /\.\w+$/.test(name));
    if (!paths.length) return [];
    const files = (await git("ls-tree", "-r", "--name-only", ref, "--", ...folders.filter(folder => !folder.startsWith(":")))).split("\n");
    return files.filter(file => paths.some(path => `/${file.toLowerCase()}`.endsWith(`/${path}`))).slice(0, 3);
  }

  return { search, update, refresh, commits, project };
}
