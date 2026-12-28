import { randomInt } from "node:crypto";
import { readFileSync, renameSync, writeFileSync } from "node:fs";
import {
  ActionRowBuilder, ButtonBuilder, ButtonStyle, LabelBuilder, MessageFlags, ModalBuilder,
  SlashCommandBuilder, StringSelectMenuBuilder, TextDisplayBuilder, TextInputBuilder, TextInputStyle,
} from "discord.js";
import { features, matchesShortcut } from "./features.mjs";

export const dailyCommand = new SlashCommandBuilder()
  .setName("daily")
  .setDescription("Guess today’s Elaris feature from three clues or check the leaderboard.");

function draw(pool) {
  return pool.splice(randomInt(pool.length), 1)[0];
}

function newRound(date, previous) {
  const names = Object.keys(features);
  const remaining = previous?.remaining.filter(name => features[name]) ?? [];
  const refill = !remaining.length;
  if (refill) remaining.push(...names.filter(name => name !== previous?.answer));
  const answer = draw(remaining);
  if (refill && names.includes(previous?.answer)) remaining.push(previous.answer);
  const others = names.filter(name => name !== answer);
  const choices = [answer, ...Array.from({ length: 5 }, () => draw(others))].sort();
  return { date, answer, remaining, choices, players: {} };
}

function card(round, content, play = true) {
  const row = new ActionRowBuilder();
  if (play) row.addComponents(new ButtonBuilder().setLabel("Play").setStyle(ButtonStyle.Primary)
    .setCustomId(`daily:play:${round.date}`));
  row.addComponents(new ButtonBuilder().setLabel("Leaderboard").setStyle(ButtonStyle.Secondary)
    .setCustomId(`daily:scores:${round.date}`));
  const reset = Date.parse(round.date) / 1000 + 86400;
  return {
    content: `${content}\n-# Elaris Daily · ${round.date} UTC · Next puzzle <t:${reset}:R>`,
    components: [row],
  };
}

function invitation(round) {
  return card(round, [
    "## Guess the Elaris feature",
    "Three clues. One guess. **Play** opens your private clues and starts the clock.",
    "**100** for the feature · up to **60** for speed · **25** for its shortcut",
    "Lose one speed point per second. Closing the form won’t pause the clock.",
  ].join("\n"));
}

function puzzle(round, user) {
  const clues = features[round.answer].clues.map((clue, i) => `**${i + 1}.** ${clue}`);
  return new ModalBuilder().setTitle("Which Elaris feature is it?")
    .setCustomId(`daily:guess:${round.date}:${user}`)
    .addTextDisplayComponents(new TextDisplayBuilder().setContent(clues.join("\n")))
    .addLabelComponents(
      new LabelBuilder().setLabel("Your guess").setStringSelectMenuComponent(
        new StringSelectMenuBuilder().setCustomId("feature").setPlaceholder("Choose one feature")
          .setRequired(true).addOptions(round.choices.map(name => ({ label: name, value: name }))),
      ),
      new LabelBuilder().setLabel("Default shortcut · +25 points")
        .setDescription("Use the macOS or Linux shortcut.")
        .setTextInputComponent(new TextInputBuilder().setCustomId("shortcut")
          .setStyle(TextInputStyle.Short).setRequired(false).setMaxLength(50)
          .setPlaceholder("e.g. ⌘T or Ctrl+T")),
    );
}

function result(round, player) {
  const { points, speed, bonus, elapsed } = player;
  const shortcut = features[round.answer].shortcut;
  const title = points ? `Correct! ${points} points` : "Not quite · 0 points";
  const breakdown = points ? `\n100 feature + ${speed} speed + ${bonus} shortcut` : "";
  return card(round, `## ${title}\n**${round.answer}** · \`Cmd+${shortcut}\` or \`Ctrl+${shortcut}\`\n` +
    `You answered in ${(elapsed / 1000).toFixed(1)}s.${breakdown}`, false);
}

function leaderboard(round, user) {
  const ranked = Object.entries(round.players).filter(([, p]) => p.points)
    .sort(([, a], [, b]) => b.points - a.points || a.elapsed - b.elapsed);
  const lines = ranked.flatMap(([id, p], i) => i < 10 || id === user
    ? [`**${i + 1}.** <@${id}> · **${p.points} pts** · ${(p.elapsed / 1000).toFixed(1)}s`] : []);
  return card(round, `## Today’s top scores\n${lines.join("\n") || "No solves yet. Be the first!"}`,
    round.players[user]?.points === undefined);
}

export function daily({ guildId, channels }, file, now = Date.now) {
  let round;
  let posting = false;

  function save() {
    try {
      writeFileSync(`${file}.tmp`, JSON.stringify(round), { mode: 0o600 });
      renameSync(`${file}.tmp`, file);
    } catch (error) {
      round = undefined;
      throw error;
    }
  }

  function today(time) {
    if (!round) {
      try {
        round = JSON.parse(readFileSync(file, "utf8"));
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
      }
    }
    const date = new Date(time).toISOString().slice(0, 10);
    if (round?.date !== date) {
      round = newRound(date, round);
      save();
    }
    return round;
  }

  async function announce(send) {
    const current = today(now());
    if (current.posted || posting) return;
    posting = true;
    try {
      await send(invitation(current));
      if (current === round) {
        current.posted = true;
        save();
      }
    } finally {
      posting = false;
    }
  }

  async function interact(interaction) {
    if (interaction.guildId !== guildId) return;
    const command = interaction.isChatInputCommand() && interaction.commandName === dailyCommand.name;
    const id = interaction.customId;
    if (!command && !id?.startsWith("daily:")) return;
    const reply = data => interaction.reply({ ...data, flags: MessageFlags.Ephemeral });
    if (!channels.has(interaction.channelId)) return reply({ content: "Use /daily in an Aris help channel." });
    const time = now();
    const current = today(time);
    const user = interaction.user.id;
    const player = current.players[user];
    if (id === `daily:scores:${current.date}` && interaction.isButton()) return reply(leaderboard(current, user));
    const play = id === `daily:play:${current.date}` && interaction.isButton();
    const guess = id === `daily:guess:${current.date}:${user}` && interaction.isModalSubmit();
    if (!command && !play && !guess) return reply({ content: "That round isn’t available. Run /daily to play." });
    if (player?.points !== undefined) return reply(result(current, player));
    if (command) return reply(invitation(current));
    if (play) {
      if (!player) {
        current.players[user] = { start: time };
        save();
      }
      return interaction.showModal(puzzle(current, user));
    }
    const [choice] = interaction.fields.getStringSelectValues("feature");
    if (!player || !current.choices.includes(choice)) return reply({ content: "Start your guess with /daily." });
    const shortcut = interaction.fields.getTextInputValue("shortcut") ?? "";
    const correct = choice === current.answer;
    player.elapsed = Math.max(0, time - player.start);
    player.speed = correct ? Math.max(0, 60 - Math.floor(player.elapsed / 1000)) : 0;
    player.bonus = correct && matchesShortcut(shortcut, features[current.answer]) ? 25 : 0;
    player.points = correct ? 100 + player.speed + player.bonus : 0;
    save();
    return reply(result(current, player));
  }

  return { interact, announce };
}
