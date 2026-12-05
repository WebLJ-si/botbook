#!/usr/bin/env python3
"""Same-origin static fixture → login → API/SSE, using disposable Docker state and mock only."""
import http.client
import json
from pathlib import Path
import subprocess
import tempfile
import time

if not __debug__:
    raise SystemExit("this smoke test checks with assert; run it without -O or PYTHONOPTIMIZE")

IMAGE = "botbook:dev"
PUID, PGID = "12345", "12346"
PASSWORD = "gateway-fixture-password"
FIXTURE = '<!doctype html><html lang="en"><title>Botbook fixture</title><main>ui-fixture-only</main></html>\n'


def docker(args, data=None, check=True):
    result = subprocess.run(["docker", *args], input=data, capture_output=True,
                            text=True, timeout=50)
    if check:
        assert result.returncode == 0, "Docker operation failed (credential-bearing output withheld)"
    return result


with tempfile.TemporaryDirectory(prefix="botbook-ui-") as directory:
    name = Path(directory).name
    volume = name + "-data"
    created = False
    mounted = ["--mount", f"type=volume,source={volume},target=/data"]
    identity = ["-e", "PUID=" + PUID, "-e", "PGID=" + PGID]
    execution = ["exec", "--user", PUID + ":" + PGID]
    try:
        docker(["volume", "create", volume])
        setup = docker(["run", "--rm", "--read-only", "--network", "none", "-i",
                        *mounted, *identity, IMAGE, "serverctl", "wizard", "en"],
                       f"UI fixture\nowner\n{PASSWORD}\n{PASSWORD}\nmock\n")
        assert PASSWORD not in setup.stdout and PASSWORD not in setup.stderr
        initialized = json.loads(setup.stdout.splitlines()[-1])
        expected_org = initialized["organization_id"]
        assert initialized["execution_available"]
        docker(["run", "-d", "--read-only", "--name", name,
                "--security-opt", "no-new-privileges:true",
                "--publish", "127.0.0.1::8090", *mounted, *identity, IMAGE])
        created = True
        state = json.loads(docker(["inspect", name]).stdout)[0]
        published = state["NetworkSettings"]["Ports"]["8090/tcp"]
        assert len(published) == 1 and published[0]["HostIp"] == "127.0.0.1"
        assert set(state["HostConfig"]["PortBindings"]) == {"8090/tcp"}
        assert state["HostConfig"]["ReadonlyRootfs"]
        assert not state["HostConfig"]["Privileged"]
        assert not state["HostConfig"].get("CapAdd")
        assert [mount["Destination"] for mount in state["Mounts"]] == ["/data"]
        port = int(published[0]["HostPort"])

        def request(path, body=None, token=None, key=None, cookie=None):
            headers = {} if cookie is None else {"Cookie": cookie}
            if token is not None:
                headers["Authorization"] = "Bearer " + token
            if key is not None:
                headers["Idempotency-Key"] = key
            payload = None
            if body is not None:
                payload = json.dumps(body)
                headers["Content-Type"] = "application/json"
            connection = http.client.HTTPConnection("127.0.0.1", port, timeout=20)
            try:
                connection.request("POST" if body is not None else "GET", path,
                                   body=payload, headers=headers)
                response = connection.getresponse()
                result = response.read(1024 * 1024).decode()
                return response.status, dict((key.lower(), value) for key, value in response.getheaders()), result
            finally:
                connection.close()

        def ready():
            for _ in range(150):
                try:
                    if request("/health")[0] == 401:
                        return
                except (OSError, http.client.HTTPException):
                    pass
                time.sleep(0.1)
            raise AssertionError("Gateway readiness timeout")

        ready()
        # Without installed assets the gateway serves the UI built into the daemon.
        status, headers, body = request("/")
        assert status == 200 and "<title>Botbook</title>" in body and body != FIXTURE
        assert headers["content-type"].startswith("text/html")
        docker([*execution, "-i", name, "sh", "-c",
                'mkdir -p /data/ui && cat > /data/ui/index.html'], FIXTURE)
        for path in ["/", "/sessions/fixture"]:
            status, headers, body = request(path)
            assert status == 200 and body == FIXTURE
            assert headers["content-type"].startswith("text/html")
        # A desktop is never forwarded without the cookie Botbook issues.
        desktop = "/desktop/botbook-desktop-" + "0" * 32 + "-abc123/"
        assert request(desktop)[0] == 401
        assert request(desktop + "websocket")[0] == 401
        assert request("/v1/auth/login", {"username": "owner", "password": "wrong"})[0] == 401
        status, headers, body = request("/v1/auth/login", {"username": "owner", "password": PASSWORD})
        assert status == 200 and headers["cache-control"] == "no-store"
        org = headers["x-organization-id"]
        assert org == expected_org
        token = json.loads(body)["token"]
        me = f"/v1/orgs/{org}/auth/me"
        assert request(me)[0] == 401
        assert request(me, token="invalid")[0] == 401
        status, headers, body = request(me, token=token)
        assert status == 200 and headers["cache-control"] == "no-store"
        assert "access-control-allow-origin" not in headers
        current = json.loads(body)
        assert current["organization"] == {"id": org, "name": "UI fixture"}
        assert current["actor"]["role"] == "owner"
        # With its cookie the gateway lets an administrator through. No desktop runs here, so the
        # answer is that the desktop cannot be reached.
        own = "botbook-desktop-" + org.replace("-", "") + "-abc123"
        status, headers, body = request(f"/v1/orgs/{org}/desktop-containers/{own}/ticket", {}, token)
        assert status == 204, f"desktop ticket answered {status}"
        cookie = headers["set-cookie"].split(";")[0]
        for path in [f"/desktop/{own}/", f"/desktop/{own}/websocket"]:
            status, _, body = request(path, cookie=cookie)
            assert status == 503, f"a valid desktop cookie answered {status}"
            assert json.loads(body)["error"] == "driver_unavailable"
        assert request(f"/desktop/{own}/", cookie="botbook_desktop=guess")[0] == 401
        status, _, body = request(f"/v1/orgs/{org}/tokens", {"scope": "read", "lifetime_seconds": 600}, token)
        assert status == 200
        read_token = json.loads(body)["token"]
        path = f"/v1/orgs/{org}/tasks"
        task_body = {"input": "gateway hello", "approval": False}
        assert request(path, task_body, read_token, "read-denied")[0] == 403
        status, _, body = request(path, task_body, token, "gateway-task")
        assert status == 201
        task = json.loads(body)
        event_path = f"{path}/{task['id']}/events"
        status, headers, body = request(event_path, token=token)
        assert status == 200 and headers["content-type"].startswith("text/event-stream")
        assert "data: mock: gateway hello" in body
        docker(["stop", "--time", "30", name])
        assert json.loads(docker(["inspect", name]).stdout)[0]["State"]["ExitCode"] == 0
        docker(["start", name])
        # Docker may allocate a new ephemeral host port when restarting the same container.
        restarted = json.loads(docker(["inspect", name]).stdout)[0]
        published = restarted["NetworkSettings"]["Ports"]["8090/tcp"]
        assert len(published) == 1 and published[0]["HostIp"] == "127.0.0.1"
        port = int(published[0]["HostPort"])
        ready()
        assert request("/")[2] == FIXTURE
        assert request(me, token=token)[0] == 200
        status, _, body = request(f"{path}/{task['id']}", token=token)
        assert status == 200 and json.loads(body)["state"] == "completed"
        assert "audit_ok" in docker([*execution, name, "serverctl", "verify-audit"]).stdout
        # An unexpected gateway exit must stop/join the daemon rather than leave a partial stack.
        docker([*execution, name, "sh", "-c", '''
for entry in /proc/[0-9]*/comm; do
    IFS= read -r process_name < "$entry" || continue
    if [ "$process_name" = caddy ]; then
        process_path="${entry%/comm}"
        kill -TERM "${process_path##*/}"
        exit 0
    fi
done
exit 1
'''])
        assert docker(["wait", name]).stdout.strip() == "1"
        assert not json.loads(docker(["inspect", name]).stdout)[0]["State"]["Running"]
        print("PASS: same-origin UI fixture, orgless login, identity, scoped authorization, mock task/SSE, durable restart and joined child failure")
    finally:
        if created:
            docker(["rm", "--force", name], check=False)
        docker(["volume", "rm", volume], check=False)
