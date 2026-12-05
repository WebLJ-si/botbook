#!/usr/bin/env python3
"""Docker runtime smoke with an isolated disposable volume and no published ports/socket."""
import json
from pathlib import Path
import subprocess
import tempfile
import time

if not __debug__:
    raise SystemExit("this smoke test checks with assert; run it without -O or PYTHONOPTIMIZE")

IMAGE = "botbook:dev"
PUID, PGID = "12345", "12346"
PASSWORD = "container-smoke-password"


def docker(args, data=None, check=True):
    result = subprocess.run(["docker", *args], input=data, capture_output=True, text=True, timeout=40)
    if check:
        assert result.returncode == 0, "Docker operation failed (credential-bearing output withheld)"
    return result


with tempfile.TemporaryDirectory(prefix="botbook-docker-") as directory:
    name = Path(directory).name
    volume = name + "-data"
    created = False
    mounted = ["--mount", f"type=volume,source={volume},target=/data"]
    identity = ["-e", "PUID=" + PUID, "-e", "PGID=" + PGID]
    try:
        docker(["volume", "create", volume])
        initialized = docker(["run", "--rm", "--read-only", "-i", *mounted, *identity, IMAGE, "serverctl", "wizard", "en"], f"Docker\nowner\n{PASSWORD}\n{PASSWORD}\nmock\n")
        assert PASSWORD not in initialized.stdout
        setup = json.loads(initialized.stdout.splitlines()[-1])
        assert setup["execution_available"] is True
        org, token = setup["organization_id"], setup["token"]
        repeated = docker(["run", "--rm", "--read-only", "-i", *mounted, *identity, IMAGE, "serverctl", "wizard", "en"], "", check=False)
        assert repeated.returncode == 1 and not repeated.stdout
        docker(["run", "-d", "--read-only", "--name", name, *mounted, *identity, "-e", "MOCK_WORKER_INTERVAL_MS=5000", IMAGE])
        created = True
        execution = ["exec", "--user", PUID + ":" + PGID]

        def request(path, body=None):
            config = "\n".join([
                "url = " + json.dumps("http://127.0.0.1:8080" + path),
                "header = " + json.dumps("Authorization: Bearer " + token),
                "header = " + json.dumps("X-Organization-ID: " + org),
                'write-out = "\\n%{http_code}"',
                *( [] if body is None else [
                    'request = "POST"',
                    'header = "Content-Type: application/json"',
                    'header = "Idempotency-Key: docker-restart"',
                    "data = " + json.dumps(json.dumps(body))]),
            ])
            result = docker([*execution, "-i", name, "curl", "--silent", "--show-error", "--max-time", "15", "--config", "-"], config, check=False)
            assert result.returncode == 0, "Container HTTP operation failed"
            payload, status = result.stdout.rsplit("\n", 1)
            return payload, int(status)

        def ready():
            for _ in range(100):
                try:
                    if request("/health")[1] == 200:
                        return
                except (AssertionError, ValueError):
                    time.sleep(0.1)
            raise AssertionError("Container readiness timeout")

        ready()
        channels, status = request(f"/v1/orgs/{org}/channels/telegram")
        assert status == 200 and json.loads(channels) == []
        process = docker([*execution, name, "cat", "/proc/1/status"]).stdout
        assert next(line for line in process.splitlines() if line.startswith("Uid:")).split()[1] == PUID
        assert next(line for line in process.splitlines() if line.startswith("Gid:")).split()[1] == PGID
        inspected = json.loads(docker(["inspect", name]).stdout)[0]
        assert [mount["Destination"] for mount in inspected["Mounts"]] == ["/data"]
        assert not inspected["HostConfig"]["Privileged"]
        assert not inspected["HostConfig"].get("CapAdd")
        assert not inspected["HostConfig"].get("PortBindings")
        assert inspected["HostConfig"]["ReadonlyRootfs"]
        health = inspected["Config"]["Healthcheck"]["Test"]
        assert health[0] == "CMD-SHELL"
        docker([*execution, name, "sh", "-c", health[1]])

        payload, status = request(f"/v1/orgs/{org}/tasks", {"input": "container hello", "approval": False})
        assert status == 201
        task = json.loads(payload)
        assert task["state"] == "queued"
        docker(["stop", "--time", "10", name])
        assert json.loads(docker(["inspect", name]).stdout)[0]["State"]["ExitCode"] == 0
        docker(["start", name])
        ready()
        payload, status = request(f"/v1/orgs/{org}/tasks/{task['id']}/events")
        assert status == 200 and "data: mock: container hello" in payload
        assert "audit_ok" in docker([*execution, name, "serverctl", "verify-audit"]).stdout
        backup = docker([*execution, name, "serverctl", "backup"]).stdout.strip()
        assert backup.startswith("/data/backup-")
        print("PASS: Docker wizard, /data-only volume, PUID/PGID, default-off channels, graceful restart, mock SSE, backup and audit")
    finally:
        if created:
            docker(["rm", "--force", name], check=False)
        docker(["volume", "rm", volume], check=False)
