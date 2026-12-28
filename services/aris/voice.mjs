import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { MessageFlags } from "discord.js";

const folder = join(homedir(), ".local/share/aris");
const model = join(folder, "neutts-mini-1");
const notes = join(model, "arena-voice.json");
const python = join(folder, "neutts/bin/python");
const script = fileURLToPath(new URL("voice.py", import.meta.url));
const run = promisify(execFile);

function note({ duration, waveform, audio }) {
  return {
    flags: MessageFlags.IsVoiceMessage,
    files: [{ attachment: Buffer.from(audio, "base64"), name: "voice-message.ogg", duration, waveform }],
  };
}

export async function announce(channel, winner, file = notes) {
  let clips;
  try {
    clips = JSON.parse(await readFile(file, "utf8"));
  } catch (error) {
    if (error.code === "ENOENT") return;
    throw error;
  }
  if (clips[winner]) await channel.send(note(clips[winner]));
}

export async function synthesize(text) {
  const job = run(python, ["-I", script, "--reply"], {
    env: { HOME: homedir(), PATH: `${process.env.PATH}:/opt/homebrew/bin`, HF_HUB_OFFLINE: "1" },
    timeout: 12_000,
  });
  job.child.stdin.on("error", () => {}).end(text);
  return JSON.parse((await job).stdout);
}

export function voiceReplies(now = Date.now, render = synthesize) {
  if (render === synthesize && ![python, join(model, "neutts-backbone-q8_0.gguf"),
    join(model, "neutts-decoder-q8_0.gguf")].every(file => existsSync(file))) return;
  const last = new Map();
  let active = 0;

  function mode(question) {
    if (/\b(?:no voice|no audio|text[- ]only|don['’]?t (?:speak|read|send|use)|without (?:a )?(?:voice|audio))\b/i.test(question)) return;
    const speech = /\b(?:read|say|speak)\b.{0,60}\b(?:aloud|out loud)\b|\bhear your voice\b/i;
    const audio = /\b(?:answer|respond|reply|say|send|give|record|speak|make|use|scream|shout|sing|whisper|laugh|tell)\b.{0,60}\b(?:voice|audio|voicenote)\b/i;
    const voiceNote = /\bvoice[- ]?(?:note|message|reply|clip)\b(?: please| pls)?[?!. ]*$/i;
    return speech.test(question) || audio.test(question) || voiceNote.test(question) ? "requested" : "optional";
  }

  async function reply(message, content, requested) {
    const time = now();
    if (active >= 2 || (!requested && time - (last.get(message.channelId) ?? -Infinity) < 30 * 60_000)) return;
    const text = content.replace(/https?:\/\/\S+|<[^>]*>|`{3}[^]*?`{3}/gi, "")
      .replace(/[*_`~[\]]/g, "").replace(/#(\d+)/g, "issue $1")
      .replace(/\s+/g, " ").trim();
    if (!/[\p{L}\p{N}]/u.test(text) || text.length > 350) return;
    last.set(message.channelId, time);
    active++;
    try {
      return await message.reply(note(await render(text)));
    } catch {
      console.warn("Chat voice note unavailable.");
    } finally {
      active--;
    }
  }

  return { mode, reply };
}
