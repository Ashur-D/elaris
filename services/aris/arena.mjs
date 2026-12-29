import { randomInt } from "node:crypto";
import { ActionRowBuilder, ButtonBuilder, ButtonStyle, MessageFlags, SlashCommandBuilder } from "discord.js";
import { gameStore } from "./game-store.mjs";
import { announce } from "./voice.mjs";

export const arenaCommand = new SlashCommandBuilder()
  .setName("arena")
  .setDescription("Start a Feature Arena battle or find the current match. Play points only.");

const fighters = {
  "Peek": ["The Hit-and-Run Tab", "pops out of a link and lands a surprise jab"],
  "Split View": ["The Great Divider", "splits the ring in half and attacks from both sides"],
  "Command palette": ["The Keymaster", "types >uppercut and hits Enter"],
  "Pinned tabs": ["The Immovable Object", "pins the opposition to the toolbar"],
  "Hibernation": ["The Nap Champion", "puts the entire front row to sleep"],
  "Spaces": ["The Dimension Hopper", "dodges into another workspace and swings back"],
  "Sidebar": ["The Vanishing Wall", "slides out of hiding for a body slam"],
  "Tab archive": ["The Comeback Kid", "summons an army of closed tabs"],
  "Shields": ["The Block Party", "blocks a punch and 47 trackers"],
  "Private window": ["The Phantom", "lands a hit and leaves no history"],
};

const stake = 10;
const cooldown = 5 * 60_000;
const pick = list => list[randomInt(list.length)];
const timestamp = time => `<t:${Math.floor(time / 1000)}:R>`;

function matchup(id, channel, time, champion) {
  const names = Object.keys(fighters);
  const left = champion ?? pick(names);
  const right = pick(names.filter(name => name !== left));
  return { id, channel, sides: [left, right], bets: {}, close: time + 60_000, hits: [] };
}

function board(match) {
  const { sides, hits, bets, close, winner } = match;
  const lines = ["## Feature Arena", `### ${sides.join("   vs   ")}`];
  const row = new ActionRowBuilder();
  if (!hits.length) {
    for (const [i, name] of sides.entries()) {
      lines.push(`**${name}** · *${fighters[name][0]}*`);
      row.addComponents(new ButtonBuilder().setStyle(ButtonStyle.Primary)
        .setCustomId(`arena:${match.id}:${i}`).setLabel(`${stake} on ${name}`));
    }
    lines.push("", `Bets close ${timestamp(close)}. First to two hits wins. Each hit is a coin flip.`,
      `Start with 100 play points. Stake ${stake} once. Winners get ${stake * 2} back.`);
  } else {
    const scores = [0, 0];
    for (const hit of hits) {
      scores[hit]++;
      const name = sides[hit];
      lines.push(`\`${scores.join(" : ")}\` **${name}** ${fighters[name][1]}!`);
    }
    if (winner) {
      const picks = Object.values(bets);
      const won = picks.filter(side => sides[side] === winner).length;
      lines.push(`### Champion: ${winner} · ${fighters[winner][0]}`,
        picks.length ? `${won} of ${picks.length} backed the champion. Each win pays ${stake * 2} points.` :
          "No bets this time. Even the referee was asleep.",
        `Next challenger: run \`/arena\` ${timestamp(close + cooldown)}.`);
    } else lines.push("**Bets locked.** The battle is on!");
  }
  row.addComponents(new ButtonBuilder().setCustomId("arena:stats").setLabel("My stats").setStyle(ButtonStyle.Secondary));
  return { content: lines.join("\n"), components: [row] };
}

function scorecard(player, match, user) {
  const { balance = 100, wins = 0, losses = 0 } = player ?? {};
  const side = match?.bets[user];
  const lines = [`**${balance} play points** · ${wins} wins · ${losses} losses`];
  if (side !== undefined) {
    const name = match.sides[side];
    const outcome = !match.winner ? "pending" : name === match.winner ? `won +${stake}` : `lost ${stake}`;
    lines.push(`Latest bet: ${name} · ${outcome}`);
  }
  if (!balance && match?.winner) lines.push("Out of points? Your next match comes with a free stake.");
  return lines.join("\n");
}

export function arena({ guildId, channels, silence }, file, edit, now = Date.now, speak = announce) {
  const { read, save } = gameStore(file);
  let opening = false;
  let editing = false;
  let retryAt = 0;

  async function interact(interaction) {
    if (interaction.guildId !== guildId) return;
    const command = interaction.isChatInputCommand() && interaction.commandName === arenaCommand.name;
    const id = interaction.customId;
    if (!command && !id?.startsWith("arena:")) return;
    const tell = content => interaction.reply({ content, flags: MessageFlags.Ephemeral });
    if (!channels.has(interaction.channelId)) return tell("Use /arena in an Aris help channel.");
    const state = read();
    const { match } = state;
    const time = now();
    const user = interaction.user.id;
    if (command) {
      if (opening) return tell("The fighters are entering the ring. Check the channel in a moment.");
      if (match && (!match.winner || time < match.close + cooldown)) {
        const link = `https://discord.com/channels/${guildId}/${match.channel}/${match.message}`;
        const next = match.winner ? ` Next battle ${timestamp(match.close + cooldown)}.` : "";
        return tell(`[Watch the match](<${link}>)${next}`);
      }
      opening = true;
      try {
        const next = matchup(interaction.id, interaction.channelId, time, match?.winner);
        const sent = await interaction.reply({ ...board(next), withResponse: true });
        next.message = sent.resource.message.id;
        state.match = next;
        state.players ??= {};
        save();
      } finally {
        opening = false;
      }
      return;
    }
    if (!interaction.isButton()) return;
    const player = state.players?.[user];
    if (id === "arena:stats") return tell(scorecard(player, match, user));
    if (!match || interaction.message.id !== match.message || time >= match.close) {
      return tell("Betting is closed. Use /arena to find the latest battle.");
    }
    const side = match.sides.findIndex((_, i) => id === `arena:${match.id}:${i}`);
    if (side < 0) return tell("That bet isn’t available.");
    if (match.bets[user] !== undefined) return tell(`Bet already locked.\n${scorecard(player, match, user)}`);
    const account = state.players[user] ??= { balance: 100, wins: 0, losses: 0 };
    account.balance = Math.max(stake, account.balance) - stake;
    match.bets[user] = side;
    save();
    return tell(`Locked in **${stake} on ${match.sides[side]}**. You have ${account.balance} play points left.`);
  }

  async function tick() {
    const { match, players } = read();
    if (editing || !match || match.finished || now() < match.close) return;
    const due = 1 + Math.floor((now() - match.close) / 4000);
    while (!match.winner && match.hits.length < due) {
      const hit = randomInt(2);
      match.hits.push(hit);
      if (match.hits.filter(side => side === hit).length === 2) {
        match.winner = match.sides[hit];
        for (const [user, side] of Object.entries(match.bets)) {
          if (side === hit) {
            players[user].balance += stake * 2;
            players[user].wins++;
          } else players[user].losses++;
        }
      }
      save();
    }
    if (match.shown === match.hits.length || !channels.has(match.channel) || silence?.active(match.channel) || now() < retryAt) return;
    editing = true;
    try {
      const updated = await edit(match.channel, match.message, board(match));
      match.shown = match.hits.length;
      match.finished = !!match.winner;
      save();
      if (match.finished && updated?.channel && !silence?.active(match.channel)) {
        await speak(updated.channel, match.winner).catch(() => console.warn("Arena voice note unavailable."));
      }
    } catch (error) {
      retryAt = now() + 60_000;
      throw error;
    } finally {
      editing = false;
    }
  }

  return { interact, tick };
}
