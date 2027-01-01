import { Buffer } from "node:buffer";
import { createPrivateKey, sign } from "node:crypto";

const API = "https://api.github.com";
const REPO = "obliqueco/elaris";

function jwt(env) {
  const now = Math.floor(Date.now() / 1000);
  const encode = value => Buffer.from(JSON.stringify(value)).toString("base64url");
  const payload = `${encode({ alg: "RS256", typ: "JWT" })}.${encode({ iat: now - 30, exp: now + 300, iss: env.GITHUB_APP_ID })}`;
  const key = createPrivateKey(env.GITHUB_APP_PRIVATE_KEY);
  return `${payload}.${sign("RSA-SHA256", Buffer.from(payload), key).toString("base64url")}`;
}

async function github(path, token, body) {
  const response = await fetch(API + path, {
    method: "POST",
    redirect: "manual",
    signal: AbortSignal.timeout(8000),
    headers: {
      "Accept": "application/vnd.github+json",
      "Authorization": `Bearer ${token}`,
      "Content-Type": "application/json",
      "User-Agent": "Elaris-Feedback",
      "X-GitHub-Api-Version": "2022-11-28",
    },
    body: JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`github_${response.status}`);
  return response.json();
}

export function issueContent(report) {
  // A single HTML block keeps Markdown literal. GitHub still auto-links mentions
  // and issue references inside HTML, so separate their prefixes from the text.
  const description = report.description
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replace(/[@#](?=\w)|(?:\bGH-|\/(?:issues|pull)\/)(?=\d)/gi, "<span>$&</span>")
    .replaceAll("\n", "<br>");
  const setup = report.version && report.os ? `\n\nElaris: ${report.version}\nOS: ${report.os}` : "";
  return {
    title: `[${report.kind === "bug" ? "Bug" : "Feedback"}] ${report.title.replaceAll("@", "＠")}`,
    body: `<p>${description}</p>\n\n---\n\nSubmitted from Elaris.${setup}`,
  };
}

export async function createIssue(env, report) {
  const { GITHUB_APP_ID, GITHUB_INSTALLATION_ID, GITHUB_REPOSITORY_ID, GITHUB_APP_PRIVATE_KEY } = env;
  if (![GITHUB_APP_ID, GITHUB_INSTALLATION_ID, GITHUB_REPOSITORY_ID].every(value => /^[1-9]\d{0,15}$/.test(value ?? "")) ||
      !GITHUB_APP_PRIVATE_KEY) throw new Error("not_configured");
  const { token } = await github(`/app/installations/${GITHUB_INSTALLATION_ID}/access_tokens`, jwt(env), {
    repository_ids: [Number(GITHUB_REPOSITORY_ID)],
    permissions: { issues: "write" },
  });
  if (typeof token !== "string" || !token) throw new Error("no_token");
  const result = await github(`/repos/${REPO}/issues`, token, issueContent(report));
  if (!Number.isSafeInteger(result.number) || result.number < 1) throw new Error("bad_issue_response");
  return `https://github.com/${REPO}/issues/${result.number}`;
}
