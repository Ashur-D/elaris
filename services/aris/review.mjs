import { MessageFlags } from "discord.js";

const quote = text => text.slice(0, 700).toWellFormed().replace(/^/gm, "> ");

// Posts answers that need work to a private channel, so the guide can be improved.
export function review({ guildId, channels }, post) {
  const seen = new Set();

  async function send(heading, message, question, answer) {
    const lines = [`**${heading}** in <#${message.channelId}> · [Open](<${message.url}>)`, quote(question)];
    if (answer) lines.push("**Aris said**", quote(answer));
    await post({ content: lines.join("\n"), flags: MessageFlags.SuppressEmbeds, allowedMentions: { parse: [] } });
  }

  async function onReaction(reaction, user) {
    const { message } = reaction;
    if (!reaction.emoji.name?.startsWith("👎") || user.bot || message.guildId !== guildId ||
        !channels.has(message.channelId) || seen.has(message.id)) return;
    seen.add(message.id);
    const answer = await message.fetch();
    if (answer.author.id !== answer.client.user.id || !answer.content) return;
    const asked = answer.reference ? await answer.fetchReference().catch(() => null) : null;
    await send("👎 Bad answer", answer, asked?.content || "(The question was deleted or had no text.)", answer.content);
  }

  const unsure = (message, question, answer) => send("❓ Couldn’t answer", message, question, answer);
  return { onReaction, unsure };
}
