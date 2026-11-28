#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
checker=$repo_root/scripts/check-f2-runner-host.sh
tmp_root=$(mktemp -d "${TMPDIR:-/tmp}/botbook-f2-host-check.XXXXXX")
trap 'rm -rf "$tmp_root"' EXIT HUP INT TERM

fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }
assert_contains() {
    case "$1" in *"$2"*) ;; *) fail "expected output to contain: $2" ;; esac
}
assert_not_contains() {
    case "$1" in *"$2"*) fail "output unexpectedly contained sensitive path text: $2" ;; esac
}
make_fixture() {
    name=$1 membership=${2:-/tenant/job} mount_root=${3:-/} mount_point=${4:-/sys/fs/cgroup}
    fixture=$tmp_root/$name
    mkdir -p "$fixture/cgroup/proc/self" "$fixture/cgroup/tenant/job"
    printf '0::%s\n' "$membership" >"$fixture/cgroup/proc/self/cgroup"
    printf '29 23 0:26 %s %s rw - cgroup2 cgroup rw\n' "$mount_root" "$mount_point" >"$fixture/cgroup/proc/self/mountinfo"
    printf 'cpu memory pids\n' >"$fixture/cgroup/cgroup.controllers"
    printf '+cpu +memory +pids\n' >"$fixture/cgroup/cgroup.subtree_control"
    : >"$fixture/cgroup/cgroup.procs"
    : >"$fixture/cgroup/cpu.max"
    : >"$fixture/cgroup/memory.max"
    : >"$fixture/cgroup/pids.max"
}
run_fixture() {
    fixture=$1
    set +e
    output=$(sh "$checker" --fixture-root "$fixture/cgroup" 2>&1)
    status=$?
    set -e
    [ "$status" -eq 1 ] || fail "fixture should be NOT READY (exit 1), got $status: $output"
    assert_contains "$output" 'Overall host prerequisite: NOT READY - fixture results are not host evidence.'
    assert_not_contains "$output" "$fixture"
    printf '%s\n' "$output"
}

sh -n "$checker" || fail 'checker shell syntax'
sh -n "$0" || fail 'fixture shell syntax'
help=$(sh "$checker" --help)
assert_contains "$help" 'Report Linux cgroup v2 membership'
assert_contains "$help" 'The report is diagnostic only.'
assert_contains "$help" 'writes cgroups'

# Fully mapped fixture reports the distinct visibility/delegation checks, but
# must remain NOT READY because synthetic data cannot attest the current host.
make_fixture valid
output=$(run_fixture "$tmp_root/valid")
assert_contains "$output" 'Process cgroup membership: FIXTURE MAPPED - path maps beneath supplied hierarchy; this is not host membership evidence.'
assert_not_contains "$output" '/tenant/job'
assert_contains "$output" 'Controller availability: READY - cpu memory pids (fixture only).'
assert_contains "$output" 'Controller delegation: READY - cpu memory pids enabled for child cgroups (fixture only).'
assert_contains "$output" 'Required control files: READY'
assert_contains "$output" 'does not prove broker workload placement'
printf '%s\n' 'PASS valid delegated fixture'

# A non-root cgroup mount root must map the process path relative to that root.
make_fixture nested /slice/tenant/job /slice
output=$(run_fixture "$tmp_root/nested")
assert_contains "$output" 'Process cgroup membership: FIXTURE MAPPED - path maps beneath supplied hierarchy; this is not host membership evidence.'
assert_not_contains "$output" '/slice/tenant/job'
assert_not_contains "$output" '/tenant/job'
printf '%s\n' 'PASS mount-root subpath mapping'

make_fixture mount-root-membership /slice /slice
output=$(run_fixture "$tmp_root/mount-root-membership")
assert_contains "$output" 'Process cgroup membership: FIXTURE MAPPED - path maps beneath supplied hierarchy; this is not host membership evidence.'
printf '%s\n' 'PASS process at mount root'

# Availability and delegation are separate: visible-but-not-enabled pids fails.
make_fixture disabled
printf 'cpu memory pids\n' >"$tmp_root/disabled/cgroup/cgroup.controllers"
printf '+cpu +memory\n' >"$tmp_root/disabled/cgroup/cgroup.subtree_control"
output=$(run_fixture "$tmp_root/disabled")
assert_contains "$output" 'Controller availability: READY - cpu memory pids (fixture only).'
assert_contains "$output" 'Controller delegation: NOT READY - not enabled in cgroup.subtree_control: pids (fixture only).'
printf '%s\n' 'PASS available-but-not-delegated controller'

make_fixture missing-controller
printf 'cpu memory\n' >"$tmp_root/missing-controller/cgroup/cgroup.controllers"
output=$(run_fixture "$tmp_root/missing-controller")
assert_contains "$output" 'Controller availability: NOT READY - unavailable: pids (fixture only).'
printf '%s\n' 'PASS missing controller'

make_fixture missing-file
rm "$tmp_root/missing-file/cgroup/pids.max"
output=$(run_fixture "$tmp_root/missing-file")
assert_contains "$output" 'Required control files: NOT READY - missing, unreadable, or invalid: pids.max (fixture only).'
printf '%s\n' 'PASS missing control file'

make_fixture unreadable-control
rm "$tmp_root/unreadable-control/cgroup/pids.max"
ln -s "$tmp_root/unreadable-control/does-not-exist" "$tmp_root/unreadable-control/cgroup/pids.max"
output=$(run_fixture "$tmp_root/unreadable-control")
assert_contains "$output" 'Required control files: NOT READY - missing, unreadable, or invalid: pids.max (fixture only).'
printf '%s\n' 'PASS unreadable control target rejected'

make_fixture wrong-type-control
rm "$tmp_root/wrong-type-control/cgroup/pids.max"
mkdir "$tmp_root/wrong-type-control/cgroup/pids.max"
output=$(run_fixture "$tmp_root/wrong-type-control")
assert_contains "$output" 'Required control files: NOT READY - missing, unreadable, or invalid: pids.max (fixture only).'
printf '%s\n' 'PASS non-file control entry rejected'

make_fixture failed-read
mkdir -p "$tmp_root/fake-bin"
cat >"$tmp_root/fake-bin/cat" <<'EOF'
#!/bin/sh
printf 'cpu memory pids\n'
exit 1
EOF
chmod +x "$tmp_root/fake-bin/cat"
set +e
output=$(PATH="$tmp_root/fake-bin:$PATH" /bin/sh "$checker" --fixture-root "$tmp_root/failed-read/cgroup" 2>&1)
read_rc=$?
set -e
[ "$read_rc" -eq 1 ] || fail "failed control read should exit 1, got $read_rc"
assert_contains "$output" 'Controller availability: NOT READY - cgroup.controllers could not be read completely.'
assert_contains "$output" 'Controller delegation: NOT READY - cgroup.subtree_control could not be read completely.'
assert_contains "$output" 'Overall host prerequisite: NOT READY - fixture results are not host evidence.'
assert_not_contains "$output" "$tmp_root"
printf '%s\n' 'PASS partial read failures are not accepted as READY'

make_fixture failed-parser
real_awk=$(command -v awk)
cat >"$tmp_root/fake-bin/awk" <<'EOF'
#!/bin/sh
case "$*" in
    *'/proc/self/cgroup'*)
        printf '/private/f2-secret-fixture-membership\n'
        exit 1
        ;;
    *) exec "$REAL_AWK" "$@" ;;
esac
EOF
chmod +x "$tmp_root/fake-bin/awk"
set +e
output=$(PATH="$tmp_root/fake-bin:$PATH" REAL_AWK="$real_awk" /bin/sh "$checker" --fixture-root "$tmp_root/failed-parser/cgroup" 2>&1)
parser_rc=$?
set -e
[ "$parser_rc" -eq 1 ] || fail "failed mount parser should exit 1, got $parser_rc"
assert_contains "$output" 'mount metadata is malformed or contains empty fields'
assert_contains "$output" 'Overall host prerequisite: NOT READY - fixture results are not host evidence.'
assert_not_contains "$output" '/private/f2-secret-fixture-membership'
printf '%s\n' 'PASS parser failure is redacted and fail-closed'

make_fixture ambiguous
printf '30 23 0:27 / /sys/fs/cgroup rw - cgroup2 cgroup rw\n' >>"$tmp_root/ambiguous/cgroup/proc/self/mountinfo"
output=$(run_fixture "$tmp_root/ambiguous")
assert_contains "$output" 'cgroup2 mount mapping is missing or ambiguous'
printf '%s\n' 'PASS ambiguous cgroup2 mounts'

make_fixture multiple-mounts
printf '30 23 0:27 /slice /alt/cgroup rw - cgroup2 cgroup rw\n' >>"$tmp_root/multiple-mounts/cgroup/proc/self/mountinfo"
output=$(run_fixture "$tmp_root/multiple-mounts")
assert_contains "$output" 'cgroup2 mount mapping is missing or ambiguous'
assert_not_contains "$output" '/alt/cgroup'
printf '%s\n' 'PASS multiple cgroup2 mount mappings rejected'

make_fixture bind-mount /slice/tenant/job /slice
output=$(run_fixture "$tmp_root/bind-mount")
assert_contains "$output" 'Process cgroup membership: FIXTURE MAPPED - path maps beneath supplied hierarchy; this is not host membership evidence.'
printf '%s\n' 'PASS single bind-mounted subtree maps safely'

make_fixture optional-mount-fields
printf '29 23 0:26 / /sys/fs/cgroup rw shared:4 master:1 - cgroup2 cgroup rw\n' >"$tmp_root/optional-mount-fields/cgroup/proc/self/mountinfo"
output=$(run_fixture "$tmp_root/optional-mount-fields")
assert_contains "$output" 'Process cgroup membership: FIXTURE MAPPED - path maps beneath supplied hierarchy; this is not host membership evidence.'
printf '%s\n' 'PASS valid mountinfo optional fields accepted'

make_fixture escaped
printf '29 23 0:26 /bad\\040root /sys/fs/cgroup rw - cgroup2 cgroup rw\n' >"$tmp_root/escaped/cgroup/proc/self/mountinfo"
output=$(run_fixture "$tmp_root/escaped")
assert_contains "$output" 'escaped mount paths are unsupported'
assert_not_contains "$output" '/bad\040root'
printf '%s\n' 'PASS escaped mount path rejected'

make_fixture escaped-mount-point
printf '29 23 0:26 / /sys/fs/cgroup\\040alias rw - cgroup2 cgroup rw\n' >"$tmp_root/escaped-mount-point/cgroup/proc/self/mountinfo"
output=$(run_fixture "$tmp_root/escaped-mount-point")
assert_contains "$output" 'escaped mount paths are unsupported'
assert_not_contains "$output" '/sys/fs/cgroup\040alias'
printf '%s\n' 'PASS escaped mount point rejected'

make_fixture empty-mountinfo-field
printf '29 23 0:26 /  /sys/fs/cgroup rw - cgroup2 cgroup rw\n' >"$tmp_root/empty-mountinfo-field/cgroup/proc/self/mountinfo"
output=$(run_fixture "$tmp_root/empty-mountinfo-field")
assert_contains "$output" 'mount metadata is malformed or contains empty fields'
printf '%s\n' 'PASS empty mountinfo field rejected'

make_fixture extra-mountinfo-field
printf '29 23 0:26 / /sys/fs/cgroup rw - cgroup2 cgroup rw trailing\n' >"$tmp_root/extra-mountinfo-field/cgroup/proc/self/mountinfo"
output=$(run_fixture "$tmp_root/extra-mountinfo-field")
assert_contains "$output" 'mount metadata is malformed or contains empty fields'
printf '%s\n' 'PASS extra mountinfo field rejected'

make_fixture traversal /tenant/../outside
output=$(run_fixture "$tmp_root/traversal")
assert_contains "$output" 'v2 membership path is malformed or unsafe'
assert_not_contains "$output" '/tenant/../outside'
printf '%s\n' 'PASS traversal membership rejected'

make_fixture escaped-membership '/tenant/escaped\040name'
output=$(run_fixture "$tmp_root/escaped-membership")
assert_contains "$output" 'v2 membership path is malformed or unsafe'
assert_not_contains "$output" '/tenant/escaped\040name'
printf '%s\n' 'PASS escaped membership rejected'

make_fixture malformed-membership '/secret-org/profile/task:unexpected'
output=$(run_fixture "$tmp_root/malformed-membership")
assert_contains "$output" 'v2 membership path is malformed or unsafe'
assert_not_contains "$output" '/secret-org/profile/task'
printf '%s\n' 'PASS malformed membership rejected without path leak'

make_fixture glob-membership '/secret[org]/profile/*'
output=$(run_fixture "$tmp_root/glob-membership")
assert_contains "$output" 'v2 membership path is malformed or unsafe'
assert_not_contains "$output" '/secret[org]/profile/*'
printf '%s\n' 'PASS shell pattern characters rejected without path leak'

make_fixture no-membership
: >"$tmp_root/no-membership/cgroup/proc/self/cgroup"
output=$(run_fixture "$tmp_root/no-membership")
assert_contains "$output" 'no unique v2 membership entry was found'
printf '%s\n' 'PASS missing membership rejected'

make_fixture missing-proc-file
rm "$tmp_root/missing-proc-file/cgroup/proc/self/mountinfo"
output=$(run_fixture "$tmp_root/missing-proc-file")
assert_contains "$output" 'proc metadata is missing or the mount path is unsafe'
assert_not_contains "$output" "$tmp_root"
printf '%s\n' 'PASS missing proc metadata rejected without path leak'

make_fixture duplicate-membership
printf '0::/other\n' >>"$tmp_root/duplicate-membership/cgroup/proc/self/cgroup"
output=$(run_fixture "$tmp_root/duplicate-membership")
assert_contains "$output" 'no unique v2 membership entry was found'
printf '%s\n' 'PASS duplicate membership rejected'

make_fixture malformed-v2-membership '/secret-org/profile/task'
printf '0:cpu:/unexpected-v1-line\n' >"$tmp_root/malformed-v2-membership/cgroup/proc/self/cgroup"
output=$(run_fixture "$tmp_root/malformed-v2-membership")
assert_contains "$output" 'v2 membership path is malformed or unsafe'
assert_not_contains "$output" '/secret-org/profile/task'
assert_not_contains "$output" '/unexpected-v1-line'
printf '%s\n' 'PASS malformed v2 membership rejected without path leak'

make_fixture outside-mount-root /elsewhere/job /slice
output=$(run_fixture "$tmp_root/outside-mount-root")
assert_contains "$output" 'membership does not safely map beneath the selected hierarchy.'
assert_not_contains "$output" '/elsewhere/job'
printf '%s\n' 'PASS membership outside mount root rejected'

make_fixture symlink-component
mkdir -p "$tmp_root/outside/job"
rm -rf "$tmp_root/symlink-component/cgroup/tenant"
ln -s "$tmp_root/outside" "$tmp_root/symlink-component/cgroup/tenant"
output=$(run_fixture "$tmp_root/symlink-component")
assert_contains "$output" 'membership does not safely map beneath the selected hierarchy.'
printf '%s\n' 'PASS symlink membership component rejected'

make_fixture symlink-root
ln -s "$tmp_root/symlink-root/cgroup" "$tmp_root/cgroup-root-link"
set +e
output=$(sh "$checker" --fixture-root "$tmp_root/cgroup-root-link" 2>&1)
link_status=$?
set -e
[ "$link_status" -eq 1 ] || fail "symlink fixture root should be NOT READY, got $link_status"
assert_contains "$output" 'membership does not safely map beneath the selected hierarchy.'
printf '%s\n' 'PASS symlink fixture root rejected'

make_fixture malformed-mount-root /tenant/job /slice/../escape
output=$(run_fixture "$tmp_root/malformed-mount-root")
assert_contains "$output" 'mount path is unsafe'
assert_not_contains "$output" '/slice/../escape'
printf '%s\n' 'PASS malformed mount root rejected'

set +e
bad_args=$(sh "$checker" --unknown 2>&1)
bad_status=$?
set -e
[ "$bad_status" -eq 2 ] || fail "unknown option should exit 2, got $bad_status"
assert_contains "$bad_args" 'Usage:'
printf '%s\n' 'PASS unknown option rejected'

printf '%s\n' 'All synthetic cgroup host-checker fixtures passed.'
