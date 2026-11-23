"""No model calls or credential-file access. Only CLI status/help/schema operations."""
import os
from pathlib import Path
import subprocess
import tempfile

with tempfile.TemporaryDirectory(prefix="botbook-profile-spike-") as directory:
    for name in ("a", "b"):
        profile = Path(directory) / name
        (profile / "codex").mkdir(parents=True)
        (profile / "claude").mkdir()
        env = {k: v for k, v in os.environ.items()
               if not any(word in k.upper() for word in
                          ("TOKEN", "API_KEY", "AUTH", "SECRET", "CLAUDE", "CODEX"))}
        env.update(CODEX_HOME=str(profile / "codex"),
                   CLAUDE_CONFIG_DIR=str(profile / "claude"),
                   CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1")
        for command in (("codex", "login", "status"),
                        ("claude", "auth", "status", "--json")):
            result = subprocess.run(command, capture_output=True, text=True,
                                    timeout=20, env=env)
            # Never relay raw CLI output that might contain account information.
            print(name, command[0], "status_exit", result.returncode)
        result = subprocess.run(
            ["codex", "app-server", "generate-json-schema", "--out", str(profile / "schema")],
            capture_output=True, text=True, timeout=20, env=env)
        print(name, "schema_exit", result.returncode)
        for filename in ("ClientRequest.json", "ServerRequest.json", "GetAccountRateLimitsResponse.json"):
            for path in (profile / "schema").rglob(filename):
                content = path.read_text()
                print(filename, "rateLimits", "rateLimits" in content,
                      "requestApproval", "requestApproval" in content)
