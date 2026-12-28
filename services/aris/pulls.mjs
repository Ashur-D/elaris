import { terms } from "./words.mjs";

const mentioned = text => [...text.replace(/https?:\/\/(?!github\.com\/obliqueco\/elaris\/)\S+/gi, "")
  .matchAll(/(?:#|\/pull\/|\b(?:prs?|pull requests?)\s+)(\d{1,6})\b/gi)].map(match => Number(match[1]));

// Code first, so a long pull request loses its tests and docs before anything else.
const order = path => /(^|\/)(Cargo\.lock|package-lock\.json)$/.test(path) ? 3 : /\.md$/.test(path) ? 2 : /test/.test(path) ? 1 : 0;

function summarize(number, item, diff, most) {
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
  const about = item ? `${item.author ? ` by ${item.author}` : ""}: ${item.title}` : "";
  return `## Pull request #${number}${about}, ${files.length} files\n${list.join("\n")}\n\n${shown.join("")}`;
}

// Gets the changes in the pull requests a question names, someone's open ones, all the open ones, or those the conversation was about.
// The .diff pages are public and don't count towards GitHub's hourly API limit.
export function pulls({ get, openPulls }, request = fetch, { most = 500_000, now = Date.now } = {}) {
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

  // Discord names rarely match GitHub ones exactly, so "Ash" finds Ashur-D.
  function by(names) {
    return openPulls().filter(({ author }) => names.some(name => author?.toLowerCase().startsWith(name)));
  }

  function choose(question, history, asker) {
    const named = mentioned(question);
    if (named.length) return named;
    if (/\b(prs?|pull requests?|merge)\b/i.test(question)) {
      const theirs = by(terms(question));
      if (theirs.length) return theirs.map(({ number }) => number);
      if (/\b(my|mine)\b/i.test(question)) return by(terms(asker)).map(({ number }) => number);
      const open = openPulls();
      if (/\b(latest|newest|last)\b/i.test(question)) return open.slice(0, 1).map(({ number }) => number);
      const ready = open.filter(({ draft }) => /draft/i.test(question) || !draft);
      if (/\b(open|all|which|any|the prs)\b/i.test(question)) return ready.map(({ number }) => number);
    }
    return history.slice(-2).flatMap(({ content }) => mentioned(content));
  }

  return async (question, history = [], asker = "") => {
    const numbers = [...new Set(choose(question, history, asker))].slice(0, 12);
    const found = (await Promise.all(numbers.map(async number => ({ number, text: await diff(number).catch(() => "") }))));
    const unread = found.filter(({ number, text }) => !text && get(number)?.pull_request).map(({ number }) => `#${number}`);
    // Small pull requests are kept whole, and the biggest ones share what's left.
    let left = most;
    const smallest = found.filter(({ text }) => text).sort((a, b) => a.text.length - b.text.length);
    smallest.forEach((pull, i) => {
      const share = Math.min(pull.text.length, Math.floor(left / (smallest.length - i)));
      left -= share;
      pull.part = summarize(pull.number, get(pull.number), pull.text, share);
    });
    return [...found.map(({ part }) => part).filter(Boolean),
      ...unread.length ? [`Couldn't get the changes in ${unread.join(", ")}.`] : []].join("\n\n");
  };
}
