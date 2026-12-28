"""python3 -m unittest -v   (standard library only, no network, no real email)"""

import http.client
import json
import pathlib
import re
import tempfile
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, HTTPServer

import server

PASSWORD = "a-long-test-password"


class FakeCloudflare(BaseHTTPRequestHandler):
    mails, broken = [], False

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        ok = not type(self).broken
        if ok:
            type(self).mails.append((self.path, self.headers["Authorization"], body))
        answer = json.dumps({"success": ok, "errors": [], "result": {"permanent_bounces": []}}).encode()
        self.send_response(200 if ok else 403)
        self.send_header("Content-Length", str(len(answer)))
        self.end_headers()
        self.wfile.write(answer)

    def log_message(self, *_):
        pass


def message(**changes):
    return {"category": "bug-report", "message": "It broke", "contact": "",
            "appVersion": "1.0.0+abc", "meta": {"os": "windows", "locale": "en"}, **changes}


class Inbox(unittest.TestCase):
    settings = {}

    def setUp(self):
        FakeCloudflare.mails, FakeCloudflare.broken = [], False
        self.mail = HTTPServer(("127.0.0.1", 0), FakeCloudflare)
        threading.Thread(target=self.mail.serve_forever, args=(0.02,), daemon=True).start()
        self.folder = tempfile.TemporaryDirectory()
        self.server, self.app = server.make_server(server.Config({
            "INBOX_PASSWORD": PASSWORD, "PORT": "0", "DATABASE": self.folder.name + "/f.db",
            "CF_ACCOUNT_ID": "acc", "CF_EMAIL_TOKEN": "token", "MAIL_FROM": "app@example.test",
            "MAIL_TO": "owner@example.test", "MAIL_EVERY_SECONDS": "0.2",
            "MAIL_API": f"http://127.0.0.1:{self.mail.server_port}", **self.settings}), "127.0.0.1")
        threading.Thread(target=self.server.serve_forever, args=(0.02,), daemon=True).start()

    def tearDown(self):
        self.app.mailer.stop.set()
        self.app.mailer.wake.set()
        for item in (self.server, self.mail):
            item.shutdown()
            item.server_close()
        self.folder.cleanup()

    def call(self, method, path, body=None, **headers):
        connection = http.client.HTTPConnection("127.0.0.1", self.server.server_port, timeout=5)
        connection.request(method, "/feedback" + path, body,
                           {k.replace("_", "-"): v for k, v in headers.items()})
        reply = connection.getresponse()
        text = reply.read().decode()
        connection.close()
        return reply, text

    def send(self, value, **headers):
        reply, text = self.call("POST", "/api/v1/send", json.dumps(value),
                                Content_Type="application/json", **headers)
        return reply.status, json.loads(text)

    def login(self):
        reply, _ = self.call("POST", "/inbox/login", f"password={PASSWORD}")
        self.assertEqual(reply.status, 303)
        header = reply.getheader("Set-Cookie")
        for flag in ("HttpOnly", "Secure", "SameSite=Strict", "Path=/feedback/inbox"):
            self.assertIn(flag, header)
        cookie = header.split(";")[0]
        _, page = self.call("GET", "/inbox", Cookie=cookie)
        return cookie, re.search(r'name="csrf" value="(\w+)"', page)[1]

    def wait(self, check):
        end = time.time() + 5
        while not check():
            self.assertLess(time.time(), end, "timed out")
            time.sleep(0.02)

    def test_a_report_is_saved_mailed_and_shown_escaped(self):
        status, reply = self.send(message(
            category="ai-answer", message="", contact="<b>x</b>@example.test",
            report={"reason": "dangerous-command", "answer": "<script>rm -rf /</script>",
                    "question": "how?", "model": "m1"}))
        self.assertEqual((status, reply["ok"]), (200, True))
        self.wait(lambda: FakeCloudflare.mails)
        path, key, mail = FakeCloudflare.mails[0]
        self.assertEqual((path, key), ("/accounts/acc/email/sending/send", "Bearer token"))
        self.assertEqual(mail["to"], "owner@example.test")
        self.assertIn("Dangerous command", mail["text"])
        self.assertNotIn("html", mail)
        cookie, _ = self.login()
        _, page = self.call("GET", "/inbox?view=ai", Cookie=cookie)
        self.assertIn("&lt;script&gt;rm -rf /", page)
        self.assertNotIn("<script>", page)
        self.assertNotIn("<b>x", page)

    def test_failed_email_keeps_the_message_and_is_sent_later(self):
        FakeCloudflare.broken = True
        self.send(message())
        self.wait(lambda: self.app.mailer.error)
        cookie, _ = self.login()
        self.assertIn("Last email failed", self.call("GET", "/inbox", Cookie=cookie)[1])
        FakeCloudflare.broken = False
        self.wait(lambda: FakeCloudflare.mails)
        self.wait(lambda: self.app.store.count("mailed = 0") == 0)
        self.assertEqual(len(FakeCloudflare.mails), 1)

    def test_a_burst_is_a_few_emails_and_nothing_is_lost(self):
        for index in range(9):
            self.assertEqual(self.send(message(message=f"note-{index}."))[0], 200)
        self.wait(lambda: self.app.store.count("mailed = 0") == 0)
        texts = "".join(mail[2]["text"] for mail in FakeCloudflare.mails)
        self.assertLess(len(FakeCloudflare.mails), 9)
        for index in range(9):
            self.assertEqual(texts.count(f"note-{index}."), 1)

    def test_bad_input_is_refused(self):
        bad = [[], message(category="x"), message(category=[]), message(message=" "),
               message(message="x" * 2001), message(message="a\u0007"), message(message=5),
               message(meta=[]), message(category="ai-answer", report={"reason": {}}),
               message(category="ai-answer", message="", report={"reason": "wrong"})]
        for value in bad:
            self.assertEqual(self.send(value)[0], 400, value)
        self.assertEqual(self.call("POST", "/api/v1/send", "{", Content_Type="application/json")[0].status, 400)
        self.assertEqual(self.call("POST", "/api/v1/send", "{}", Content_Type="text/plain")[0].status, 415)
        self.assertEqual(self.send(message(message="x" * 100_000))[0], 413)
        self.assertEqual(self.app.store.count(), 0)

    def test_senders_are_limited_by_the_address_apache_saw(self):
        for index in range(10):
            self.assertEqual(self.send(message(), X_Forwarded_For=f"9.9.9.{index}, 1.1.1.1")[0], 200)
        self.assertEqual(self.send(message(), X_Forwarded_For="8.8.8.8, 1.1.1.1")[0], 429)
        self.assertEqual(self.send(message(), X_Forwarded_For="2.2.2.2")[0], 200)
        self.assertEqual(self.app.store.count(), 11)

    def test_behind_cloudflare_each_visitor_has_a_limit(self):
        self.app.config.behind_cloudflare = True
        for index in range(11):
            status, _ = self.send(message(), X_Forwarded_For="172.64.0.1", CF_Connecting_IP=f"1.1.1.{index}")
            self.assertEqual(status, 200)

    def test_the_inbox_needs_the_password_and_the_page_token(self):
        self.send(message(message="private words"))
        for cookie in ("", "inbox=", "inbox=9999999999.aa.bad", "inbox=x"):
            _, page = self.call("GET", "/inbox", Cookie=cookie)
            self.assertNotIn("private words", page)
        self.assertEqual(self.call("POST", "/inbox/login", "password=no")[0].status, 403)
        cookie, csrf = self.login()
        row = self.app.store.run("SELECT id FROM messages")[0]["id"]
        self.assertEqual(self.call("POST", "/inbox/done", f"id={row}", Cookie=cookie)[0].status, 403)
        self.assertEqual(self.call("POST", "/inbox/done", f"id={row}&csrf={csrf}")[0].status, 403)
        # Only a message marked as done can be deleted.
        self.call("POST", "/inbox/delete", f"id={row}&csrf={csrf}", Cookie=cookie)
        self.assertEqual(self.app.store.count(), 1)
        self.call("POST", "/inbox/done", f"id={row}&csrf={csrf}", Cookie=cookie)
        self.assertEqual(self.app.store.count("done = 1"), 1)
        self.call("POST", "/inbox/delete", f"id={row}&csrf={csrf}", Cookie=cookie)
        self.assertEqual(self.app.store.count(), 0)

    def test_password_guessing_is_slowed_down(self):
        for _ in range(10):
            self.assertEqual(self.call("POST", "/inbox/login", "password=no")[0].status, 403)
        self.assertEqual(self.call("POST", "/inbox/login", f"password={PASSWORD}")[0].status, 429)

    def test_the_app_and_the_server_share_one_contract(self):
        path = pathlib.Path(__file__).parent.parent / "tests/fixtures/feedback-contract.json"
        contract = json.loads(path.read_text())
        self.assertEqual(contract["path"], "/feedback/api/v1/send")
        self.assertEqual(contract["maximumLengths"], server.LIMITS)
        self.assertEqual(contract["categoryValues"], list(server.CATEGORIES))
        self.assertEqual(contract["reasonValues"], list(server.REASONS))

    def test_other_paths_are_not_found(self):
        self.assertEqual(self.call("GET", "/health")[1], "ok")
        self.assertEqual(self.call("GET", "/data/feedback.sqlite3")[0].status, 404)
        self.assertEqual(self.call("GET", "/api/v1/send")[0].status, 404)


class NoEmail(Inbox):
    settings = {"CF_EMAIL_TOKEN": "", "TOTAL_PER_DAY": "2"}

    def test_a_report_is_saved_mailed_and_shown_escaped(self):
        self.assertEqual([self.send(message())[0] for _ in range(3)], [200, 200, 429])
        cookie, _ = self.login()
        self.assertIn("Email is off", self.call("GET", "/inbox", Cookie=cookie)[1])
        self.assertEqual(FakeCloudflare.mails, [])

    test_failed_email_keeps_the_message_and_is_sent_later = None
    test_a_burst_is_a_few_emails_and_nothing_is_lost = None
    test_senders_are_limited_by_the_address_apache_saw = None
    test_behind_cloudflare_each_visitor_has_a_limit = None


if __name__ == "__main__":
    unittest.main()
