#!/usr/bin/env python3
"""Three isolated packaged instances on an internal Docker network; fixed trusted TLS fixture only."""
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("diagnostics_docker_fixture", ROOT / "scripts/smoke-endpoints-docker.py")
fixture = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fixture)
docker, require, SmokeFailure = fixture.docker, fixture.require, fixture.SmokeFailure
spec = importlib.util.spec_from_file_location("diagnostics_tls_fixture", ROOT / "scripts/smoke-organization-bridges.py")
tls = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tls)
PASSWORD = "diagnostics-docker-synthetic-owner-password"
MARKER = "private-diagnostic-docker-input-not-for-logs"
IDENTITY = ["-e", "PUID=12345", "-e", "PGID=12346"]

# Administrator-controlled, fixed fixture, not model output. Only the private internal Docker
# network can reach it; there are no published host ports or Internet access.
PROXY = r"""
import https from 'node:https';import http from 'node:http';import fs from 'node:fs';
const server=https.createServer({key:fs.readFileSync('/data/diagnostic-fixture/key.pem'),cert:fs.readFileSync('/data/diagnostic-fixture/cert.pem'),minVersion:'TLSv1.2'},(req,res)=>{
  if(req.method!=='POST'||req.url!=='/v1/diagnostics/ingest'){res.writeHead(404);res.end();return;}
  let bytes=0;const chunks=[];req.setTimeout(15000,()=>req.destroy());
  req.on('error',()=>{});req.on('data',chunk=>{bytes+=chunk.length;if(bytes>40960){req.destroy();return;}chunks.push(chunk);});
  req.on('end',()=>{
    const body=Buffer.concat(chunks);
    const upstream=http.request({hostname:'127.0.0.1',port:8080,path:'/v1/diagnostics/ingest',method:'POST',headers:{Authorization:req.headers.authorization??'', 'Content-Type':'application/json','Content-Length':body.length}},response=>{
      let size=0;const data=[];response.on('error',()=>res.destroy());response.on('data',chunk=>{size+=chunk.length;if(size>4096){response.destroy();res.destroy();return;}data.push(chunk);});
      response.on('end',()=>{const payload=Buffer.concat(data);res.writeHead(response.statusCode,{'Content-Type':'application/json','Content-Length':payload.length});res.end(payload);});
    });upstream.setTimeout(10000,()=>upstream.destroy());upstream.on('error',()=>{if(!res.headersSent){res.writeHead(502);res.end('{}');}else{res.destroy();}});upstream.end(body);
  });
});server.on('error',()=>process.exit(2));server.listen(8443,'0.0.0.0');
"""


def wait(check, label, seconds=20):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = check()
        if value:
            return value
        time.sleep(0.2)
    raise SmokeFailure(label)


class Node:
    def __init__(self, name, network, collector=False):
        self.name, self.volume, self.collector = name, name + "-data", collector
        self.mounted = ["--mount", f"type=volume,source={self.volume},target=/data"]
        self.created = False
        docker(["volume", "create", self.volume])
        result = docker(["run", "--rm", "--read-only", "--network", "none", "-i", *self.mounted,
                         *IDENTITY, "botbook:dev", "serverctl", "wizard", "en"],
                        f"{name}\nowner\n{PASSWORD}\n{PASSWORD}\nmock\n")
        setup = json.loads(result.stdout.splitlines()[-1])
        self.org, self.token = setup["organization_id"], setup["token"]
        arguments = ["run", "--detach", "--name", name, "--read-only", "--network", network,
                     "--security-opt", "no-new-privileges:true", *self.mounted, *IDENTITY]
        if collector:
            arguments += ["--network-alias", "collector"]
        docker([*arguments, "botbook:dev"])
        self.created = True
        self.ready()

    def ready(self):
        def check():
            result = docker(["exec", "--user", "12345:12346", self.name, "curl", "--silent", "--max-time", "1",
                             "--output", "/dev/null", "--write-out", "%{http_code}", "http://127.0.0.1:8080/health"], check=False)
            return result.returncode == 0 and result.stdout == "401"
        wait(check, "diagnostic Docker node did not become ready")

    def api(self, suffix, method="GET", body=None, credential=None, expected=200, key=None):
        config = ["url = " + json.dumps(f"http://127.0.0.1:8080/v1/orgs/{self.org}" + suffix),
                  "request = " + json.dumps(method), 'write-out = "\\n%{http_code}"',
                  "header = " + json.dumps("Authorization: Bearer " + (self.token if credential is None else credential))]
        if key:
            config.append("header = " + json.dumps("Idempotency-Key: " + key))
        if body is not None:
            config += ['header = "Content-Type: application/json"', "data = " + json.dumps(json.dumps(body))]
        result = docker(["exec", "--user", "12345:12346", "-i", self.name, "curl", "--silent", "--show-error",
                         "--max-time", "15", "--config", "-"], "\n".join(config))
        require(len(result.stdout.encode()) <= 1024 * 1024, "diagnostic Docker response exceeded bound")
        payload, status = result.stdout.rsplit("\n", 1)
        require(int(status) == expected, "unexpected diagnostic Docker API status; output withheld")
        return json.loads(payload) if payload else None

    def stop(self):
        docker(["stop", "--time", "30", self.name])
        state = json.loads(docker(["inspect", self.name]).stdout)[0]
        require(state["State"]["ExitCode"] == 0, "diagnostic Docker node did not stop gracefully")

    def start(self):
        docker(["start", self.name])
        self.ready()

    def cleanup(self):
        if self.created:
            docker(["rm", "--force", self.name], check=False)
        docker(["volume", "rm", self.volume], check=False)


def fail_task(node, key):
    task = node.api("/tasks", "POST", {"input": MARKER, "approval": False,
                    "execution": {"kind": "mechanical", "operation": {"op": "json_validate"}}}, expected=201, key=key)
    wait(lambda: node.api("/tasks/" + task["id"])["state"] == "failed", "diagnostic Docker task did not fail")
    return task["id"]


def records(collector, node):
    return collector.api(f"/diagnostics?node_id={node}&kind=task_failure&severity=error")["events"]


def main():
    docker(["run", "--rm", "--read-only", "--network", "none", "--user", "12345:12346",
            "--tmpfs", "/data:rw,nosuid,nodev,noexec,mode=1777", "-e", "HOME=/data", "-e", "XDG_DATA_HOME=/data/caddy",
            "-e", "XDG_CONFIG_HOME=/data/caddy", "--mount",
            f"type=bind,source={ROOT / 'docker/Caddyfile.https.example'},target=/etc/botbook/public.Caddyfile,readonly",
            "--entrypoint", "caddy", "botbook:dev", "validate", "--config", "/etc/botbook/public.Caddyfile", "--adapter", "caddyfile"])
    with tempfile.TemporaryDirectory(prefix="botbook-diagnostic-docker-") as directory:
        root = Path(directory)
        network = root.name + "-network"
        nodes = []
        try:
            docker(["network", "create", "--internal", network])
            for index in range(3):
                nodes.append(Node(root.name + "-" + str(index), network, collector=index == 0))
            collector, first, second = nodes
            ca, certificate, private_key = tls.certificates(root, "collector")
            for name, content in (("key.pem", private_key.read_text()), ("cert.pem", certificate.read_text()), ("proxy.mjs", PROXY)):
                docker(["exec", "--user", "12345:12346", "-i", collector.name, "sh", "-c",
                        "umask 077; mkdir -p /data/diagnostic-fixture; cat > /data/diagnostic-fixture/" + name], content)

            def start_proxy():
                docker(["exec", "--user", "12345:12346", collector.name, "node", "--check", "/data/diagnostic-fixture/proxy.mjs"])
                docker(["exec", "--detach", "--user", "12345:12346", collector.name, "node", "/data/diagnostic-fixture/proxy.mjs"])

            start_proxy()
            collector_id = collector.api("/diagnostics")["node_id"]
            ids, tasks, grants, configs = {}, {}, {}, {}
            for node in (first, second):
                ids[node] = node.api("/diagnostics")["node_id"]
                require(node.api("/diagnostics/target") is None, "Docker diagnostic forwarding did not default off")
                tasks[node] = fail_task(node, "initial-failure")
                require(not records(collector, ids[node]), "Docker node forwarded without explicit target")
                grants[node] = collector.api("/diagnostics/grants", "POST", {"source_node_id": ids[node],
                                            "source_organization_id": node.org, "lifetime_seconds": 3600}, expected=201)
                collector.api("/auth/me", credential=grants[node]["credential"], expected=401)
                configs[node] = {"origin": "https://collector:8443", "collector_node_id": collector_id,
                                 "credential": grants[node]["credential"], "ca_pem": ca.read_text(), "expected_revision": 0}
                view = node.api("/diagnostics/target", "PUT", configs[node])
                require(not view["enabled"] and "credential" not in view, "Docker target exposed its credential or defaulted on")
                node.api("/diagnostics/target", "PUT", {**configs[node], "expected_revision": 1, "enabled": True})
                wait(lambda: records(collector, ids[node]), "Docker node did not forward through verified HTTPS")
            first.stop()
            collector.api("/auth/logout", "POST", expected=204)
            collector.token = collector.api("/auth/login", "POST", {"username": "owner", "password": PASSWORD})["token"]
            first.start()
            first.api("/auth/logout", "POST", expected=204)
            first.token = first.api("/auth/login", "POST", {"username": "owner", "password": PASSWORD})["token"]
            first.stop()
            collector.api("/diagnostics/grants/" + grants[first]["grant"]["id"], "DELETE", expected=204)
            first.start()
            pending = fail_task(first, "revoked-grant")
            wait(lambda: first.api("/diagnostics?kind=forwarding_failure")["events"], "revoked Docker grant was not reported")
            require(all(row["event"]["task_id"] != pending for row in records(collector, ids[first])), "revoked Docker grant uploaded errors")
            grant = collector.api("/diagnostics/grants", "POST", {"source_node_id": ids[first],
                                  "source_organization_id": first.org, "lifetime_seconds": 3600}, expected=201)
            first.api("/diagnostics/target", "PUT", {**configs[first], "credential": grant["credential"], "expected_revision": 2, "enabled": True})
            first.stop()
            first.start()
            wait(lambda: any(row["event"]["task_id"] == pending for row in records(collector, ids[first])), "Docker regrant lost backlog")
            collector.stop()
            offline = fail_task(second, "offline-collector")
            time.sleep(2.2)
            second.stop()
            collector.start()
            start_proxy()
            second.start()
            wait(lambda: any(row["event"]["task_id"] == offline for row in records(collector, ids[second])), "Docker collector/source restart lost backlog")
            for node in (first, second):
                rows = records(collector, ids[node])
                require(any(row["event"]["task_id"] == tasks[node] for row in rows), "Docker changed source attribution")
                require(len({row["event"]["id"] for row in rows}) == len(rows), "Docker forwarding duplicated retained failures")
                require(MARKER not in json.dumps(node.api("/diagnostics")), "private Docker task input entered logs")
            require(MARKER not in json.dumps(collector.api("/diagnostics")), "collector exposed private Docker task input")
            for node in nodes:
                result = docker(["exec", "--user", "12345:12346", node.name, "serverctl", "verify-audit"])
                require("audit_ok" in result.stdout, "Docker diagnostic audit failed")
                state = json.loads(docker(["inspect", node.name]).stdout)[0]
                require(state["HostConfig"]["ReadonlyRootfs"] and not state["HostConfig"]["Privileged"]
                        and not state["HostConfig"]["PortBindings"], "diagnostic fixture exposed ports or privileges")
                node.stop()
            print("PASS: three isolated Docker nodes, internal network/private volumes/no host ports, verified HTTPS central diagnostics, "
                  "encrypted default-off forwarding, revocation/regrant, unique errors, offline backlog/restart and audit")
        finally:
            for node in reversed(nodes):
                node.cleanup()
            docker(["network", "rm", network], check=False)


if __name__ == "__main__":
    try:
        main()
    except (SmokeFailure, tls.SmokeFailure) as error:
        print("FAIL: " + str(error), file=sys.stderr)
        sys.exit(1)
    except Exception:
        print("FAIL: diagnostic Docker fixture failed; private output withheld", file=sys.stderr)
        sys.exit(1)
