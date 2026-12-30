#!/bin/sh
# Passes a hook's input to the window of Fidele that shows this checkout, and prints what it answers.
# Never holds the agent up: without a window, or when it is slow, nothing is said.
folder=${CLAUDE_PROJECT_DIR:-$PWD}

while [ ! -f "$folder/.reading/address" ]; do
  parent=$(dirname "$folder")
  [ "$parent" = "$folder" ] && exit 0
  folder=$parent
done

# The file may have come with someone else's repository: only this computer is told.
address=$(cat "$folder/.reading/address")
port=${address#http://localhost:}

case $port in
  "$address" | '' | *[!0-9]*) exit 0 ;;
esac

curl --silent --fail --noproxy '*' --max-time 2 --header 'Content-Type: application/json' --data-binary @- \
  "http://localhost:$port/api/agents/hook"

exit 0
