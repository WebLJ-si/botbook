#!/usr/bin/env python3
"""Start pinned vendor CLIs under mandatory enforcement using empty disposable profiles only.

This checks local --version/auth-status compatibility. It never starts login, a model request,
or a session with credentials. Raw subprocess output and environment are never printed.
"""
import argparse
import json
import os
from pathlib import Path
import re
import selectors
import signal
import stat
import subprocess
import sys
import tempfile
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
CLAUDE_VERSION = "2.1.220"
CODEX_VERSION = "0.146.0"
COMMAND_TIMEOUT = 30
MAX_CAPTURE = 64 * 1024
MAX_TRACE = 1024 * 1024


class SmokeFailure(Exception):
    """Messages are stable labels; never construct one from subprocess output."""


def require(condition, label):
    if not condition:
        raise SmokeFailure(label)


def strict_json(data, label):
    def pairs(items):
        result = {}
        for key, value in items:
            require(key not in result, label)
            result[key] = value
        return result

    def reject_constant(_value):
        raise SmokeFailure(label)

    try:
        return json.loads(data.decode("utf-8"), object_pairs_hook=pairs,
                          parse_constant=reject_constant)
    except (ValueError, UnicodeError, RecursionError):
        raise SmokeFailure(label) from None


def verified_probe(code, output):
    probe = strict_json(output, "invalid sandbox probe JSON (output withheld)")
    require(isinstance(probe, dict) and set(probe) == {"available", "reason"},
            "invalid sandbox probe schema (output withheld)")
    if probe["available"] is False and probe["reason"] == "sandbox_unavailable":
        require(code == 2, "invalid unavailable sandbox exit status")
        return False
    require(code == 0 and probe["available"] is True
            and probe["reason"] == "sandbox_verified", "sandbox probe failed (output withheld)")
    return True


def startup_evidence(code, output, errors):
    """Expose only numeric metadata and fixed diagnostic categories, never CLI output."""
    combined = (output + errors).lower()
    categories = []
    for category, markers in [
        ("memory_reservation", [b"out of memory", b"failed to reserve", b"failed to allocate"]),
        ("thread_creation", [b"pthread_create", b"resource temporarily unavailable"]),
        ("permission_denied", [b"permission denied", b"operation not permitted"]),
        ("helper_failure", [b"sandbox_unavailable", b"sandbox_setup_failed", b"driver_unavailable",
                            b"invalid_input"]),
    ]:
        if any(marker in combined for marker in markers):
            categories.append(category)
    classification = ",".join(categories) or ("unexpected_output" if code == 0 else "unclassified")
    return (f"exit={code}; stdout_bytes={len(output)}; stderr_bytes={len(errors)}; "
            f"categories={classification}; output withheld")


def sanitized_denials(trace, profile):
    """Render fixed vocabulary only, never paths, arguments or subprocess text."""
    allowed_calls = {
        "open", "openat", "openat2", "access", "faccessat", "faccessat2", "stat", "lstat",
        "newfstatat", "statx", "readlink", "readlinkat", "execve", "execveat", "socket",
        "socketpair", "connect", "bind", "listen", "accept", "accept4", "clone", "clone3",
        "fork", "vfork", "prctl", "io_uring_setup", "mkdir", "mkdirat", "rename", "renameat",
        "renameat2", "unlink", "unlinkat", "chmod", "fchmodat", "setpgid", "setsid", "ptrace",
    }
    call_pattern = re.compile(r"^\s*(?:\d+\s+)?(?:([a-z][a-z0-9_]*)\(|<\.\.\. ([a-z][a-z0-9_]*) resumed>)")
    error_pattern = re.compile(r"= -1 (EACCES|EPERM)\b")
    pending = {}
    counts = {}
    for line in trace.decode("utf-8", errors="replace").splitlines():
        pid_match = re.match(r"^\s*(\d+)\s+", line)
        pid = pid_match.group(1) if pid_match else "single"
        if "<unfinished ...>" in line:
            pending[pid] = line[:4096]
            continue
        call = call_pattern.search(line)
        error = error_pattern.search(line)
        context = pending.pop(pid, "") + line if " resumed>" in line else line
        if not call or not error:
            continue
        name = call.group(1) or call.group(2)
        name = name if name in allowed_calls else "other_syscall"
        if str(profile) in context:
            category = "selected_profile"
        elif re.search(r"/proc/(?:self|thread-self|\d+)/maps\b", context):
            category = "proc_maps"
        elif "/proc/" in context:
            category = "proc_metadata"
        elif "/sys/" in context:
            category = "sys_metadata"
        elif ('"/etc/ssl/openssl.cnf"' in context or '"/usr/lib/ssl/openssl.cnf"' in context):
            category = "openssl_configuration"
        elif "/etc/passwd" in context or "/etc/group" in context:
            category = "identity_database"
        elif "/etc/" in context:
            category = "system_configuration"
        elif "/dev/tty" in context:
            category = "terminal"
        elif "/dev/" in context:
            category = "device"
        elif any(prefix in context for prefix in ["/usr/", "/bin/", "/lib/", "/lib64/"]):
            category = "runtime_toolchain"
        elif "/opt/hostedtoolcache/" in context:
            category = "hosted_toolchain"
        elif "/tmp/" in context:
            category = "shared_temporary"
        else:
            category = "other"
        key = (name, error.group(1), category)
        counts[key] = counts.get(key, 0) + 1
    return [{"syscall": name, "errno": error, "path_category": category, "count": count}
            for (name, error, category), count in sorted(counts.items())]


def diagnose_codex_startup(helper, data, organization):
    """One traced --version in another empty profile; never trace a logged-in/model command."""
    profile = data / "organizations" / organization / "profiles" / str(uuid.uuid4())
    home = private_directory(profile / "home")
    config = private_directory(profile / "config")
    workspace = private_directory(profile / "workspace")
    temporary = private_directory(workspace / "tmp")
    environment = clean_environment(data, home, temporary)
    environment["XDG_CONFIG_HOME"] = str(config)
    environment["CODEX_HOME"] = str(config)
    trace = data / "codex-startup.trace"
    # The helper takes min(inherited soft, inherited hard, configured cap), so it preserves this
    # stricter diagnostic file limit. The original untraced result remains the readiness result.
    command = ["/usr/bin/prlimit", f"--fsize={MAX_TRACE}:{MAX_TRACE}", "--", "/usr/bin/strace",
               "-f", "-qq", "-s", "128", "-e", "trace=%file,%process,%network,io_uring_setup,prctl",
               "-o", str(trace), "--", str(helper), "--home", str(home), "--config", str(config),
               "--workspace", str(workspace), "--", "codex", "--version"]
    try:
        code, output, errors = run_bounded(command, environment, workspace, "codex startup trace")
        with trace.open("rb") as stream:
            raw = stream.read(MAX_TRACE + 1)
        require(len(raw) <= MAX_TRACE, "codex startup trace: file limit")
        truncated = len(raw) == MAX_TRACE or code in (-signal.SIGXFSZ, 128 + signal.SIGXFSZ)
        print("DIAGNOSTIC: codex traced empty-profile --version ("
              + f"trace_bytes={len(raw)}; trace_truncated={str(truncated).lower()}; "
              + startup_evidence(code, output, errors) + ")")
        print("DIAGNOSTIC: sanitized denied syscalls "
              + json.dumps(sanitized_denials(raw, profile), separators=(",", ":")))
    except (SmokeFailure, OSError):
        print("DIAGNOSTIC: codex startup trace unavailable; output withheld")


def run_bounded(arguments, environment, directory, label):
    """Bound both output streams and elapsed time; always kill/join the issued process group."""
    process = None
    buffers = {"stdout": bytearray(), "stderr": bytearray()}
    try:
        process = subprocess.Popen(
            arguments, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, env=environment, cwd=directory,
            close_fds=True, start_new_session=True, bufsize=0,
        )
        deadline = time.monotonic() + COMMAND_TIMEOUT
        with selectors.DefaultSelector() as selector:
            for stream, name in [(process.stdout, "stdout"), (process.stderr, "stderr")]:
                selector.register(stream, selectors.EVENT_READ, name)
            while selector.get_map() or process.poll() is None:
                remaining = deadline - time.monotonic()
                require(remaining > 0, label + ": timeout (output withheld)")
                for key, _events in selector.select(min(remaining, 0.1)):
                    chunk = os.read(key.fileobj.fileno(), 4096)
                    if not chunk:
                        selector.unregister(key.fileobj)
                        continue
                    require(sum(map(len, buffers.values())) + len(chunk) <= MAX_CAPTURE,
                            label + ": capture limit (output withheld)")
                    buffers[key.data].extend(chunk)
            code = process.wait(timeout=1)
        return code, bytes(buffers["stdout"]), bytes(buffers["stderr"])
    except (OSError, subprocess.SubprocessError):
        raise SmokeFailure(label + ": command unavailable (output withheld)") from None
    finally:
        if process is not None:
            # Enforcement forbids process-group escape. Kill any remaining members, including
            # descendants of a parent which already exited, before deleting private profile state.
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            finally:
                try:
                    process.wait(timeout=5)
                finally:
                    if process.stdout is not None:
                        process.stdout.close()
                    if process.stderr is not None:
                        process.stderr.close()


def private_directory(path):
    path.mkdir(mode=0o700, parents=True, exist_ok=True)
    require(path.resolve() == path, "profile path is not canonical")
    require(stat.S_IMODE(path.stat().st_mode) == 0o700, "profile path is not private")
    return path


def clean_environment(data, temporary_home, temporary):
    # Deliberately omit inherited credentials, proxies, provider flags and desktop HOME/config.
    return {
        "PATH": "/usr/local/bin:/usr/bin:/bin",
        "DATA_DIR": str(data),
        "HOME": str(temporary_home),
        "XDG_CONFIG_HOME": str(temporary_home),
        "TMPDIR": str(temporary),
        "LANG": "C.UTF-8",
        "LC_ALL": "C.UTF-8",
        "TERM": "dumb",
        "DISABLE_TELEMETRY": "1",
        "DISABLE_ERROR_REPORTING": "1",
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
    }


def unavailable(required, reason):
    print("COULD NOT TEST: " + reason + "; pinned CLI startup requires Linux sandbox enforcement")
    return 1 if required else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--helper", type=Path, default=ROOT / "target/debug/botbook-sandbox",
                        help="built sandbox helper path (provider executables stay fixed under /usr/local/bin)")
    parser.add_argument("--require-enforcement", action="store_true",
                        help="fail instead of skipping when Linux enforcement is unavailable")
    parser.add_argument("--startup-diagnostics", action="store_true",
                        help="trace only a failed Codex --version in another empty profile; sanitize all output")
    args = parser.parse_args()
    def interrupted(_signal, _frame):
        raise SmokeFailure("interrupted; subprocess output withheld")
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    if sys.platform != "linux":
        return unavailable(args.require_enforcement, "native_linux_required")

    helper = args.helper.resolve(strict=True)
    require(helper.is_file() and os.access(helper, os.X_OK), "sandbox helper unavailable")
    previous_umask = os.umask(0o077)
    try:
        with tempfile.TemporaryDirectory(prefix="botbook-isolated-clis-") as directory:
            data = Path(directory).resolve(strict=True)
            probe_home = private_directory(data / "probe-home")
            probe_tmp = private_directory(data / "probe-tmp")
            environment = clean_environment(data, probe_home, probe_tmp)
            code, output, _errors = run_bounded([str(helper), "--probe"], environment,
                                               data, "sandbox probe")
            if not verified_probe(code, output):
                return unavailable(args.require_enforcement, "sandbox_unavailable")
            print("PASS: mandatory sandbox enforcement probe")

            organization = str(uuid.uuid4())
            for driver, expected_version in [
                ("claude", f"{CLAUDE_VERSION} (Claude Code)"),
                ("codex", f"codex-cli {CODEX_VERSION}"),
            ]:
                require(Path("/usr/local/bin", driver).is_file(),
                        driver + ": fixed executable unavailable")
                profile = data / "organizations" / organization / "profiles" / str(uuid.uuid4())
                home = private_directory(profile / "home")
                config = private_directory(profile / "config")
                workspace = private_directory(profile / "workspace")
                temporary = private_directory(workspace / "tmp")
                require(not any(home.iterdir()) and not any(config.iterdir()),
                        driver + ": profile was not empty")
                environment = clean_environment(data, home, temporary)
                environment["XDG_CONFIG_HOME"] = str(config)
                environment["CLAUDE_CONFIG_DIR" if driver == "claude" else "CODEX_HOME"] = str(config)
                launch = [str(helper), "--home", str(home), "--config", str(config),
                          "--workspace", str(workspace), "--", driver]
                code, output, errors = run_bounded([*launch, "--version"], environment,
                                                  workspace, driver + " --version")
                if (args.startup_diagnostics and driver == "codex"
                        and not (code == 0 and output.strip() == expected_version.encode())):
                    diagnose_codex_startup(helper, data, organization)
                require(code == 0 and output.strip() == expected_version.encode(),
                        driver + ": pinned version failed (" + startup_evidence(code, output, errors) + ")")
                status_args = (["--safe-mode", "--setting-sources", "", "auth", "status", "--json"]
                               if driver == "claude" else
                               ["-c", 'cli_auth_credentials_store="file"', "login", "status"])
                code, output, errors = run_bounded([*launch, *status_args], environment,
                                                   workspace, driver + " local auth status")
                require(code == 1, driver + ": expected logged-out exit status ("
                        + startup_evidence(code, output, errors) + ")")
                if driver == "claude":
                    status = strict_json(output, "claude: invalid status JSON (output withheld)")
                    require(isinstance(status, dict) and status.get("loggedIn") is False,
                            "claude: expected logged-out status (output withheld)")
                else:
                    require(not output.strip() and errors.strip() == b"Not logged in",
                            "codex: expected logged-out status (output withheld)")
                print(f"PASS: {driver} {CLAUDE_VERSION if driver == 'claude' else CODEX_VERSION} "
                      "version and logged-out local status under enforcement")
            print("PASS: isolated pinned CLI startup with empty disposable profiles")
            return 0
    finally:
        os.umask(previous_umask)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SmokeFailure as error:
        print("FAIL: " + str(error), file=sys.stderr)
        sys.exit(1)
    except (OSError, subprocess.SubprocessError):
        # Keep provider output, argv, environment and credential-related diagnostics out of logs.
        print("FAIL: isolated CLI smoke failed; subprocess output withheld", file=sys.stderr)
        sys.exit(1)
