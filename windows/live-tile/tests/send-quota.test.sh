#!/usr/bin/env bash
set -eu

sender=$(cd -- "$(dirname -- "$0")/.." && pwd)/send-quota.sh
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export XDG_STATE_HOME="$work/state" PATH="$work:$PATH"

printf '%s\n' '#!/usr/bin/env bash' 'printf "fixture\n"' >"$work/python"
printf '%s\n' '#!/usr/bin/env bash' 'set -eu' \
	'[[ ${@: -3:1} == -- && ${@: -2:1} == user@example.invalid && ${@: -1} == "$OPENCODE_QUOTA_SSH_COMMAND" ]]' \
	'IFS= read -r line && [[ $line == fixture ]]' >"$work/ssh"
chmod +x "$work/python" "$work/ssh"

expect_config_error() {
	local status=0
	"$@" >"$work/output" 2>&1 || status=$?
	[[ $status == 2 && ! -e $XDG_STATE_HOME ]]
	grep -q 'OPENCODE_QUOTA_SSH_DESTINATION' "$work/output"
}

unset OPENCODE_QUOTA_SSH_DESTINATION OPENCODE_QUOTA_SSH_COMMAND
expect_config_error bash "$sender" --start
export OPENCODE_QUOTA_SSH_DESTINATION=user@example.invalid
expect_config_error bash "$sender" 1
export OPENCODE_QUOTA_SSH_COMMAND='dotnet "C:\Example Folder\TilePublisher.dll" --receive'
OPENCODE_QUOTA_SSH_DESTINATION=-V expect_config_error bash "$sender" 1
OPENCODE_QUOTA_SSH_DESTINATION='user host' expect_config_error bash "$sender" 1
OPENCODE_QUOTA_SSH_COMMAND='   ' expect_config_error bash "$sender" 1
bash "$sender" 1
printf '%s\n' 'Sender configuration and mocked SSH checks passed.'
