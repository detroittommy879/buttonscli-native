# Feedback inbox

Receives **Help → Send Feedback** and **Report** (bad AI answers) from the app,
stores them, emails them, and shows them on a private page. One Python file,
no packages, SQLite, in a container on the buttonscli.com server.

| Address | What |
| --- | --- |
| `https://buttonscli.com/feedback/inbox` | Private inbox (password) |
| `POST https://buttonscli.com/feedback/api/v1/send` | Used by the app |
| `https://buttonscli.com/feedback/health` | Says `ok` |

## Install or update

Copy this folder to the server and run it as the normal user:

```sh
./install.sh          # podman, or docker if there is no podman
```

The first run makes `~/.config/buttonscli-feedback/feedback.env` with a random
inbox password. Then add this to the HTTPS vhost of buttonscli.com, once
(needs `sudo a2enmod proxy proxy_http`), and reload Apache:

```apache
ProxyPass        /feedback/ http://127.0.0.1:8787/feedback/ timeout=30
ProxyPassReverse /feedback/ http://127.0.0.1:8787/feedback/
```

Rootless podman only restarts containers after a reboot with
`systemctl --user enable podman-restart.service` and
`sudo loginctl enable-linger "$USER"`.

## Email through Cloudflare

1. In the Cloudflare dashboard, **Email Service**: the domain needs Email Routing
   or Email Sending, and the address that gets the mail must be a verified
   *destination address*. Use that address itself as `MAIL_TO`, not an address
   that is forwarded to it. Sending to it is free on every plan.
2. Make an account API token with only **Email Sending: Edit**.
3. Fill in `CF_ACCOUNT_ID`, `CF_EMAIL_TOKEN`, `MAIL_FROM` (on that
   domain) and `MAIL_TO` in `feedback.env`, and run `./install.sh` again.
4. Open the inbox and press **Send a test email**.

New messages go out at once; during a burst, as one email every five minutes.
If Cloudflare refuses, the inbox shows why and the messages are tried again.

## Privacy and abuse

- No IP address is stored or logged; it is only counted in memory.
- 10 messages an hour per sender, 300 a day in total. Keep
  `BEHIND_CLOUDFLARE=1` while Cloudflare proxies the site; without that proxy
  use 0, or senders could invent their address.
- Messages are deleted after `KEEP_DAYS` (365).

## Test

```sh
python3 -m unittest -v
```

`tests/fixtures/feedback-contract.json` holds the message format; tests of the
app and of this server both check it. With the server running locally, the app's
own request: `BUTTONSCLI_FEEDBACK_TEST_URL=http://127.0.0.1:8787/feedback/api/v1/send
cargo test --lib a_running_receiver -- --ignored`.
