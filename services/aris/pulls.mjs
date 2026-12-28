const mentioned = text => [...text.replace(/https?:\/\/(?!github\.com\/obliqueco\/elaris\/)\S+/gi, "")
  .matchAll(/(?:#|\/pull\/|\b(?:prs?|pull requests?)\s+)(\d{1,6})\b/gi)].map(match => Number(match[1]));

// Code first, so a long pull request loses its tests and docs before anything else.
const order = path => /(^|\/)(Cargo\.lock|package-lock\.json)$/.test(path) ? 3 : /\.md$/.test(path) ? 2 : /test/.test(path) ? 1 : 0;

function summarize(number, diff, most) {
  const files = diff.split(/^(?=diff --git )/m).filter(Boolean).map(text => {
    const path = text.match(/^diff --git .* b\/(.+)$/m)?.[1] ?? "unknown";
    return { path, text, added: text.match(/^\+(?!\+\+ )/gm)?.length ?? 0, removed: text.match(/^-(?!-- )/gm)?.length ?? 0 };
  }).sort((a, b) => order(a.path) - order(b.path));
  let left = most;
  const shown = [];
  const list = files.map(({ path, text, added, removed }) => {
    const part = text.slice(0, Math.max(0, left));
    left -= text.length;
    if (part) shown.push(part);
    return `${path} +${added} -${removed}${part.length === text.length ? "" : part ? " (only the start is shown)" : " (not shown)"}`;
  });
  return `## Pull request #${number}, ${files.length} files\n${list.join("\n")}\n\n${shown.join("")}`;
}

// Gets the changes in the pull requests a question names, or the one the conversation was already about.
// The .diff pages are public and don't count towards GitHub's hourly API limit.
export function pulls(get = () => undefined, request = fetch, { most = 60_000, now = Date.now } = {}) {
  const saved = new Map();

  async function diff(number) {
    const item = get(number);
    if (item && !item.pull_request) return "";
    const old = saved.get(number);
    if (old && now() - old.time < 5 * 60_000) return old.text;
    const response = await request(`https://github.com/obliqueco/elaris/pull/${number}.diff`, { signal: AbortSignal.timeout(10_000) });
    const text = response.ok ? await response.text() : "";
    // An issue's number leads to its web page instead of a diff.
    const found = text.startsWith("diff --git ") ? text : "";
    if (saved.size >= 20) saved.delete(saved.keys().next().value);
    saved.set(number, { time: now(), text: found });
    return found;
  }

  return async (question, history = []) => {
    const named = mentioned(question);
    const numbers = [...new Set(named.length ? named : history.flatMap(({ content }) => mentioned(content)).slice(-1))].slice(0, 2);
    const parts = await Promise.all(numbers.map(async number => {
      const text = await diff(number);
      return text && summarize(number, text, most / numbers.length);
    }));
    return parts.filter(Boolean).join("\n\n");
  };
}
