import { pictures } from "./images.mjs";

const time = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit", timeZone: "UTC" }).format;

// Reads back through a channel, newest messages first, until it has enough of them. Returns them oldest first.
export async function readBack(channel, nameOf, { before, most = 300, room = 40_000, bot } = {}) {
  const lines = [];
  let left = room;
  for (let read = 0; read < most;) {
    const limit = Math.min(most - read, 100);
    const page = [...(await channel.messages.fetch({ limit, before })).values()].sort((a, b) => b.createdTimestamp - a.createdTimestamp);
    for (const message of page) {
      if (message.webhookId || message.author.bot && message.author.id !== bot) continue;
      const replied = message.mentions?.repliedUser;
      const text = (message.cleanContent ?? message.content).replace(/\s+/g, " ").trim().slice(0, 1000);
      const line = `[${time(message.createdTimestamp)}] ${nameOf(message)}${replied ? ` → ${nameOf({ author: replied })}` : ""}: ${text}${pictures(message).length ? " [picture]" : ""}`;
      left -= line.length;
      if (left < 0) return lines.reverse().join("\n");
      if (text || pictures(message).length) lines.push(line);
    }
    if (page.length < limit) break;
    read += page.length;
    before = page.at(-1).id;
  }
  return lines.reverse().join("\n");
}
