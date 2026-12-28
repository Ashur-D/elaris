import {
  ActionRowBuilder, ButtonBuilder, ButtonStyle, MessageFlags, SlashCommandBuilder, StringSelectMenuBuilder,
} from "discord.js";
import { gameStore } from "./game-store.mjs";

export const voteCommand = new SlashCommandBuilder()
  .setName("vote")
  .setDescription("Vote for the Elaris feature you want next and see the server’s priorities.");

const proposals = new Map([
  ["330", "Reader View for articles"],
  ["809", "Dedicated New Tab page"],
  ["333", "Address bar search suggestions"],
  ["745", "macOS Passwords autofill"],
  ["860", "Copy link to highlighted text"],
  ["73", "Website time tracking and focus sessions"],
  ["834", "Shortcuts on New Tab"],
  ["398", "Element picker shortcut"],
  ["890", "AppleScript support"],
]);

function ballot(open, votes) {
  const counts = new Map(open.map(id => [id, 0]));
  let total = 0;
  for (const id of Object.values(votes)) {
    if (!counts.has(id)) continue;
    counts.set(id, counts.get(id) + 1);
    total++;
  }
  const lines = [...counts].sort(([, a], [, b]) => b - a).map(([id, count]) => {
    const url = `https://github.com/obliqueco/elaris/issues/${id}`;
    return `**${count}** · [${proposals.get(id)}](<${url}>)`;
  });
  const components = [];
  if (open.length) {
    components.push(new ActionRowBuilder().addComponents(new StringSelectMenuBuilder()
      .setCustomId("vote:pick").setPlaceholder("Which feature should come next?")
      .addOptions(open.map(id => ({ label: proposals.get(id), value: id })))));
  }
  components.push(new ActionRowBuilder().addComponents(
    new ButtonBuilder().setCustomId("vote:refresh").setLabel("Refresh totals").setStyle(ButtonStyle.Secondary),
    new ButtonBuilder().setCustomId("vote:remove").setLabel("Withdraw vote").setStyle(ButtonStyle.Secondary),
  ));
  return {
    content: [
      "## Feature Vote",
      "Which feature do you want most? One vote per person. Switch anytime.",
      "",
      ...(lines.length ? lines : ["There are no open proposals on the ballot."]),
      `-# ${total} ${total === 1 ? "vote" : "votes"} across this server · Community priorities, not a release promise`,
    ].join("\n"),
    components,
  };
}

export function vote({ guildId, channels }, file, github) {
  const { read, save } = gameStore(file);
  return async interaction => {
    if (interaction.guildId !== guildId) return;
    const command = interaction.isChatInputCommand() && interaction.commandName === voteCommand.name;
    const id = interaction.customId;
    if (!command && !id?.startsWith("vote:")) return;
    const reply = data => interaction.reply({ ...data, flags: MessageFlags.Ephemeral });
    if (!channels.has(interaction.channelId)) return reply({ content: "Use /vote in an Aris help channel." });
    const user = interaction.user.id;
    const votes = read();
    const open = [...proposals.keys()].filter(n => github.get(Number(n))?.state !== "closed");
    let notice;
    if (id === "vote:pick" && interaction.isStringSelectMenu()) {
      const [choice] = interaction.values;
      if (open.includes(choice)) {
        votes[user] = choice;
        save();
        notice = `Your vote is in for **${proposals.get(choice)}**. Pick another to switch.`;
      } else {
        notice = "That proposal is no longer on the ballot. Please choose another.";
      }
    } else if (id === "vote:remove" && interaction.isButton()) {
      delete votes[user];
      save();
      notice = "Vote withdrawn. You can vote again anytime.";
    }
    const data = ballot(open, votes);
    if (command) return interaction.reply(data);
    await interaction.update(data);
    if (notice) await interaction.followUp({ content: notice, flags: MessageFlags.Ephemeral });
  };
}
