#!/bin/sh
# Stands in for the `claude` program in tests/program.rs: it calls no model and uses no network. The test says what it does
# next, one word on each line of the pipe `goes_on`. It tells the test what it did on the pipe `tells`, which ends once this
# program and its bridge are gone. When the test is gone `goes_on` ends, and so does this.
exec 3>"$STAND_IN/tells"

/bin/cat >"$STAND_IN/input"
# Only what the test asks about, as the rest is the environment of whoever runs the tests.
/usr/bin/env | /usr/bin/grep -E '^(CLAUDE_CODE_[A-Z_]*|ANTHROPIC_API_KEY)=' >"$STAND_IN/environment"
echo "something private" >&2
pwd -P >&3

# The arguments of the program, up to those that name the bridge.
while [ $# -gt 0 ] && [ "$1" != "--mcp-config" ]; do shift; done
core=${2#*\"command\":\"}
core=${core%%\"*}
ticket=${2#*\"--task\",\"}
ticket=${ticket%%\"*}

while read -r next; do
    case $next in
    connect)
        # Only this program holds the input of the bridge open, as the real one does.
        exec 4<>"$STAND_IN/to_the_core"
        "$core" tools --task "$ticket" <"$STAND_IN/to_the_core" >"$STAND_IN/from_the_core" 2>/dev/null 4>&- &
        exec 5<"$STAND_IN/from_the_core"
        echo '{"jsonrpc":"2.0","id":1,"method":"ping"}' >&4
        read -r _ <&5
        echo '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"mcp__sorcerer__nodes","input":{}}]}}'
        echo connected >&3
        ;;
    finish)
        echo '{"type":"result","is_error":false,"result":"Done."}'
        exit
        ;;
    esac
done <"$STAND_IN/goes_on"
