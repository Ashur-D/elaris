import assert from "node:assert/strict";
import { test } from "node:test";
import { draft, quickDraft, release } from "./draft.mjs";
import { issues } from "./issues.mjs";
import { luna } from "./luna.mjs";

const description = "On higher than 60hz screens everything feels choppy and stutters on macOS";
const question = `Aris make an issue in GitHub pls \n\nmacOS \nv0.5.0 dev \n\n${description}`;
const fields = { kind: "bug", title: "Stuttering above 60 Hz", description, version: "0.5.0 dev", os: "macOS" };

test("a complete multiline Discord report goes straight to a confirmable preview without Luna", async () => {
  const ask = luna(() => assert.fail("no model call"));
  const { report } = await ask({ question, named: true, history: [] });
  assert.deepEqual(report, { ...fields, title: description, version: "0.5.0-dev", os: "macos" });
  const { offer } = issues({ guildId: "g", channels: new Set(["c"]) }, () => assert.fail("not confirmed"));
  const sent = await offer({ guildId: "g", channelId: "c", author: { id: "a" }, reply: async data => ({
    ...data, awaitMessageComponent: async () => ({ customId: "cancel", update() {} }),
  }) }, report);
  assert.match(sent.content, /Post this publicly[^]*Elaris: 0\.5\.0-dev\nOS: macos[^]*stutters/);
  assert.equal(sent.components[0].components[0].data.custom_id, "publish");
  assert.equal(quickDraft(question.replace("make", "do not make")), undefined);
  assert.match(quickDraft(question.replace(description, "Security bug: private key disclosed")), /privately/);
});

test("normalize build labels for chat and slash reports without accepting malformed versions", () => {
  for (const version of ["0.5.0-dev", "v0.5.0 dev", "v0.5.0 (dev)", "0.5.0 DEV"]) {
    assert.equal(release(version), "0.5.0-dev");
  }
  assert.equal(release("v0.4.0-beta.1"), "0.4.0-beta.1");
  for (const version of ["0.5", "v0.5.0.2", "0.5.0-foo!", "not 0.5.0", "latest"]) assert.equal(release(version), undefined);
});

test("a follow-up reuses the reporter’s own build, not the model’s guess or another member’s setup", async () => {
  const ask = luna(async () => `ISSUE ${JSON.stringify(fields)}`);
  const input = { question: "just file it", engaged: true, recent: "Pat: I have Linux 0.4.0",
    history: [{ role: "user", content: `${description}, v0.5.0 (dev)` }, { role: "assistant", content: "File it?" }] };
  assert.deepEqual((await ask(input)).report, { ...fields, version: "0.5.0-dev", os: "macos" });
  const missing = await ask({ ...input, history: [{ role: "user", content: "File a bug, it stutters on my Mac" }] });
  assert.match(missing, /exact version/);
  assert.doesNotMatch(missing, /your OS/);
  assert.match(draft(fields, "File a bug: stuttering in v0.5.0 dev"), /your OS/);
  assert.match(draft(fields, "File a bug: stuttering in 10.5.0 and 20.5.0 on Linux"), /exact version/);
  assert.match(draft(fields, "Report an XSS vulnerability on macOS 0.5.0"), /privately/);
});
