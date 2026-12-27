import { MessageFlags, MessageType } from "discord.js";

const minute = 60_000;

function shorten(text, limit) {
  if (text.length <= limit) return text;
  const start = text.slice(0, limit - 1).toWellFormed();
  return `${start.replace(/\s+\S*$/, "").trimEnd()}…`;
}

function link(text) {
  return text.replace(/#(\d+)/g, "[#$1](<https://github.com/obliqueco/elaris/issues/$1>)");
}

export function chat({ guildId, channels }, ask, offer, now = Date.now) {
  const sessions = new Map();
  const pending = new Set();
  let requests = [];
  let day;
  let count = 0;

  return async message => {
    if (message.guildId !== guildId || !channels.has(message.channelId) ||
        message.author.bot || message.webhookId ||
        ![MessageType.Default, MessageType.Reply].includes(message.type)) return;
    const id = message.client.user.id;
    const ping = new RegExp(`<@!?${id}>`, "g");
    const reply = message.mentions.repliedUser?.id === id;
    const direct = reply || message.mentions.users.has(id) || /\baris\b/i.test(message.content);
    if (message.type === MessageType.Reply && !direct) return;
    const text = message.content.replace(ping, "").replace(/<(@[!&]?|#)\d+>/g, "[$1]").trim();
    if (!text && !direct) return;
    const user = message.author.id;
    const key = `${message.channelId}:${user}`;
    const time = now();
    const today = Math.floor(time / 86_400_000);
    if (day !== today) {
      day = today;
      count = 0;
    }
    requests = requests.filter(entry => time - entry.time < minute);
    if (pending.has(user) || requests.filter(entry => entry.user === user).length >= 6) return;
    if (count >= 500 || requests.length >= 30) {
      if (direct) await message.reply("I’m at my chat limit. Try again later or use /issue for feedback.");
      return;
    }
    count++;
    requests.push({ user, time });
    pending.add(user);
    try {
      const question = shorten(text || "Hi Aris", 1500);
      let history = sessions.get(key)?.turns ?? [];
      if (reply && message.reference?.messageId && message.reference.messageId !== sessions.get(key)?.lastId) {
        const referenced = await message.fetchReference().catch(() => null);
        if (referenced?.author.id === id && referenced.content) {
          history = [{ role: "assistant", content: shorten(referenced.content, 350) }];
        }
      }
      let answer;
      try {
        answer = await ask({ direct, history, question });
      } catch (error) {
        console.warn(`Luna request failed. ${error.message}`);
        if (direct) await message.reply("I can’t reach Luna right now. Please try again shortly.");
        return;
      }
      if (!answer) return;
      const content = answer.report ? "I showed you an issue draft to confirm." : shorten(answer, 350);
      const sent = answer.report ? await offer(message, answer.report) :
        await message.reply({ content: link(content), flags: MessageFlags.SuppressEmbeds });
      const turns = [...history.slice(-2), { role: "user", content: question }, { role: "assistant", content }];
      clearTimeout(sessions.get(key)?.expiry);
      const expiry = setTimeout(() => sessions.delete(key), 10 * minute).unref();
      sessions.set(key, { turns, lastId: sent.id, expiry });
    } finally {
      pending.delete(user);
    }
  };
}
