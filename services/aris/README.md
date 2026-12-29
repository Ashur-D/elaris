# Aris

Aris is a Discord Gateway bot for Elaris support. In the channels you select,
members can ask ordinary browser questions, mention Aris or reply to it.
GPT-6 Luna gets the project overview and matching sections of the local guides.
It shows a typing indicator and always answers mentions and replies. A bare ping answers the message before it. Otherwise it speaks only when a message is clearly an Elaris
question, and stays quiet when unsure. Sometimes it reacts with an emoji instead. Replies are capped at 350 characters.

## Connect Discord and Luna

1. Create **Aris** in the [Discord Developer Portal](https://discord.com/developers/applications).
   On **Bot**, enable **Message Content Intent** and generate a bot token.
   Leave **Interactions Endpoint URL** empty so commands arrive over the Gateway.
2. Install it on the Elaris server with `bot` and `applications.commands`.
   Grant **View Channel**, **Send Messages**, **Add Reactions** and **Read Message History** in
   the selected help channels, not Administrator. Members need **Use Application Commands**.
   Under **User Settings → Advanced**, enable Developer Mode to copy server and channel IDs.
3. Install the [Codex CLI](https://developers.openai.com/codex/cli) and sign in with the ChatGPT
   account whose Codex allowance Aris should use. Its login is separate from your own:

   ```sh
   mkdir -p -m 700 ~/.codex-aris
   CODEX_HOME=~/.codex-aris codex login
   ```

   Every member's question draws from that account's limit. OpenAI's terms don't
   normally allow this, so only run it with OpenAI's permission.
4. Set these values in the host's secret manager, or for local testing in
   `services/aris/.env` (ignored by Git, restrict permissions to the owner):

   ```dotenv
   DISCORD_TOKEN=
   DISCORD_GUILD_ID=
   DISCORD_CHANNEL_IDS=
   ```

   Channel IDs are comma-separated. Use dedicated text channels and tell
   members that **even unpinged messages may be sent to OpenAI**. For example:

   > Aris reads this channel to answer Elaris questions using OpenAI. Don't share
   > secrets or private data. Use `/issue` to preview a public bug or suggestion.

Aris also reads the public issues and pull requests in `obliqueco/elaris`, without a GitHub token. It
checks for changes every five minutes, and again right before answering a question about GitHub if the last check was over a minute ago. GitHub allows
60 requests an hour, so those extra checks stop when 15 are left. It also fetches `main` and the release tags into refs of its own, under
`refs/aris/`, so it can tell what's fixed but not released. It reads titles, descriptions, dates and labels, not comments. It saves them in
`.github-cache.json`, so a restart only asks for what changed, and it waits when GitHub's hourly limit runs out.

Only listed channels in that server are eligible. DMs, bots, webhooks and
files aren't forwarded. Pictures are: up to three PNG, JPEG, WebP or GIF images go to OpenAI with a message Aris
considers answering, or from the message a member pings Aris about. A picture posted on its own isn't sent. Aris keeps two exchanges per member and the last
twenty messages per channel in memory for ten minutes, and starts each conversation afresh ten minutes after it began. It sends those recent messages, including replies between members, and everyone's
display names along with each question so Luna can follow the conversation. It doesn't log message bodies and uses ephemeral Codex threads.
The provider's own retention policy still applies. Answers come from `guide.md` and the docs of the release
named at the top of it. When a newer stable release comes out, Aris switches to that release's docs and notes by itself, and tells the
review channel that `guide.md` needs updating.

## Files you can edit

Aris reads these for every message, so edits apply without a restart:

- `personality.md`: who Aris is and how it talks.
- `rules.md`: the reminder it posts when several people keep pestering it.
- `guide.md`: what it knows about using Elaris.
- `welcome.md`: how it greets new members.
- `answers.md`: answers staff taught it. Git ignores it because it quotes members.
- `memory.md`: what it was asked to remember. Git ignores it because it holds members' notes and Discord IDs.

Members can say "Aris, remember I'm on Linux", "what do you remember about me?" or "forget me". Aris only keeps facts that
help with Elaris, like someone's system or setup, and turns down jokes and made-up rules. It uses a member's notes
only when answering them. Only members with **Manage Server** can save or remove notes for everyone. Notes are sent to OpenAI
with questions. Aris keeps up to 15 per member and 50 for everyone.

## Forums

Set `DISCORD_FORUM_IDS` to a comma-separated list of forum channels, such as bug reports and feature requests. Aris needs
**View Channel**, **Send Messages in Posts** and **Read Message History** there. It answers each new post once: it links a matching
issue, explains the fix, asks for a missing version or OS, or offers to file the issue. After that it only replies to the post's
author when they answer it or ask for help, and to anyone who mentions it. It reads up to 40 messages of a post from Discord each
time, and sends the last 20 to OpenAI. It leaves posts from before it was set up alone until their author writes again.

## Review answers

Set `DISCORD_LOG_CHANNEL_ID` to a private channel where Aris can **View Channel** and **Send Messages**.
Aris posts the question and its answer there when someone reacts 👎 to a reply or tells it an answer
was wrong, and when it can't answer an Elaris question. Everyone in that channel can read quotes from every channel Aris uses.

Members with **Manage Server** can reply to a logged question with the right answer. Aris saves it in `answers.md` and uses it
over the guide from then on, in every channel. Reply `undo` to remove it, or edit the file.

## Welcomes and releases

When Discord posts a join message in a listed channel, Aris replies with `welcome.md`, where `{member}` becomes the member's
name. Each person is greeted once, and at most five a minute. `.welcomed.json` keeps their Discord IDs.

Set `DISCORD_RELEASE_CHANNEL_ID` to have Aris post a short summary of each new stable GitHub release there, within about ten
minutes. The first run only records the current release. Until the version at the top of `guide.md` is updated, Aris also answers from the new notes.

## Run

Use Node 24. From the checkout root:

```sh
cd services/aris
npm ci --ignore-scripts
npm test
npm start
```

After a restart or a long disconnect, Aris reads each channel's last 50 messages and answers each member's last ping
or message to it that it missed, up to an hour old.

On macOS, a LaunchAgent can start Aris at login and restart it after a crash. Run `node index.mjs` from this folder with
`KeepAlive` → `SuccessfulExit` set to `false`, and put `node` and `codex` on its `PATH`. If yours is labelled
`com.elaris.aris`, restart it with `launchctl kickstart -k gui/$(id -u)/com.elaris.aris` and stop it with
`launchctl bootout gui/$(id -u)/com.elaris.aris`. Don't also run `npm start`.

Run **one copy** on a machine that stays awake, with outbound HTTPS and WebSocket
access. No public port or Discord webhook is needed.

Aris starts `codex app-server` and gives each question a new isolated thread with no
tools, files, MCP servers or inherited instructions. It refuses to answer if Codex
doesn't confirm that isolation. Codex 0.179.0 is known to work. Set `ARIS_CODEX_HOME`
to use a different login folder. A reply that takes over 20 seconds is retried once.

The ready log follows registration of `/issue`, `/daily`, `/arena` and `/vote` on the server. Test
`How do I import my bookmarks?` without a ping, reply `What about Arc?`,
then mention Aris. Check that other channels stay quiet.

## Contributor channels

Set `DISCORD_OPEN_CHANNEL_IDS` to private channels, also listed in `DISCORD_CHANNEL_IDS`, where Aris should help with anything. It has no
message or small-talk limits there, remembers an hour of conversation, writes up to 1,900 characters and can use up to 90 seconds.
For each question there, it sends OpenAI:

- Up to 14,000 characters of matching source from `main`. Aris reads it from its own ref, so
  your branches and files don't change. It never reads local edits.
- Up to 300 earlier messages, or 40,000 characters, from that channel when someone talks to Aris, and from a listed public channel they name. They come from
  Discord each time and aren't saved. Named channels must allow everyone to view the channel and read its message history;
  public channels never get these older messages.
- `AGENTS.md` and `CONTRIBUTING.md`, so its suggestions follow the project's rules.
- The public diffs of pull requests someone asks about: by number, by author ("the PRs from Ash"), their own ("my PRs") or all the open ones.
  That's up to 12 pull requests and 500,000 characters. If it's more, the biggest lose tests and docs first, and Aris is told what it can't see.

Aris still can't run anything or open files. Everyone in these channels shares the account's Codex limit, so keep them private.

People in these channels, and the server owner anywhere, can ask Aris how much of the Codex limits is used.

## Pictures

In any listed channel, but not in forum posts, people can ask Aris to make a picture, or to change one that's attached or replied to. Each takes about
half a minute, and Aris makes two at a time at most. Everyone gets two an hour, except in contributor channels, which have no cap. Pictures don't use up
small talk. OpenAI says they use the account's limit three to five times faster than words, so they stop once either limit is 80% used.

Codex can only offer its picture tool with isolation off, so `draw.mjs` starts a separate Codex for each picture with its other tools switched
off, inside a macOS sandbox. It can't run commands, read your files or change Aris's Codex settings. It can only use Aris's sign-in and an empty
folder that's deleted afterwards. This needs macOS; on Linux, Aris says it can't make pictures.

## When Codex stops working

If Aris loses its ChatGPT sign-in, uses up its Codex limit or fails three times in a row, it mentions the server owner in the review
channel and says how to fix it, at most once an hour. In each channel, one member an hour hears that it can't answer. Aris checks every
two minutes without using the limit, picks up a new sign-in by itself, and then answers what it missed in the last hour.

## Limits

`limits.mjs` caps what Aris sends to Luna. The caps are in memory, so a restart resets them.

| | Per member | Whole server |
| --- | --- | --- |
| Messages sent to Luna | 3 a minute, 15 an hour | 8 a minute, 60 an hour, 400 a day |
| Small talk answered | 3 an hour | 10 an hour |
| Pictures | 2 an hour | 2 at a time |

Once someone is out of small talk, Aris stops answering it and sometimes reacts with 🚫. Trying to get it to say sexual, romantic or
silly things uses up their small talk for an hour straight away. If at least two people are turned down five times between them within
30 minutes, Aris posts `rules.md` in that channel, at most once every three hours. Elaris questions, forum posts, `/issue` and the
games still work.

Unpinged messages are only sent if they look like they're about Elaris, come within two minutes of Aris answering that
member (five in contributor channels), or come within five minutes of Aris asking them something. In contributor channels, any question or mention
of a pull request is sent too.

Aris is told who the member was last talking with. If someone else has spoken since Aris answered them, or they've just replied to or
pinged another person, it stays out unless the message is clearly for it. In public channels it still helps someone new with a question.
Saying "aris quiet" stops all unpinged replies in that channel for 30 minutes, or until someone talks to Aris again.

They pause for 15 minutes when the Codex allowance runs out. Aris checks the account's Codex limits every two minutes. Once either
is 80% used, it stops small talk for everyone.

## Elaris Daily

Run `/daily` in any listed channel to post a public game card. **Play** starts your timer and opens three
private clues. Pick a feature and optionally type its default macOS or Linux
shortcut (for example `⌘⇧T` or `Ctrl+Shift+T`). Closing and reopening the form
keeps the original timer. You get one submission per UTC day across all channels.

A correct guess earns 100 points, plus 60 minus one per full second (minimum
zero speed points), plus 25 for the correct shortcut. The public card shows
today’s top ten solvers by points, then time, without revealing the answer. Use
**Refresh scores** to include results from other cards.
Everyone gets the same puzzle. A new one starts at midnight UTC.

To post a **Play** invitation automatically, set `DISCORD_DAILY_CHANNEL_ID` to
one of `DISCORD_CHANNEL_IDS`. Otherwise the game runs only on demand. Aris
checks on startup and every minute. Keep `.daily.json` writable and persistent:
it holds the puzzle rotation, posting status and the current round’s Discord
user IDs, times and scores. Aris never stores shortcut text or sends guesses to Luna.

## Feature Arena

`/arena` opens a public match. Pick either feature to bet 10 play points before
the 60-second countdown ends. One bet per member. The card updates hit by hit:
each hit is a coin flip and the first to two wins. The champion defends its title
next time. There’s one match per server, with five minutes between the close of
betting and the next challenge.

Players start with 100 points. A win pays 20 including the stake. At zero the
next stake is free. Points have no cash value and are separate from quiz scores.
**My stats** is private. Keep `.arena.json` writable across restarts for the
current match, Discord IDs, bets, balances and win/loss records.

### Local voice notes

To give Aris a voice, grant **Send Voice Messages** in the game channels and
run this once as the account running the bot, from `services/aris`. Install
[uv](https://docs.astral.sh/uv/) and FFmpeg with `libopus` first. Review the
[NeuTTS Mini 1 licence and access terms](https://huggingface.co/neuphonic/neutts-mini-1)
and obtain access using the same Hugging Face account you sign in with below.

```sh
uv venv --python 3.12 ~/.local/share/aris/neutts
uv pip install --python ~/.local/share/aris/neutts/bin/python neutts==2.0.1
~/.local/share/aris/neutts/bin/hf auth login
~/.local/share/aris/neutts/bin/python voice.py
```

Setup downloads the NeuTTS Mini 1 CPU weights and renders ten scripted victory
lines locally with the built-in Amelia voice. It also downloads the 107 MB dictionary the two Japanese voices need. Only the winning clip goes
to Discord, as a separate voice note after the public result. Re-run `voice.py`
after editing the lines. Remove `~/.local/share/aris/neutts-mini-1/arena-voice.json` to
disable victory clips. Audio failures don’t affect payouts or replay a match.

Restart Aris after setup. Try “Aris, send a voice note explaining Peek”.
Aris has NeuTTS's 22 built-in voices: two English ones, and others for German, Spanish, French, Italian, Portuguese, Japanese, Korean and Chinese that
can also speak English with an accent. It picks one itself, keeps it for that channel until someone wants another, and lists them if asked. Try “say hi as
Oscar” or “say it in a German accent”. The list is in `voice.mjs`. People can ask Aris to remember the one they like.

When addressed directly, Aris can also choose a spoken reply for a joke or
celebration, at most once per channel every 30 minutes. “Text only” skips
audio. Voice replies have no duplicate text. If generation or delivery fails,
Aris sends the text instead. Only the answer is synthesized locally, without
an audio API or saved chat recordings. Missed messages are text only. The bot
needs `ffmpeg` on its PATH or in `/opt/homebrew/bin`. Chat synthesis uses the
local model files with telemetry off and does not require a Hugging Face login
at runtime. Move `~/.local/share/aris/neutts` aside and restart to disable chat speech.

## Feature Vote

`/vote` posts a public ballot with links to feature requests. Pick one from the
menu to vote or switch, or **Withdraw vote**. Totals are shared across the
server; **Refresh totals** updates older cards. Only the voter sees their
confirmation. `.vote.json` maps each voter’s Discord ID to one issue number.
Edit the shortlist in `vote.mjs`; the GitHub cache hides closed requests and
their votes. Voting doesn't change GitHub or commit the project to a release.

## Public issues

Ask Aris in chat to file a bug or suggestion, or use `/issue`. In chat, Luna drafts the
issue from what the member said and asks for a missing version or OS. The draft is visible
in the channel, and only that member can post it.

`/issue` takes a kind, title, description, Elaris version and OS. Only the
requester sees the preview. Try **Cancel** to test without posting. **Post publicly**
within two minutes sends only those fields and consent to the
[feedback Worker](../feedback/README.md). The Worker uses the existing
`elaris-feedback` GitHub App. Aris needs no GitHub token or private key.
Names, attachments and other chat are not added. Luna cannot publish anything itself.
Report [security problems privately](https://github.com/obliqueco/elaris/security/advisories/new).

Aris saves the issue number and the member's Discord ID in `.reports.json`. When the issue closes, and again when a
release built after that comes out, it pings them in the channel, or in a DM if they used `/issue`. It then
forgets them. It checks every ten minutes.

Aris allows one submission per member every ten minutes. The Worker also
limits the host IP to eight per UTC hour and shares 60 per UTC day with
other clients. If confirmation fails, check GitHub before trying again.
