import { Client, Events, GatewayIntentBits, MessageFlags, Options, Partials } from "discord.js";
import { chat, link } from "./chat.mjs";
import { codex } from "./codex.mjs";
import { daily, dailyCommand } from "./daily.mjs";
import { command, issues } from "./issues.mjs";
import { luna } from "./luna.mjs";
import { reports } from "./reports.mjs";
import { review } from "./review.mjs";
import { tracker } from "./tracker.mjs";

try {
  process.loadEnvFile(new URL(".env", import.meta.url));
} catch {}

function required(name) {
  const value = process.env[name]?.trim();
  if (!value) throw new Error(`Missing ${name}`);
  return value;
}

const guildId = required("DISCORD_GUILD_ID");
const channels = new Set(required("DISCORD_CHANNEL_IDS").split(",").map(id => id.trim()));
const dailyChannel = process.env.DISCORD_DAILY_CHANNEL_ID?.trim();
if (dailyChannel && !channels.has(dailyChannel)) {
  throw new Error("DISCORD_DAILY_CHANNEL_ID must be one of DISCORD_CHANNEL_IDS.");
}
const logChannel = process.env.DISCORD_LOG_CHANNEL_ID?.trim();
if (![guildId, ...channels, ...logChannel ? [logChannel] : []].every(id => /^\d{17,20}$/.test(id))) {
  throw new Error("Set a Discord server ID and comma-separated channel IDs.");
}
const token = required("DISCORD_TOKEN");
const run = codex();
const game = daily({ guildId, channels }, `${import.meta.dirname}/.daily.json`);
const github = tracker(fetch, new URL(".github-cache.json", import.meta.url));
const client = new Client({
  intents: [GatewayIntentBits.Guilds, GatewayIntentBits.GuildMessages, GatewayIntentBits.GuildMessageReactions,
    GatewayIntentBits.MessageContent],
  partials: [Partials.Message, Partials.Reaction, Partials.User],
  allowedMentions: { parse: [], repliedUser: false },
  makeCache: Options.cacheWithLimits({ ...Options.DefaultMakeCacheSettings, MessageManager: 0 }),
});

const filed = reports(github, async ({ user, channel }, text) => {
  const target = channel ? await client.channels.fetch(channel) : await client.users.fetch(user);
  await target.send({
    content: channel ? `<@${user}> ${link(text)}` : link(text),
    allowedMentions: { users: [user] }, flags: MessageFlags.SuppressEmbeds,
  });
}, new URL(".reports.json", import.meta.url));
const sync = async () => {
  try {
    await github.sync();
    if (client.isReady()) await filed.check();
  } catch (error) {
    console.warn(`GitHub sync failed. ${error.message}`);
  }
};
sync();
setInterval(sync, 10 * 60_000).unref();
const answers = review({ guildId, channels }, async data => {
  if (logChannel) await (await client.channels.fetch(logChannel)).send(data);
});
const onCommand = issues({ guildId, channels }, fetch, filed.add);
const onMessage = chat({ guildId, channels }, luna(run, github.search), onCommand.offer, Date.now, { unsure: answers.unsure });

client.on(Events.Error, () => console.error("Discord connection error."));
client.once(Events.ClientReady, async ready => {
  try {
    const guild = ready.guilds.cache.get(guildId);
    if (!guild) throw new Error();
    await guild.commands.create(command);
    await guild.commands.create(dailyCommand);
    if (dailyChannel) {
      const post = () => game.announce(data => guild.channels.cache.get(dailyChannel).send(data))
        .catch(() => console.warn("Couldn’t post the daily game. Check the channel and permissions."));
      post();
      setInterval(post, 60_000).unref();
    }
    console.log("Aris is ready.");
  } catch {
    console.error("Check the server ID, bot invitation and application command permissions.");
    await client.destroy();
    process.exitCode = 1;
  }
});
client.on(Events.MessageCreate, message => {
  onMessage(message).catch(() => console.warn("Discord reply failed."));
});
client.on(Events.MessageReactionAdd, (reaction, user) => {
  answers.onReaction(reaction, user).catch(error => console.warn(`Couldn't log a reaction. ${error.message}`));
});
client.on(Events.InteractionCreate, interaction => {
  onCommand(interaction).catch(() => console.warn("Discord interaction failed."));
  game.interact(interaction).catch(() => console.warn("Daily game interaction failed."));
});
for (const signal of ["SIGTERM", "SIGINT"]) {
  process.once(signal, () => {
    run.stop();
    client.destroy();
  });
}
try {
  await client.login(token);
} catch {
  console.error("Discord login failed. Check the bot token and Message Content Intent.");
  await client.destroy();
  process.exitCode = 1;
}
