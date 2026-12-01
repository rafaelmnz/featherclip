#!/bin/bash
# Runs keys.ps1 on the Windows laptop in the signed-in desktop session and fetches the log
# and screenshots. Usage: run-keys.sh <user@host> step...
set -e
target=$1; shift
here=$(cd "$(dirname "$0")" && pwd)
scp -q "$here/keys.ps1" "${target}:fc-test/keys.ps1"
steps=$(IFS=,; echo "$*")
ssh "$target" "del /q fc-test\\*.png fc-test\\log.txt 2>nul & schtasks /create /tn fc-keys /f /sc once /st 23:59 /it ${FC_RL:-} /tr \"powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File %USERPROFILE%\\fc-test\\keys.ps1 -Steps $steps\" >nul && schtasks /run /tn fc-keys >nul"
for _ in $(seq 1 40); do
  sleep 1
  ssh "$target" "type fc-test\\log.txt 2>nul" | grep -q done && break
done
ssh "$target" "type fc-test\\log.txt"
mkdir -p "$here/out"; rm -f "$here/out/"*.png
scp -q "${target}:fc-test/*.png" "$here/out/" 2>/dev/null || true
