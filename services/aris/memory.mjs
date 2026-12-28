import { readFileSync, writeFileSync } from "node:fs";

const intro = "What Aris remembers. Edit the \"- \" lines freely; changes apply to the next message.";
const limits = { everyone: 50, member: 15 };

// Notes live in a Markdown file that's read each time, so it can be edited by hand while Aris runs.
export function memory(file) {
  function load() {
    const sections = new Map([["everyone", []]]);
    let text = "";
    try {
      text = readFileSync(file, "utf8");
    } catch (error) {
      if (error.code !== "ENOENT") throw error;
    }
    let notes;
    for (const line of text.split("\n")) {
      const heading = line.match(/^# (?:Everyone|Member (\d+))\s*$/);
      if (heading) {
        const key = heading[1] ?? "everyone";
        notes = sections.get(key) ?? [];
        sections.set(key, notes);
      } else if (line.startsWith("- ") && line.slice(2).trim()) {
        notes?.push(line.slice(2).trim());
      }
    }
    return sections;
  }

  function save(sections) {
    const text = [...sections].filter(([key, notes]) => key === "everyone" || notes.length).map(([key, notes]) =>
      [`# ${key === "everyone" ? "Everyone" : `Member ${key}`}`, "", ...notes.map(note => `- ${note}`), ""].join("\n"));
    writeFileSync(file, [intro, "", ...text].join("\n"), { mode: 0o600 });
  }

  function recall(user) {
    const sections = load();
    return { everyone: sections.get("everyone"), member: sections.get(user) ?? [] };
  }

  // Each returns what Aris should say.
  function remember(user, staff, { shared, note }) {
    if (shared && !staff) return "Only server staff can change what I remember for everyone.";
    const sections = load();
    const key = shared ? "everyone" : user;
    const notes = sections.get(key) ?? [];
    if (notes.length >= limits[shared ? "everyone" : "member"]) return "My memory is full. Tell me something to forget first.";
    const line = note.replace(/\s+/g, " ").trim().slice(0, 200).toWellFormed();
    if (!notes.includes(line)) sections.set(key, [...notes, line]);
    save(sections);
    return `Got it, I’ll remember${shared ? " for everyone" : ""}: ${line}`;
  }

  function forget(user, staff, { shared, number }) {
    if (shared && !staff) return "Only server staff can change what I remember for everyone.";
    const sections = load();
    const key = shared ? "everyone" : user;
    const notes = sections.get(key) ?? [];
    if (!number) {
      sections.set(key, []);
      save(sections);
      return "Done, I’ve forgotten everything you told me to remember.";
    }
    const [gone] = notes.splice(number - 1, 1);
    if (!gone) return "I don’t have that one saved.";
    save(sections);
    return `Forgotten: ${gone}`;
  }

  return { recall, remember, forget };
}
