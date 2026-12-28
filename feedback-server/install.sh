#!/bin/sh
# Build and (re)start the feedback inbox on the web server. Safe to run again:
# messages (volume) and settings (feedback.env) stay.
#   ./install.sh            keeps the engine it was installed with; else podman, else docker
set -eu
cd "$(dirname "$0")"
NAME=buttonscli-feedback
PORT="${HOST_PORT:-8787}"
CONFIG_DIR="${CONFIG_DIR:-$HOME/.config/buttonscli-feedback}"
ENV_FILE="$CONFIG_DIR/feedback.env"

if [ -n "${ENGINE:-}" ]; then :
elif command -v docker >/dev/null 2>&1 && docker container inspect "$NAME" >/dev/null 2>&1; then
  ENGINE=docker # already installed with docker: its messages are there
elif command -v podman >/dev/null 2>&1; then ENGINE=podman
elif command -v docker >/dev/null 2>&1; then ENGINE=docker
else echo "Install podman or docker first." >&2; exit 1; fi

if [ ! -f "$ENV_FILE" ]; then
  mkdir -p "$CONFIG_DIR"
  chmod 700 "$CONFIG_DIR"
  password=$(od -An -N18 -tx1 /dev/urandom | tr -d ' \n')
  (umask 077; sed "s/^INBOX_PASSWORD=.*/INBOX_PASSWORD=$password/" feedback.env.example > "$ENV_FILE")
  echo "Made $ENV_FILE. The inbox password is in it."
fi

"$ENGINE" build -t "$NAME" -f Containerfile .
"$ENGINE" rm -f "$NAME" >/dev/null 2>&1 || true
"$ENGINE" run -d --name "$NAME" --restart=always \
  --env-file "$ENV_FILE" -p "127.0.0.1:$PORT:8080" -v "$NAME-data:/data" \
  --read-only --cap-drop=ALL --security-opt=no-new-privileges \
  --memory=128m --pids-limit=64 "$NAME" >/dev/null

tries=0
until curl -fsS "http://127.0.0.1:$PORT/feedback/health" >/dev/null 2>&1; do
  tries=$((tries + 1))
  if [ "$tries" -ge 20 ]; then
    echo "It did not start:" >&2; "$ENGINE" logs "$NAME" >&2; exit 1
  fi
  sleep 1
done
"$ENGINE" logs "$NAME" 2>&1 | tail -n 1
echo "Running on 127.0.0.1:$PORT. Apache must forward /feedback/ to it (README.md)."
