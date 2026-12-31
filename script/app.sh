#!/usr/bin/env bash
# What the scripts that build, install and open Wavelope.app share. They source it.

# Tells Launch Services of an app: -f APP, it's there; -u APP, it's not to be listed.
launch_services() {
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister \
    "$@" >/dev/null 2>&1 || true
}

# Ends the Wavelope open from APP ($1), if one is, and waits till it's gone: it has its database
# open till then. One that's still there after 10 s stops the script.
quit_app() {
  local program="$1/Contents/MacOS/Wavelope"
  pkill -f "$program" 2>/dev/null || return 0
  for _ in $(seq 1 100); do
    pgrep -qf "$program" || return 0
    sleep 0.1
  done
  echo "Wavelope is still open from $1: quit it first" >&2
  return 1
}
