import { test } from "node:test";
import assert from "node:assert/strict";
import { MessageFlags, MessageType } from "discord.js";
import { chat } from "./chat.mjs";
import { command, issues } from "./issues.mjs";
import { luna } from "./luna.mjs";
import { handle } from "../feedback/worker.mjs";
import { issueContent } from "../feedback/github.mjs";

const scope = { guildId: "server", channels: new Set(["support", "help"]) };
const user = { id: "person" };
const bot = { id: "123", bot: true };

function message(overrides = {}) {
  return {
    type: MessageType.Default, guildId: "server", channelId: "support", client: { user: bot },
    author: user, content: "How do I import bookmarks?", mentions: { users: new Set() },
    reply: async value => value,
    ...overrides,
  };
}

test("unpinged questions use Luna with local guides; replies and mentions use scoped history", async () => {
  const calls = [];
  const replies = [];
  const ask = luna("fixture", async (url, options) => {
    assert.equal(url, "https://api.openai.com/v1/responses");
    assert.equal(options.headers.Authorization, "Bearer fixture");
    calls.push(JSON.parse(options.body));
    return Response.json({ output: [
      { type: "reasoning" },
      { type: "message", content: [{ type: "output_text", text: "Try Settings → Bookmarks." }] },
    ] });
  });
  const send = chat(scope, ask);
  await send(message({ reply: async result => {
    replies.push(result);
    return { id: "first" };
  } }));
  assert.equal(replies[0].content, "Try Settings → Bookmarks.");
  assert.equal(calls[0].model, "gpt-6-luna");
  assert.equal(calls[0].store, false);
  assert.match(calls[0].instructions, /docs\/browser-import.md/);
  assert.match(calls[0].instructions, /SKIP/);
  await send(message({
    type: MessageType.Reply, mentions: { repliedUser: bot }, reference: { messageId: "first" }, content: "From Arc too?",
  }));
  assert.match(calls[1].instructions, /addressed directly/);
  assert.deepEqual(calls[1].input, [
    { role: "user", content: "How do I import bookmarks?" },
    { role: "assistant", content: replies[0].content },
    { role: "user", content: "From Arc too?" },
  ]);
  await send(message({ channelId: "help", mentions: { users: new Set([bot.id]) }, content: "<@123> Hello" }));
  assert.deepEqual(calls[2].input, [{ role: "user", content: "Hello" }]);
  assert.match(calls[2].instructions, /addressed directly/);
  await send(message({ author: { id: "other" } }));
  assert.equal(calls[3].input.length, 1);
});

test("a new member replying to Aris gets the public answer as context, not the original user's history", async () => {
  let input;
  const send = chat(scope, async request => { input = request; return "Try the Linux package."; });
  await send(message({ content: "My Mac is an M2" }));
  await send(message({
    author: { id: "other" }, content: "And for Linux?", type: MessageType.Reply,
    mentions: { repliedUser: bot }, reference: { messageId: "older" },
    fetchReference: async () => ({ author: bot, content: "Download the DMG." }),
  }));
  assert.deepEqual(input.history, [{ role: "assistant", content: "Download the DMG." }]);
});

test("never forwards bots, webhooks, DMs, other channels or replies between people", async () => {
  let count = 0;
  const send = chat(scope, async () => { count++; });
  for (const overrides of [
    { author: bot }, { webhookId: "hook" }, { channelId: "private" }, { guildId: null },
    { guildId: "another" }, { content: "" }, { type: MessageType.Reply, mentions: { repliedUser: user, users: new Set() } },
  ]) await send(message(overrides));
  assert.equal(count, 0);
});

test("chatter stays silent and even an overlong model answer stays short", async () => {
  const replies = [];
  const reply = result => {
    replies.push(result);
    return { id: "answer" };
  };
  const ask = luna("fixture", async () => Response.json({
    output: [{ type: "message", content: [{ type: "output_text", text: "SKIP" }] }],
  }));
  await chat(scope, ask)(message({ content: "lunch time", reply }));
  assert.equal(replies.length, 0);
  await chat(scope, async () => "Long reply. ".repeat(100))(message({ reply }));
  assert.ok(replies[0].content.length <= 350);
  assert.equal(replies[0].flags, MessageFlags.SuppressEmbeds);
});

test("rate limits per user and server before calling Luna, then resets", async () => {
  let time = 0;
  let count = 0;
  const send = chat(scope, async () => { count++; }, () => time);
  for (let i = 0; i < 7; i++) await send(message());
  assert.equal(count, 6);
  for (let i = 0; i < 30; i++) await send(message({ author: { id: String(i) } }));
  assert.equal(count, 30);
  time += 60000;
  await send(message());
  assert.equal(count, 31);
});

const fields = {
  kind: "bug", title: "Tabs lose focus", description: "Close one of two tabs.",
  version: "0.1.0-beta.1", os: "linux",
};

function interaction(choice, values = fields) {
  const replies = [];
  const record = data => replies.push(data);
  return {
    replies, guildId: "server", channelId: "support", commandName: "issue", user,
    isChatInputCommand: () => true,
    options: { getString: key => values[key] },
    editReply: record,
    reply: async data => {
      record(data);
      const awaitMessageComponent = async ({ filter }) => {
        if (!choice || !filter({ user })) throw new Error("timeout");
        return { customId: choice, update: record };
      };
      return { resource: { message: { awaitMessageComponent } } };
    },
  };
}

test("only the author's confirmation sends the previewed fields through the feedback Worker", async () => {
  assert.deepEqual(command.toJSON().options.map(o => o.name), Object.keys(fields));
  const run = interaction("publish");
  const url = "https://github.com/obliqueco/elaris/issues/123";
  let posted;
  const submit = issues(scope, async (target, options) => {
    assert.equal(target, "https://elaris-feedback.theoslater1.workers.dev/v1/report");
    assert.match(run.replies.at(-1).content, /Posting/);
    const request = new Request(target, options);
    request.headers.set("CF-Connecting-IP", "192.0.2.1");
    return handle(request, {
      FEEDBACK_ENABLED: "1", FEEDBACK_RATE_KEY: "fixture",
      LIMITER: { idFromName: () => "v1", get: () => ({ fetch: () => new Response(null, { status: 204 }) }) },
    }, async (_, report) => {
      posted = report;
      return url;
    });
  });
  await submit(run);
  assert.deepEqual(posted, fields);
  const preview = run.replies[0];
  assert.ok(preview.flags & MessageFlags.Ephemeral);
  assert.match(preview.content, /publicly/);
  assert.ok(preview.content.includes(issueContent(fields).body));
  assert.equal(run.replies.at(-1).content, `Filed: <${url}>`);
  const duplicate = interaction("publish");
  await submit(duplicate);
  assert.match(duplicate.replies[0].content, /wait 10 minutes/);
});

test("cancellation, expiry, other users, invalid versions and disallowed channels cannot publish", async () => {
  let count = 0;
  const submit = issues(scope, async () => { count++; });
  for (const run of [
    interaction("cancel"), interaction(null), { ...interaction("publish"), user: { id: "someone-else" } },
    interaction("publish", { ...fields, version: "unknown" }), { ...interaction("publish"), channelId: "private" },
  ]) await submit(run);
  assert.equal(count, 0);
});

test("does not repeat ambiguous submissions or relay arbitrary links", async () => {
  for (const status of [201, 429, 503]) {
    const run = interaction("publish");
    let attempts = 0;
    await issues(scope, async () => {
      attempts++;
      return Response.json({ url: "https://example.org" }, { status });
    })(run);
    assert.equal(attempts, 1);
    assert.match(run.replies.at(-1).content, status === 429 ? /limit/ : /before retrying/);
  }
});
