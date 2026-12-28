import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { MessageFlags, ModalSubmitFields, ModalSubmitInteraction } from "discord.js";
import { daily, dailyCommand } from "./daily.mjs";
import { features, matchesShortcut } from "./features.mjs";

function setup(t) {
  const dir = mkdtempSync(join(tmpdir(), "aris-daily-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const file = join(dir, "daily.json");
  let time = Date.parse("2026-12-31T12:00:00Z");
  const launch = () => daily({ guildId: "server", channels: new Set(["help", "support"]) }, file, () => time);
  return {
    ...launch(), launch, advance(ms) { time += ms; },
    state: () => JSON.parse(readFileSync(file, "utf8")),
  };
}

function input(user, customId, overrides = {}) {
  return {
    guildId: "server", channelId: "help", user: { id: user }, customId,
    commandName: customId ? undefined : "daily",
    isChatInputCommand: () => !customId,
    isButton: () => !!customId && !overrides.fields,
    isModalSubmit: () => !!overrides.fields,
    showModal: modal => modal.toJSON(),
    update: data => {
      assert.equal(data.flags, undefined);
      return data;
    },
    followUp: data => {
      assert.equal(data.flags, MessageFlags.Ephemeral);
      return data;
    },
    reply: data => {
      assert.equal(data.flags, customId || overrides.channelId === "other" ? MessageFlags.Ephemeral : undefined);
      return data;
    },
    ...overrides,
  };
}

function button(card, label) {
  return card.components?.[0].toJSON().components.find(b => b.label === label)?.custom_id;
}

function submit(user, modal, choice, shortcut = "") {
  const [, select, text] = modal.components;
  const fields = new ModalSubmitFields([
    { ...select, component: { ...select.component, values: [choice] } },
    { ...text, component: { ...text.component, value: shortcut } },
  ].map(component => ModalSubmitInteraction.transformComponent(component)));
  return input(user, modal.custom_id, { fields });
}

test("daily opens the same three private clues and six choices for every player", async t => {
  const game = setup(t);
  assert.equal(dailyCommand.toJSON().name, "daily");
  const lobby = await game.interact(input("one"));
  const play = button(lobby, "Play");
  const scores = button(lobby, "Refresh scores");
  assert.match((await game.interact(input("one", scores))).content, /No solves/);
  const first = await game.interact(input("one", play));
  const second = await game.interact(input("two", play, { channelId: "support" }));
  assert.deepEqual(first.components, second.components);
  assert.notEqual(first.custom_id, second.custom_id);
  const [clues, select, shortcut] = first.components;
  assert.equal(clues.content.split("\n").length, 3);
  const options = new Set(select.component.options.map(o => o.value));
  assert.equal(options.size, 6);
  assert.ok(options.has(game.state().answer));
  assert.equal(select.component.required, true);
  assert.equal(shortcut.component.required, false);
});

test("reopening and restarting preserve the clock, bonus and one submission across channels", async t => {
  const game = setup(t);
  const play = button(await game.interact(input("one")), "Play");
  const modal = await game.interact(input("one", play));
  const { answer, choices } = game.state();
  game.advance(5000);
  const restarted = game.launch();
  assert.deepEqual(await restarted.interact(input("one", play)), modal);
  game.advance(7800);
  const correct = submit("one", modal, answer, `Command+${features[answer].shortcut}`);
  correct.update = data => {
    assert.match(data.content, /<@one>.*173 pts/);
    assert.ok(!data.content.includes(answer));
    assert.deepEqual(data.allowedMentions, { parse: [] });
  };
  const wrong = submit("one", modal, choices.find(name => name !== answer));
  const [result, duplicate] = await Promise.all([restarted.interact(correct), restarted.interact(wrong)]);
  assert.match(result.content, /173 points/);
  assert.match(result.content, /48 speed \+ 25 shortcut/);
  assert.equal(button(result, "Play"), undefined);
  assert.equal(duplicate.content, result.content);
  const shared = await game.launch().interact(input("one", undefined, { channelId: "support" }));
  assert.ok(!shared.content.includes(answer));
  assert.equal((await game.launch().interact(input("one", button(shared, "Play"), { channelId: "support" }))).content,
    result.content);
  assert.ok(!JSON.stringify(game.state()).includes("Command+"));
});

test("speed bottoms out, wrong guesses stay at zero and the leaderboard is spoiler-free", async t => {
  const game = setup(t);
  const lobby = await game.interact(input("slow"));
  const play = button(lobby, "Play");
  const slow = await game.interact(input("slow", play));
  const { answer, choices } = game.state();
  game.advance(90_000);
  const result = await game.interact(submit("slow", slow, answer));
  assert.match(result.content, /100 points/);
  const fast = await game.interact(input("fast", play));
  game.advance(2000);
  assert.match((await game.interact(submit("fast", fast, answer, "wrong"))).content, /158 points/);
  const miss = await game.interact(input("miss", play));
  const other = choices.find(name => name !== answer);
  const lost = await game.interact(submit("miss", miss, other, `Ctrl+${features[answer].shortcut}`));
  assert.match(lost.content, /0 points/);
  assert.ok(lost.content.includes(answer));
  assert.equal((await game.interact(submit("miss", miss, answer))).content, lost.content);
  const scores = await game.interact(input("slow", button(lobby, "Refresh scores")));
  assert.match(scores.content, /<@fast>.*158 pts.*\n.*<@slow>.*100 pts/);
  assert.doesNotMatch(scores.content, /<@miss>/);
  assert.ok(!scores.content.includes(answer));
});

test("ignores other interactions and rejects wrong channels, other players and expired guesses", async t => {
  const game = setup(t);
  assert.equal(await game.interact(input("a", undefined, { commandName: "issue" })), undefined);
  assert.equal(await game.interact(input("a", "publish")), undefined);
  assert.equal(await game.interact(input("a", undefined, { guildId: "other" })), undefined);
  const play = button(await game.interact(input("a")), "Play");
  assert.match((await game.interact(input("a", play, { channelId: "other" }))).content, /help channel/);
  const modal = await game.interact(input("a", play));
  const { answer } = game.state();
  assert.match((await game.interact(submit("b", modal, answer))).content, /isn’t available/);
  game.advance(12 * 3600_000);
  assert.match((await game.interact(submit("a", modal, answer))).content, /isn’t available/);
  assert.match((await game.interact(input("a", play))).content, /isn’t available/);
  assert.deepEqual(game.state().players, {});
  assert.notEqual(game.state().answer, answer);
  assert.ok(button(await game.interact(input("a")), "Play"));
});

test("automatic invitations retry failed sends, survive restarts and rotate the whole deck", async t => {
  const game = setup(t);
  await assert.rejects(game.announce(async () => { throw new Error("offline"); }), /offline/);
  const posts = [];
  const send = async card => posts.push(card);
  const answers = new Set();
  for (const feature of Object.values(features)) {
    assert.equal(feature.clues.length, 3);
    await Promise.all([game.announce(send), game.announce(send)]);
    await game.launch().announce(send);
    answers.add(game.state().answer);
    game.advance(86400_000);
  }
  assert.equal(posts.length, Object.keys(features).length);
  assert.deepEqual(answers, new Set(Object.keys(features)));
  assert.ok(button(posts[0], "Play"));
  assert.ok(button(posts[0], "Refresh scores"));
});

test("shortcuts accept macOS symbols and Linux names but require the right keys", () => {
  for (const feature of Object.values(features)) {
    assert.ok(matchesShortcut(`Cmd+${feature.shortcut}`, feature));
    assert.ok(matchesShortcut(`Ctrl+${feature.shortcut}`, feature));
    assert.ok(!matchesShortcut("", feature));
  }
  assert.ok(matchesShortcut("⇧⌘T", features["Reopen closed tab"]));
  assert.ok(matchesShortcut("control - shift - t", features["Reopen closed tab"]));
  assert.ok(matchesShortcut("command option n", features["New space"]));
  assert.ok(matchesShortcut("⌥⌘N", features["New space"]));
  assert.ok(matchesShortcut("Ctrl+backslash", features["Split View"]));
  assert.ok(!matchesShortcut("Ctrl+T", features["Reopen closed tab"]));
  assert.ok(!matchesShortcut("Ctrl+Shift+P", features.Peek));
});
