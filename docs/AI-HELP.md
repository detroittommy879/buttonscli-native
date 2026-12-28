# AI provider settings

AI Help and Agent Mode are free with your configured provider in native debug
and release builds, without an account grant or local feature override. Open the
release executable directly to use your normal native active profile. Agent Mode
is an optional preview; select it explicitly when you want terminal execution.

For local testing on Windows, run `pwsh -NoProfile -File scripts/start-ai-help-test.ps1`.
This builds and opens an isolated debug workspace with a loopback fake provider
selected and AI Help development access enabled. Open AI Help and send a question.
No API key is needed. Its model list includes `fake-ok`, `fake-slow` (for Cancel),
`fake-error-once` (for Retry), `fake-quota`, `fake-malformed` and `fake-disconnect`.
The first line printed by `node scripts/fake-ai-provider.mjs` gives a standalone
fixture endpoint if you prefer configuring a separate test workspace yourself.
The server listens only on 127.0.0.1 and does not log prompts or contact providers.
Closing the launcher-owned app stops its provider. Test settings remain in the
printed temporary directory. `-SkipBuild` reuses the debug executable.

Automated fixture checks: `node --test scripts/test-fake-ai-provider.mjs`.
Windows app/PTY integration: `cargo test ai_help_fixture_stream_retry_cancel_and_reviewed_target_delivery --lib -- --ignored --test-threads=1`.
The latter runs real AI Help request/state/target handling against the loopback
server, without interacting with personal terminals or sending external requests.

Open **Settings → AI providers** to add a provider, choose the active provider, and edit its chat completions endpoint and model ID. The endpoint must be an HTTPS URL; plain HTTP is accepted only for loopback, private-network addresses and local names (`validate_endpoint`). You can save an API key in your operating system's credential store or keep it in memory for this app session. The key field is cleared after a save attempt; the key is never placed in native settings files.

## Use your ChatGPT plan (Sign in with ChatGPT)

**Add connection → ChatGPT plan (sign in)**, then **Continue with ChatGPT**. Your
browser opens OpenAI's sign-in page; pick the account and allow ButtonsCLI to use
your plan. Back in the app the connection shows "Connected as …" and the model list
loads by itself (**Discover models** refreshes it). The URL, format and key
fields are hidden for these connections. Every AI feature (Help, themes,
shaders, the judge model, simulated terminals) can then use it like any other
connection. **Manage usage** opens chatgpt.com/settings/usage; **Sign out**
forgets the tokens here and asks OpenAI to end the connection.

How it works: OAuth with PKCE through a one-time listener on `127.0.0.1`, with
OpenAI registering the app on first sign-in (no client secret). Requests go to
the Responses API at `api.openai.com/v1` with the access token. Tokens are kept
in the OS credential store, split into pieces because Windows limits one entry
to 1,280 characters, and refreshed one at a time so parallel shader versions
never reuse a spent refresh token. Code: `src/assistant/chatgpt.rs`.

Limits: needs an eligible ChatGPT plan (Plus or Pro at launch). OpenAI offers
plan usage to open-source and locally run apps; a paid or hosted version of the
app would need to join their waitlist first. Signing in was checked up to
OpenAI's login page; a full sign-in and request still needs a real account.

## Base URLs

You can enter a compatible provider's origin or `/v1` base URL; the app appends
`/v1/chat/completions` or `/chat/completions`, respectively. Explicit custom
completion paths are preserved. Model discovery uses the same normalized base.

**Settings → Import from original ButtonsCLI** previews provider names, endpoints and models. It also shows how many keys were found. Key transfer is an unchecked, separate choice. When selected, only keys for providers that are imported into the native profile are saved to the OS credential store. The original configuration is read only. A failed key transfer is reported separately from a successful settings import.

The provider editor can test a selected model with a short request and discover model IDs when the provider exposes a compatible models endpoint. Each operation starts only after you click its button. The response is bounded and failures do not include response bodies or credentials.

Pasted API keys are trimmed before saving and before sending, including keys
saved by earlier builds with surrounding line breaks. Embedded control characters
produce an explicit invalid-key error. HTTP 429 is reported as a provider rate
limit or quota rejection. On 2026-10-02, the configured second provider's OS key
was readable; trimming its pasted line break fixed the invalid-header failure,
then the server returned HTTP 429. Real AI Help/theme acceptance remains blocked
by that response. A replacement test key was saved in the OS vault; completion
still returned 429, while native model discovery succeeded. Further provider
testing is paused at the user's request. No key value was logged and no terminal
contents were sent.

The later Mistral test on the same day succeeded using exactly
`https://api.mistral.ai/v1/chat/completions` and `codestral-latest` for minimal
completion and streaming. Mistral was saved as a separate active provider, with
its key in OS storage. These backend checks do not replace the remaining GUI,
context-review, suggestion-quality and platform acceptance work.

Open **AI Help** in the status bar or **Help → AI Help** for a separate conversation window. The window can open while requests are locked, with an access explanation and a link to provider settings. With access available, enter a question and send it to the active provider. Answer text streams into the window without showing the response envelope, and recent successful turns stay available there until the app closes. If a request fails, **Retry last request** repeats it. Closing the AI Help window keeps the conversation and any in-flight request; closing the app cancels the request.

The **Terminal** picker defaults to the active terminal each time you open AI Help. Choose another terminal or **Chat only** for the next question. Switching terminals starts fresh model context while earlier messages remain visible. The selected shell type and real/simulated status go with the question; **Chat only** sends neither. Terminal output is optional and off by default. Turn on **Include terminal output** to prepare a snapshot automatically, expand **Snapshot ready** to review it, and use **Refresh snapshot** when needed. The preview comes from the terminal's current screen and scrollback grid, not a raw command transcript. It is limited to 200,000 characters. The app masks the configured API key and a few obvious secret patterns, but redaction is best effort; review the exact preview before sending it to your provider.

Every command in an answer has **Paste** and **Paste + Enter** beside it. **Paste** types it without running it. A loop or other multi-line script is pasted as one block; where the shell would run each line as it arrives, only **Paste + Enter** is offered. **Copy code** and **Add to left panel** sit under each block. After a **Chat only** question, or when that terminal has closed, the Paste buttons ask which terminal to use. AI Help can also suggest up to two terminal keys (**Send reviewed key**). Nothing is sent until you click. Each action stays bound to the terminal selected for that request, even after you switch the picker or reopen AI Help. The app checks that target again before sending. There is no automatic execution, file access, clipboard collection, or background terminal watcher. Large requests are limited to 1 MiB.

Reopening AI Help defaults the next question to your active terminal. In-flight
requests and existing suggestions retain their original target. A closed target
is rejected, never replaced with another terminal. Selecting a new terminal
invalidates the previous snapshot; stale preview workers cannot restore it.

Messages have separate user/assistant backgrounds, selectable text, headings,
lists, emphasis and literal code blocks with **Copy code**. Remote images, HTML
and custom styling tags are not interpreted. **Send** explains why it is disabled;
**Ctrl/Cmd+Enter** sends when ready. Ordinary chat works about simulated terminals;
Agent Mode execution in simulations is not yet available.

Agent Mode is an unfinished preview available in every native build. Its terminal
execution is separate from ordinary AI Help, and broader live provider/GUI
acceptance is pending. Enabling access starts no requests or terminal actions.

Agent Mode checks the current interpreter with an echo-only probe before sending
task commands. This also works after entering SSH/WSL or another supported shell;
the launch-shell name is not used to choose command syntax. Use an idle real
terminal at least 24 columns wide, outside full-screen applications. Each command
waits for a completion marker and a UI update before the next step. Unknown shells,
other input, cancellation or missing completion/update stop the task. A command
already sent may still be running; inspect its terminal before trying again.

Ordinary AI Help uses the active free `aiHelp` feature with your own provider. The old metrics-hosted rollout-config fetch and feedback sender are disabled pending a separate native service. Optional email-code sign-in uses the separate auth service in **Settings → Account**. The app checks server grants at sign-in, startup, and every five minutes. AI Help, Agent Mode, AI generation and local CLI/MCP control do not require server grants. Debug builds can also exercise AI Help with `BUTTONSCLI_NATIVE_DEV_AI_HELP=1`; that environment override alone has no effect in release builds.

An isolated Windows debug-build GUI pass confirmed the separate AI Help window, local model discovery, streamed fake-provider response, review-first command display, and explicit **Insert + Enter** delivery to a test terminal. This is partial M4 evidence; a later 2026-09-30 Windows pass also exercised context preview/transmission, cancellation, retry and window close/reopen using a loopback provider. Native theme selection and stable streaming control placement were repaired. Target switching, broader focus/DPI checks and cross-platform acceptance remain open. No real provider was contacted. Linux and macOS are not certified.
