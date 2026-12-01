#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 The WeaveSignal contributors
#
# Podman Quadlets for a WeaveSignal station, generated from the Compose bundle (ADR-0022: a
# documented route). The Compose file stays the one description of the station: this resolves
# it with the station's settings (`podman compose config`) and writes one systemd unit per
# container and per volume, the services' settings files, and a target that starts them all.
#
#   ./generate.sh --env-file ~/.config/weavesignal/station.env --out ~/.config/weavesignal/quadlets
#   ./generate.sh ... --create-secrets     also store the secrets as Podman secrets
#
# The settings file is the one weavesignal.sh writes (`weavesignal.sh --no-start --env-file ...`).
# No secret is written into a unit or a settings file: each container is given its secrets as
# Podman secrets (`Secret=`), which --create-secrets makes from the settings file, passing each
# value on standard input, never on a command line. Volumes keep the Compose bundle's names
# (<project>_<volume>), so a station moved from Compose to Quadlets keeps its data.
#
# Then, as the user who runs the station:
#   cp OUT/containers/systemd/* ~/.config/containers/systemd/
#   cp OUT/systemd/* ~/.config/systemd/user/
#   systemctl --user daemon-reload && systemctl --user start <project>.target
#
# On a public station there is also <project>-turn-renew.timer. LiveKit reads TURN over TLS's
# certificate once, when it starts; to have it read each renewed one by itself:
#   systemctl --user enable --now <project>-turn-renew.timer
# It runs `weavesignal.sh --renew-turn --if-idle` daily, which restarts LiveKit's unit alone, only
# when the certificate is newer than LiveKit's start, nobody is in a room and the desk is not on
# air. It calls this checkout's weavesignal.sh with this settings file: generate again if either moves.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
compose_dir=$(cd "$here/../compose" && pwd)
project=weavesignal
env_file=''
out=''
create=false
while [ $# -gt 0 ]; do
  case $1 in
    --env-file) env_file=${2:?}; shift ;;
    --out) out=${2:?}; shift ;;
    --project) project=${2:?}; shift ;;
    --create-secrets) create=true ;;
    -h|--help) sed -n '5,29p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "generate.sh: unknown option $1" >&2; exit 2 ;;
  esac
  shift
done
[ -n "$env_file" ] && [ -f "$env_file" ] || { echo "generate.sh: --env-file names no file (weavesignal.sh --no-start writes one)" >&2; exit 2; }
[ -n "$out" ] || { echo "generate.sh: --out is needed" >&2; exit 2; }
[[ $project =~ ^[a-z0-9][a-z0-9_-]*$ ]] || { echo "generate.sh: bad project name" >&2; exit 2; }
env_file=$(cd "$(dirname "$env_file")" && pwd)/$(basename "$env_file")
umask 077
mkdir -p "$out"
out=$(cd "$out" && pwd)

# A public station (PUBLIC_DOMAIN in the settings) adds the proxy: public.yaml, as weavesignal.sh does.
files=(-f compose.yaml)
grep -q '^PUBLIC_DOMAIN=.' "$env_file" && files+=(-f public.yaml)
# The telephone line (17f) adds Valkey and LiveKit's SIP service: phone.yaml.
grep -q '^PHONE=true' "$env_file" && files+=(-f phone.yaml)
# The rehearsal studio (1.3) adds the rehearsal desk: rehearsal.yaml, one more unit.
grep -qx 'REHEARSAL=true' "$env_file" && files+=(-f rehearsal.yaml)
# A GPU for the desk (17e) adds gpu.yaml, as weavesignal.sh does: GPU=nvidia with video on. The
# card reaches the desk's unit as AddDevice= with its CDI name.
grep -qx 'GPU=nvidia' "$env_file" && grep -qx 'VIDEO=true' "$env_file" && files+=(-f gpu.yaml)
resolved=$(cd "$compose_dir" && podman compose --env-file "$env_file" -p "$project" "${files[@]}" config --format json)
# The conversion reads the resolved bundle on standard input; the program itself comes on fd 3.
CREATE=$create PROJECT=$project OUT=$out ENV_FILE=$env_file RENEW=$compose_dir/weavesignal.sh python3 -I /dev/fd/3 <<< "$resolved" 3<<'PY'
import json, os, shlex, subprocess, sys

c = json.load(sys.stdin)
project, out = os.environ["PROJECT"], os.environ["OUT"]
env = {}
for line in open(os.environ["ENV_FILE"]):
    k, sep, v = line.rstrip("\n").partition("=")
    if sep and not k.startswith("#"):
        env[k] = v
secret_keys = ("LIVEKIT_API_SECRET", "LISTENERS_SOURCE_PASSWORD", "POSTGRES_PASSWORD", "CONTROL_ADMIN_TOKEN", "CHAT_EMAIL_KEY", "CONTROL_EMAIL_KEY", "CONTROL_TOKEN_KEY", "ICECAST_OUT_PASSWORD", "INGEST_TOKEN", "DESK_SOURCES_PASSWORD", "PHONE_REDIS_PASSWORD", "PHONE_TRUNK_PASSWORD")
secret_values = [env[k] for k in secret_keys if env.get(k)]
secret_by_value = {env[k]: k for k in secret_keys if env.get(k)}

def is_secret(value):
    return any(s and s in value for s in secret_values)

units = os.path.join(out, "containers", "systemd")
confdir = os.path.join(out, "config")
sysdir = os.path.join(out, "systemd")
for d in (units, confdir, sysdir):
    os.makedirs(d, exist_ok=True)

# The generated files' own header (REUSE reads the next lines as text, not as this file's licence).
# REUSE-IgnoreStart
header = ("# SPDX-License-Identifier: AGPL-3.0-only\n"
          "# Generated by deploy/quadlets/generate.sh from the Compose bundle; regenerate, do not edit.\n")
# REUSE-IgnoreEnd

def write(path, text, mode=0o644):
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, mode)

# The services settings files: Compose writes them from its inline configs; here they are files.
config_paths = {}
for name, cfg in c.get("configs", {}).items():
    content = cfg["content"]
    if is_secret(content):
        sys.exit(f"generate.sh: the {name} settings would hold a secret; refusing to write it")
    path = os.path.join(confdir, name)
    write(path, content, 0o644)
    config_paths[name] = path

def unit_name(service):
    return f"{project}-{service}"

def volume_unit(volume):
    return f"{project}-{volume}.volume"

for volume in c.get("volumes", {}):
    write(os.path.join(units, volume_unit(volume)),
          header + f"[Unit]\nDescription=WeaveSignal {project}: the {volume} volume\n\n"
          f"[Volume]\nVolumeName={project}_{volume}\n")

secrets = []
names = []
for service, s in sorted(c["services"].items()):
    name = unit_name(service)
    names.append(name)
    deps = sorted(s.get("depends_on", {}))
    lines = [header, "[Unit]", f"Description=WeaveSignal {project}: {service}"]
    if deps:
        after = " ".join(unit_name(d) + ".service" for d in deps)
        lines += [f"Requires={after}", f"After={after}"]
    lines += [f"PartOf={project}.target", "", "[Container]", f"ContainerName={name}", f"Image={s['image']}"]
    if s.get("network_mode") == "host":
        lines.append("Network=host")
    elif s.get("network_mode"):
        sys.exit(f"generate.sh: {service}: network_mode {s['network_mode']} is not handled")
    if s.get("user"):
        lines.append(f"User={s['user']}")
    if "label=disable" in s.get("security_opt", []):
        lines.append("SecurityLabelDisable=true")
    for d in s.get("devices", []):
        # A device by its CDI name (gpu.yaml's nvidia.com/gpu=all) or a host path; Compose gives
        # each as source, target and permissions, and a CDI name's target is its own name.
        src = d["source"] if isinstance(d, dict) else str(d).split(":", 1)[0]
        if not src or any(ch in src for ch in " \n\\%"):
            sys.exit(f"generate.sh: {service}: the device {src!r} cannot go into a unit")
        if isinstance(d, dict) and d.get("target") not in (None, "", src):
            src = f"{src}:{d['target']}"
        lines.append(f"AddDevice={src}")
    if s.get("entrypoint"):
        lines.append("Entrypoint=" + " ".join(s["entrypoint"]))
    for key, value in sorted((s.get("environment") or {}).items()):
        if value is None:
            continue
        if is_secret(value):
            # One Podman secret per setting; a value built from one (LiveKit's "key: secret")
            # is its own secret, named after the service.
            base = secret_by_value.get(value)
            secret = f"{project}-{(base or service + '-' + key).lower().replace('_', '-')}"
            if secret not in dict(secrets):
                secrets.append((secret, value))
            lines.append(f"Secret={secret},type=env,target={key}")
        else:
            # Quadlet drops an Environment line with a backslash escape it does not know, and
            # systemd reads % as a specifier: refuse rather than start with other words.
            if "\\" in value or "%" in value:
                sys.exit(f"generate.sh: {service}: {key} holds a backslash or a per cent sign, which a unit cannot carry whole; leave them out")
            lines.append("Environment=" + shlex.quote(f"{key}={value}"))
    for v in s.get("volumes", []):
        ro = ":ro" if v.get("read_only") else ""
        if v["type"] == "volume":
            lines.append(f"Volume={volume_unit(v['source'])}:{v['target']}{ro}")
        elif v["type"] == "bind":
            lines.append(f"Volume={v['source']}:{v['target']}{ro}")
        else:
            sys.exit(f"generate.sh: {service}: volume type {v['type']} is not handled")
    for cfg in s.get("configs", []):
        lines.append(f"Volume={config_paths[cfg['source']]}:{cfg['target']}:ro")
    hc = s.get("healthcheck")
    if hc and not hc.get("disable"):
        test = hc["test"]
        if test[0] == "CMD":
            lines.append("HealthCmd=" + json.dumps(test[1:]))
        elif test[0] == "CMD-SHELL":
            lines.append("HealthCmd=" + test[1])
        for k, q in (("interval", "HealthInterval"), ("timeout", "HealthTimeout"), ("start_period", "HealthStartPeriod")):
            if hc.get(k):
                lines.append(f"{q}={hc[k]}")
        if hc.get("retries"):
            lines.append(f"HealthRetries={hc['retries']}")
        # Units that need this one wait until it is healthy, as Compose service_healthy does.
        lines.append("Notify=healthy")
    log = s.get("logging") or {}
    if log.get("driver"):
        # Podman reads Docker's json-file as its own k8s-file; of the options it takes max-size.
        lines.append(f"LogDriver={log['driver']}")
        size = (log.get("options") or {}).get("max-size")
        if size:
            lines.append(f"LogOpt=max-size={size}")
    if service == "desk-rehearsal" and s.get("oom_score_adj"):
        # The rehearsal desk is the kernel's first choice to stop under memory pressure (1.3),
        # never the live desk; Podman raises its score (raising needs no privilege).
        lines.append(f"PodmanArgs=--oom-score-adj={int(s['oom_score_adj'])}")
    if s.get("command"):
        lines.append("Exec=" + " ".join(shlex.quote(a) for a in s["command"]))
    restart = s.get("restart", "no")
    lines += ["", "[Service]", "Restart=" + ("always" if restart in ("always", "unless-stopped") else "on-failure" if restart.startswith("on-failure") else "no"),
              "TimeoutStartSec=300", "", "[Install]", f"WantedBy={project}.target", ""]
    write(os.path.join(units, f"{name}.container"), "\n".join(lines))

write(os.path.join(sysdir, f"{project}.target"),
      header + f"[Unit]\nDescription=WeaveSignal station {project}\n"
      + "Wants=" + " ".join(n + ".service" for n in names) + "\n\n[Install]\nWantedBy=default.target\n")

if env.get("PUBLIC_DOMAIN"):
    # The opt-in renewal of TURN over TLS's certificate: the timer does nothing until enabled.
    def word(value):
        # One argument in a unit: quoted, with systemd's specifier and variable signs doubled.
        if any(ch in value for ch in '\n"\\'):
            sys.exit(f"generate.sh: a quote, a backslash or a line break cannot go into a unit: {value!r}")
        return '"' + value.replace("%", "%%").replace("$", "$$") + '"'
    renew = [os.environ["RENEW"], "--renew-turn", "--if-idle", "--engine", "podman", "--project", project, "--env-file", os.environ["ENV_FILE"]]
    path = os.environ.get("PATH", "")
    if any(ch in path for ch in '\n"\\'):
        sys.exit("generate.sh: PATH holds a quote, a backslash or a line break, which a unit cannot carry")
    write(os.path.join(sysdir, f"{project}-turn-renew.service"),
          header + f"[Unit]\nDescription=WeaveSignal {project}: LiveKit reads a renewed TURN certificate, if the station is idle\n"
          f"After={project}-livekit.service\n\n[Service]\nType=oneshot\n"
          # Podman's compose provider may live outside systemd's short PATH.
          f"Environment=\"PATH={path.replace('%', '%%')}\"\nExecStart={' '.join(word(a) for a in renew)}\n")
    write(os.path.join(sysdir, f"{project}-turn-renew.timer"),
          header + f"[Unit]\nDescription=WeaveSignal {project}: look daily for a renewed TURN certificate\n\n"
          "[Timer]\nOnCalendar=*-*-* 04:30:00\nRandomizedDelaySec=15min\nPersistent=true\n\n[Install]\nWantedBy=timers.target\n")

if os.environ["CREATE"] == "true":
    for secret, value in secrets:
        subprocess.run(["podman", "secret", "create", "--replace", secret, "-"], input=value.encode(), check=True, stdout=subprocess.DEVNULL)
    print(f"stored {len(secrets)} Podman secrets: " + ", ".join(s for s, _ in secrets))
else:
    print("Podman secrets these units need (run again with --create-secrets to store them): " + ", ".join(s for s, _ in secrets))
print(f"wrote {len(names)} containers, {len(c.get('volumes', {}))} volumes and {len(config_paths)} settings files under {out}")
PY
