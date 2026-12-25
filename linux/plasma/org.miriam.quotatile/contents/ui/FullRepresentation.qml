import QtQuick
import QtQuick.Layouts

import org.kde.kirigami as Kirigami

Item {
    id: root
    property var applet
    readonly property string pixelFont: "NeoDunggeunmo Code"

    onVisibleChanged: {
        if (root.visible) applet.refresh(false);
    }

    implicitWidth: 250
    implicitHeight: 172
    Layout.minimumWidth: 230
    Layout.minimumHeight: 156
    Layout.preferredWidth: 250
    Layout.preferredHeight: 172
    Layout.maximumWidth: 280
    Layout.maximumHeight: 190

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 5

        RowLayout {
            Layout.fillWidth: true
            Text {
                text: "사용량"
                color: Kirigami.Theme.textColor
                font.family: root.pixelFont
                font.pixelSize: 14
                Layout.fillWidth: true
            }
            Text {
                text: applet.loading && !applet.hasData ? "조회 중…" : (applet.stale ? "지난 값 · " + applet.updatedLabel : applet.updatedLabel)
                color: applet.stale ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor
                opacity: applet.stale ? 1 : 0.55
                font.family: root.pixelFont
                font.pixelSize: 10
            }
        }

        Rectangle { Layout.fillWidth: true; height: 1; color: Kirigami.Theme.textColor; opacity: 0.2 }

        Repeater {
            model: [
                { label: "Go 5h", section: "go", key: "five_hour" },
                { label: "주간", section: "go", key: "weekly" },
                { label: "월간", section: "go", key: "monthly" },
                { label: "Codex", section: "codex", key: "weekly" }
            ]
            delegate: RowLayout {
                Layout.fillWidth: true
                spacing: 8

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Text {
                            text: modelData.label
                            color: Kirigami.Theme.textColor
                            opacity: 0.62
                            font.family: root.pixelFont
                            font.pixelSize: 12
                        }
                        Text {
                            text: applet.resetLabel(modelData.section === "go" ? applet.goData : applet.codexData, modelData.key)
                            color: Kirigami.Theme.textColor
                            opacity: 0.45
                            font.family: root.pixelFont
                            font.pixelSize: 9
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        height: 5
                        radius: 2
                        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.24)
                        Rectangle {
                            height: parent.height
                            radius: parent.radius
                            color: Qt.lighter(Kirigami.Theme.highlightColor, 1.15)
                            width: parent.width * Math.max(0, Math.min(1, (applet.pct(modelData.section === "go" ? applet.goData : applet.codexData, modelData.key) || 0) / 100))
                        }
                    }
                }

                Text {
                    text: applet.fmt(applet.pct(modelData.section === "go" ? applet.goData : applet.codexData, modelData.key))
                    color: Kirigami.Theme.textColor
                    font.family: root.pixelFont
                    font.pixelSize: 18
                    Layout.minimumWidth: 50
                    horizontalAlignment: Text.AlignRight
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Text {
                text: applet.lastError !== "" ? "오류: " + applet.lastError : "클릭하여 새로고침"
                color: Kirigami.Theme.textColor
                opacity: 0.45
                font.family: root.pixelFont
                font.pixelSize: 9
                Layout.fillWidth: true
                elide: Text.ElideRight
            }
            Text { text: "↻"; color: Kirigami.Theme.textColor; opacity: 0.65; font.family: root.pixelFont; font.pixelSize: 13 }
        }
    }

    MouseArea {
        anchors.fill: parent
        cursorShape: Qt.PointingHandCursor
        onClicked: applet.refresh(true)
    }
}
