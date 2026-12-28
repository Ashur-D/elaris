import { pictures } from "./images.mjs";

// The channel a message counts as being in, or undefined if Aris doesn't work there.
export function place({ guildId, channels, forums }, message) {
  if (message.guildId !== guildId) return undefined;
  if (channels.has(message.channelId)) return "channel";
  return forums?.has(message.channel?.parentId) ? "forum" : undefined;
}

// Forum posts can stay open for weeks, so their context comes from Discord instead of Aris's short memory.
export async function readPost(message, nameOf) {
  const { channel, author, client } = message;
  const messages = [...(await channel.messages.fetch({ limit: 40 })).values()]
    .filter(other => other.createdTimestamp <= message.createdTimestamp)
    .sort((a, b) => a.createdTimestamp - b.createdTimestamp);
  const mine = messages.filter(other => other.author.id === author.id);
  const others = messages.some(other => other.author.id !== author.id);
  const tags = (channel.parent?.availableTags ?? []).filter(tag => channel.appliedTags?.includes(tag.id)).map(tag => tag.name);
  return {
    title: channel.name, forum: channel.parent?.name ?? "forum", tags,
    first: message.id === channel.id || !others,
    byAuthor: channel.ownerId === author.id,
    said: [channel.name, ...mine.map(other => other.content)].join("\n"),
    recent: messages.filter(other => other.id !== message.id).slice(-20).map(other =>
      `${other.author.id === client.user.id ? "Aris" : nameOf(other)}: ${other.content.slice(0, 1000)}${pictures(other).length ? " [picture]" : ""}`)
      .join("\n"),
    files: mine.flatMap(pictures).slice(-3),
  };
}

// Finds posts whose author wrote while Aris was away and hasn't had an answer from it.
export async function missedPosts(threads, since) {
  const missed = [];
  for (const thread of threads) {
    const messages = [...(await thread.messages.fetch({ limit: 40 })).values()].sort((a, b) => a.createdTimestamp - b.createdTimestamp);
    const last = messages.at(-1);
    if (last && last.author.id === thread.ownerId && !last.author.bot && last.createdTimestamp >= since) missed.push(last);
  }
  return missed;
}
