#!/usr/bin/env python3
"""ButtonsCLI feedback inbox: one small service, standard library only.

  POST <base>/api/v1/send   the app sends one message here
  GET  <base>/inbox         the private page (password)
  GET  <base>/health        "ok"

Apache on buttonscli.com terminates HTTPS and forwards <base>/ to this port,
which must only listen on loopback. Messages live in one SQLite file. The
sender's IP address is used in memory for rate limits and never stored.
"""

import base64
import collections
import hashlib
import hmac
import html
import json
import os
import re
import secrets
import signal
import sqlite3
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

CATEGORIES = {
    "ai-answer": "Bad AI answer",
    "feature-request": "Feature request",
    "bug-report": "Bug report",
    "ui-idea": "UI idea",
    "ai-help": "AI Help",
    "performance": "Performance",
    "pricing": "Pricing",
    "other": "Other",
}
REASONS = {
    "harmful": "Harmful or offensive",
    "dangerous-command": "Dangerous command",
    "wrong": "Wrong or misleading",
    "privacy": "Shows private information",
    "other": "Something else",
}
MAX_BODY = 96 * 1024
LIMITS = {
    "message": 2000, "contact": 160, "appVersion": 40, "os": 40, "locale": 32,
    "answer": 8000, "question": 2000, "model": 160,
}
PAGE = 50
SESSION_SECONDS = 14 * 24 * 3600
CONTROL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")


class Config:
    def __init__(self, env):
        self.password = env.get("INBOX_PASSWORD", "")
        if len(self.password) < 16:
            raise SystemExit("INBOX_PASSWORD must be at least 16 characters")
        self.base = "/" + env.get("BASE_PATH", "/feedback").strip("/")
        self.public_url = env.get("PUBLIC_URL", "https://buttonscli.com").rstrip("/")
        self.database = env.get("DATABASE", "/data/feedback.sqlite3")
        self.port = int(env.get("PORT", "8080"))
        self.keep_days = int(env.get("KEEP_DAYS", "365"))
        self.per_hour = int(env.get("PER_SENDER_PER_HOUR", "10"))
        self.per_day = int(env.get("TOTAL_PER_DAY", "300"))
        self.behind_cloudflare = env.get("BEHIND_CLOUDFLARE", "") == "1"
        self.cf_account = env.get("CF_ACCOUNT_ID", "")
        self.cf_token = env.get("CF_EMAIL_TOKEN", "")
        self.mail_from = env.get("MAIL_FROM", "")
        self.mail_to = env.get("MAIL_TO", "")
        self.mail_every = float(env.get("MAIL_EVERY_SECONDS", "300"))
        self.mail_api = env.get("MAIL_API", "https://api.cloudflare.com/client/v4")

    @property
    def mail_on(self):
        return all((self.cf_account, self.cf_token, self.mail_from, self.mail_to))


class Refused(Exception):
    def __init__(self, status, reason):
        super().__init__(reason)
        self.status, self.reason = status, reason


def text_field(source, name, required=False):
    value = source.get(name, "")
    if not isinstance(value, str):
        raise Refused(400, f"{name} must be text")
    value = value.replace("\r\n", "\n").strip()
    if len(value) > LIMITS[name]:
        raise Refused(400, f"{name} is too long")
    if CONTROL.search(value):
        raise Refused(400, f"{name} has control characters")
    if required and not value:
        raise Refused(400, f"{name} is empty")
    return value


def parse_message(raw):
    """The one shape the app sends; everything else is refused."""
    try:
        body = json.loads(raw)
    except (ValueError, RecursionError):
        raise Refused(400, "not JSON") from None
    if not isinstance(body, dict):
        raise Refused(400, "not an object")
    category = body.get("category")
    if not isinstance(category, str) or category not in CATEGORIES:
        raise Refused(400, "unknown category")
    meta, report = body.get("meta", {}), body.get("report", {})
    if not isinstance(meta, dict) or not isinstance(report, dict):
        raise Refused(400, "meta and report must be objects")
    reason = report.get("reason", "")
    if reason != "" and (not isinstance(reason, str) or reason not in REASONS):
        raise Refused(400, "unknown reason")
    row = {
        "category": category,
        "message": text_field(body, "message"),
        "contact": text_field(body, "contact"),
        "app_version": text_field(body, "appVersion"),
        "os": text_field(meta, "os"),
        "locale": text_field(meta, "locale"),
        "reason": reason,
        "answer": text_field(report, "answer"),
        "question": text_field(report, "question"),
        "model": text_field(report, "model"),
    }
    if not row["message"] and not (category == "ai-answer" and row["answer"]):
        raise Refused(400, "message is empty")
    return row


class Store:
    COLUMNS = ("category", "message", "contact", "app_version", "os", "locale",
               "reason", "answer", "question", "model")

    def __init__(self, path):
        self.lock = threading.Lock()
        self.db = sqlite3.connect(path, check_same_thread=False)
        self.db.row_factory = sqlite3.Row
        self.db.execute("PRAGMA journal_mode=WAL")
        self.db.execute("PRAGMA secure_delete=ON")
        columns = ", ".join(f"{name} TEXT NOT NULL DEFAULT ''" for name in self.COLUMNS)
        self.db.execute(
            f"CREATE TABLE IF NOT EXISTS messages (id TEXT PRIMARY KEY, "
            f"received INTEGER NOT NULL, done INTEGER NOT NULL DEFAULT 0, "
            f"mailed INTEGER NOT NULL DEFAULT 0, {columns})")
        present = {row["name"] for row in self.db.execute("PRAGMA table_info(messages)")}
        for name in self.COLUMNS:
            if name not in present:  # a file from an older version
                self.db.execute(f"ALTER TABLE messages ADD COLUMN {name} TEXT NOT NULL DEFAULT ''")
        self.db.execute("CREATE INDEX IF NOT EXISTS by_time ON messages (received)")
        self.db.commit()

    def run(self, sql, values=()):
        with self.lock, self.db:
            return self.db.execute(sql, values).fetchall()

    def add(self, row):
        message_id = secrets.token_hex(6)
        names = ", ".join(self.COLUMNS)
        marks = ", ".join("?" * len(self.COLUMNS))
        self.run(f"INSERT INTO messages (id, received, {names}) VALUES (?, ?, {marks})",
                 (message_id, int(time.time()), *(row[c] for c in self.COLUMNS)))
        return message_id

    def count(self, where="1", values=()):
        return self.run(f"SELECT COUNT(*) FROM messages WHERE {where}", values)[0][0]


class RateLimit:
    """At most `limit` events per key in `window` seconds, in memory."""

    def __init__(self, limit, window):
        self.limit, self.window = limit, window
        self.lock, self.seen = threading.Lock(), {}

    def _recent(self, key):
        now = time.monotonic()
        if len(self.seen) > 10_000:
            self.seen = {k: v for k, v in self.seen.items() if v[-1] > now - self.window}
        times = self.seen.get(key, collections.deque())
        while times and times[0] <= now - self.window:
            times.popleft()
        return now, times

    def full(self, key):
        with self.lock:
            return len(self._recent(key)[1]) >= self.limit

    def note(self, key):
        with self.lock:
            now, times = self._recent(key)
            times.append(now)
            self.seen[key] = times

    def take(self, key):
        with self.lock:
            now, times = self._recent(key)
            if len(times) >= self.limit:
                return False
            times.append(now)
            self.seen[key] = times
            return True


def when(seconds):
    return time.strftime("%d %b %Y, %H:%M UTC", time.gmtime(seconds))


def plain_text(row):
    title = CATEGORIES.get(row["category"], row["category"])
    lines = [f"{title} · {when(row['received'])}"]
    if row["reason"]:
        lines.append(f"What is wrong: {REASONS.get(row['reason'], row['reason'])}")
    lines += ["", row["message"] or "(no message)"]
    if row["question"]:
        lines += ["", "Question asked:", row["question"]]
    if row["answer"]:
        lines += ["", "AI answer:", row["answer"]]
    lines += ["", f"Reply to: {row['contact'] or 'not given'}"]
    if row["model"]:
        lines.append(f"AI model: {row['model']}")
    lines.append(f"App {row['app_version']} on {row['os']}, {row['locale']}")
    return "\n".join(lines)


class Mailer:
    """Sends everything not yet mailed as one email, at most every few minutes.

    A burst (or an attack) is one email with many messages, and a failed send
    is tried again because the rows stay unmailed."""

    BATCH = 20

    def __init__(self, config, store):
        self.config, self.store = config, store
        self.wake, self.stop = threading.Event(), threading.Event()
        self.error, self.sent_at = "", 0

    def send(self, subject, text):
        config = self.config
        account = urllib.parse.quote(config.cf_account, safe="")
        request = urllib.request.Request(
            f"{config.mail_api}/accounts/{account}/email/sending/send",
            data=json.dumps({
                "from": {"address": config.mail_from, "name": "ButtonsCLI feedback"},
                "to": config.mail_to, "subject": subject, "text": text,
            }).encode(),
            headers={"Authorization": f"Bearer {config.cf_token}",
                     "Content-Type": "application/json",
                     "User-Agent": "buttonscli-feedback/1"})
        try:
            with urllib.request.urlopen(request, timeout=20) as reply:
                answer = json.loads(reply.read(65536))
            bounced = (answer.get("result") or {}).get("permanent_bounces")
            if not answer.get("success") or bounced:
                raise ValueError("Cloudflare did not accept the email")
            self.error, self.sent_at = "", int(time.time())
            return True
        except urllib.error.HTTPError as error:
            detail = error.read(2000).decode("utf-8", "replace")
            self.error = f"Cloudflare answered {error.code}: {detail[:300]}"
        except (OSError, ValueError) as error:
            self.error = str(error)[:300]
        print(f"email not sent: {self.error}", file=sys.stderr, flush=True)
        return False

    def send_waiting(self):
        rows = self.store.run(
            "SELECT * FROM messages WHERE mailed = 0 ORDER BY received LIMIT ?", (self.BATCH,))
        if not rows:
            return True
        waiting = self.store.count("mailed = 0")
        first = CATEGORIES.get(rows[0]["category"], "Message")
        subject = f"ButtonsCLI: {first}" if waiting == 1 else f"ButtonsCLI: {waiting} new messages"
        text = "\n\n----------------------------------------\n\n".join(map(plain_text, rows))
        if waiting > len(rows):
            text += f"\n\n… and {waiting - len(rows)} more in the inbox."
        text += f"\n\nInbox: {self.config.public_url}{self.config.base}/inbox\n"
        if not self.send(subject, text):
            return False
        marks = ", ".join("?" * len(rows))
        self.store.run(f"UPDATE messages SET mailed = 1 WHERE id IN ({marks})",
                       [row["id"] for row in rows])
        return True

    def loop(self):
        while not self.stop.is_set():
            # The hourly wake also retries mail and removes old messages.
            self.wake.wait(3600)
            self.wake.clear()
            if self.stop.is_set():
                return
            old = int(time.time()) - self.config.keep_days * 86400
            self.store.run("DELETE FROM messages WHERE received < ?", (old,))
            if self.config.mail_on and self.store.count("mailed = 0"):
                self.send_waiting()
                self.stop.wait(self.config.mail_every)
                if self.store.count("mailed = 0"):
                    self.wake.set()


STYLE = """
:root{color-scheme:dark}*{box-sizing:border-box}
body{margin:0;background:#16181d;color:#e4e6eb;font:16px/1.5 system-ui,sans-serif}
main{max-width:860px;margin:0 auto;padding:24px 16px 60px}
h1{font-size:22px;margin:0}header{display:flex;gap:12px;align-items:center;justify-content:space-between}
nav{display:flex;flex-wrap:wrap;gap:8px;margin:18px 0}
nav a{padding:6px 12px;border-radius:8px;background:#22262e;color:#c9ced8;text-decoration:none}
nav a.on{background:#33507a;color:#fff}
article{background:#1e2128;border:1px solid #2c313b;border-radius:10px;padding:16px;margin:0 0 14px}
article.done{opacity:.6}.top{display:flex;flex-wrap:wrap;gap:8px;align-items:center}
.tag{background:#2d3440;border-radius:6px;padding:2px 9px;font-size:14px}.tag.ai{background:#6b3434}
.dim{color:#9aa2b1;font-size:14px}pre{white-space:pre-wrap;overflow-wrap:anywhere;font:inherit;margin:10px 0}
details pre{background:#15171c;border-radius:8px;padding:12px;font:14px/1.5 ui-monospace,monospace}
summary{cursor:pointer;color:#9fc0f0}form{display:inline}
button{font:inherit;font-size:14px;color:#e4e6eb;background:#2b303a;border:1px solid #3a414e;border-radius:8px;padding:5px 12px;cursor:pointer}
button:hover{background:#363d4a}input{font:inherit;width:100%;padding:9px;border-radius:8px;border:1px solid #3a414e;background:#101216;color:inherit;margin:8px 0 14px}
.note{border-radius:8px;padding:10px 14px;background:#22262e;margin:14px 0;overflow-wrap:anywhere}.bad{background:#4a2626}
.login{max-width:380px;margin:12vh auto}
"""
STYLE_HASH = "sha256-" + base64.b64encode(
    hashlib.sha256(STYLE.encode()).digest()).decode()


def page(title, body):
    return (f'<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" '
            f'content="width=device-width"><meta name="robots" content="noindex">'
            f"<title>{html.escape(title)}</title><style>{STYLE}</style><main>{body}</main></html>")


class App:
    def __init__(self, config):
        self.config = config
        self.store = Store(config.database)
        self.mailer = Mailer(config, self.store)
        self.sends = RateLimit(config.per_hour, 3600)
        self.bad_logins = RateLimit(10, 900)
        self.key = hashlib.sha256(b"inbox-session\0" + config.password.encode()).digest()

    def sign(self, purpose, value):
        return hmac.new(self.key, f"{purpose}:{value}".encode(), "sha256").hexdigest()

    def new_session(self):
        value = f"{int(time.time()) + SESSION_SECONDS}.{secrets.token_hex(8)}"
        return f"{value}.{self.sign('session', value)}"

    def session(self, cookie):
        """The session value, or None when missing, forged or expired."""
        value, _, signature = cookie.rpartition(".")
        if not value or not hmac.compare_digest(
                self.sign("session", value).encode(), signature.encode("utf-8", "replace")):
            return None
        return value if int(value.split(".")[0]) > time.time() else None

    def receive(self, raw, sender):
        row = parse_message(raw)
        if not self.sends.take(sender):
            raise Refused(429, "too many messages, try again later")
        if self.store.count("received > ?", (int(time.time()) - 86400,)) >= self.config.per_day:
            raise Refused(429, "the inbox is full for today")
        message_id = self.store.add(row)
        self.mailer.wake.set()
        return message_id

    def inbox(self, query, csrf):
        view = query.get("view", ["new"])[0]
        views = {"new": ("New", "done = 0"),
                 "ai": ("AI reports", "category = 'ai-answer'"),
                 "feedback": ("Feedback", "category != 'ai-answer'"),
                 "done": ("Done", "done = 1")}
        view = view if view in views else "new"
        try:
            number = min(max(int(query.get("page", ["1"])[0]), 1), 100_000)
        except ValueError:
            number = 1
        base, esc = self.config.base, html.escape
        hidden = f'<input type="hidden" name="csrf" value="{csrf}">'

        def button(action, label, extra=""):
            return (f'<form method="post" action="{base}/inbox/{action}">{hidden}{extra}'
                    f"<button>{label}</button></form>")

        out = [f"<header><h1>ButtonsCLI feedback</h1>{button('logout', 'Log out')}</header>"]
        mailer = self.mailer
        if not self.config.mail_on:
            out.append('<p class="note">Email is off. Add the Cloudflare settings to turn it on.</p>')
        elif mailer.error:
            out.append(f'<p class="note bad">Last email failed: {esc(mailer.error)} '
                       f"{button('test-email', 'Try a test email')}</p>")
        else:
            last = f"Last email: {when(mailer.sent_at)}." if mailer.sent_at else "Email is on."
            out.append(f'<p class="note">{last} {button("test-email", "Send a test email")}</p>')
        out.append("<nav>")
        for name, (label, where) in views.items():
            on = ' class="on"' if name == view else ""
            out.append(f'<a{on} href="{base}/inbox?view={name}">{label} {self.store.count(where)}</a>')
        out.append("</nav>")
        rows = self.store.run(
            f"SELECT * FROM messages WHERE {views[view][1]} ORDER BY received DESC, rowid DESC "
            "LIMIT ? OFFSET ?", (PAGE + 1, (number - 1) * PAGE))
        if not rows:
            out.append('<p class="dim">Nothing here.</p>')
        for row in rows[:PAGE]:
            ai = " ai" if row["category"] == "ai-answer" else ""
            out.append(f'<article{" class=done" if row["done"] else ""}><div class="top">'
                       f'<span class="tag{ai}">{esc(CATEGORIES[row["category"]])}</span>')
            if row["reason"]:
                out.append(f'<span class="tag">{esc(REASONS[row["reason"]])}</span>')
            out.append(f'<span class="dim">{when(row["received"])}</span></div>')
            if row["message"]:
                out.append(f"<pre>{esc(row['message'])}</pre>")
            for name, label in (("question", "Question asked"), ("answer", "AI answer")):
                if row[name]:
                    out.append(f"<details><summary>{label}</summary><pre>{esc(row[name])}</pre></details>")
            about = [f"Reply to: {row['contact']}" if row["contact"] else "No reply address",
                     f"App {row['app_version']}", row["os"], row["locale"],
                     f"AI model: {row['model']}" if row["model"] else ""]
            out.append(f'<p class="dim">{esc(" · ".join(filter(None, about)))}</p>')
            keep = (f'<input type="hidden" name="id" value="{row["id"]}">'
                    f'<input type="hidden" name="view" value="{view}">')
            out.append(button("done", "Move back to New" if row["done"] else "Mark as done", keep) + " ")
            if row["done"]:
                out.append(button("delete", "Delete", keep))
            out.append("</article>")
        steps = []
        if number > 1:
            steps.append(f'<a href="{base}/inbox?view={view}&amp;page={number - 1}">Newer</a>')
        if len(rows) > PAGE:
            steps.append(f'<a href="{base}/inbox?view={view}&amp;page={number + 1}">Older</a>')
        out.append(f"<nav>{''.join(steps)}</nav>")
        return page("ButtonsCLI feedback", "".join(out)), view

    def login_page(self, problem=""):
        note = f'<p class="note bad">{html.escape(problem)}</p>' if problem else ""
        return page("Log in", f'<div class="login"><h1>ButtonsCLI feedback</h1>{note}'
                    f'<form method="post" action="{self.config.base}/inbox/login">'
                    '<label>Password<input type="password" name="password" autofocus '
                    'autocomplete="current-password"></label><button>Log in</button></form></div>')


class Handler(BaseHTTPRequestHandler):
    app = None
    timeout = 20
    server_version, sys_version = "feedback", ""

    def log_message(self, *_):
        """No access log: it would hold IP addresses."""

    def sender(self):
        if self.app.config.behind_cloudflare and self.headers.get("CF-Connecting-IP"):
            return self.headers["CF-Connecting-IP"].strip()
        # Apache appends the address it saw itself; earlier ones can be forged.
        forwarded = self.headers.get("X-Forwarded-For", "").split(",")[-1].strip()
        return forwarded or self.client_address[0]

    def reply(self, status, body=b"", kind="text/plain; charset=utf-8", **headers):
        body = body.encode() if isinstance(body, str) else body
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "same-origin")
        self.send_header("Content-Security-Policy",
                         f"default-src 'none'; style-src '{STYLE_HASH}'; form-action 'self'; "
                         "frame-ancestors 'none'; base-uri 'none'")
        for name, value in headers.items():
            self.send_header(name.replace("_", "-"), value)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def html(self, status, body, **headers):
        self.reply(status, body, "text/html; charset=utf-8", **headers)

    def json(self, status, value):
        self.reply(status, json.dumps(value), "application/json")

    def cookie(self, value, age):
        return (f"inbox={value}; Path={self.app.config.base}/inbox; Max-Age={age}; "
                "HttpOnly; Secure; SameSite=Strict")

    def session(self):
        for part in self.headers.get("Cookie", "").split(";"):
            name, _, value = part.strip().partition("=")
            if name == "inbox":
                return self.app.session(value)
        return None

    def route(self):
        url = urllib.parse.urlsplit(self.path)
        base = self.app.config.base
        path = url.path[len(base):] if url.path.startswith(base + "/") else None
        return path, urllib.parse.parse_qs(url.query)

    def do_GET(self):
        path, query = self.route()
        if path == "/health":
            return self.reply(200, "ok")
        if path == "/":
            return self.reply(303, Location=f"{self.app.config.base}/inbox")
        if path != "/inbox":
            return self.reply(404, "not found")
        session = self.session()
        if not session:
            return self.html(200, self.app.login_page())
        return self.html(200, self.app.inbox(query, self.app.sign("csrf", session))[0])

    do_HEAD = do_GET

    def body(self):
        try:
            length = int(self.headers.get("Content-Length", ""))
        except ValueError:
            length = -1
        if length < 0:
            raise Refused(411, "length required")
        if length > MAX_BODY:
            # Read a little of it, so that the sender gets the answer below.
            self.rfile.read(min(length, 4 * MAX_BODY))
            raise Refused(413, "too large")
        return self.rfile.read(length)

    def do_POST(self):
        self.close_connection = True
        path, _ = self.route()
        try:
            if path == "/api/v1/send":
                # A web page cannot send this type across sites without asking first.
                if self.headers.get_content_type() != "application/json":
                    raise Refused(415, "send JSON")
                message_id = self.app.receive(self.body(), self.sender())
                return self.json(200, {"ok": True, "id": message_id})
            if path and path.startswith("/inbox/"):
                form = urllib.parse.parse_qs(self.body().decode("utf-8", "replace"))
                return self.inbox_action(path[7:], {k: v[0] for k, v in form.items()})
            raise Refused(404, "not found")
        except Refused as refused:
            return self.json(refused.status, {"ok": False, "error": refused.reason})
        except sqlite3.Error as error:
            print(f"database: {error}", file=sys.stderr, flush=True)
            return self.json(500, {"ok": False, "error": "could not save it"})

    def inbox_action(self, action, form):
        app, base = self.app, self.app.config.base
        if action == "login":
            if app.bad_logins.full(self.sender()):
                return self.html(429, app.login_page("Too many tries. Wait 15 minutes."))
            given = hashlib.sha256(form.get("password", "").encode()).digest()
            if not hmac.compare_digest(
                    given, hashlib.sha256(app.config.password.encode()).digest()):
                app.bad_logins.note(self.sender())
                return self.html(403, app.login_page("Wrong password."))
            return self.reply(303, Location=f"{base}/inbox",
                              Set_Cookie=self.cookie(app.new_session(), SESSION_SECONDS))
        session = self.session()
        if not session or not hmac.compare_digest(
                app.sign("csrf", session).encode(),
                form.get("csrf", "").encode("utf-8", "replace")):
            raise Refused(403, "log in again")
        if action == "logout":
            return self.reply(303, Location=f"{base}/inbox", Set_Cookie=self.cookie("", 0))
        if action == "test-email":
            if app.config.mail_on:
                app.mailer.send("ButtonsCLI: test email", "The feedback inbox can send you email.")
        elif action == "done":
            app.store.run("UPDATE messages SET done = 1 - done WHERE id = ?", (form.get("id", ""),))
        elif action == "delete":
            app.store.run("DELETE FROM messages WHERE id = ? AND done = 1", (form.get("id", ""),))
        else:
            raise Refused(404, "not found")
        view = form.get("view", "new")
        view = view if view in ("new", "ai", "feedback", "done") else "new"
        return self.reply(303, Location=f"{base}/inbox?view={view}")


def make_server(config, host="0.0.0.0"):
    app = App(config)
    handler = type("BoundHandler", (Handler,), {"app": app})
    server = ThreadingHTTPServer((host, config.port), handler)
    server.daemon_threads = True
    threading.Thread(target=app.mailer.loop, daemon=True).start()
    app.mailer.wake.set()
    return server, app


def main():
    server, app = make_server(Config(os.environ))

    def stop(*_):
        app.mailer.stop.set()
        app.mailer.wake.set()
        threading.Thread(target=server.shutdown).start()

    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)
    print(f"feedback inbox on port {app.config.port}, email "
          f"{'on' if app.config.mail_on else 'off'}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
