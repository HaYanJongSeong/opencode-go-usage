pragma ComponentBehavior: Bound

import QtQuick
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as Plasma5Support

PlasmoidItem {
    id: root

    readonly property string backendPath: "/home/Miriam/ShareDrive/Hermes/.hermes/tools/bin/quota-widget-data"
    property var payload: ({})
    property bool loading: true
    property bool busy: false
    property string lastError: ""
    property double nowMs: Date.now()
    property double lastRequestMs: 0
    readonly property bool hasData: payload !== undefined && payload !== null && payload.providers !== undefined && payload.providers !== null
    readonly property var providers: hasData ? payload.providers : ({})
    readonly property var goData: providers.go || ({})
    readonly property var codexData: providers.codex || ({})
    readonly property double updatedMs: (hasData && payload.updated_ms) ? Number(payload.updated_ms) : 0
    readonly property bool stale: hasData && updatedMs > 0 && (nowMs - updatedMs > 120000)
    readonly property string updatedLabel: updatedMs > 0 ? Qt.formatDateTime(new Date(updatedMs), "HH:mm") : ""

    Plasmoid.backgroundHints: PlasmaCore.Types.NoBackground
    Plasmoid.title: "사용량"
    Plasmoid.status: PlasmaCore.Types.ActiveStatus
    toolTipMainText: "사용량"
    toolTipSubText: {
        if (!hasData) {
            return loading ? "불러오는 중…" : "조회 필요";
        }
        const lines = [];
        lines.push("Go 5h " + fmt(pct(goData, "five_hour")) + " · 주간 " + fmt(pct(goData, "weekly")) + " · 월간 " + fmt(pct(goData, "monthly")));
        lines.push("Codex " + fmt(pct(codexData, "weekly")));
        lines.push((stale ? "지난 값 · " : "") + "업데이트 " + updatedLabel);
        if (lastError !== "") lines.push("오류: " + lastError);
        return lines.join("\n");
    }

    compactRepresentation: CompactRepresentation {
        applet: root
        onToggleRequested: {
            root.expanded = !root.expanded;
            if (root.expanded) root.refresh(false);
        }
        onHovered: root.refresh(false)
    }
    fullRepresentation: FullRepresentation {
        applet: root
    }

    function pct(section, key) {
        if (!section) return null;
        const item = section[key];
        if (!item || item.remaining === undefined || item.remaining === null) return null;
        return Number(item.remaining);
    }

    function fmt(value) {
        if (value === null || value === undefined || isNaN(value)) return "–";
        const rounded = Math.round(value * 100) / 100;
        if (Math.abs(rounded - Math.round(rounded)) < 0.005) return Math.round(rounded) + "%";
        return rounded.toFixed(2).replace(/0+$/, "").replace(/\.$/, "") + "%";
    }

    function resetLabel(section, key) {
        if (!section) return "리셋 –";
        const item = section[key];
        if (!item || !item.resets_at) return "리셋 –";
        const target = Date.parse(item.resets_at);
        if (isNaN(target)) return "리셋 –";
        const diff = target - Date.now();
        if (diff <= 0) return "리셋 곧";
        const totalMinutes = Math.max(1, Math.round(diff / 60000));
        const days = Math.floor(totalMinutes / 1440);
        const hours = Math.floor((totalMinutes % 1440) / 60);
        const minutes = totalMinutes % 60;
        if (days > 0) return "리셋 " + days + "일" + (hours > 0 ? " " + hours + "시간" : "");
        if (hours > 0) return "리셋 " + hours + "시간" + (minutes > 0 ? " " + minutes + "분" : "");
        return "리셋 " + minutes + "분";
    }

    function refresh(force) {
        if (busy) return;
        const now = Date.now();
        if (!force && now - lastRequestMs < 5000) return;
        lastRequestMs = now;
        nowMs = now;
        busy = true;
        if (!hasData) loading = true;
        source.connectSource(force ? backendPath + " --force" : backendPath);
    }

    onExpandedChanged: {
        if (root.expanded) root.refresh(false);
    }

    Connections {
        target: root.Window.window
        function onVisibleChanged() {
            if (root.Window.window && root.Window.window.visible) root.refresh(false);
        }
    }

    Component.onCompleted: refresh(false)

    Plasma5Support.DataSource {
        id: source
        engine: "executable"
        connectedSources: []
        onNewData: (sourceName, data) => {
            if (data["exit code"] === undefined) return;
            disconnectSource(sourceName);
            root.busy = false;
            root.loading = false;
            if (data["exit code"] !== 0) {
                root.lastError = "exit " + data["exit code"];
                return;
            }
            try {
                const parsed = JSON.parse(data.stdout || "");
                if (!parsed || typeof parsed !== "object") throw new Error("bad payload");
                root.payload = parsed;
                root.nowMs = Date.now();
                root.lastError = (parsed.errors && parsed.errors.length) ? parsed.errors.join(", ") : "";
            } catch (error) {
                root.lastError = "parse";
            }
        }
    }

}
