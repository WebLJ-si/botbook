#!/usr/bin/env python3
"""Exercise actual binaries and HTTP/SSE, without model calls or printed credentials."""
import json
import os
from pathlib import Path
import signal
import socket
import sqlite3
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

if not __debug__:
    raise SystemExit("this smoke test checks with assert; run it without -O or PYTHONOPTIMIZE")

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "target" / "debug"
PASSWORD = "smoke-test-password-only"


def run(args, env, secret="", expected=0):
    result = subprocess.run(args, env=env, input=secret, text=True,
                            capture_output=True, timeout=20)
    assert result.returncode == expected, "command failed (output withheld to protect credentials)"
    return result.stdout


with tempfile.TemporaryDirectory(prefix="botbook-smoke-") as directory:
    env = dict(os.environ, DATA_DIR=directory, MOCK_WORKER_INTERVAL_MS="5000")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env["BIND_ADDR"] = f"127.0.0.1:{port}"
    setup = json.loads(run([str(BIN / "serverctl"), "init", "Smoke", "owner"], env, PASSWORD + "\n"))
    org, token = setup["organization_id"], setup["token"]
    run([str(BIN / "serverctl"), "init", "Duplicate", "owner"], env, PASSWORD + "\n", expected=1)
    reader = json.loads(run([str(BIN / "serverctl"), "add-user", "reader", "reader", "read"], env, token + "\n" + PASSWORD + "\n"))["token"]
    guest = json.loads(run([str(BIN / "serverctl"), "add-user", "guest", "guest", "read"], env, token + "\n" + PASSWORD + "\n"))["token"]
    base = f"http://127.0.0.1:{port}"
    daemon = None

    def request(path, method="GET", body=None, auth=token, extra=None, expected=200, raw=False):
        headers = {"Authorization": "Bearer " + auth}
        if body is not None:
            headers["Content-Type"] = "application/json"
        if extra:
            headers.update(extra)
        req = urllib.request.Request(base + path, method=method, headers=headers,
                                     data=None if body is None else json.dumps(body).encode())
        try:
            with urllib.request.urlopen(req, timeout=15) as response:
                assert response.status == expected
                value = response.read()
                return value.decode() if raw else (json.loads(value) if value else None)
        except urllib.error.HTTPError as error:
            assert error.code == expected, f"unexpected status {error.code}"
            return None

    def start():
        global daemon
        daemon = subprocess.Popen([str(BIN / "botbookd")], env=env,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            exit_code = daemon.poll()
            if exit_code is not None:
                daemon.wait()
                raise AssertionError(f"daemon exited during startup (exit code {exit_code})")
            try:
                request("/health", extra={"X-Organization-ID": org})
                return
            except (urllib.error.URLError, ConnectionError):
                time.sleep(0.05)
        raise AssertionError("health readiness deadline exceeded (10 seconds)")

    def stop():
        global daemon
        if daemon is not None and daemon.poll() is None:
            daemon.send_signal(signal.SIGINT)
            try:
                assert daemon.wait(timeout=5) == 0, "daemon did not stop gracefully"
            except subprocess.TimeoutExpired:
                daemon.kill()
                daemon.wait(timeout=5)
                raise AssertionError("daemon did not stop after the shutdown signal")
        daemon = None

    try:
        start()
        # A second daemon must not recover or steal work from the live process.
        run([str(BIN / "botbookd")], env, expected=1)
        identity = f"/v1/orgs/{org}"
        session = request(identity + "/auth/login", "POST", {"username": "owner", "password": PASSWORD})
        limited = request(identity + "/tokens", "POST", {"scope": "read", "lifetime_seconds": 600}, auth=session["token"])
        request(identity + "/tokens", "POST", {"scope": "admin", "lifetime_seconds": 600}, auth=limited["token"], expected=403)
        rotated = request(identity + "/tokens/rotate", "POST", auth=limited["token"])
        request(identity + "/tokens", auth=limited["token"], expected=401)
        request(identity + "/tokens/" + rotated["info"]["id"], "DELETE", auth=rotated["token"], expected=204)
        request(identity + "/tokens", auth=rotated["token"], expected=401)
        request(identity + "/auth/logout", "POST", auth=session["token"], expected=204)
        path = f"/v1/orgs/{org}/tasks"
        request(path, "POST", {"input": "forbidden"}, auth=reader,
                extra={"Idempotency-Key": "reader"}, expected=403)
        request(path, "POST", {"input": "forbidden"}, auth="invalid",
                extra={"Idempotency-Key": "invalid"}, expected=401)
        queued = request(path, "POST", {"input": "hello", "approval": False},
                         extra={"Idempotency-Key": "restart"}, expected=201)
        assert queued["state"] == "queued"
        stop()
        env["MOCK_WORKER_INTERVAL_MS"] = "100"
        start()
        task_path = path + "/" + queued["id"]
        stream = request(task_path + "/events", raw=True)
        assert "event: answer" in stream and "data: mock: hello" in stream
        assert request(task_path)["state"] == "completed"
        task_page = json.loads(run(
            [str(BIN / "serverctl"), "tasks", "--state", "completed", "--limit", "10"],
            env,
            token + "\n",
        ))
        assert any(task["id"] == queued["id"] for task in task_page["tasks"])
        event_batch = json.loads(run(
            [str(BIN / "serverctl"), "task-events", queued["id"], "--after", "0"],
            env,
            token + "\n",
        ))
        assert any(event["kind"] == "answer" and event["data"] == "mock: hello"
                   for event in event_batch["events"])
        assert event_batch["next_after"] is not None and event_batch["data_truncated"] is False
        bad_page = run(
            [str(BIN / "serverctl"), "tasks", "--limit", "101"],
            env,
            token + "\n",
            expected=1,
        )
        assert token not in bad_page
        request(task_path, auth=guest, expected=403)
        approved = request(path, "POST", {"input": "approved task"},
                           extra={"Idempotency-Key": "approval"}, expected=201)
        approved_path = path + "/" + approved["id"]
        assert request(approved_path)["state"] == "awaiting_approval"
        request(approved_path + "/approve", "POST", auth=reader, expected=403)
        request(approved_path + "/approve", "POST", expected=204)
        assert "event: completed" in request(approved_path + "/events", raw=True)
        rejected = request(path, "POST", {"input": "reject this task"},
                           extra={"Idempotency-Key": "rejection"}, expected=201)
        rejected_path = path + "/" + rejected["id"]
        request(rejected_path + "/reject", "POST", auth=reader, expected=403)
        request(rejected_path + "/reject", "POST", expected=204)
        assert request(rejected_path)["error"] == "approval_rejected"
        assert "event: failed" in request(rejected_path + "/events", raw=True)
        request(rejected_path + "/approve", "POST", expected=409)
        specification = request(f"/v1/orgs/{org}/openapi.json")
        assert specification["components"]["securitySchemes"]["bearer"]["scheme"] == "bearer"
        profiles_path = f"/v1/orgs/{org}/profiles"
        request(profiles_path, "POST", {"name": "denied", "kind": "mock"}, auth=reader, expected=403)
        request(profiles_path, auth=guest, expected=403)
        profile = request(profiles_path, "POST", {"name": "isolated-codex", "kind": "codex_cli"}, expected=201)
        # Without a sign-in a CLI profile is never reported executable; which reason is given
        # depends on whether this machine has a sandbox.
        assert profile["execution_available"] is not True
        assert profile["unavailable_reason"] in ("sandbox_unavailable", "login_required", "runtime_check_required")
        assert profile["profile"]["subscription_opt_in"] is False
        config = json.loads(run([str(BIN / "serverctl"), "profile-paths", profile["profile"]["id"]], env, token + "\n"))
        assert Path(config["config"]).is_relative_to(Path(directory))
        assert not list(Path(config["config"]).iterdir())
        agents_path = f"/v1/orgs/{org}/agents"
        agent = request(agents_path, "POST", {"name": "isolated-worker", "profile_id": profile["profile"]["id"]}, expected=201)
        blocked = request(path, "POST", {"input": "no unsafe fallback", "approval": False,
                         "agent_id": agent["id"], "execution": {"kind": "agent"}},
                         extra={"Idempotency-Key": "unavailable-runner"}, expected=201)
        blocked_path = path + "/" + blocked["id"]
        assert "event: failed" in request(blocked_path + "/events", raw=True)
        assert request(blocked_path)["error"] in ("driver_unavailable", "sandbox_unavailable", "provider_login_required")
        no_fallback = request(path, "POST", {"input": "default must not impersonate CLI", "approval": False, "agent_id": agent["id"]}, extra={"Idempotency-Key": "no-mock-fallback"}, expected=201)
        no_fallback_path = path + "/" + no_fallback["id"]
        assert "event: failed" in request(no_fallback_path + "/events", raw=True)
        assert request(no_fallback_path)["error"] in ("driver_unavailable", "sandbox_unavailable", "provider_login_required")

        mock = request(profiles_path, "POST", {"name": "second-mock", "kind": "mock"}, expected=201)
        request(agents_path + "/" + agent["id"] + "/profile", "POST", {"profile_id": mock["profile"]["id"]}, expected=204)
        bound = request(path, "POST", {"input": "bound to profile", "approval": False,
                        "agent_id": agent["id"], "execution": {"kind": "agent"}},
                        extra={"Idempotency-Key": "bound-mock"}, expected=201)
        assert bound["profile_id"] == mock["profile"]["id"]
        assert "data: mock: bound to profile" in request(path + "/" + bound["id"] + "/events", raw=True)
        mechanical = request(path, "POST", {"input": "abc", "approval": False,
                             "execution": {"kind": "mechanical", "operation": {"op": "sha256"}}},
                             extra={"Idempotency-Key": "mechanical-hash"}, expected=201)
        mechanical_path = path + "/" + mechanical["id"]
        assert "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" in request(mechanical_path + "/events", raw=True)
        failed = request(path, "POST", {"input": "not JSON", "approval": False,
                         "execution": {"kind": "mechanical", "operation": {"op": "json_validate"}}},
                         extra={"Idempotency-Key": "mechanical-failure"}, expected=201)
        failed_path = path + "/" + failed["id"]
        assert "event: failed" in request(failed_path + "/events", raw=True)
        assert request(failed_path)["error"] == "invalid_input"
        assert request("/health", extra={"X-Organization-ID": org})["status"] == "ok"
        sessions_path = f"/v1/orgs/{org}/sessions"
        conversation = request(sessions_path, "POST", {"title": "Persistent chat", "agent_id": agent["id"]}, expected=201)
        conversation_path = sessions_path + "/" + conversation["id"]
        request(conversation_path, auth=guest, expected=403)
        request(conversation_path + "/messages", "POST", {"content": "reader cannot write"}, auth=reader,
                extra={"Idempotency-Key": "session-denied"}, expected=403)
        request(conversation_path + "/messages", "POST", {"content": "data", "role": "system"},
                extra={"Idempotency-Key": "role-injection"}, expected=400)
        request(conversation_path + "/summary", "POST", {"summary": "handoff summary", "expected_revision": 0})
        first = request(conversation_path + "/messages", "POST", {"content": "first session turn", "approval": False},
                        extra={"Idempotency-Key": "session-first"}, expected=201)
        assert "event: completed" in request(path + "/" + first["id"] + "/events", raw=True)
        stop()
        start()
        assert len(request(conversation_path + "/messages")) == 2
        second = request(conversation_path + "/messages", "POST", {"content": "second session turn", "approval": True},
                         extra={"Idempotency-Key": "session-second"}, expected=201)
        current_revision = request(conversation_path)["revision"]
        request(conversation_path + "/summary", "POST", {"summary": "changed for future turns", "expected_revision": current_revision})
        request(conversation_path + "/summary", "POST", {"summary": "stale write", "expected_revision": 0}, expected=409)
        handoff = request(profiles_path, "POST", {"name": "handoff-mock", "kind": "mock"}, expected=201)
        request(agents_path + "/" + agent["id"] + "/profile", "POST", {"profile_id": handoff["profile"]["id"]}, expected=204)
        third = request(conversation_path + "/messages", "POST", {"content": "future session turn", "approval": False},
                        extra={"Idempotency-Key": "session-third"}, expected=201)
        assert request(path + "/" + third["id"])["state"] == "queued"
        request(path + "/" + second["id"] + "/approve", "POST", expected=204)
        assert "event: completed" in request(path + "/" + second["id"] + "/events", raw=True)
        frozen = request(path + "/" + second["id"] + "/context")
        assert frozen["frozen"] is True and frozen["trust"] == "untrusted_data"
        assert frozen["summary"] == "handoff summary"
        assert [message["content"] for message in frozen["messages"]] == ["first session turn", "mock: first session turn", "second session turn"]
        assert "event: completed" in request(path + "/" + third["id"] + "/events", raw=True)
        transferred = request(path + "/" + third["id"] + "/context")
        assert len(transferred["messages"]) == 5 and transferred["summary"] == "changed for future turns"
        assert third["profile_id"] == handoff["profile"]["id"]
        assert second["profile_id"] != third["profile_id"]
        assert len(request(conversation_path + "/messages")) == 6
        request(conversation_path + "/context", auth=guest, expected=403)
        assert request(conversation_path + "/context")["trust"] == "untrusted_data"
        # Execution observations are available per frozen profile and agent after restart/handoff.
        usage_path = profiles_path + "/" + third["profile_id"] + "/usage"
        usage = request(usage_path)
        observed = next(item for item in usage["attempts"] if item["task_id"] == third["id"])
        assert observed["state"] == "completed" and observed["measurement"] == "not_applicable"
        assert observed["tokens"] is None and observed["quota_percent"] is None and observed["cost_eur"] is None
        assert "input" not in observed and "output" not in observed
        request(usage_path, auth=reader, expected=403)
        agent_usage = request(agents_path + "/" + agent["id"] + "/usage")
        assert any(item["task_id"] == second["id"] for item in agent_usage["attempts"])
        stop()
        start()
        assert request(usage_path) == usage
        page = request(path + "?state=completed&limit=2")
        assert len(page["tasks"]) == 2 and page["next_before"] is not None
        assert all(item["state"] == "completed" and "input" not in item and "output" not in item
                   for item in page["tasks"])
        older = request(path + "?state=completed&limit=2&before=" + str(page["next_before"]))
        assert not ({item["id"] for item in page["tasks"]} & {item["id"] for item in older["tasks"]})
        assert all(item["shared"] for item in request(path, auth=guest)["tasks"])
        backup = Path(run([str(BIN / "serverctl"), "backup"], env).strip())
        assert backup.is_relative_to(Path(directory))
        with sqlite3.connect(backup) as database:
            assert database.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
        assert "audit_ok" in run([str(BIN / "serverctl"), "verify-audit"], env)
        stop()
        # Tampering must be detected by both verification and daemon startup.
        db_path = Path(directory) / "organizations" / org / "store.sqlite"
        with sqlite3.connect(db_path) as database:
            database.execute("UPDATE audit SET action='tampered' WHERE seq=2")
        run([str(BIN / "serverctl"), "verify-audit"], env, expected=1)
        run([str(BIN / "botbookd")], env, expected=1)
        print("PASS: mock HTTP/SSE, restart queue, approvals, roles, tenant store, backup, audit tampering and exclusive daemon lock")
    finally:
        stop()
