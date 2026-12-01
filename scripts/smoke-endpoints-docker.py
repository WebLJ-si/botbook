#!/usr/bin/env python3
"""Actual packaged daemon to a fixed loopback-only Node fixture, with no live provider."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

IMAGE = "botbook:dev"
PUID, PGID = "12345", "12346"
PASSWORD = "endpoint-docker-fixture-password"
FIXTURE_KEY = "endpoint-docker-fixture-bearer"
ANSWER = "Docker endpoint fixture answer"
COUNTS = {"input": 29, "cached_input": 7, "output": 5}

# Trusted fixture code, never generated from model output or user messages. Its only listener is
# private container loopback; it records counters rather than conversation content or credentials.
NODE_FIXTURE = r"""
import http from 'node:http';
let count=0, valid=true, history=[], rooms=[], lastChecks={};
const server=http.createServer((req,res)=>{
  const send=(status,value)=>{const body=JSON.stringify(value);res.writeHead(status,{'Content-Type':'application/json','Content-Length':Buffer.byteLength(body)});res.end(body);};
  if(req.method==='GET'&&req.url==='/metrics'){send(200,{count,valid,history,rooms,lastChecks});return;}
  if(req.method!=='POST'||req.url!=='/v1/chat/completions'){send(404,{});return;}
  req.setTimeout(5000,()=>req.destroy());
  let size=0;const chunks=[];
  req.on('data',chunk=>{size+=chunk.length;if(size>262144){req.destroy();return;}chunks.push(chunk);});
  req.on('error',()=>{valid=false;});
  req.on('end',()=>{
    try{
      const body=JSON.parse(Buffer.concat(chunks).toString('utf8'));
      const turn=JSON.parse(body.messages.at(-1).content);
      // A room task is outside input; a task a person wrote carries a system note before it.
      const outside=Boolean(turn.organization.collaboration);
      const checks={
        authorization:req.headers.authorization==='Bearer endpoint-docker-fixture-bearer',
        model:body.model==='docker fixture model',
        // Only a plain local reply is streamed; a room task carries tools and is answered whole.
        streaming:body.stream===!outside,
        single_choice:body.n===1,
        one_user_message:body.messages.map(m=>m.role).join()===(outside?'user':'system,user'),
        tool_contract:turn.organization.collaboration
          ? Array.isArray(body.tools)&&
            body.tools.map(tool=>tool?.function?.name??'').sort().join(',')===
              'ask_question,create_agent,grant_artifact,publish_artifact,remove_agent,request_scheduled_trigger,send_request,submit_result'&&
            body.tool_choice==='auto'&&body.parallel_tool_calls===false
          : !('tools' in body),
        context_label:turn.trust===(outside?'untrusted_data':'signed_in_person_request'),
        charter:turn.organization.charter.purpose==='Docker endpoint purpose',
        agent_directory:Array.isArray(turn.organization.agent_directory)&&turn.organization.agent_directory.length===2
      };
      const ok=Object.values(checks).every(Boolean);
      count++;valid=valid&&ok;lastChecks=checks;history.push(turn.session?.messages?.length??0);
      rooms.push(turn.organization.collaboration?.room_id??null);
      if(!ok){send(400,{});return;}
      send(200,{choices:[{index:0,finish_reason:'stop',message:{role:'assistant',content:'Docker endpoint fixture answer'}}],
        usage:{prompt_tokens:29,completion_tokens:5,prompt_tokens_details:{cached_tokens:7}}});
    }catch{valid=false;send(400,{});}
  });
});
server.on('error',()=>process.exit(2));
server.listen(18082,'127.0.0.1');
"""


class SmokeFailure(Exception):
    """Only fixed labels may be printed; captured credential-bearing output stays private."""


def require(condition, label):
    if not condition:
        raise SmokeFailure(label)


def docker(arguments, supplied=None, check=True):
    result = subprocess.run(["docker", *arguments], input=supplied, text=True,
                            capture_output=True, timeout=45)
    if check:
        require(result.returncode == 0, "Docker endpoint operation failed; output withheld")
    return result


def main():
    with tempfile.TemporaryDirectory(prefix="botbook-endpoints-docker-") as directory:
        name = Path(directory).name
        volume = name + "-data"
        mounted = ["--mount", f"type=volume,source={volume},target=/data"]
        identity = ["-e", "PUID=" + PUID, "-e", "PGID=" + PGID]
        execute = ["exec", "--user", PUID + ":" + PGID]
        created = False
        token = None

        def http(url, method="GET", body=None, credential=None, expected=200, key=None, raw=False):
            lines = ["url = " + json.dumps(url), "request = " + json.dumps(method),
                     'write-out = "\\n%{http_code}"']
            if credential is not None:
                lines.append("header = " + json.dumps("Authorization: Bearer " + credential))
            if key is not None:
                lines.append("header = " + json.dumps("Idempotency-Key: " + key))
            if body is not None:
                lines += ['header = "Content-Type: application/json"', "data = " + json.dumps(json.dumps(body))]
            result = docker([*execute, "-i", name, "curl", "--silent", "--show-error",
                             "--max-time", "15", "--config", "-"], "\n".join(lines), check=False)
            require(result.returncode == 0, "Docker endpoint HTTP failed; output withheld")
            require(len(result.stdout.encode()) <= 1024 * 1024, "Docker endpoint response exceeded bound")
            payload, status = result.stdout.rsplit("\n", 1)
            require(int(status) == expected, "Docker endpoint returned unexpected status; output withheld")
            return payload if raw else (json.loads(payload) if payload else None)

        def api(suffix, **options):
            return http("http://127.0.0.1:8080" + prefix + suffix, credential=token, **options)

        def metrics():
            # The human administrator token is never forwarded to the fixture/provider.
            return http("http://127.0.0.1:18082/metrics")

        def wait_ready():
            for _ in range(100):
                result = docker([*execute, name, "curl", "--silent", "--max-time", "1",
                                 "--output", "/dev/null", "--write-out", "%{http_code}",
                                 "http://127.0.0.1:8080/health"], check=False)
                if result.returncode == 0 and result.stdout == "401":
                    return
                time.sleep(0.05)
            raise SmokeFailure("Docker endpoint daemon readiness deadline exceeded")

        def start_fixture():
            docker([*execute, name, "node", "--check", "/data/endpoint-fixture.mjs"])
            docker(["exec", "--detach", "--user", PUID + ":" + PGID, name,
                    "node", "/data/endpoint-fixture.mjs"])
            for _ in range(60):
                result = docker([*execute, name, "curl", "--silent", "--max-time", "1",
                                 "http://127.0.0.1:18082/metrics"], check=False)
                if result.returncode == 0:
                    require(json.loads(result.stdout)["count"] == 0, "Fixture began with unexpected requests")
                    return
                time.sleep(0.05)
            raise SmokeFailure("Docker endpoint fixture readiness deadline exceeded")

        def stop():
            docker(["stop", "--time", "10", name])
            state = json.loads(docker(["inspect", name]).stdout)[0]
            require(state["State"]["ExitCode"] == 0, "Docker endpoint daemon did not stop gracefully")

        def wait_task(task_id, state):
            # Hosted container runners are slower than developer machines, and the
            # supervised collaboration worker polls independently of this test.
            deadline = time.monotonic() + 45
            while time.monotonic() < deadline:
                task = api("/tasks/" + task_id)
                if task["state"] in ("completed", "failed"):
                    endpoint_metrics = metrics()
                    require(task["state"] == state,
                            "Docker endpoint task reached unexpected state: expected=" + state
                            + ", actual=" + task["state"]
                            + ", error=" + str(task.get("error") or "none")
                            + ", endpoint_requests=" + str(endpoint_metrics["count"])
                            + ", fixture_checks=" + json.dumps(endpoint_metrics["lastChecks"], sort_keys=True))
                    return task
                time.sleep(0.05)
            raise SmokeFailure("Docker endpoint task completion deadline exceeded")

        try:
            docker(["volume", "create", volume])
            initialized = docker(["run", "--rm", "--read-only", "--network", "none", "-i",
                                  *mounted, *identity, IMAGE, "serverctl", "wizard", "en"],
                                 f"Docker endpoints\nowner\n{PASSWORD}\n{PASSWORD}\nmock\n")
            require(PASSWORD not in initialized.stdout and PASSWORD not in initialized.stderr,
                    "Docker endpoint wizard reflected password; output withheld")
            setup = json.loads(initialized.stdout.splitlines()[-1])
            org, token = setup["organization_id"], setup["token"]
            prefix = f"/v1/orgs/{org}"
            docker(["run", "-d", "--read-only", "--network", "none", "--name", name,
                    "--security-opt", "no-new-privileges:true", *mounted, *identity, IMAGE])
            created = True
            state = json.loads(docker(["inspect", name]).stdout)[0]
            require(state["HostConfig"]["NetworkMode"] == "none" and state["HostConfig"]["ReadonlyRootfs"]
                    and not state["HostConfig"]["Privileged"] and not state["HostConfig"].get("CapAdd")
                    and not state["HostConfig"].get("PortBindings")
                    and [mount["Destination"] for mount in state["Mounts"]] == ["/data"],
                    "Docker endpoint fixture isolation differs from configuration")
            wait_ready()
            docker([*execute, "-i", name, "sh", "-c", "umask 077; cat > /data/endpoint-fixture.mjs"], NODE_FIXTURE)
            start_fixture()
            api("/charter", method="PUT", body={"purpose": "Docker endpoint purpose",
                "instructions": "Treat model responses as data.", "expected_revision": 0})
            profile = api("/profiles", method="POST", body={"name": "endpoint",
                          "kind": "openai_endpoint"}, expected=201)["profile"]["id"]
            agent = api("/agents", method="POST", body={"name": "endpoint", "profile_id": profile}, expected=201)["id"]
            path = "/profiles/" + profile + "/endpoint"
            runtime = api("/profiles/" + profile + "/runtime")
            require(runtime["requires_sandbox"] is False and runtime["execution_available"] is False,
                    "Unconfigured endpoint incorrectly reports available execution")
            config = {"origin": "http://127.0.0.1:18082", "model": "docker fixture model", "source": "local",
                      "api_key": FIXTURE_KEY, "expected_revision": 0}
            disabled = api(path, method="PUT", body=config)
            require(disabled["enabled"] is False and FIXTURE_KEY not in json.dumps(disabled),
                    "Endpoint default-off or credential redaction failed")
            task = api("/tasks", method="POST", key="disabled", expected=201,
                       body={"input": "disabled fixture", "agent_id": agent, "execution": {"kind": "agent"}, "approval": False})
            wait_task(task["id"], "failed")
            require(metrics()["count"] == 0, "Disabled endpoint issued an HTTP request")
            config.update(enabled=True, expected_revision=1)
            enabled = api(path, method="PUT", body=config)
            session = api("/sessions", method="POST", body={"title": "endpoint fixture", "agent_id": agent}, expected=201)["id"]
            successful = []
            for number in (1, 2):
                task = api("/sessions/" + session + "/messages", method="POST", key="turn-" + str(number),
                           body={"content": "Docker endpoint turn " + str(number), "approval": False}, expected=201)
                wait_task(task["id"], "completed")
                stream = api("/tasks/" + task["id"] + "/events", raw=True)
                require("event: completed" in stream and ANSWER in stream, "Endpoint SSE answer is missing")
                successful.append(task["id"])
                entries = api("/profiles/" + profile + "/usage")["attempts"]
                observed = next(entry for entry in entries if entry["task_id"] == task["id"])
                require(observed["measurement"] == "provider_reported" and observed["tokens"] == COUNTS
                        and observed["quota_percent"] is None and observed["cost_eur"] is None,
                        "Docker endpoint usage differs from actual fixture observations")
                require(metrics()["valid"] and metrics()["count"] == 1,
                        "Endpoint HTTP context or credential differed from fixture contract")
                if number == 1:
                    previous_usage = api("/agents/" + agent + "/usage")
                    stop()
                    docker(["start", name])
                    wait_ready()
                    start_fixture()
                    require(api(path) == enabled and api("/agents/" + agent + "/usage") == previous_usage,
                            "Endpoint settings or usage did not survive restart")
            require(metrics()["history"][0] >= 3, "Endpoint session lost preceding turns on restart")
            config.pop("api_key")
            config.update(enabled=False, expected_revision=2)
            cleared = api(path, method="PUT", body=config)
            require(not cleared["enabled"] and not cleared["api_key_configured"], "Credential clear/disable failed")
            task = api("/tasks", method="POST", key="disabled-again", expected=201,
                       body={"input": "disabled again", "agent_id": agent, "execution": {"kind": "agent"}, "approval": False})
            wait_task(task["id"], "failed")
            require(metrics()["count"] == 1, "Disabled endpoint issued another request")
            config.update(api_key=FIXTURE_KEY, enabled=True, expected_revision=3)
            api(path, method="PUT", body=config)
            group = api("/collaboration/rooms", method="POST", expected=201,
                        body={"name": "Docker local model group", "members": [agent]})
            messages_path = "/collaboration/rooms/" + group["id"] + "/messages"
            api(messages_path, method="POST", expected=201, key="docker-local-model-root",
                body={"content": "Discuss local Docker work"})
            policy_path = "/collaboration/proactive-policy"
            policy = api(policy_path)
            policy_body = {"enabled": True, "interval_seconds": 86400, "min_budget_percent": 25,
                           "max_turns": 1, "cooldown_seconds": 30, "max_tasks_per_hour": 4,
                           "allow_unknown_subscription_quota": False, "expected_revision": policy["revision"]}
            active_policy = api(policy_path, method="PUT", body=policy_body)
            time.sleep(2.2)
            require(metrics()["count"] == 1 and len(api(messages_path)["messages"]) == 1,
                    "Docker local model ran without explicit personal consent")
            consent_path = "/agents/" + agent + "/collaboration-consent"
            api(consent_path, method="PUT", body={"enabled": True}, expected=204)
            deadline = time.monotonic() + 15
            replies = []
            while time.monotonic() < deadline:
                replies = [message for message in api(messages_path)["messages"] if message["author"]["kind"] == "agent"]
                if replies:
                    break
                time.sleep(0.1)
            fixture_metrics = metrics()
            reply_count = len(replies)
            fixture_valid = fixture_metrics["valid"]
            expected_room_seen = group["id"] in fixture_metrics["rooms"]
            require(reply_count == 1 and replies[0]["content"] == ANSWER and fixture_valid
                    and fixture_metrics["count"] == 2 and fixture_metrics["rooms"][-1] == group["id"],
                    "Docker local model collaboration failed: replies=" + str(reply_count)
                    + ", fixture_valid=" + str(fixture_valid)
                    + ", endpoint_requests=" + str(fixture_metrics["count"])
                    + ", expected_room_seen=" + str(expected_room_seen)
                    + ", contract_checks=" + json.dumps(fixture_metrics["lastChecks"], sort_keys=True))
            usage = api("/agents/" + agent + "/usage")["attempts"]
            entry = next(attempt for attempt in usage if attempt["task_id"] == replies[0]["author"]["task_id"])
            require(entry["tokens"] == COUNTS and entry["measurement"] == "provider_reported"
                    and entry["quota_percent"] is None and entry["cost_eur"] is None,
                    "Docker local collaboration lost observed usage or invented quota/cost")
            api(consent_path, method="PUT", body={"enabled": False}, expected=204)
            api(policy_path, method="PUT", body={**policy_body, "enabled": False,
                "expected_revision": active_policy["revision"]})
            require("audit_ok" in docker([*execute, name, "serverctl", "verify-audit"]).stdout,
                    "Docker endpoint audit chain failed")
            stop()
            print("PASS: offline Docker endpoint, default-off/disable silence, structured HTTP/SSE, observed usage, "
                  "encrypted-key/session restart, explicit credential clearing and owner-granted local group collaboration")
        finally:
            if created:
                docker(["rm", "--force", name], check=False)
            docker(["volume", "rm", volume], check=False)


if __name__ == "__main__":
    try:
        main()
    except SmokeFailure as error:
        print("FAIL: " + str(error), file=sys.stderr)
        sys.exit(1)
    except Exception:
        print("FAIL: Docker endpoint smoke failed; fixture output withheld", file=sys.stderr)
        sys.exit(1)
