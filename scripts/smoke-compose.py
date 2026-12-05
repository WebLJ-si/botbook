#!/usr/bin/env python3
"""Exercise the repository Compose service with a private volume and networking disabled."""
import json
from pathlib import Path
import subprocess
import tempfile

if not __debug__:
    raise SystemExit("this smoke test checks with assert; run it without -O or PYTHONOPTIMIZE")

ROOT = Path(__file__).resolve().parents[1]
PUID, PGID = "12345", "12346"


with tempfile.TemporaryDirectory(prefix="botbook-compose-") as directory:
    project = Path(directory).name
    override = Path(directory, "override.yaml")
    # Compose's explicit reset removes published ports rather than merging an empty list.
    override.write_text(f"""services:
  botbook:
    image: botbook:dev
    pull_policy: never
    network_mode: none
    ports: !reset []
    read_only: true
    environment:
      PUID: '{PUID}'
      PGID: '{PGID}'
    volumes:
      - type: volume
        source: smoke-data
        target: /data
    healthcheck:
      interval: 1s
      timeout: 3s
      retries: 30
volumes:
  smoke-data: {{}}
""")
    prefix = ["docker", "compose", "--project-name", project,
              "--file", str(ROOT / "compose.yaml"), "--file", str(override)]

    def compose(args, data=None, check=True):
        result = subprocess.run([*prefix, *args], input=data, text=True,
                                capture_output=True, timeout=55)
        if check:
            assert result.returncode == 0, "Compose operation failed (credential-bearing output withheld)"
        return result

    execution = ["exec", "-T", "--user", PUID + ":" + PGID, "botbook"]
    try:
        config = json.loads(compose(["config", "--format", "json"]).stdout)
        service = config["services"]["botbook"]
        # Verify merge semantics before starting anything: never use the repository bind mount.
        assert service["network_mode"] == "none" and service["read_only"]
        assert not service.get("ports")
        assert len(service["volumes"]) == 1
        assert service["volumes"][0]["type"] == "volume"
        assert service["volumes"][0]["target"] == "/data"
        assert "no-new-privileges:true" in service["security_opt"]
        password = "compose-fixture-password"
        setup = compose(["run", "--rm", "--no-deps", "-T", "botbook", "serverctl", "wizard", "sl"],
                        f"Compose\nowner\n{password}\n{password}\nmock\n")
        assert password not in setup.stdout and password not in setup.stderr
        setup = json.loads(setup.stdout.splitlines()[-1])
        org, token = setup["organization_id"], setup["token"]
        assert setup["execution_available"]
        compose(["up", "--no-build", "--wait", "--wait-timeout", "35"])
        container = compose(["ps", "--quiet", "botbook"]).stdout.strip()
        assert container

        def inspect():
            result = subprocess.run(["docker", "inspect", container], text=True,
                                    capture_output=True, timeout=10, check=True)
            return json.loads(result.stdout)[0]

        def request(path, body=None):
            fields = [
                "url = " + json.dumps("http://127.0.0.1:8080" + path),
                "header = " + json.dumps("Authorization: Bearer " + token),
                "header = " + json.dumps("X-Organization-ID: " + org),
                'write-out = "\\n%{http_code}"',
            ]
            if body is not None:
                fields += ['request = "POST"', 'header = "Content-Type: application/json"',
                           'header = "Idempotency-Key: compose-task"',
                           "data = " + json.dumps(json.dumps(body))]
            result = compose([*execution, "curl", "--silent", "--show-error", "--max-time", "15", "--config", "-"],
                             "\n".join(fields))
            payload, status = result.stdout.rsplit("\n", 1)
            return payload, int(status)

        state = inspect()
        assert state["HostConfig"]["ReadonlyRootfs"]
        assert state["HostConfig"]["NetworkMode"] == "none"
        assert not state["HostConfig"]["Privileged"]
        assert not state["HostConfig"].get("CapAdd")
        assert not state["HostConfig"].get("PortBindings")
        assert [mount["Destination"] for mount in state["Mounts"]] == ["/data"]
        process = compose([*execution, "cat", "/proc/1/status"]).stdout
        for key, value in [("Uid:", PUID), ("Gid:", PGID)]:
            assert next(line for line in process.splitlines() if line.startswith(key)).split()[1] == value
        assert request("/health")[1] == 200
        channels, status = request(f"/v1/orgs/{org}/channels/telegram")
        assert status == 200 and json.loads(channels) == []
        payload, status = request(f"/v1/orgs/{org}/tasks", {"input": "compose hello", "approval": False})
        assert status == 201
        task = json.loads(payload)
        stream, status = request(f"/v1/orgs/{org}/tasks/{task['id']}/events")
        assert status == 200 and "data: mock: compose hello" in stream
        compose(["stop", "--timeout", "10"])
        assert inspect()["State"]["ExitCode"] == 0
        compose(["up", "--no-build", "--wait", "--wait-timeout", "35"])
        payload, status = request(f"/v1/orgs/{org}/tasks/{task['id']}")
        assert status == 200 and json.loads(payload)["state"] == "completed"
        assert "audit_ok" in compose([*execution, "serverctl", "verify-audit"]).stdout
        print("PASS: Compose wizard, private /data volume, PUID/PGID, no network, mock SSE, graceful restart and audit")
    finally:
        cleanup = compose(["down", "--volumes", "--timeout", "10"], check=False)
        assert cleanup.returncode == 0, "Compose smoke resource cleanup failed"
