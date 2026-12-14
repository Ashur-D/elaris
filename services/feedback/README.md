# In-app beta feedback relay

The desktop beta posts to `https://feedback.elarisbrowser.com/v1/report` only when
someone confirms that the report will be public and presses **Create public
issue**. The form includes the category, title, description, Elaris version and
OS. No browsing URL, logs, cookies, profile ID or attachments are collected.
Drafts are in memory. Private windows do not show the form. A non-beta debug
build can show it with `ELARIS_FEEDBACK_PREVIEW=1`; it will not publish.

## Stage and deploy

1. Create a private GitHub App owned by the Elaris organisation. Give it
   **Issues: read and write** and install it only for `elarisbrowser/elaris`.
   No webhook is needed. Copy the numeric App ID, installation ID and repository
   ID, and generate a private key. Keep the key out of Git and the app binary.
2. From this directory, run `node --test worker.test.mjs`. Log into the
   organisation's Cloudflare account with Wrangler. Deploy this Worker disabled
   first and add the `feedback.elarisbrowser.com` custom domain. The config
   disables workers.dev and preview URLs.
3. Set `GITHUB_APP_ID`, `GITHUB_INSTALLATION_ID`, `GITHUB_REPOSITORY_ID`,
   `GITHUB_APP_PRIVATE_KEY` (the entire PEM), and a separate random
   `FEEDBACK_RATE_KEY` as Worker secrets with `wrangler secret put NAME`.
   Do not pass secrets in command arguments or paste them in chats.
4. Test success and rate limiting with mocked issue creation. A live smoke
   creates a real public issue: use an explicitly approved test report, verify
   it comes from the app, and close it after testing. Set `FEEDBACK_ENABLED=1`
   only when approved to accept submissions. Unset it to stop submissions
   without shipping a new app.
5. In the signed beta, verify keyboard navigation, cancel, failure preserving
   input, and success returning the exact issue link. Test on macOS and Linux.
   Before launch, verify the repo permits public issue creation and testers know
   the public report appears under the app's identity.

The Worker limits requests to three per source per UTC hour and 40 per UTC day
across the repository; it stores only keyed source digests in the daily bucket,
cleared on rollover. It does not log request bodies. The recipient repository is
hard-coded and installation tokens are limited to that repository and Issues
write. GitHub receives the description as literal text. Do not add request-body
logging or automatic retries; a timed-out submission may already have created
an issue. If abuse exhausts the cap, disable the endpoint and add a real
anti-abuse challenge before raising the cap.
