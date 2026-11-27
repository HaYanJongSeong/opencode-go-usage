"""Export only the fields used by the Windows tile, without CLI fallback."""

import json
from base64 import b64encode
from http.client import HTTPConnection, HTTPException
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from left_rpc import _budget, _registration, _remaining, _response  # noqa: E402


def main() -> int:
    try:
        with _budget() as deadline:
            registration = _registration()
            if registration is None:
                raise ValueError
            headers = {"Content-Type": "application/json"}
            if registration.password is not None:
                basic = b64encode(f"opencode:{registration.password}".encode()).decode("ascii")
                headers["Authorization"] = f"Basic {basic}"
            connection = HTTPConnection(registration.host, registration.port, timeout=_remaining(deadline))
            try:
                connection.request("GET", "/api/info", headers=headers)
                info = json.loads(_response(connection, 16384))
                if info.get("pid") != registration.pid or info.get("version") != registration.version:
                    raise ValueError
                connection.request("POST", "/api/rpc/go-codex-quota/read", '{"input":{}}', headers)
                raw = _response(connection, 16384)
            finally:
                connection.close()
        data = json.loads(raw)["output"]
        snapshot = {"checkedAt": data["checkedAt"]}
        for provider in ("go", "codex"):
            section = data[provider]
            if "error" in section:
                code = section["error"]["code"]
                snapshot[provider] = {"error": {"code": "expired" if code == "expired" else "unavailable"}}
            else:
                snapshot[provider] = {"windows": [
                    {"remainingPercent": row["remainingPercent"], "resetsAt": row["resetsAt"]}
                    for row in section["windows"]
                ]}
        print(json.dumps(snapshot, allow_nan=False))
        return 0
    except (OSError, HTTPException, ValueError, KeyError, TypeError, AttributeError):
        print("Could not read quota from the running local OpenCode service", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
