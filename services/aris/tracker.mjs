import { readFileSync, writeFileSync } from "node:fs";
import { terms, words } from "./words.mjs";

const repo = "https://api.github.com/repos/obliqueco/elaris";
const first = `${repo}/issues?state=all&per_page=100&sort=updated&direction=desc`;

function status(item) {
  if (item.pull_request?.merged_at) return `merged ${item.pull_request.merged_at.slice(0, 10)}`;
  if (item.state === "open") return item.draft ? "open draft" : "open";
  return item.state_reason === "not_planned" ? "closed as not planned" : "closed";
}

function line(item) {
  return `#${item.number} ${item.pull_request ? `PR${item.author ? ` by ${item.author}` : ""}` : "issue"}, ${status(item)}: ${item.title}`;
}

export function tracker(request = fetch, file) {
  let items = new Map();
  let since;
  let heldUntil = 0;
  let listed = { time: 0, releases: [] };
  // Restarting continues from the saved copy instead of downloading everything again.
  try {
    const saved = JSON.parse(readFileSync(file, "utf8"));
    items = new Map(saved.items.map(item => [item.number, item]));
    // Copies saved before authors were kept are downloaded again.
    since = saved.items.every(item => "author" in item) ? saved.since : undefined;
  } catch {}

  async function get(url) {
    // Without a token, GitHub only returns what the public can already see.
    const response = await request(url, {
      headers: { Accept: "application/vnd.github+json", "User-Agent": "Elaris-Aris" },
      signal: AbortSignal.timeout(15000),
    });
    if (response.status === 403 || response.status === 429) {
      const reset = Number(response.headers.get("x-ratelimit-reset")) * 1000;
      const retry = Date.now() + Number(response.headers.get("retry-after")) * 1000;
      heldUntil = Math.max(reset, retry, Date.now() + 60_000);
      throw new Error(`GitHub's limit is used up until ${new Date(heldUntil).toISOString()}`);
    }
    if (!response.ok) throw new Error(`GitHub returned ${response.status}`);
    return response;
  }

  // Newest first. GitHub dates a release by the commit it was built from.
  async function releases() {
    if (Date.now() < heldUntil || Date.now() - listed.time < 5 * 60_000) return listed.releases;
    const list = await (await get(`${repo}/releases?per_page=20`)).json();
    listed = { time: Date.now(), releases: list.filter(release => !release.draft).map(release => ({
      name: release.tag_name.replace(/^v/, ""), built: release.created_at, published: release.published_at,
      prerelease: release.prerelease, body: release.body ?? "", url: release.html_url,
    })) };
    return listed.releases;
  }

  const latest = () => listed.releases.find(release => !release.prerelease);

  async function sync() {
    if (Date.now() < heldUntil) return;
    const started = new Date(Date.now() - 60_000).toISOString();
    let url = since ? `${first}&since=${since}` : first;
    while (url) {
      const response = await get(url);
      for (const { number, title, body, state, state_reason, draft, closed_at, pull_request, user } of await response.json()) {
        items.set(number, {
          number, title: title.slice(0, 200), body: (body ?? "").slice(0, 3000), state, state_reason, draft, closed_at, author: user?.login ?? null,
          pull_request: pull_request && { merged_at: pull_request.merged_at },
        });
      }
      url = response.headers.get("link")?.match(/<(https:\/\/api\.github\.com\/[^>]+)>; rel="next"/)?.[1];
    }
    since = started;
    if (file) writeFileSync(file, JSON.stringify({ since, items: [...items.values()] }));
  }

  function search(query) {
    if (!items.size) return "GitHub issues and pull requests aren't loaded right now.";
    const all = [...items.values()].sort((a, b) => b.number - a.number);
    const wanted = terms(query);
    const named = [...query.matchAll(/(?:#|\/(?:issues|pull)\/|\b(?:issue|pr)\s+)(\d+)/gi)]
      .map(match => items.get(Number(match[1]))).filter(Boolean);
    const matches = all.map(item => {
      const title = words(item.title);
      const body = words(item.body);
      return { item, score: wanted.reduce((sum, term) => sum + (title.has(term) ? 4 : 0) + Number(body.has(term)), 0) };
    }).filter(match => match.score >= 4).sort((a, b) => b.score - a.score).slice(0, 6).map(match => match.item);
    const details = [...new Set([...named.slice(0, 3), ...matches])].map(item =>
      `${line(item)}\n${item.body.slice(0, named.includes(item) ? 1500 : 300)}`);
    const open = all.filter(item => item.state === "open");
    return [
      "## Best matches", ...details,
      "## Open pull requests, newest first", ...open.filter(item => item.pull_request).slice(0, 40).map(line),
      "## Open issues, newest first", ...open.filter(item => !item.pull_request).slice(0, 100).map(line),
      "## Recently merged", ...all.filter(item => item.pull_request?.merged_at)
        .sort((a, b) => b.pull_request.merged_at.localeCompare(a.pull_request.merged_at)).slice(0, 15).map(line),
    ].join("\n");
  }

  return { sync, search, releases, latest, get: number => items.get(number),
    openPulls: () => [...items.values()].filter(item => item.pull_request && item.state === "open").sort((a, b) => b.number - a.number) };
}
