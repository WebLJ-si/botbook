#!/usr/bin/env python3
"""Exercise two standalone organization deployments with real private Compose bridge networks."""
import http.client
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
IMAGE = "botbook:dev"
PASSWORD = "organization-compose-fixture-password"
PUID, PGID = "12345", "12346"
MAX_BODY = 1024 * 1024


class SmokeFailure(Exception):
    """Only fixed labels may be printed; command output and tokens remain private."""


def require(condition, label):
    if not condition:
        raise SmokeFailure(label)


def docker(arguments, check=True):
    result = subprocess.run(["docker", *arguments], capture_output=True, text=True, timeout=50)
    if check:
        require(result.returncode == 0, "Docker fixture operation failed; output withheld")
    return result


class Project:
    def __init__(self, directory, stem, label):
        self.project = stem + "-" + label.lower()
        self.volume = self.project + "-data"
        self.node = str(uuid.uuid4())
        self.label = label
        self.owned = False
        self.container = None
        self.port = None
        self.token = None
        self.org = None
        values = {"BOTBOOK_PROJECT": self.project, "BOTBOOK_NODE_ID": self.node,
                  "BOTBOOK_DATA_VOLUME": self.volume, "BOTBOOK_UI_PORT": "0",
                  "BOTBOOK_IMAGE": IMAGE, "PUID": PUID, "PGID": PGID}
        env_file = directory / (label.lower() + ".env")
        env_file.write_text("".join(name + "=" + value + "\n" for name, value in values.items()))
        # Explicit fixture env files remain authoritative over inherited deployment identifiers.
        self.environment = {name: value for name, value in os.environ.items() if name not in values}
        self.prefix = ["docker", "compose", "--project-name", self.project, "--env-file", str(env_file),
                       "--file", str(ROOT / "compose.organization.yaml")]

    def compose(self, arguments, supplied=None, check=True):
        result = subprocess.run([*self.prefix, *arguments], env=self.environment, input=supplied,
                                capture_output=True, text=True, timeout=55)
        if check:
            require(result.returncode == 0, "organization Compose operation failed; output withheld")
        return result

    def initialize(self):
        require(not docker(["ps", "--all", "--quiet", "--filter",
                            "label=com.docker.compose.project=" + self.project]).stdout.strip(),
                "fixture project already exists; refusing to alter it")
        require(docker(["volume", "inspect", self.volume], check=False).returncode != 0,
                "fixture volume already exists; refusing to alter it")
        require(not docker(["network", "ls", "--quiet", "--filter",
                            "label=com.docker.compose.project=" + self.project]).stdout.strip(),
                "fixture project network already exists; refusing to alter it")
        config = json.loads(self.compose(["config", "--format", "json"]).stdout)
        service = config["services"]["botbook"]
        require(config["name"] == self.project and service["hostname"] == self.node
                and service["labels"]["org.botbook.node-id"] == self.node,
                "standalone Compose project or node identity was not selected")
        require(service["image"] == IMAGE and service["read_only"]
                and "no-new-privileges:true" in service["security_opt"]
                and not service.get("privileged") and not service.get("cap_add")
                and service.get("network_mode") not in ("none", "host"),
                "standalone deployment hardening or bridge networking differs from configuration")
        require(len(service["volumes"]) == 1 and service["volumes"][0]["type"] == "volume"
                and service["volumes"][0]["target"] == "/data"
                and config["volumes"]["organization-data"]["name"] == self.volume,
                "standalone deployment did not select its unique data volume")
        require(len(service["ports"]) == 1 and service["ports"][0]["host_ip"] == "127.0.0.1"
                and str(service["ports"][0]["published"]) == "0"
                and service["ports"][0]["target"] == 8090,
                "standalone deployment did not select ephemeral loopback publication")
        self.owned = True
        setup = self.compose(["run", "--rm", "--no-deps", "--pull", "never", "-T", "botbook",
                              "serverctl", "wizard", "en"],
                             f"Organization {self.label}\nowner\n{PASSWORD}\n{PASSWORD}\nmock\n")
        require(PASSWORD not in setup.stdout and PASSWORD not in setup.stderr,
                "fixture password was reflected; output withheld")
        initialized = json.loads(setup.stdout.splitlines()[-1])
        require(initialized["execution_available"] is True, "standalone fixture did not select mock execution")
        self.org = initialized["organization_id"]
        self.token = initialized["token"]

    def up(self):
        self.compose(["up", "--detach", "--no-build", "--pull", "never"])
        self.container = self.compose(["ps", "--quiet", "botbook"]).stdout.strip()
        require(bool(self.container), "standalone fixture container is missing")
        self.inspect()
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=2)
            try:
                connection.request("GET", "/health")
                response = connection.getresponse()
                response.read(MAX_BODY)
                if response.status == 401:
                    self.api("/auth/me")
                    return
            except (OSError, http.client.HTTPException):
                pass
            finally:
                connection.close()
            time.sleep(0.05)
        raise SmokeFailure("standalone organization readiness deadline exceeded")

    def inspect(self):
        state = json.loads(docker(["inspect", self.container]).stdout)[0]
        configuration, host = state["Config"], state["HostConfig"]
        require(configuration["Hostname"] == self.node
                and configuration["Labels"]["org.botbook.node-id"] == self.node
                and configuration["Labels"]["com.docker.compose.project"] == self.project,
                "container project or deployment node identity differs")
        require(host["ReadonlyRootfs"] and not host["Privileged"] and not host.get("CapAdd")
                and host["SecurityOpt"] == ["no-new-privileges:true"]
                and host["NetworkMode"] == self.project + "_default",
                "container root filesystem, privilege or bridge-network policy differs")
        require(len(state["Mounts"]) == 1 and state["Mounts"][0]["Type"] == "volume"
                and state["Mounts"][0]["Name"] == self.volume
                and state["Mounts"][0]["Destination"] == "/data",
                "container mounted something other than its own data volume")
        networks = state["NetworkSettings"]["Networks"]
        require(set(networks) == {self.project + "_default"}, "container crossed Compose project networks")
        published = state["NetworkSettings"]["Ports"]["8090/tcp"]
        require(set(host["PortBindings"]) == {"8090/tcp"}
                and len(published) == 1 and published[0]["HostIp"] == "127.0.0.1",
                "container exposed an unexpected port or host address")
        self.port = int(published[0]["HostPort"])
        require(self.port > 0, "ephemeral gateway port was not allocated")
        return state

    def request(self, path, method="GET", body=None, token=None, expected=200, raw=False, key=None):
        headers = {"Authorization": "Bearer " + (self.token if token is None else token)}
        if body is not None:
            headers["Content-Type"] = "application/json"
        if key is not None:
            headers["Idempotency-Key"] = key
        connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=20)
        try:
            connection.request(method, path, headers=headers,
                               body=None if body is None else json.dumps(body))
            response = connection.getresponse()
            payload = response.read(MAX_BODY + 1)
            require(response.status == expected, "unexpected standalone fixture HTTP status; output withheld")
            require(len(payload) <= MAX_BODY, "standalone fixture response exceeded bound")
            value = payload.decode() if raw else (json.loads(payload) if payload else None)
            return value, {name.lower(): value for name, value in response.getheaders()}
        finally:
            connection.close()

    def api(self, suffix, method="GET", body=None, token=None, expected=200, raw=False, key=None):
        return self.request(f"/v1/orgs/{self.org}" + suffix, method, body, token, expected, raw, key)[0]

    def down(self):
        if self.owned:
            result = self.compose(["down", "--volumes", "--timeout", "30"], check=False)
            require(result.returncode == 0, "owned standalone Compose resource cleanup failed")

    def absent(self):
        require(not docker(["ps", "--all", "--quiet", "--filter",
                            "label=com.docker.compose.project=" + self.project]).stdout.strip(),
                "owned standalone Compose container remains after cleanup")
        require(docker(["volume", "inspect", self.volume], check=False).returncode != 0,
                "owned standalone Compose volume remains after cleanup")
        require(not docker(["network", "ls", "--quiet", "--filter",
                            "label=com.docker.compose.project=" + self.project]).stdout.strip(),
                "owned standalone Compose network remains after cleanup")


def main():
    with tempfile.TemporaryDirectory(prefix="botbook-organization-compose-") as directory:
        stem = "botbook-org-" + uuid.uuid4().hex[:12]
        projects = [Project(Path(directory), stem, label) for label in ("A", "B")]
        first, second = projects
        try:
            for project in projects:
                project.initialize()
            for project in projects:
                project.up()
            require(first.org != second.org and first.node != second.node
                    and first.port != second.port and first.volume != second.volume,
                    "standalone organizations shared an identity, published port or data volume")
            saved = {}
            for project in projects:
                login, headers = project.request("/v1/auth/login", "POST", {"username": "owner", "password": PASSWORD})
                require(headers["x-organization-id"] == project.org, "standalone orgless login selected another organization")
                project.token = login["token"]
                identity = project.api("/auth/me")
                require(identity["organization"] == {"id": project.org, "name": "Organization " + project.label},
                        "standalone organization metadata crossed deployment boundaries")
                charter = project.api("/charter")
                charter = project.api("/charter", "PUT", {"purpose": "Purpose " + project.label,
                                      "instructions": "Private fixture instructions " + project.label,
                                      "expected_revision": charter["revision"]})
                node = project.api("/node", "PUT", {"node_id": project.node, "label": "Node " + project.label})
                require(node["organization_id"] == project.org and node["node_id"] == project.node,
                        "application node binding differs from its deployment node UUID")
                task = project.api("/tasks", "POST", {"input": "Organization " + project.label + " hello", "approval": False},
                                   expected=201, key="isolated-organization-task")
                stream = project.api("/tasks/" + task["id"] + "/events", raw=True)
                require("event: completed" in stream and "data: mock: Organization " + project.label + " hello" in stream,
                        "standalone organization mock task did not complete through SSE")
                saved[project.label] = (charter, node, task)
                process = project.compose(["exec", "-T", "--user", PUID + ":" + PGID,
                                           "botbook", "cat", "/proc/1/status"]).stdout
                for name, value in (("Uid:", PUID), ("Gid:", PGID)):
                    require(next(line for line in process.splitlines() if line.startswith(name)).split()[1] == value,
                            "standalone process did not drop to its configured identity")
            first.api("/auth/me", token=second.token, expected=401)
            second.api("/auth/me", token=first.token, expected=401)
            second.api("/tasks", "POST", {"input": "forbidden cross-organization task", "approval": False},
                       token=first.token, expected=401, key="cross-organization-denied")
            second_container = second.container
            second_port = second.port
            first.compose(["stop", "--timeout", "30"])
            stopped = json.loads(docker(["inspect", first.container]).stdout)[0]
            require(stopped["State"]["ExitCode"] == 0, "first organization did not stop gracefully")
            require(second.api("/auth/me")["organization"]["id"] == second.org,
                    "stopping the first organization disrupted the second")
            first.up()
            for project in projects:
                charter, node, task = saved[project.label]
                require(project.api("/charter") == charter and project.api("/node") == node
                        and project.api("/tasks/" + task["id"])["state"] == "completed",
                        "organization restart lost or crossed durable deployment state")
            require(second.container == second_container and second.inspect()["State"]["Running"]
                    and second.port == second_port, "first organization restart recreated the second deployment")
            first.down()
            first.absent()
            require(second.inspect()["State"]["Running"]
                    and second.api("/charter") == saved["B"][0]
                    and second.api("/node") == saved["B"][1],
                    "tearing down the first project disrupted the second organization")
            require("audit_ok" in second.compose(["exec", "-T", "--user", PUID + ":" + PGID,
                                                  "botbook", "serverctl", "verify-audit"]).stdout,
                    "surviving organization audit verification failed")
        finally:
            failures = []
            for project in projects:
                if project.owned:
                    try:
                        project.down()
                        project.absent()
                    except Exception:
                        failures.append(project.label)
            require(not failures, "owned standalone Compose cleanup or final inventory failed")
        print("PASS: two standalone Compose projects, private bridge networks/volumes, loopback ephemeral ports, "
              "node identity, orgless login, token isolation, mock SSE, independent restart/teardown and cleanup")


if __name__ == "__main__":
    try:
        main()
    except SmokeFailure as error:
        print("FAIL: " + str(error), file=sys.stderr)
        sys.exit(1)
    except Exception:
        print("FAIL: standalone organization Compose smoke failed; fixture output withheld", file=sys.stderr)
        sys.exit(1)
