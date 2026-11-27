#!/usr/bin/env bash
set -o pipefail

if [[ -z ${OPENCODE_QUOTA_SSH_DESTINATION//[[:space:]]/} ||
      -z ${OPENCODE_QUOTA_SSH_COMMAND//[[:space:]]/} ]]; then
	printf '%s\n' 'Set OPENCODE_QUOTA_SSH_DESTINATION and OPENCODE_QUOTA_SSH_COMMAND before starting the quota sender.' >&2
	exit 2
fi
if [[ $OPENCODE_QUOTA_SSH_DESTINATION == -* || $OPENCODE_QUOTA_SSH_DESTINATION == *[[:space:]]* ]]; then
	printf '%s\n' 'OPENCODE_QUOTA_SSH_DESTINATION must be a single SSH destination, not SSH options.' >&2
	exit 2
fi

directory=$(cd -- "$(dirname -- "$0")" && pwd) || exit 1
umask 077
state=${XDG_STATE_HOME:-$HOME/.local/state}/opencode-quota-sender
mkdir -p -- "$state" || exit 1
if [[ ${1:-} == --start ]]; then
	# Detach from the calling shell; the loop owns the lock.
	setsid nohup bash "$directory/send-quota.sh" </dev/null >/dev/null 2>&1 &
	exit 0
fi
count=${1:-0}
[[ $count =~ ^[0-9]+$ ]] || exit 2
exec 9>"$state/sender.lock" || exit 1
flock -n -E 75 9 || exit "$?"
for ((i = 1; count == 0 || i <= count; i++)); do
	if ! timeout -k 2s 25s python "$directory/read-snapshot.py" 9>&- |
		timeout -k 2s 25s ssh -T -o BatchMode=yes -o ConnectTimeout=8 \
			-o ServerAliveInterval=5 -o ServerAliveCountMax=2 -- "$OPENCODE_QUOTA_SSH_DESTINATION" \
			"$OPENCODE_QUOTA_SSH_COMMAND" 9>&-; then
		printf '%s\n' 'Quota refresh failed; no cached values were sent.' >&2
		((count == 0)) || exit 1
	fi
	if ((count == 0 || i < count)); then sleep 60 9>&-; fi
done
