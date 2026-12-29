import { copyFileSync, lstatSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { delimiter, dirname, join } from "node:path";
import { codex, codexHome } from "./codex.mjs";

const features = ["shell_tool", "unified_exec", "view_image", "apps", "plugins", "remote_plugin", "multi_agent", "multi_agent_v2", "tool_suggest",
  "goals", "hooks", "browser_use", "computer_use", "in_app_browser", "sleep_tool", "skill_mcp_dependency_install", "shell_snapshot"];

function installed() {
  for (const folder of [...(process.env.PATH ?? "").split(delimiter), join(homedir(), ".local/bin")]) {
    try {
      return realpathSync(join(folder, "codex"));
    } catch {}
  }
  throw new Error("Codex isn't installed");
}

// Codex may read and write only an empty folder and its sign-in, run only itself, and not reach other programs on this computer.
// The rest of the login folder stays off limits, as settings written there would apply to the Codex that answers questions.
export function profile({ cwd, login, program }) {
  const path = folder => `(subpath ${JSON.stringify(folder)})`;
  return `(version 1)
(allow default)
(deny file-read-data ${["/Users", "/Volumes", "/private/tmp"].map(path).join(" ")})
(deny file-write*)
(deny process-exec*)
(deny network-outbound (remote ip "localhost:*"))
(allow file-read-data file-write* ${path(cwd)} (literal ${JSON.stringify(login)}))
(allow file-write* ${path("/dev")})
(allow file-read-data process-exec* ${path(program)})`;
}

export function hostedTool(tool, { platform = process.platform, timeout, start = codex } = {}) {
  if (platform !== "darwin") return undefined;
  const search = tool === "search";
  let active = 0;

  return async (rules, question, images = []) => {
    if (active >= 2) throw new Error(search ? "Already searching" : "Already drawing");
    active++;
    const cwd = realpathSync(mkdtempSync(join(tmpdir(), `aris-${tool}-`)));
    const home = join(cwd, "home");
    const linked = join(home, "auth.json");
    let login;
    let run;
    try {
      login = realpathSync(join(codexHome(), "auth.json"));
      mkdirSync(home);
      symlinkSync(login, linked);
      const command = installed();
      run = start({
        command: "/usr/bin/sandbox-exec", hosted: tool, cwd, home, timeout,
        args: ["-p", profile({ cwd, login, program: dirname(dirname(command)) }), command, "app-server",
          ...features.flatMap(name => ["-c", `features.${name}=false`]),
          ...search ? ["-c", "features.image_generation=false", "-c", 'web_search="live"'] : ["-c", 'web_search="disabled"']],
      });
      return await run({ rules, notes: "", effort: "low", history: [], question, images });
    } finally {
      active--;
      run?.stop();
      // Keeps a renewed sign-in if Codex replaced the link instead of writing through it.
      if (login && lstatSync(linked, { throwIfNoEntry: false })?.isFile()) copyFileSync(linked, login);
      // Codex may still be writing there as it stops.
      rmSync(cwd, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
    }
  };
}
