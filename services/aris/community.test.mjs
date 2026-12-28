import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { MessageFlags } from "discord.js";
import { arena, arenaCommand } from "./arena.mjs";
import { vote, voteCommand } from "./vote.mjs";

const scope = { guildId: "server", channels: new Set(["help", "support"]) };

function setup(t) {
  const dir = mkdtempSync(join(tmpdir(), "aris-community-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "state.json");
  let time = 100_000;
  const edits = [];
  const edit = async (channel, id, data) => {
    assert.equal(channel, "help");
    assert.equal(id, "board");
    edits.push(data);
  };
  const closed = new Set();
  return {
    edits, closed, advance(ms) { time += ms; },
    launch: (send = edit) => arena(scope, file, send, () => time),
    poll: () => vote(scope, file, { get: n => ({ state: closed.has(n) ? "closed" : "open" }) }),
    state: () => JSON.parse(readFileSync(file, "utf8")),
  };
}

function event(user, action, overrides = {}) {
  const command = !action.includes(":");
  const interaction = {
    guildId: "server", channelId: "help", id: "123", user: { id: user }, message: { id: "board" },
    commandName: command ? action : undefined, customId: command ? undefined : action,
    isChatInputCommand: () => command, isButton: () => !command && !overrides.values,
    isStringSelectMenu: () => !!overrides.values,
    reply: async data => {
      if (data.flags === MessageFlags.Ephemeral) interaction.private = data.content;
      else interaction.public = data;
      if (data.withResponse) return { resource: { message: interaction.message } };
    },
    update: async data => {
      assert.equal(data.flags, undefined);
      interaction.public = data;
    },
    followUp: async data => {
      assert.equal(data.flags, MessageFlags.Ephemeral);
      interaction.private = data.content;
    },
    ...overrides,
  };
  return interaction;
}

test("a public arena takes one private bet per member and pays out exactly once after restart", async t => {
  const game = setup(t);
  const arena = game.launch();
  const start = event("a", arenaCommand.toJSON().name);
  const duplicate = event("b", "arena");
  await Promise.all([arena.interact(start), arena.interact(duplicate)]);
  assert.match(start.public.content, /Feature Arena/);
  assert.ok(duplicate.private);
  const [left, right, stats] = start.public.components[0].toJSON().components;
  assert.notEqual(left.label, right.label);
  const repeat = event("a", right.custom_id);
  await arena.interact(event("a", left.custom_id));
  await arena.interact(repeat);
  assert.match(repeat.private, /already locked/);
  await arena.interact(event("b", right.custom_id));
  assert.deepEqual(game.state().match.bets, { a: 0, b: 1 });
  assert.equal(game.state().players.a.balance, 90);
  game.advance(60_000);
  const late = event("c", left.custom_id);
  await arena.interact(late);
  assert.match(late.private, /closed/);
  await arena.tick();
  assert.match(game.edits[0].content, /Bets locked/);
  assert.equal(game.edits[0].components[0].toJSON().components.length, 1);
  game.advance(8000);
  const offline = game.launch(async () => { throw new Error("offline"); });
  await assert.rejects(offline.tick(), /offline/);
  const { players, match } = game.state();
  assert.deepEqual(Object.values(players).map(p => p.balance).sort((a, b) => a - b), [90, 110]);
  assert.equal(players.a.wins + players.b.wins, 1);
  assert.equal(players.a.losses + players.b.losses, 1);
  const restarted = game.launch();
  await restarted.tick();
  await restarted.tick();
  assert.deepEqual(game.state().players, players);
  assert.equal(game.edits.length, 2);
  assert.match(game.edits[1].content, /Champion: .*1 of 2/s);
  assert.doesNotMatch(game.edits[1].content, /<@/);
  const mine = event("a", stats.custom_id);
  await restarted.interact(mine);
  assert.match(mine.private, /Latest bet/);
  const cooling = event("a", "arena");
  await restarted.interact(cooling);
  assert.match(cooling.private, /Watch the match.*Next battle/);
  game.advance(300_000);
  await restarted.interact(event("c", "arena", { id: "456" }));
  assert.equal(game.state().match.sides[0], match.winner);
  await restarted.interact(event("a", left.custom_id));
  assert.deepEqual(game.state().match.bets, {});
});

test("feature vote shares totals across cards, never voters, and allows switching and withdrawal", async t => {
  const game = setup(t);
  const poll = game.poll();
  const start = event("a", voteCommand.toJSON().name);
  await poll(start);
  assert.match(start.public.content, /Feature Vote/);
  assert.match(start.public.content, /0 votes/);
  const [menu, buttons] = start.public.components.map(row => row.toJSON().components);
  const [first, second] = menu[0].options;
  const pick = (user, option) => event(user, menu[0].custom_id, { values: [option.value] });
  const ballot = pick("a", first);
  await poll(ballot);
  assert.ok(ballot.private.includes(first.label));
  assert.match(ballot.public.content, /1 vote across/);
  assert.doesNotMatch(ballot.public.content, /your vote|<@/);
  await poll(pick("a", first));
  await poll(pick("a", second));
  const fromElsewhere = pick("b", second);
  fromElsewhere.channelId = "support";
  await poll(fromElsewhere);
  assert.match(fromElsewhere.public.content, /\*\*2\*\* · \[Dedicated New Tab page/);
  const restarted = game.poll();
  const refresh = event("c", buttons[0].custom_id);
  await restarted(refresh);
  assert.equal(refresh.public.content, fromElsewhere.public.content);
  const withdraw = event("b", buttons[1].custom_id);
  await restarted(withdraw);
  assert.match(withdraw.public.content, /1 vote across/);
  assert.deepEqual(game.state(), { a: second.value });
  game.closed.add(Number(second.value));
  const stale = pick("c", second);
  await restarted(stale);
  assert.match(stale.private, /no longer/);
  assert.match(stale.public.content, /0 votes/);
  assert.ok(!stale.public.content.includes(second.label));
});

test("community interactions respect the server and channel allowlist and ignore unrelated buttons", async t => {
  const game = setup(t);
  for (const [handle, name, action] of [
    [game.launch().interact, "arena", "arena:stats"], [game.poll(), "vote", "vote:remove"],
  ]) {
    for (const denied of [event("a", name, { guildId: "other" }), event("a", "publish"), event("a", "daily")]) {
      await handle(denied);
      assert.equal(denied.public, undefined);
      assert.equal(denied.private, undefined);
    }
    for (const kind of [name, action]) {
      const denied = event("a", kind, { channelId: "blocked" });
      await handle(denied);
      assert.match(denied.private, /help channel/);
      assert.equal(denied.public, undefined);
    }
  }
});
