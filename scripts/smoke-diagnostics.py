#!/usr/bin/env python3
"""Three actual daemons, verified loopback HTTPS, durable diagnostic forwarding; no live providers."""
import http.client
import http.server
import importlib.util
import json
from pathlib import Path
import ssl
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[1]
# Reuse only a fixed, trusted repository fixture, never content supplied by an agent or API.
spec = importlib.util.spec_from_file_location("diagnostic_fixture_base", ROOT / "scripts/smoke-organization-bridges.py")
base = importlib.util.module_from_spec(spec)
spec.loader.exec_module(base)
require, SmokeFailure, Node = base.require, base.SmokeFailure, base.Node
MARKER = "private-input-and-header-must-not-be-a-diagnostic-message"


def wait(check, label, seconds=12):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        result = check()
        if result:
            return result
        time.sleep(0.1)
    raise SmokeFailure(label)


def raw(node, token, body):
    connection = http.client.HTTPConnection("127.0.0.1", node.port, timeout=15)
    try:
        connection.request("POST", "/v1/diagnostics/ingest", json.dumps(body),
                           {"Authorization": "Bearer " + token, "Content-Type": "application/json"})
        response = connection.getresponse()
        payload = response.read(65537)
        require(len(payload) <= 65536 and MARKER.encode() not in payload, "diagnostic response reflected private data")
        return response.status, json.loads(payload)
    finally:
        connection.close()


class Proxy:
    def __init__(self, destination, certificate, key):
        proxy = self
        self.lock = threading.Lock()
        self.batches, self.statuses = [], []
        self.drop_next_receipt = True

        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *_args):
                pass

            def do_POST(self):
                self.connection.settimeout(15)
                connection = http.client.HTTPConnection("127.0.0.1", destination.port, timeout=10)
                try:
                    require(self.path == "/v1/diagnostics/ingest", "unexpected diagnostic TLS path")
                    length = int(self.headers.get("Content-Length", "0"))
                    require(0 < length <= 40960, "diagnostic TLS request exceeded bound")
                    body = self.rfile.read(length)
                    connection.request("POST", self.path, body,
                                       {"Authorization": self.headers.get("Authorization", ""), "Content-Type": "application/json"})
                    response = connection.getresponse()
                    payload = response.read(4097)
                    require(len(payload) <= 4096, "diagnostic receipt exceeded bound")
                    status = response.status
                    with proxy.lock:
                        proxy.batches.append(json.loads(body))
                        proxy.statuses.append(status)
                        if status == 200 and proxy.drop_next_receipt:
                            proxy.drop_next_receipt = False
                            status, payload = 503, b'{}'
                    self.send_response(status)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(payload)))
                    self.end_headers()
                    self.wfile.write(payload)
                except Exception:
                    self.close_connection = True
                finally:
                    connection.close()

        class Server(http.server.ThreadingHTTPServer):
            daemon_threads = False
            block_on_close = True

            def handle_error(self, *_args):
                pass

        self.server = Server(("127.0.0.1", 0), Handler)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.minimum_version = ssl.TLSVersion.TLSv1_2
        context.load_cert_chain(certificate, key)
        self.server.socket = context.wrap_socket(self.server.socket, server_side=True)
        self.origin = f"https://127.0.0.1:{self.server.server_port}"
        self.thread = threading.Thread(target=self.server.serve_forever, kwargs={"poll_interval": 0.05})
        self.thread.start()

    def close(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=10)


def fail_task(node, key):
    task = node.api("/tasks", "POST", {"input": MARKER, "approval": False,
                    "execution": {"kind": "mechanical", "operation": {"op": "json_validate"}}},
                    key=key, expected=201)
    wait(lambda: node.api("/tasks/" + task["id"])["state"] == "failed", "diagnostic mechanical failure deadline")
    return task["id"]


def rows(collector, node, kind="task_failure"):
    return collector.api(f"/diagnostics?node_id={node}&kind={kind}&limit=100")["events"]


def main():
    with tempfile.TemporaryDirectory(prefix="botbook-diagnostics-") as directory:
        root = Path(directory)
        nodes, proxy = [], None
        try:
            for label in ("collector", "source-a", "source-b"):
                node = Node(root / label, label)
                nodes.append(node)
                (node.data / "tmp").mkdir()
                node.env["TMPDIR"] = str(node.data / "tmp")
                node.start()
            collector, first, second = nodes
            ca, cert, key = base.certificates(root)
            proxy = Proxy(collector, cert, key)
            collector_id = collector.api("/diagnostics")["node_id"]
            collector.api("/diagnostics", token=collector.reader, expected=403)
            identities, tasks, configs, grants = {}, {}, {}, {}
            for source in (first, second):
                node_id = source.api("/diagnostics")["node_id"]
                identities[source] = node_id
                require(source.api("/diagnostics/target") is None, "diagnostic forwarding did not default off")
                tasks[source] = fail_task(source, "initial-diagnostic-failure")
                require(rows(source, node_id)[0]["event"]["task_id"] == tasks[source], "local failure missing")
                require(not rows(collector, node_id), "unconfigured machine forwarded diagnostics")
                grant = collector.api("/diagnostics/grants", "POST", {"source_node_id": node_id,
                                      "source_organization_id": source.org, "lifetime_seconds": 3600}, expected=201)
                grants[source] = grant
                collector.api("/auth/me", token=grant["credential"], expected=401)
                config = {"origin": proxy.origin, "collector_node_id": collector_id,
                          "credential": grant["credential"], "ca_pem": ca.read_text(), "expected_revision": 0}
                configs[source] = config
                target = source.api("/diagnostics/target", "PUT", config)
                require(not target["enabled"] and grant["credential"] not in json.dumps(target), "target default-off/redaction failed")
                encrypted = source.inspect("SELECT credential FROM diagnostic_target")[0][0]
                require(grant["credential"].encode() not in encrypted, "diagnostic target credential was not encrypted")
            first.api("/diagnostics/target", "PUT", {**configs[first], "enabled": True, "expected_revision": 1})
            # Explicit service configuration must survive ordinary interactive UI logout.
            collector.api("/auth/logout", "POST", expected=204)
            collector.token = collector.api("/auth/login", "POST", {"username": "owner", "password": base.PASSWORD})["token"]
            wait(lambda: rows(collector, identities[first]), "first machine did not reach verified HTTPS collector")
            first.api("/auth/logout", "POST", expected=204)
            first.token = first.api("/auth/login", "POST", {"username": "owner", "password": base.PASSWORD})["token"]
            # The receiver committed, but the proxy hid its first receipt. Source restart must retry safely.
            first.stop()
            first.start()
            wait(lambda: first.api("/diagnostics/target")["acknowledged_sequence"] > 0,
                 "lost-receipt retry did not persist acknowledgement")
            second.api("/diagnostics/target", "PUT", {**configs[second], "enabled": True, "expected_revision": 1})
            wait(lambda: rows(collector, identities[second]), "second machine did not reach collector")
            for source in (first, second):
                records = rows(collector, identities[source])
                require(any(r["event"]["task_id"] == tasks[source] and r["remote"] for r in records), "remote failure attribution changed")
                require(len({r["event"]["id"] for r in records}) == len(records), "lost receipt duplicated diagnostic events")
                require(MARKER not in json.dumps(source.api("/diagnostics"))
                        and MARKER not in json.dumps(collector.api("/diagnostics")), "private input entered diagnostic metadata")
            with proxy.lock:
                batch = json.loads(json.dumps(proxy.batches[0]))
            status, receipt = raw(collector, grants[first]["credential"], batch)
            require(status == 200 and receipt["accepted"] == 0, "replayed diagnostic batch duplicated retained events")
            batch["events"][0]["message"] = MARKER
            require(raw(collector, grants[first]["credential"], batch)[0] == 400, "collector accepted arbitrary diagnostic text")
            first.stop()
            collector.api("/diagnostics/grants/" + grants[first]["grant"]["id"], "DELETE", expected=204)
            first.start()
            rejected = fail_task(first, "revoked-diagnostic-failure")
            wait(lambda: first.api("/diagnostics?kind=forwarding_failure")["events"], "revoked forwarding did not produce local status")
            time.sleep(2.2)
            require(all(r["event"]["task_id"] != rejected for r in rows(collector, identities[first])), "revoked machine uploaded new events")
            # A new explicit grant plus target revision restores the retained backlog.
            grant = collector.api("/diagnostics/grants", "POST", {"source_node_id": identities[first],
                                  "source_organization_id": first.org, "lifetime_seconds": 3600}, expected=201)
            first.api("/diagnostics/target", "PUT", {**configs[first], "credential": grant["credential"],
                      "enabled": True, "expected_revision": 2})
            first.stop()
            first.start()
            wait(lambda: any(r["event"]["task_id"] == rejected for r in rows(collector, identities[first])),
                 "new grant did not restore durable backlog")
            collector.stop()
            pending = fail_task(second, "offline-collector-failure")
            time.sleep(2.2)
            second.stop()
            collector.start()
            second.start()
            wait(lambda: any(r["event"]["task_id"] == pending for r in rows(collector, identities[second])),
                 "collector/source restart lost pending diagnostic events")
            require(all(g["last_received_at"] is not None for g in collector.api("/diagnostics/grants") if not g["revoked"]),
                    "collector omitted last-seen metadata for machines")
            for node in nodes:
                require("audit_ok" in node.command(["verify-audit"]), "diagnostic control audit failed")
                node.stop()
            print("PASS: three actual daemons, verified HTTPS central diagnostics, owner/source scope, private-data exclusion, "
                  "default-off encrypted targets, lost-receipt dedup, revocation/regrant, offline backlog and restart")
        finally:
            for node in nodes:
                node.cleanup()
            if proxy is not None:
                proxy.close()


if __name__ == "__main__":
    try:
        main()
    except SmokeFailure as error:
        print("FAIL: " + str(error), file=sys.stderr)
        sys.exit(1)
    except Exception:
        print("FAIL: diagnostic process fixture failed; private output withheld", file=sys.stderr)
        sys.exit(1)
