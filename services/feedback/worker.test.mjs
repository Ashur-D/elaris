import { test } from "node:test";
import assert from "node:assert/strict";
import { generateKeyPairSync } from "node:crypto";
import { createIssue, issueContent } from "./github.mjs";
import { FeedbackLimiter, handle, validate } from "./worker.mjs";

const report = {
  kind: "bug",
  title: "A tab loses focus",
  description: "Open a tab and return to it.",
  version: "0.1.0-beta.1",
  os: "linux",
  public: true,
};
const request = (value = report) => new Request("https://elaris-feedback.theoslater1.workers.dev/v1/report", {
  method: "POST",
  headers: { "Content-Type": "application/json", "CF-Connecting-IP": "192.0.2.1" },
  body: JSON.stringify(value),
});
const expected = "https://github.com/obliqueco/elaris/issues/123";
function environment(status = 204) {
  return {
    FEEDBACK_ENABLED: "1",
    FEEDBACK_RATE_KEY: "fixture-only",
    LIMITER: {
      idFromName: () => "test",
      get: () => ({
        fetch: (_url, init) => {
          assert.match(init.body, /^[a-f0-9]{64}$/);
          return new Response(null, { status });
        },
      }),
    },
  };
}

test("publishes only approved report fields and returns the issue link", async () => {
  const response = await handle(request(), environment(), async (_env, value) => {
    assert.deepEqual(value, validate(report));
    return expected;
  });
  assert.equal(response.status, 201);
  assert.deepEqual(await response.json(), { url: expected });
  assert.equal(response.headers.get("Cache-Control"), "no-store");
});

test("only suggestions can omit setup, without publishing placeholders or extra fields", async () => {
  const suggestion = { kind: "suggestion", title: "Extension shortcuts", description: "Bind a key to an extension action.", public: true };
  let ticket;
  const response = await handle(request(suggestion), environment(), async (_, value) => {
    ticket = issueContent(value);
    return expected;
  });
  assert.equal(response.status, 201);
  assert.deepEqual(ticket, {
    title: "[Feedback] Extension shortcuts",
    body: `<p>${suggestion.description}</p>\n\n---\n\nSubmitted from Elaris.`,
  });
  assert.ok(validate({ ...report, kind: "suggestion" }));
  for (const extra of [{ kind: "bug" }, { public: false }, { os: "linux" }, { version: "0.1.0" }, { author: "someone" }]) {
    assert.equal(validate({ ...suggestion, ...extra }), null);
  }
});

test("puts the version and OS below the report for prerelease and stable builds", async () => {
  for (const version of ["0.1.0-alpha.7", "0.1.0-beta.1", "0.1.0", "0.1.0-dev.1"]) {
    let ticket;
    const response = await handle(request({ ...report, version }), environment(), async (_env, value) => {
      ticket = issueContent(value);
      return expected;
    });
    assert.equal(response.status, 201);
    assert.equal(ticket.body, `<p>${report.description}</p>\n\n---\n\nSubmitted from Elaris.\n\nElaris: ${version}\nOS: ${report.os}`);
  }
});

test("refuses missing consent, extra metadata and oversized bodies before GitHub", async () => {
  const submit = () => assert.fail("should not publish");
  for (const invalid of [
    { ...report, public: false },
    { ...report, url: "https://example.org/" },
    { ...report, title: "line\nline" },
    { ...report, description: "x".repeat(9000) },
  ]) {
    const r = await handle(request(invalid), environment(), submit);
    assert.equal(r.status, 400);
  }
  assert.equal((await handle(request(), {}, submit)).status, 503);
  assert.equal((await handle(request(), environment(429), submit)).status, 429);
});

test("does not disclose provider errors", async () => {
  const response = await handle(request(), environment(), () => { throw new Error("secret"); });
  assert.equal(response.status, 503);
  assert.deepEqual(await response.json(), { error: "unavailable", reason: "internal" });
});

test("reports only fixed failure reason codes", async () => {
  for (const [message, reason] of [["github_401", "github_401"], ["not_configured", "not_configured"], ["token abc", "internal"]]) {
    const response = await handle(request(), environment(), () => { throw new Error(message); });
    assert.deepEqual(await response.json(), { error: "unavailable", reason });
  }
});

test("long reports wrap as prose and keep the author's line breaks", () => {
  const line = "Select a favourite tab, switch to an existing tab and close that tab. ".repeat(4).trim();
  const ticket = issueContent(validate({ ...report, description: `${line}\r\n\r\n    Expected: return to the favourite.` }));
  assert.ok(ticket.body.includes(`<p>${line}<br><br>    Expected: return to the favourite.</p>`));
});

test("keeps mentions, references, markup and HTML inert in the GitHub issue", () => {
  const description = "@org/team #123 GH-1179 gh-42\n# Heading\n```\n</p><img src=x> &lt;tag&gt;\n![image](https://example.org)";
  const ticket = issueContent(validate({ ...report, title: "@name", description }));
  assert.equal(ticket.title, "[Bug] ＠name");
  assert.ok(ticket.body.includes("<p><span>@</span>org/team <span>#</span>123 " +
    "<span>GH-</span>1179 <span>gh-</span>42<br># Heading<br>```<br>" +
    "&lt;/p&gt;&lt;img src=x&gt; &amp;lt;tag&amp;gt;<br>![image](https://example.org)</p>"));
});

test("keeps full GitHub issue and pull request URLs as plain text", () => {
  const repo = "https://github.com/obliqueco/elaris";
  const description = `${repo}/issues/1179 ${repo}/pull/1210`;
  const ticket = issueContent(validate({ ...report, description }));
  assert.ok(ticket.body.includes(`<p>${repo}<span>/issues/</span>1179 ${repo}<span>/pull/</span>1210</p>`));
});

test("limits each source and the whole repository's daily intake", async () => {
  const map = new Map();
  const storage = {
    transaction: fn => fn({
      get: name => structuredClone(map.get(name)),
      put: (name, value) => map.set(name, structuredClone(value)),
      delete: name => map.delete(name),
    }),
    setAlarm: () => {},
  };
  const limiter = new FeedbackLimiter({ storage });
  const take = key => limiter.fetch(new Request("https://limit.internal", {
    method: "POST",
    body: key.toString(16).padStart(64, "0"),
  }));
  for (let i = 0; i < 8; ++i) assert.equal((await take(0)).status, 204);
  assert.equal((await take(0)).status, 429);
  for (let i = 1; i <= 52; ++i) assert.equal((await take(i)).status, 204);
  assert.equal((await take(53)).status, 429);
});

test("published issues go to the renamed repository without redirecting", async t => {
  const { privateKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
  const urls = [];
  t.mock.method(globalThis, "fetch", async (url, options) => {
    urls.push(url);
    assert.equal(options.redirect, "manual");
    if (urls.length === 1) {
      assert.deepEqual(JSON.parse(options.body), {
        repository_ids: [1393447642],
        permissions: { issues: "write" },
      });
      return Response.json({ token: "fixture" });
    }
    assert.equal(options.headers.Authorization, "Bearer fixture");
    return Response.json({ number: 123 });
  });
  assert.equal(await createIssue({
    GITHUB_APP_ID: "1",
    GITHUB_INSTALLATION_ID: "2",
    GITHUB_REPOSITORY_ID: "1393447642",
    GITHUB_APP_PRIVATE_KEY: privateKey.export({ format: "pem", type: "pkcs8" }),
  }, validate(report)), expected);
  assert.deepEqual(urls, [
    "https://api.github.com/app/installations/2/access_tokens",
    "https://api.github.com/repos/obliqueco/elaris/issues",
  ]);
});
