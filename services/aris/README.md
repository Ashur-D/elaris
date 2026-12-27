# Aris

Aris is a Discord Gateway bot for Elaris support. In the channels you select,
members can ask ordinary browser questions, mention Aris or reply to it.
GPT-6 Luna gets the project overview and matching sections of the local guides.
It can stay silent on unrelated conversation. Replies are capped at 350 characters.

## Connect Discord and Luna

1. Create **Aris** in the [Discord Developer Portal](https://discord.com/developers/applications).
   On **Bot**, enable **Message Content Intent** and generate a bot token.
   Leave **Interactions Endpoint URL** empty so commands arrive over the Gateway.
2. Install it on the Elaris server with `bot` and `applications.commands`.
   Grant **View Channel**, **Send Messages** and **Read Message History** in
   the selected help channels, not Administrator. Members need **Use Application Commands**.
   Under **User Settings → Advanced**, enable Developer Mode to copy server and channel IDs.
3. Use a dedicated OpenAI project key with Responses API access to `gpt-6-luna`.
   If using [subscription API credits](https://help.openai.com/en/articles/20001626-api-credits-benefit-for-eligible-chatgpt-subscriptions),
   claim them first and check the receiving organization and its billing settings.
   A ChatGPT login isn't an API key. API usage beyond available credits can cost money.
4. Set these values in the host's secret manager, or for local testing in
   `services/aris/.env` (ignored by Git, restrict permissions to the owner):

   ```dotenv
   DISCORD_TOKEN=
   DISCORD_GUILD_ID=
   DISCORD_CHANNEL_IDS=
   OPENAI_API_KEY=
   ```

   Channel IDs are comma-separated. Use dedicated text channels and tell
   members that **even unpinged messages may be sent to OpenAI**. For example:

   > Aris reads this channel to answer Elaris questions using OpenAI. Don't share
   > secrets or private data. Use `/issue` to preview a public bug or suggestion.

Only listed channels in that server are eligible. DMs, bots, webhooks and
attachments aren't forwarded. Aris keeps two exchanges per member per channel
in memory for ten minutes, doesn't log message bodies and requests `store: false`.
The provider's own retention policy still applies. Rebuild after updating the guides.

## Run

Use Node 24. From the checkout root:

```sh
cd services/aris
npm ci --ignore-scripts
npm test
npm start
```

For continuous availability, run **one replica** on an always-on host with
outbound HTTPS and WebSocket access. No public port or Discord webhook is needed.
From the checkout root:

```sh
docker build -f services/aris/Dockerfile -t elaris-aris .
docker run -d --name aris --restart unless-stopped --env-file services/aris/.env elaris-aris
```

The ready log follows registration of the server's `/issue` command. Test
`How do I import my bookmarks?` without a ping, reply `What about Arc?`,
then mention Aris. Check that other channels stay quiet. Luna requests are
limited to six per member per minute, 30 per minute overall and 500 per UTC
day. Limits are in memory and reset on restart, not a hard billing cap.

## Public issues

`/issue` takes a kind, title, description, Elaris version and OS. Only the
requester sees the preview. Try **Cancel** to test without posting. **Post publicly**
within two minutes sends only those fields and consent to the
[feedback Worker](../feedback/README.md). The Worker uses the existing
`elaris-feedback` GitHub App. Aris needs no GitHub token or private key.
Chat, names and attachments are not added. Luna cannot publish anything.
Report [security problems privately](https://github.com/obliqueco/elaris/security/advisories/new).

Aris allows one submission per member every ten minutes. The Worker also
limits the host IP to eight per UTC hour and shares 60 per UTC day with
other clients. If confirmation fails, check GitHub before trying again.
