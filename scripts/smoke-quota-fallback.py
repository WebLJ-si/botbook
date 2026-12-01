#!/usr/bin/env python3
"""Verify durable profile fallback against a bounded local OpenAI-compatible fixture."""
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "target" / "debug"
PASSWORD = "quota-fallback-owner-password"
PRIMARY_KEY = "quota-primary-fixture-secret"
BACKUP_KEY = "quota-backup-fixture-secret"
MODEL = "local quota fixture"
ANSWER = "answer from the fallback profile"


class SmokeFailure(Exception):
    """A fixed-label smoke failure; never include request/provider bodies."""


def require(condition, label):
    if not condition:
        raise SmokeFailure(label)


def main():
    requests = []
    lock = threading.Lock()

    class FixtureHandler(BaseHTTPRequestHandler):
        def log_message(self, *_args):
            pass

        def do_POST(self):
            try:
                length = int(self.headers.get("Content-Length", "0"))
                if not 0 < length <= 256 * 1024:
                    raise ValueError("bad request length")
                body = json.loads(self.rfile.read(length))
                authorization = self.headers.get("Authorization")
                label = "primary" if authorization == "Bearer " + PRIMARY_KEY else (
                    "backup" if authorization == "Bearer " + BACKUP_KEY else "unknown")
                with lock:
                    requests.append({"label": label, "body": body})
                if label == "primary":
                    status = 429
                    response = {"error": {"code": "organization_usage_limit_exceeded",
                                           "message": "private fixture error"}}
                elif label == "backup":
                    status = 200
                    response = {"choices": [{"index": 0, "finish_reason": "stop",
                                               "message": {"role": "assistant", "content": ANSWER}}],
                                "usage": {"prompt_tokens": 8, "completion_tokens": 5,
                                          "prompt_tokens_details": {"cached_tokens": 0}}}
                else:
                    status, response = 401, {"error": {"message": "private unauthorized"}}
                encoded = json.dumps(response).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(encoded)))
                self.end_headers()
                self.wfile.write(encoded)
            except Exception:
                self.close_connection = True

    class FixtureServer(ThreadingHTTPServer):
        daemon_threads = True

        def handle_error(self, *_args):
            pass

    with tempfile.TemporaryDirectory(prefix="botbook-quota-fallback-") as directory:
        data = Path(directory)
        temp = data / "tmp"
        temp.mkdir()
        env = {key: os.environ[key] for key in ("PATH", "LANG", "LC_ALL") if key in os.environ}
        env.update(DATA_DIR=directory, TMPDIR=str(temp), MOCK_WORKER_INTERVAL_MS="40",
                   BOTBOOK_SANDBOX_HELPER=str(data / "missing-cli-helper"))
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
        env["BIND_ADDR"] = f"127.0.0.1:{port}"
        fixture = FixtureServer(("127.0.0.1", 0), FixtureHandler)
        fixture_thread = threading.Thread(target=fixture.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True)
        fixture_thread.start()
        origin = f"http://127.0.0.1:{fixture.server_port}"
        daemon = None

        def command(args, supplied=""):
            result = subprocess.run([str(BIN / "serverctl"), *args], env=env, input=supplied,
                                    capture_output=True, text=True, timeout=20)
            require(result.returncode == 0, "fixture setup command failed; output withheld")
            require(PASSWORD not in result.stdout + result.stderr and PRIMARY_KEY not in result.stdout + result.stderr
                    and BACKUP_KEY not in result.stdout + result.stderr,
                    "fixture command reflected a secret; output withheld")
            return result.stdout

        def request(path, method="GET", body=None, token=None, expected=200, key=None, raw=False):
            headers = {"X-Organization-ID": org}
            if token:
                headers["Authorization"] = "Bearer " + token
            if body is not None:
                headers["Content-Type"] = "application/json"
            if key:
                headers["Idempotency-Key"] = key
            connection = http.client.HTTPConnection("127.0.0.1", port, timeout=20)
            try:
                connection.request(method, path, body=None if body is None else json.dumps(body), headers=headers)
                response = connection.getresponse()
                payload = response.read(1024 * 1024 + 1)
                require(len(payload) <= 1024 * 1024, "API response exceeded bound")
                require(response.status == expected, "unexpected API status; output withheld")
                require(PRIMARY_KEY.encode() not in payload and BACKUP_KEY.encode() not in payload
                        and PASSWORD.encode() not in payload,
                        "API reflected a secret; output withheld")
                return (payload.decode() if raw else (json.loads(payload) if payload else None)), response.status
            finally:
                connection.close()

        token = None

        def api(path, method="GET", body=None, expected=200, key=None, raw=False):
            return request(prefix + path, method, body, token, expected, key, raw)[0]

        def start():
            nonlocal daemon
            daemon = subprocess.Popen([str(BIN / "botbookd")], env=env, stdin=subprocess.DEVNULL,
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                require(daemon.poll() is None, "daemon exited during fixture startup")
                try:
                    api("/auth/me")
                    return
                except (OSError, http.client.HTTPException):
                    time.sleep(0.05)
            raise SmokeFailure("daemon readiness deadline exceeded")

        def stop():
            nonlocal daemon
            if daemon and daemon.poll() is None:
                daemon.send_signal(signal.SIGINT)
                require(daemon.wait(timeout=10) == 0, "daemon did not stop gracefully")
            daemon = None

        def wait_task(task_id):
            deadline = time.monotonic() + 12
            while time.monotonic() < deadline:
                require(daemon is not None and daemon.poll() is None, "daemon exited during task")
                task, _ = request(prefix + "/tasks/" + task_id, token=token)
                if task["state"] in ("completed", "failed"):
                    return task
                time.sleep(0.04)
            raise SmokeFailure("fallback task completion timed out")

        try:
            setup = json.loads(command(["wizard", "en"],
                                      f"Quota fallback fixture\nowner\n{PASSWORD}\n{PASSWORD}\nmock\n").splitlines()[-1])
            org = setup["organization_id"]
            token = setup["token"]
            prefix = f"/v1/orgs/{org}"
            start()

            primary = api("/profiles", "POST", {"name": "primary endpoint", "kind": "openai_endpoint"}, 201)["profile"]["id"]
            backup = api("/profiles", "POST", {"name": "fallback endpoint", "kind": "openai_endpoint"}, 201)["profile"]["id"]
            agent = api("/agents", "POST", {"name": "fallback agent", "profile_id": primary}, 201)["id"]
            for profile, key in ((primary, PRIMARY_KEY), (backup, BACKUP_KEY)):
                endpoint = f"/profiles/{profile}/endpoint"
                first = api(endpoint, "PUT", {"origin": origin, "model": MODEL, "source": "local",
                                                 "api_key": key, "expected_revision": 0})
                api(endpoint, "PUT", {"origin": origin, "model": MODEL, "source": "local",
                                       "api_key": key, "enabled": True,
                                       "expected_revision": first["revision"]})

            route_path = f"/agents/{agent}/route"
            links = [{"profile_id": primary, "mode": "auto"}, {"profile_id": backup, "mode": "auto"}]
            route = api(route_path, "PUT", {"links": links, "policy": {"availability": "only_available",
                               "api_key_opt_in": None}, "revision": 0})
            require(route["revision"] == 1, "route config did not advance revision")
            session = api("/sessions", "POST", {"title": "Quota fallback continuity", "agent_id": agent}, 201)
            message = "Keep this same turn when the first profile is exhausted"
            task = api(f"/sessions/{session['id']}/messages", "POST",
                       {"content": message, "approval": True}, 201, "quota-fallback-session-turn")
            # Change the live route after enqueue; the queued task must retain its original route snapshot.
            api(route_path, "PUT", {"links": [links[0]], "policy": route["policy"], "revision": 1})
            api(f"/tasks/{task['id']}/approve", "POST", expected=204)
            result = wait_task(task["id"])
            require(result["output"] == ANSWER and result["profile_id"] == primary,
                    "fallback changed task identity or failed to complete")

            with lock:
                observed = list(requests)
            require([entry["label"] for entry in observed] == ["primary", "backup"],
                    "quota fallback did not make exactly one attempt per eligible profile")
            require(observed[0]["body"] == observed[1]["body"],
                    "fallback changed the frozen conversation request")
            first_turn = json.loads(observed[0]["body"]["messages"][-1]["content"])
            second_turn = json.loads(observed[1]["body"]["messages"][-1]["content"])
            require(first_turn == second_turn and first_turn["input"] == message
                    and first_turn["session"]["session_id"] == session["id"],
                    "fallback lost the original user turn or session context")
            history = api(f"/sessions/{session['id']}/messages")
            require(len(history) == 2 and history[0]["role"] == "user"
                    and history[0]["content"] == message and history[1]["content"] == ANSWER,
                    "fallback duplicated or lost session messages")
            events = api(f"/tasks/{task['id']}/events", raw=True)
            require("event: waiting" in events and "quota_exhausted" in events,
                    "quota fallback transition was not recorded")
            primary_usage = api(f"/profiles/{primary}/usage")["attempts"]
            backup_usage = api(f"/profiles/{backup}/usage")["attempts"]
            require(len(primary_usage) == len(backup_usage) == 1
                    and primary_usage[0]["state"] == "failed"
                    and backup_usage[0]["state"] == "completed"
                    and primary_usage[0]["task_id"] == backup_usage[0]["task_id"] == task["id"],
                    "fallback attempt usage was attributed to the wrong profile")

            # Runtime policy skips a profile outside its configured window, while retaining the
            # same queued task and choosing the next eligible link.
            windowed_links = [
                {"profile_id": primary, "mode": "auto", "hours": {"start": 0, "end": 0}},
                links[1],
            ]
            route = api(route_path, "PUT", {"links": windowed_links, "policy": route["policy"],
                               "revision": 2})
            window_session = api("/sessions", "POST", {"title": "Window policy", "agent_id": agent}, 201)
            window_task = api(f"/sessions/{window_session['id']}/messages", "POST",
                              {"content": "Skip the profile with an empty UTC window", "approval": True},
                              201, "route-window-filter")
            api(f"/tasks/{window_task['id']}/approve", "POST", expected=204)
            window_result = wait_task(window_task["id"])
            require(window_result["output"] == ANSWER,
                    "runtime hour policy did not select the eligible fallback profile")

            # A numeric usage filter fails closed when the provider has not reported a percentage.
            usage_links = [
                {"profile_id": primary, "mode": "auto", "usage": {"kind": "at_most", "value": 80}},
                links[1],
            ]
            api(route_path, "PUT", {"links": usage_links, "policy": route["policy"], "revision": 3})
            usage_session = api("/sessions", "POST", {"title": "Unknown usage policy", "agent_id": agent}, 201)
            usage_task = api(f"/sessions/{usage_session['id']}/messages", "POST",
                             {"content": "Skip the profile with unknown usage", "approval": True},
                             201, "route-unknown-usage-filter")
            api(f"/tasks/{usage_task['id']}/approve", "POST", expected=204)
            usage_result = wait_task(usage_task["id"])
            require(usage_result["output"] == ANSWER,
                    "unknown usage was treated as satisfying an at-most filter")
            with lock:
                policy_labels = [entry["label"] for entry in requests]
            require(policy_labels == ["primary", "backup", "backup", "backup"],
                    f"runtime policy selected unexpected fixture profiles: {policy_labels!r}")
            require("audit_ok" in command(["verify-audit"]), "fallback transition broke the audit chain")
            stop()
            print("PASS: daemon quota classification, frozen route snapshot, sequential fallback, session continuity, per-profile usage, UTC hours, and unknown-usage filtering")
        finally:
            if daemon is not None and daemon.poll() is None:
                daemon.send_signal(signal.SIGINT)
                try:
                    daemon.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    daemon.kill()
                    daemon.wait(timeout=5)
            fixture.shutdown()
            fixture.server_close()
            fixture_thread.join(timeout=5)


if __name__ == "__main__":
    try:
        main()
    except SmokeFailure as error:
        print("FAIL: " + str(error), file=sys.stderr)
        raise SystemExit(1)
