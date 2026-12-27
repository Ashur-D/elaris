import { terms, words } from "./words.mjs";

const first = "https://api.github.com/repos/obliqueco/elaris/issues?state=all&per_page=100&sort=updated&direction=desc";

function status(item) {
  if (item.pull_request?.merged_at) return `merged ${item.pull_request.merged_at.slice(0, 10)}`;
  if (item.state === "open") return item.draft ? "open draft" : "open";
  return item.state_reason === "not_planned" ? "closed as not planned" : "closed";
}

function line(item) {
  return `#${item.number} ${item.pull_request ? "PR" : "issue"}, ${status(item)}: ${item.title}`;
}

export function tracker(request = fetch) {
  const items = new Map();
  let since;

  async function sync() {
    const started = new Date(Date.now() - 60_000).toISOString();
    let url = since ? `${first}&since=${since}` : first;
    while (url) {
      // Without a token, GitHub only returns what the public can already see.
      const response = await request(url, {
        headers: { Accept: "application/vnd.github+json", "User-Agent": "Elaris-Aris" },
        signal: AbortSignal.timeout(15000),
      });
      if (!response.ok) throw new Error(`GitHub returned ${response.status}`);
      for (const item of await response.json()) {
        items.set(item.number, { ...item, title: item.title.slice(0, 200), body: (item.body ?? "").slice(0, 3000) });
      }
      url = response.headers.get("link")?.match(/<(https:\/\/api\.github\.com\/[^>]+)>; rel="next"/)?.[1];
    }
    since = started;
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

  return { sync, search };
}
