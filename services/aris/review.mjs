import { MessageFlags } from "discord.js";

const missing = "(The question was deleted or had no text.)";
const quote = text => text.slice(0, 550).toWellFormed().replace(/^/gm, "> ");

// Posts answers that need work to a private channel, so the guide can be improved.
export function review({ guildId, channels }, post) {
  const seen = new Set();

  async function send(heading, message, question, answer, complaint) {
    const lines = [`**${heading}** in <#${message.channelId}> · [Open](<${message.url}>)`];
    if (complaint) lines.push(quote(complaint), "**They’d asked**");
    lines.push(quote(question));
    if (answer) lines.push("**Aris said**", quote(answer));
    await post({ content: lines.join("\n"), flags: MessageFlags.SuppressEmbeds, allowedMentions: { parse: [] } });
  }

  async function questionFor(answer) {
    const asked = answer.reference ? await answer.fetchReference().catch(() => null) : null;
    return asked?.content || missing;
  }

  async function onReaction(reaction, user) {
    const { message } = reaction;
    if (!reaction.emoji.name?.startsWith("👎") || user.bot || message.guildId !== guildId ||
        !channels.has(message.channelId) || seen.has(message.id)) return;
    seen.add(message.id);
    const answer = await message.fetch();
    if (answer.author.id !== answer.client.user.id || !answer.content) return;
    await send("👎 Bad answer", answer, await questionFor(answer), answer.content);
  }

  // Someone told Aris in chat that an answer was wrong. The answer's ID is missing if Aris can't tell which one.
  async function bad(message, id) {
    const found = id ? await message.channel.messages.fetch(id).catch(() => null) : null;
    const answer = found?.author.id === message.client.user.id ? found : null;
    await send("👎 Told it was wrong", message, answer ? await questionFor(answer) : missing, answer?.content, message.content);
  }

  const unsure = (message, question, answer) => send("❓ Couldn’t answer", message, question, answer);
  return { onReaction, unsure, bad };
}
