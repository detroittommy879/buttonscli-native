# Privacy and feedback

The app has no analytics collector and no event queue. It sends feedback only
when you press **Send**.

**Help → Send Feedback** is for reports and ideas. **Report**, next to an answer
in AI Help and in the chat window, and **Help → Report a bad AI answer** are for
harmful, dangerous or wrong answers from an AI.

| Sent | When |
| --- | --- |
| Your message and its category | Always |
| Your email address | Only if you type it, to get a reply |
| App version, operating system, language | Always |
| What is wrong, and the AI model's name | AI reports |
| The AI answer | AI reports, unless you untick it |
| Your question to the AI | Only if you tick it |

Nothing is sent when the window opens or while you type, and nothing is queued
for later. If sending fails, your text stays in the window. The app does not
attach terminal output, commands, clipboard contents, files or logs. An AI
answer can quote something you gave the AI, so look at it before you send: the
window shows all of it. Text that looks like a password or key is masked first,
but masking cannot recognize every secret.

Feedback goes over HTTPS to buttonscli.com and is read by the developer, who
also gets it by email through Cloudflare. The feedback service does not store
your IP address and deletes messages after a year; the email copy can be kept
longer.

Account sign-in and AI provider requests are separate and use their own
services.

At startup the app asks GitHub's public API
(`api.github.com`) which ButtonsCLI release is the latest, to show a link in
the status bar when a newer one exists. The request carries no account,
terminal or profile data; GitHub sees the usual connection data such as the
IP address. Untick **Check GitHub for a new release at startup** in
Settings → Workspace, or set `BUTTONSCLI_NO_UPDATE_CHECK=1`, to skip it.

Feedback is a free feature.
