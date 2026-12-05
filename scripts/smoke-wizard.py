#!/usr/bin/env python3
"""Run the real first-run command with private temporary data and no provider calls."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

if not __debug__:
    raise SystemExit("this smoke test checks with assert; run it without -O or PYTHONOPTIMIZE")

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "target" / "debug" / "serverctl"

with tempfile.TemporaryDirectory(prefix="botbook-wizard-") as directory:
    env = dict(os.environ, DATA_DIR=directory)
    password = "wizard-fixture-password"
    answers = f"Example\nowner\n{password}\n{password}\nmock\n"
    result = subprocess.run([str(BIN), "wizard", "sl"], input=answers, text=True,
                            capture_output=True, timeout=20, env=env)
    assert result.returncode == 0, "wizard failed (output withheld)"
    assert password not in result.stdout and password not in result.stderr
    setup = json.loads(result.stdout.splitlines()[-1])
    assert setup["requested_driver"] == "mock"
    assert setup["execution_available"] is True
    assert result.stdout.count(setup["token"]) == 1
    assert json.loads(Path(directory, "organization.json").read_text()) == setup["organization_id"]
    again = subprocess.run([str(BIN), "wizard", "sl"], input="", text=True,
                           capture_output=True, timeout=20, env=env)
    assert again.returncode == 1 and not again.stdout
    assert setup["token"] not in again.stderr
    verify = subprocess.run([str(BIN), "verify-audit"], text=True,
                            capture_output=True, timeout=20, env=env)
    assert verify.returncode == 0 and "audit_ok" in verify.stdout

print("wizard smoke passed: localized setup, one-time token, reinitialization denial, audit")
