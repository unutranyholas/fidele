#!/bin/sh
# Fidele's command line: the app's own program, which is one when it is called `fide`.
exec "$(dirname "$(readlink -f "$0")")/../MacOS/fide" "$@"
