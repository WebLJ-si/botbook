#!/usr/bin/env python3
"""Actual-process MFA enrollment/recovery/replay checks. Never prints credentials."""
import base64
import hashlib
import hmac
import json
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

if not __debug__:
    raise SystemExit("this smoke test checks with assert; run it without -O or PYTHONOPTIMIZE")

BIN = Path(__file__).resolve().parents[1] / "target" / "debug"
PASSWORD = "mfa-smoke-test-password"


def code(secret):
    key = base64.b32decode(secret + "=" * (-len(secret) % 8))
    digest = hmac.digest(key, struct.pack(">Q", int(time.time()) // 30), hashlib.sha1)
    offset = digest[-1] & 15
    number = struct.unpack(">I", digest[offset:offset + 4])[0] & 0x7fffffff
    return f"{number % 1000000:06d}"


with tempfile.TemporaryDirectory(prefix="botbook-mfa-smoke-") as directory:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = dict(os.environ, DATA_DIR=directory, BIND_ADDR=f"127.0.0.1:{port}")
    initial = subprocess.run([str(BIN / "serverctl"), "init", "MFA", "owner"],
                             env=env, input=PASSWORD + "\n", capture_output=True, text=True, timeout=20)
    assert initial.returncode == 0, "setup failed (output withheld)"
    initial = json.loads(initial.stdout)
    org, old = initial["organization_id"], initial["token"]
    base = f"http://127.0.0.1:{port}"
    daemon = None

    def request(suffix, body=None, token=old, expected=200):
        headers = {"authorization": "Bearer " + token, "x-organization-id": org}
        if body is not None:
            headers["content-type"] = "application/json"
        req = urllib.request.Request(base + suffix, headers=headers,
                                     data=None if body is None else json.dumps(body).encode())
        try:
            with urllib.request.urlopen(req, timeout=20) as response:
                assert response.status == expected
                data = response.read()
                return json.loads(data) if data else None
        except urllib.error.HTTPError as error:
            assert error.code == expected, f"unexpected MFA status: {error.code}"
            return None

    def start(token):
        global daemon
        daemon = subprocess.Popen([str(BIN / "botbookd")], env=env,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(100):
            assert daemon.poll() is None, "MFA daemon exited"
            try:
                request("/health", token=token)
                return
            except (urllib.error.URLError, ConnectionError):
                time.sleep(0.03)
        raise AssertionError("MFA startup timeout")

    def stop():
        global daemon
        if daemon is not None and daemon.poll() is None:
            daemon.send_signal(signal.SIGTERM)
            try:
                assert daemon.wait(timeout=10) == 0, "daemon did not stop gracefully"
            except subprocess.TimeoutExpired:
                daemon.kill()
                daemon.wait(timeout=5)
                raise AssertionError("daemon did not stop after the shutdown signal")
        daemon = None

    try:
        start(old)
        path = f"/v1/orgs/{org}/auth"
        enrollment = request(path + "/totp/enroll", {"password": PASSWORD})
        assert enrollment["uri"].startswith("otpauth://totp/")
        # Confirm safely inside the current TOTP step; avoid a rollover-induced flaky replay test.
        if time.time() % 30 > 26:
            time.sleep(30 - time.time() % 30 + 0.1)
        otp = code(enrollment["secret"])
        confirmed = request(path + "/totp/confirm", {"password": PASSWORD, "code": otp})
        assert len(confirmed["recovery_codes"]) == 8
        current = confirmed["authentication"]["token"]
        request("/health", token=old, expected=401)
        request(path + "/login", {"username": "owner", "password": PASSWORD}, expected=401)
        request(path + "/login", {"username": "owner", "password": PASSWORD, "code": otp}, expected=401)
        recovered = request(path + "/login", {"username": "owner", "password": PASSWORD, "code": confirmed["recovery_codes"][0]})
        request(path + "/login", {"username": "owner", "password": PASSWORD, "code": confirmed["recovery_codes"][0]}, expected=401)
        stop()
        start(recovered["token"])
        request(path + "/totp/disable", {"password": PASSWORD, "code": confirmed["recovery_codes"][1]}, token=recovered["token"], expected=204)
        request("/health", token=current, expected=401)
        request(path + "/login", {"username": "owner", "password": PASSWORD})
        request(path + "/login", {"username": "owner", "password": PASSWORD}, expected=429)
        stop()
        Path(directory, "vault.key").unlink()
        missing = subprocess.run([str(BIN / "botbookd")], env=env, capture_output=True, text=True, timeout=10)
        assert missing.returncode == 1
        print("PASS: TOTP enrollment, replay rejection, single-use recovery, token revocation, restart, persistent throttle and lost-key failure")
    finally:
        stop()
