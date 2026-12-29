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

// NeuTTS Mini 1's built-in voices. They can all speak every one of these languages, but sound best in their own.
export const languages = { en: "English", de: "German", es: "Spanish", fr: "French", it: "Italian", pt: "Portuguese", ja: "Japanese", ko: "Korean", zh: "Chinese" };
export const voices = {
  Amelia: ["en", "female"], Oscar: ["en", "male"], Lena: ["de", "female"], Jonas: ["de", "male"], Felix: ["de", "male"],
  Lucia: ["es", "female"], Carmen: ["es", "female"], Diego: ["es", "male"], Camille: ["fr", "female"], Chloe: ["fr", "female"], Louis: ["fr", "male"],
  Giulia: ["it", "female"], Marco: ["it", "male"], Beatriz: ["pt", "female"], Rafael: ["pt", "male"], Haruka: ["ja", "female"], Kenji: ["ja", "male"],
  Minji: ["ko", "female"], Junho: ["ko", "male"], Mei: ["zh", "female"], Wei: ["zh", "male"], Hao: ["zh", "male"],
};
const names = Object.keys(voices).join("|");
const picked = new RegExp(`^(${names})(?:[\\s(]+(${Object.keys(languages).join("|")})\\)?)?\\s*:\\s*`, "i");

// Takes the voice off the start of an answer, like "Oscar: Hi" or "Jonas DE: Hallo".
export function pickVoice(answer) {
  const [prefix = "", name, language = "en"] = answer.match(picked) ?? [];
  const speaker = name && Object.keys(voices).find(voice => voice.toLowerCase() === name.toLowerCase());
  return { text: answer.slice(prefix.length), speaker, language: language.toLowerCase() };
}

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

export async function synthesize(text, speaker = "Amelia", language = "en") {
  const job = run(python, ["-I", script, "--reply", speaker.toLowerCase(), language], {
    env: { HOME: homedir(), PATH: `${process.env.PATH}:/opt/homebrew/bin`, HF_HUB_OFFLINE: "1" },
    timeout: 20_000,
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
    const note = /\bvoice[- ]?(?:note|message|reply|clip)s?\b/i;
    if (/\b(?:what|which|how many|list)\b.{0,40}\bvoices?\b/i.test(question) && !note.test(question)) return "optional";
    const character = new RegExp(`\\b(?:say|speak|talk|read|answer|reply|sing|use|try|switch|change)\\b.{0,80}\\b(?:(?:as|like|(?<=\\b(?:switch|change) )to) (?:${names})\\b|(?:${names})(?:['’]s)? voice|(?:${Object.values(languages).join("|")}) (?:accent|voice)|(?:different|another|other|new) voice)`, "i");
    const speech = /\b(?:read|say|speak)\b.{0,60}\b(?:aloud|out loud)\b|\bhear your voice\b/i;
    const audio = /\b(?:answer|respond|reply|say|send|give|record|speak|make|use|scream|shout|sing|whisper|laugh|tell)\b.{0,60}\b(?:voice|audio|voicenote)\b/i;
    const voiceNote = /\bvoice[- ]?(?:note|message|reply|clip)\b(?: please| pls)?[?!. ]*$/i;
    return character.test(question) || speech.test(question) || audio.test(question) || voiceNote.test(question) ? "requested" : "optional";
  }

  async function reply(message, content, requested, speaker, language, cancelled = () => false) {
    const time = now();
    if (active >= 2 || (!requested && time - (last.get(message.channelId) ?? -Infinity) < 30 * 60_000)) return;
    const text = content.replace(/https?:\/\/\S+|<[^>]*>|`{3}[^]*?`{3}/gi, "")
      .replace(/[*_`~[\]]/g, "").replace(/#(\d+)/g, "issue $1")
      .replace(/\s+/g, " ").trim();
    if (!/[\p{L}\p{N}]/u.test(text) || text.length > 350) return;
    last.set(message.channelId, time);
    active++;
    try {
      const audio = await render(text, speaker, language);
      if (!cancelled()) return await message.reply(note(audio));
    } catch {
      console.warn("Chat voice note unavailable.");
    } finally {
      active--;
    }
  }

  return { mode, reply };
}
