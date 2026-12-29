import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { MessageFlags, MessagePayload, MessageType } from "discord.js";
import { arena } from "./arena.mjs";
import { chat } from "./chat.mjs";
import { luna } from "./luna.mjs";
import { announce, pickVoice, voiceReplies, voices } from "./voice.mjs";

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), "aris-voice-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return join(dir, "test.json");
}

test("a prepared voice note is one Discord voice attachment with duration and waveform, or silent if missing", async t => {
  const file = fixture(t);
  const channel = { client: { options: {} }, send: t.mock.fn() };
  await announce(channel, "Peek", file);
  const audio = Buffer.from("OggS");
  const waveform = Buffer.from([0, 100, 255, 4]).toString("base64");
  writeFileSync(file, JSON.stringify({ Peek: { audio: audio.toString("base64"), duration: 4.2, waveform } }));
  await announce(channel, "Sidebar", file);
  await announce(channel, "Peek", file);
  assert.equal(channel.send.mock.callCount(), 1);
  const [data] = channel.send.mock.calls[0].arguments;
  const payload = MessagePayload.create(channel, data).resolveBody();
  await payload.resolveFiles();
  assert.equal(payload.body.flags, MessageFlags.IsVoiceMessage);
  assert.equal(payload.body.content, undefined);
  assert.equal(payload.body.attachments.length, 1);
  assert.equal(payload.body.attachments[0].waveform, waveform);
  assert.equal(payload.body.attachments[0].duration_secs, 4.2);
  assert.equal(payload.files[0].name, "voice-message.ogg");
  assert.deepEqual(payload.files[0].data, audio);
});

test("a victory is announced only after the final card and saved payout, with no retry on audio failure", async t => {
  const file = fixture(t);
  const channel = { id: "help" };
  const match = { channel: "help", message: "board", sides: ["Peek", "Sidebar"], close: 1000, bets: { a: 0 }, hits: [] };
  writeFileSync(file, JSON.stringify({ match, players: { a: { balance: 90, wins: 0, losses: 0 } } }));
  let time = 1000;
  const edits = [];
  const speak = t.mock.fn(async () => { throw new Error("Missing permission"); });
  const edit = async (id, message, data) => {
    edits.push(data.content);
    return { channel };
  };
  const launch = () => arena({ channels: new Set(["help"]) }, file, edit, () => time, speak);
  const game = launch();
  await game.tick();
  assert.equal(speak.mock.callCount(), 0);
  time += 8000;
  await game.tick();
  const state = JSON.parse(readFileSync(file));
  assert.equal(state.match.finished, true);
  assert.ok(edits.at(-1).includes(`Champion: ${state.match.winner}`));
  assert.equal(state.players.a.balance, state.match.winner === "Peek" ? 110 : 90);
  await launch().tick();
  assert.equal(edits.length, 2);
  assert.equal(speak.mock.callCount(), 1);
  assert.deepEqual(speak.mock.calls[0].arguments, [channel, state.match.winner]);
});

const unlimited = { busy: () => false, asked() {}, chattedOut: () => false, chatted() {}, block() {}, refuse: () => false, remind: () => false };

function conversation(render) {
  let time = 100_000;
  let answer;
  const sent = [];
  const spoken = [];
  const asked = [];
  const cast = [];
  const now = () => time;
  const voice = voiceReplies(now, render ?? (async (text, ...voice) => {
    spoken.push(text);
    cast.push(voice.filter(Boolean).join(" "));
    return { duration: 1, waveform: "AA==", audio: "T2dnUw==" };
  }));
  const send = chat({ guildId: "server", channels: new Set(["help", "general"]) },
    luna(async input => { asked.push(input); return answer; }), undefined, now, { voice, limit: unlimited });
  function message(content, channelId = "help") {
    return {
      type: MessageType.Default, guildId: "server", channelId, content,
      client: { user: { id: "bot" } }, author: { id: "member" }, mentions: { users: new Set() },
      channel: { sendTyping: async () => {}, send: async data => sent.push(data) },
      reply: async data => { sent.push(data); return { id: "reply" }; },
    };
  }
  return {
    sent, spoken, asked, cast, advance(ms) { time += ms; },
    ask(content, response, channel) {
      answer = response;
      return send(message(content, channel));
    },
    catchUp() {
      answer = "VOICE: Here's my delayed answer.";
      return send.catchUp([{ ...message("Aris, voice note please"), id: "missed", createdTimestamp: time }], time - 1000);
    },
  };
}

test("requested speech replaces the public text, reads only the answer, and bypasses the spontaneous cooldown", async () => {
  const chat = conversation();
  await chat.ask("Aris, celebrate!", "VOICE: We did it!");
  await chat.ask("Aris, send a voice note explaining Peek", "Try **Shift-click** on a link. https://example.org");
  await chat.ask("Aris, read that out loud", "Shift-click a link.");
  assert.deepEqual(chat.spoken, ["We did it!", "Try Shift-click on a link.", "Shift-click a link."]);
  assert.equal(chat.sent.length, 3);
  for (const data of chat.sent) {
    assert.equal(data.content, undefined);
    assert.equal(data.flags, MessageFlags.IsVoiceMessage);
    assert.equal(data.files.length, 1);
  }
});

test("control words never show up in a message, and asking for a voice message works without a ping", async () => {
  const chat = conversation();
  await chat.ask("Aris, are you there?", "CHAT Yep.");
  await chat.ask("Explain that in a voice message", "VOICE CHAT Here you go!");
  await chat.ask("new voice", "VOICE BAD, I should have asked.");
  await chat.ask("Aris, voice note please", "VOICE UNSURE I don't know that one.");
  await chat.ask("ok", "VOICE SKIP");
  assert.deepEqual(chat.spoken, ["Here you go!", "I don't know that one."]);
  assert.deepEqual(chat.sent.map(data => data.content), ["Yep.", undefined, "I should have asked.", undefined]);
});

test("Aris picks a voice, keeps it for the channel, and can say which ones it has", async () => {
  const chat = conversation();
  await chat.ask("Aris, say hi as Oscar", "VOICE Oscar: Hi there!");
  await chat.ask("Aris, say something in a voice message", "Here you go.");
  await chat.ask("Aris, say hi in a German accent", "VOICE Lena DE: Hallo zusammen.");
  await chat.ask("Aris, use another voice", "jonas: BAD Is this better?");
  await chat.ask("Aris, send a voice message", "VOICE: Hello.", "general");
  assert.deepEqual(chat.spoken, ["Hi there!", "Here you go.", "Hallo zusammen.", "Is this better?", "Hello."]);
  assert.deepEqual(chat.cast, ["Oscar en", "Oscar", "Lena de", "Jonas en", "en"]);
  assert.match(chat.asked[1].rules, /keep Oscar, the last one/);
  await chat.ask("Aris, what voices do you have?", "Amelia and Oscar, for a start.");
  assert.equal(chat.sent.at(-1).content, "Amelia and Oscar, for a start.");
  assert.match(chat.asked.at(-1).rules, /You have 22 voices[^]*English: Amelia \(female\), Oscar \(male\); German: Lena/);
  assert.deepEqual(pickVoice("Oscar is a good name: yes"), { text: "Oscar is a good name: yes", speaker: undefined, language: "en" });
  const { mode } = voiceReplies(Date.now, async () => {});
  assert.deepEqual(["say hi to Felix", "list your voices", "can you use a different voice", "talk like Giulia", "read it in Marco's voice", "switch to Kenji"].map(mode),
    ["optional", "optional", "requested", "requested", "requested", "requested"]);
  assert.equal(Object.keys(voices).length, 22);
});

test("spontaneous speech is scoped, rate limited and never replays missed chat or text-only replies", async () => {
  const chat = conversation();
  await chat.ask("Aris, good news!", "VOICE: Nice!");
  await chat.ask("Aris, another joke?", "VOICE: Knock knock.");
  await chat.ask("Aris, another joke?", "VOICE: Hello!", "general");
  chat.advance(30 * 60_000);
  await chat.ask("Aris, text only please", "VOICE: No audio.");
  await chat.ask("How does Peek work?", "VOICE: Shift-click a link.");
  await chat.ask("Aris, hello!", "VOICE: Welcome back.");
  await chat.catchUp();
  assert.deepEqual(chat.spoken, ["Nice!", "Hello!", "Welcome back."]);
  assert.ok(chat.sent.every(data => !data.content?.startsWith("VOICE:")));
  assert.equal(chat.sent.at(-1).content, "Here's my delayed answer.");
});

test("voice generation failures leave the text reply intact", async () => {
  const chat = conversation(async () => { throw new Error("offline"); });
  await chat.ask("Aris, send me a voice message", "Hi there!");
  assert.deepEqual(chat.sent.map(data => data.content), ["Hi there!"]);
});
