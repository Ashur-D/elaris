import { Client, Events, GatewayIntentBits, Options } from "discord.js";
import { chat } from "./chat.mjs";
import { codex } from "./codex.mjs";
import { command, issues } from "./issues.mjs";
import { luna } from "./luna.mjs";
import { tracker } from "./tracker.mjs";

function required(name) {
  const value = process.env[name]?.trim();
  if (!value) throw new Error(`Missing ${name}`);
  return value;
}

const guildId = required("DISCORD_GUILD_ID");
const channels = new Set(required("DISCORD_CHANNEL_IDS").split(",").map(id => id.trim()));
if (![guildId, ...channels].every(id => /^\d{17,20}$/.test(id))) {
  throw new Error("Set a Discord server ID and comma-separated channel IDs.");
}
const token = required("DISCORD_TOKEN");
const run = codex();
const github = tracker(fetch, new URL(".github-cache.json", import.meta.url));
const sync = () => github.sync().catch(error => console.warn(`GitHub sync failed. ${error.message}`));
sync();
setInterval(sync, 10 * 60_000).unref();
const onCommand = issues({ guildId, channels });
const onMessage = chat({ guildId, channels }, luna(run, github.search), onCommand.offer);
const client = new Client({
  intents: [GatewayIntentBits.Guilds, GatewayIntentBits.GuildMessages, GatewayIntentBits.MessageContent],
  allowedMentions: { parse: [], repliedUser: false },
  makeCache: Options.cacheWithLimits({ ...Options.DefaultMakeCacheSettings, MessageManager: 0 }),
});

client.on(Events.Error, () => console.error("Discord connection error."));
client.once(Events.ClientReady, async ready => {
  try {
    const guild = ready.guilds.cache.get(guildId);
    if (!guild) throw new Error();
    await guild.commands.create(command);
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
client.on(Events.InteractionCreate, interaction => {
  onCommand(interaction).catch(() => console.warn("Discord interaction failed."));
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
