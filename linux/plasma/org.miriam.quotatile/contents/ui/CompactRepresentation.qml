import QtQuick
import QtQuick.Layouts

import org.kde.kirigami as Kirigami

Item {
    id: root
    property var applet
    signal toggleRequested()
    signal hovered()

    readonly property string pixelFont: "NeoDunggeunmo Code"
    readonly property int fontSize: 8
    readonly property int rowHeight: 8
    readonly property var rows: [
        { label: "Go 5h", section: "go", key: "five_hour" },
        { label: "주간", section: "go", key: "weekly" },
        { label: "월간", section: "go", key: "monthly" },
        { label: "Codex", section: "codex", key: "weekly" }
    ]
    implicitWidth: Math.ceil(Math.max(content.implicitWidth, placeholder.implicitWidth)) + 6
    implicitHeight: rowHeight * 4
    Layout.minimumWidth: implicitWidth
    Layout.preferredWidth: implicitWidth
    Layout.maximumWidth: implicitWidth
    Layout.minimumHeight: implicitHeight
    Layout.preferredHeight: implicitHeight
    Layout.maximumHeight: implicitHeight

    Column {
        id: content
        anchors.centerIn: parent
        visible: applet.hasData
        spacing: 0

        Repeater {
            model: root.rows
            delegate: Row {
                height: root.rowHeight
                spacing: 3
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: modelData.label
                    color: Kirigami.Theme.textColor
                    opacity: 0.62
                    font.family: root.pixelFont
                    font.pixelSize: root.fontSize
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: applet.fmt(applet.pct(modelData.section === "go" ? applet.goData : applet.codexData, modelData.key))
                    color: Kirigami.Theme.textColor
                    font.family: root.pixelFont
                    font.pixelSize: root.fontSize
                }
            }
        }
    }

    Text {
        id: placeholder
        anchors.centerIn: parent
        visible: !applet.hasData
        text: "사용량 …"
        color: Kirigami.Theme.textColor
        opacity: 0.7
        font.family: root.pixelFont
        font.pixelSize: root.fontSize
    }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onEntered: root.hovered()
        onClicked: root.toggleRequested()
    }
}
