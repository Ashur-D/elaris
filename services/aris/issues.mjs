import {
  ActionRowBuilder, ButtonBuilder, ButtonStyle, MessageFlags, SlashCommandBuilder,
} from "discord.js";
import { validate } from "../feedback/worker.mjs";
import { issueContent } from "../feedback/github.mjs";

const endpoint = "https://elaris-feedback.theoslater1.workers.dev/v1/report";
const security = "https://github.com/obliqueco/elaris/security/advisories/new";

export const command = new SlashCommandBuilder()
  .setName("issue")
  .setDescription("Preview a public Elaris issue privately. Not for security reports.")
  .addStringOption(o => o.setName("kind").setDescription("Type of feedback").setRequired(true)
    .addChoices({ name: "Bug", value: "bug" }, { name: "Suggestion", value: "suggestion" }))
  .addStringOption(o => o.setName("title").setDescription("Short summary").setRequired(true).setMaxLength(100))
  .addStringOption(o => o.setName("description").setDescription("Steps, expected result and actual result, or your suggestion. No private data.")
    .setRequired(true).setMinLength(10).setMaxLength(500))
  .addStringOption(o => o.setName("version").setDescription("Elaris version from Settings → About, without a leading v")
    .setRequired(true).setMaxLength(48))
  .addStringOption(o => o.setName("os").setDescription("Operating system").setRequired(true)
    .addChoices({ name: "macOS", value: "macos" }, { name: "Linux", value: "linux" }));

async function publish(report, request) {
  try {
    const response = await request(endpoint, {
      method: "POST",
      redirect: "error",
      headers: { "Content-Type": "application/json" },
      signal: AbortSignal.timeout(20000),
      body: JSON.stringify({ ...report, public: true }),
    });
    if (response.status === 429) return "The feedback limit was reached. Try again later.";
    if (response.status === 201) {
      const { url } = await response.json();
      if (/^https:\/\/github\.com\/obliqueco\/elaris\/issues\/[1-9]\d*$/.test(url)) return `Filed: <${url}>`;
    }
  } catch {
    console.warn("Feedback request failed.");
  }
  return "I couldn’t confirm submission. Check <https://github.com/obliqueco/elaris/issues> before retrying.";
}

export function issues({ guildId, channels }, request = fetch) {
  const submitted = new Set();
  return async interaction => {
    if (!interaction.isChatInputCommand() || interaction.commandName !== command.name ||
        interaction.guildId !== guildId) return;
    const tell = content => interaction.reply({ content, flags: MessageFlags.Ephemeral });
    if (!channels.has(interaction.channelId)) return tell("Use /issue in an Aris help channel.");
    const user = interaction.user.id;
    const limited = "Please wait 10 minutes between reports.";
    if (submitted.has(user)) return tell(limited);
    const fields = Object.fromEntries(command.options.map(({ name }) => [name, interaction.options.getString(name, true)]));
    const report = validate({ ...fields, public: true });
    if (!report) return tell("Check your version (e.g. 0.1.0-beta.1), title and description (at least 10 characters).");
    const { title, body } = issueContent(report);
    const text = `${title}\n\n${body}`.replaceAll("`", "`\u200b");
    if (text.length > 1700) return tell("Too many lines to preview. Please shorten the description.");
    const buttons = new ActionRowBuilder().addComponents(
      new ButtonBuilder().setCustomId("publish").setLabel("Post publicly").setStyle(ButtonStyle.Danger),
      new ButtonBuilder().setCustomId("cancel").setLabel("Cancel").setStyle(ButtonStyle.Secondary),
    );
    const preview = await interaction.reply({
      content: `Post this publicly to **obliqueco/elaris**? Remove private data. [Report security issues privately](${security}).\n` +
        `\`\`\`\n${text}\n\`\`\``,
      components: [buttons],
      flags: MessageFlags.Ephemeral | MessageFlags.SuppressEmbeds,
      withResponse: true,
    });
    const click = await preview.resource.message.awaitMessageComponent({
      filter: button => button.user.id === user,
      time: 120000,
    }).catch(() => null);
    if (!click) return interaction.editReply({ content: "Preview expired. Nothing posted.", components: [] });
    if (click.customId !== "publish") return click.update({ content: "Cancelled. Nothing posted.", components: [] });
    if (submitted.has(user)) return click.update({ content: limited, components: [] });
    submitted.add(user);
    setTimeout(() => submitted.delete(user), 600000).unref();
    await click.update({ content: "Posting to GitHub…", components: [] });
    await interaction.editReply({ content: await publish(report, request) });
  };
}
