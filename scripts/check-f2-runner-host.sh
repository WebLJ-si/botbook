#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Usage: sh scripts/check-f2-runner-host.sh [--fixture-root DIR]

Report Linux cgroup v2 membership, CPU/memory/pids availability and delegation,
and required controller files. The report is diagnostic only. This script never
writes cgroups, launches workloads, or calls Docker.

--fixture-root DIR  Read synthetic controller files and proc/self metadata below
                    DIR. Fixture mode always reports overall NOT READY.
--help              Show this help.
EOF
}

fixture_mode=0
case "${1-}" in
    --help)
        [ "$#" -eq 1 ] || { usage >&2; exit 2; }
        usage
        exit 0
        ;;
    --fixture-root)
        if [ "$#" -ne 2 ] || [ -z "${2-}" ]; then
            usage >&2
            exit 2
        fi
        fixture_mode=1
        cgroup_root=$2
        ;;
    "")
        [ "$#" -eq 0 ] || { usage >&2; exit 2; }
        cgroup_root=/sys/fs/cgroup
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac

host_ready=1
mount_ready=1
membership_ready=1
controllers_ready=1
delegation_ready=1
files_ready=1
missing_controllers=
missing_delegated=
missing_files=

# Emit one delimited record only after finding one unambiguous, well-formed
# cgroup2 mount and exactly one valid v2 membership. Raw paths stay internal.
read_membership_mapping() {
    proc_root=$1
    if [ ! -r "$proc_root/self/cgroup" ] || [ ! -r "$proc_root/self/mountinfo" ]; then
        printf '%s\n' 'ERROR|missing-proc-metadata'
        return 0
    fi
    mapping_output=$(awk '
        FILENAME == ARGV[1] {
            field_count = split($0, cgroup_fields, ":")
            if (cgroup_fields[1] == "0") {
                membership_count++
                if (field_count != 3 || cgroup_fields[2] != "") invalid_membership = 1
                membership = cgroup_fields[3]
            }
            next
        }
        {
            if ($0 == "" || $0 ~ /^[[:space:]]/ || $0 ~ /[[:space:]]$/ || $0 ~ /[[:space:]][[:space:]]/) {
                malformed_mountinfo = 1
                next
            }
            separator = 0
            for (i = 6; i <= NF; i++) {
                if ($i == "-") { separator = i; break }
            }
            if (NF < 10 || $1 !~ /^[0-9]+$/ || $2 !~ /^[0-9]+$/ || $3 !~ /^[0-9]+:[0-9]+$/ ||
                separator < 7 || separator + 3 != NF || $6 == "") {
                malformed_mountinfo = 1
                next
            }
            if ($(separator + 1) == "cgroup2") {
                mount_count++
                if ($5 == "/sys/fs/cgroup") target_mount_count++
                mount_root = $4
                mount_point = $5
                if (index(mount_root, sprintf("%c", 92)) || index(mount_point, sprintf("%c", 92))) escaped = 1
            }
        }
        function invalid_path(path, n, parts, i) {
            if (path !~ /^\// || path ~ /[[:space:]|]/ || index(path, sprintf("%c", 92)) ||
                index(path, "*") || index(path, "?") || index(path, "[") || index(path, "]")) return 1
            if (path != "/" && (path ~ /\/$/ || path ~ /\/\//)) return 1
            n = split(path, parts, "/")
            for (i = 1; i <= n; i++) if (parts[i] == "." || parts[i] == "..") return 1
            return 0
        }
        END {
            if (malformed_mountinfo) { print "ERROR|malformed-mountinfo"; exit }
            if (membership_count != 1) { print "ERROR|v2-membership-count"; exit }
            if (invalid_membership || invalid_path(membership)) { print "ERROR|unsafe-membership-path"; exit }
            if (escaped) { print "ERROR|escaped-mount-path"; exit }
            if (mount_count != 1 || target_mount_count != 1) { print "ERROR|cgroup2-mount-count"; exit }
            if (invalid_path(mount_root) || mount_point != "/sys/fs/cgroup") {
                print "ERROR|unsafe-mount-path"; exit
            }
            print "OK|" mount_root "|" mount_point "|" membership
        }
    ' "$proc_root/self/cgroup" "$proc_root/self/mountinfo" 2>/dev/null) || {
        printf '%s\n' 'ERROR|malformed-mountinfo'
        return 0
    }
    printf '%s\n' "$mapping_output"
}

if [ "$fixture_mode" -eq 1 ]; then
    host_ready=0
    mount_ready=0
    printf '%s\n' 'Host platform: NOT READY - injected fixture cannot attest the running kernel.'
    printf '%s\n' 'Cgroup v2 mount: FIXTURE ONLY - synthetic mountinfo; no host mount check performed.'
    proc_root=$cgroup_root/proc
    membership_record=$(read_membership_mapping "$proc_root")
else
    system=$(uname -s 2>/dev/null || printf 'unknown')
    if [ "$system" = Linux ]; then
        printf '%s\n' 'Host platform: READY - Linux detected.'
    else
        printf 'Host platform: NOT READY - Linux is required (detected %s).\n' "$system"
        host_ready=0
    fi
    proc_root=/proc
    membership_record=$(read_membership_mapping "$proc_root")
    case "$membership_record" in
        OK\|*)
            printf '%s\n' 'Cgroup v2 mount: READY - unique cgroup2 mount found at /sys/fs/cgroup.'
            ;;
        ERROR\|cgroup2-mount-count)
            printf '%s\n' 'Cgroup v2 mount: NOT READY - missing or ambiguous cgroup2 mount at /sys/fs/cgroup.'
            mount_ready=0
            ;;
        ERROR\|escaped-mount-path)
            printf '%s\n' 'Cgroup v2 mount: NOT READY - escaped mount paths are unsupported and cannot be mapped safely.'
            mount_ready=0
            ;;
        ERROR\|malformed-mountinfo)
            printf '%s\n' 'Cgroup v2 mount: NOT READY - mount metadata is malformed or contains empty fields.'
            mount_ready=0
            ;;
        ERROR\|*)
            printf 'Cgroup v2 mount: NOT READY - membership or mount metadata is invalid or ambiguous (%s).\n' "${membership_record#ERROR|}"
            mount_ready=0
            ;;
    esac
fi

case "$membership_record" in
    OK\|*)
        old_ifs=$IFS
        set -f
        IFS='|'
        set -- $membership_record
        IFS=$old_ifs
        set +f
        hierarchy_root=$2
        hierarchy_mount=$3
        process_membership=$4
        if [ "$hierarchy_root" = / ]; then
            relative_membership=${process_membership#/}
        elif [ "$process_membership" = "$hierarchy_root" ]; then
            relative_membership=
        else
            case "$process_membership" in
                "$hierarchy_root"/*) relative_membership=${process_membership#"$hierarchy_root"/} ;;
                *) relative_membership=; membership_ready=0 ;;
            esac
        fi

        if [ "$membership_ready" -eq 1 ]; then
            mapped_path=$cgroup_root
            remaining=$relative_membership
            if [ -L "$mapped_path" ]; then membership_ready=0; fi
            while [ -n "$remaining" ] && [ "$membership_ready" -eq 1 ]; do
                component=${remaining%%/*}
                if [ "$remaining" = "$component" ]; then
                    remaining=
                else
                    remaining=${remaining#*/}
                fi
                case "$component" in
                    ""|.|..) membership_ready=0 ;;
                    *)
                        mapped_path=$mapped_path/$component
                        if [ -L "$mapped_path" ]; then membership_ready=0; fi
                        ;;
                esac
            done
        fi

        if [ "$membership_ready" -eq 1 ] && [ -d "$mapped_path" ]; then
            if [ "$fixture_mode" -eq 1 ]; then
                printf '%s\n' 'Process cgroup membership: FIXTURE MAPPED - path maps beneath supplied hierarchy; this is not host membership evidence.'
            else
                printf '%s\n' 'Process cgroup membership: READY - path maps beneath the selected cgroup2 mount.'
            fi
        else
            membership_ready=0
            printf '%s\n' 'Process cgroup membership: NOT READY - membership does not safely map beneath the selected hierarchy.'
        fi
        ;;
    ERROR\|v2-membership-count)
        membership_ready=0
        printf '%s\n' 'Process cgroup membership: NOT READY - no unique v2 membership entry was found.'
        ;;
    ERROR\|unsafe-membership-path)
        membership_ready=0
        printf '%s\n' 'Process cgroup membership: NOT READY - v2 membership path is malformed or unsafe.'
        ;;
    ERROR\|cgroup2-mount-count)
        membership_ready=0
        printf '%s\n' 'Process cgroup membership: NOT READY - cgroup2 mount mapping is missing or ambiguous.'
        ;;
    ERROR\|escaped-mount-path)
        membership_ready=0
        printf '%s\n' 'Process cgroup membership: NOT READY - escaped mount paths are unsupported and cannot be mapped safely.'
        ;;
    ERROR\|malformed-mountinfo)
        membership_ready=0
        printf '%s\n' 'Process cgroup membership: NOT READY - mount metadata is malformed or contains empty fields.'
        ;;
    ERROR\|*)
        membership_ready=0
        printf '%s\n' 'Process cgroup membership: NOT READY - proc metadata is missing or the mount path is unsafe.'
        ;;
esac

has_controller() {
    controller_text=$1
    controller_name=$2
    printf '%s\n' "$controller_text" | awk -v wanted="$controller_name" '
        { for (i = 1; i <= NF; i++) { token = $i; if (substr(token, 1, 1) == "+") token = substr(token, 2); if (token == wanted) found = 1 } }
        END { exit !found }
    '
}

readable_control_file() {
    [ -f "$1" ] && [ -r "$1" ] && [ ! -L "$1" ]
}

inspect_dir=$cgroup_root
if [ "$membership_ready" -eq 1 ] && [ -n "${mapped_path:-}" ] \
    && readable_control_file "$mapped_path/cgroup.controllers"; then
    inspect_dir=$mapped_path
fi

if readable_control_file "$inspect_dir/cgroup.controllers"; then
    if available_controllers=$(cat "$inspect_dir/cgroup.controllers" 2>/dev/null); then
        for controller in cpu memory pids; do
            if ! has_controller "$available_controllers" "$controller"; then
                missing_controllers="$missing_controllers $controller"
            fi
        done
        if [ -z "$missing_controllers" ]; then
            printf 'Controller availability: READY - cpu memory pids%s.\n' \
                "$( [ "$fixture_mode" -eq 1 ] && printf ' (fixture only)' || : )"
        else
            printf 'Controller availability: NOT READY - unavailable:%s%s.\n' \
                "$missing_controllers" \
                "$( [ "$fixture_mode" -eq 1 ] && printf ' (fixture only)' || : )"
            controllers_ready=0
        fi
    else
        printf '%s\n' 'Controller availability: NOT READY - cgroup.controllers could not be read completely.'
        controllers_ready=0
    fi
else
    printf '%s\n' 'Controller availability: NOT READY - cgroup.controllers is missing, unreadable, or not a regular file.'
    controllers_ready=0
fi

if readable_control_file "$inspect_dir/cgroup.subtree_control"; then
    if delegated_raw=$(cat "$inspect_dir/cgroup.subtree_control" 2>/dev/null); then
        for controller in cpu memory pids; do
            if ! has_controller "$delegated_raw" "$controller"; then
                missing_delegated="$missing_delegated $controller"
            fi
        done
        if [ -z "$missing_delegated" ]; then
            printf 'Controller delegation: READY - cpu memory pids enabled for child cgroups%s.\n' \
                "$( [ "$fixture_mode" -eq 1 ] && printf ' (fixture only)' || : )"
        else
            printf 'Controller delegation: NOT READY - not enabled in cgroup.subtree_control:%s%s.\n' \
                "$missing_delegated" \
                "$( [ "$fixture_mode" -eq 1 ] && printf ' (fixture only)' || : )"
            delegation_ready=0
        fi
    else
        printf '%s\n' 'Controller delegation: NOT READY - cgroup.subtree_control could not be read completely.'
        delegation_ready=0
    fi
else
    printf '%s\n' 'Controller delegation: NOT READY - cgroup.subtree_control is missing, unreadable, or not a regular file.'
    delegation_ready=0
fi

for control_file in cgroup.procs cgroup.subtree_control cpu.max memory.max pids.max; do
    if ! readable_control_file "$inspect_dir/$control_file"; then
        missing_files="$missing_files $control_file"
    fi
done
if [ -z "$missing_files" ]; then
    printf 'Required control files: READY - cgroup.procs cgroup.subtree_control cpu.max memory.max pids.max%s.\n' \
        "$( [ "$fixture_mode" -eq 1 ] && printf ' (fixture only)' || : )"
else
    printf 'Required control files: NOT READY - missing, unreadable, or invalid:%s%s.\n' \
        "$missing_files" \
        "$( [ "$fixture_mode" -eq 1 ] && printf ' (fixture only)' || : )"
    files_ready=0
fi

if [ "$fixture_mode" -eq 0 ] && [ "$host_ready" -eq 1 ] && [ "$mount_ready" -eq 1 ] \
    && [ "$membership_ready" -eq 1 ] && [ "$controllers_ready" -eq 1 ] \
    && [ "$delegation_ready" -eq 1 ] && [ "$files_ready" -eq 1 ]; then
    printf '%s\n' 'Overall host prerequisite: READY - visible Linux cgroup v2 mapping, controllers and required interfaces are present.'
    printf '%s\n' 'Limit: this does not prove broker workload placement, effective limits, isolation, or safe revocation.'
    exit 0
fi

if [ "$fixture_mode" -eq 1 ]; then
    printf '%s\n' 'Overall host prerequisite: NOT READY - fixture results are not host evidence.'
else
    printf '%s\n' 'Overall host prerequisite: NOT READY - resolve every reason above before broker smoke testing.'
fi
printf '%s\n' 'Limit: this does not prove broker workload placement, effective limits, isolation, or safe revocation.'
printf '%s\n' 'This diagnostic does not change F2 acceptance and does not establish runner isolation or broker safety.'
exit 1
