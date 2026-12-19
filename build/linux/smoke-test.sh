#!/usr/bin/env bash
# Checks that a Linux build of Rustide runs: starts `rustide-cli mcp` headless on a tiny solution, sends a short
# Model Context Protocol session on standard input, and checks the answers. build-in-container.sh runs it after a build.
#     bash build/linux/smoke-test.sh <folder with rustide-cli and host/>

set -euo pipefail

program_folder="$1"
solution_folder=$(mktemp -d)
trap 'rm -rf "$solution_folder"' EXIT
cat > "$solution_folder/Smoke.slnx" <<'SOLUTION'
<Solution>
  <Folder Name="/docs/">
    <File Path="readme.md" />
  </Folder>
</Solution>
SOLUTION
touch "$solution_folder/readme.md"

session='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke-test","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"state_workspace_solution","arguments":{}}}'

answers=''
# Fails the smoke test with a message and the answers received.
fail() {
    echo "Smoke test failed: $1" >&2
    echo "$answers" >&2
    exit 1
}

# The settings of this test are its own, so it neither reads nor changes those of whoever runs it.
export XDG_CONFIG_HOME="$solution_folder/settings"
# Sends the session to rustide-cli and prints its answers.
run_session() { printf '%s\n' "$session" | timeout 60 "$program_folder/rustide-cli" mcp --solution "$solution_folder/Smoke.slnx"; }

# MCP is off until the user switches it on (ADR 0006), so without settings rustide-cli must not answer.
if answers=$(run_session 2> /dev/null); then
    fail 'rustide-cli answered although MCP is switched off.'
fi
mkdir -p "$XDG_CONFIG_HOME/rustide"
echo '{ "mcp.enabled": true }' > "$XDG_CONFIG_HOME/rustide/settings.json"
answers=$(run_session) || fail "rustide-cli exited with status $?."

server_name=$(jq -r 'select(.id == 1) | .result.serverInfo.name' <<< "$answers")
[[ "$server_name" == rustide ]] || fail 'initialize did not name the rustide server.'
tool_count=$(jq -r 'select(.id == 2) | .result.tools | length' <<< "$answers")
[[ "$tool_count" -gt 0 ]] || fail 'tools/list returned no tools.'
# The printed value is compared rather than jq's exit status: jq 1.6, as AlmaLinux 9 has it, exits with status 4 when the
# last input gives no output, even after printing true.
has_solution_tool=$(jq -r 'select(.id == 2) | .result.tools | any(.name == "state_workspace_solution")' <<< "$answers")
[[ "$has_solution_tool" == true ]] || fail 'tools/list has no state_workspace_solution tool.'
solution=$(jq -r 'select(.id == 3) | .result.content[0].text' <<< "$answers")
[[ $(jq -r '.name' <<< "$solution") == Smoke ]] || fail 'state_workspace_solution does not show the Smoke solution.'

echo "Smoke test passed: rustide-cli answered initialize, listed $tool_count tools and read the open solution: $solution"
