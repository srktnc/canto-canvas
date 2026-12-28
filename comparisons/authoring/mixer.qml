import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
Rectangle {
    required property real gain
    required property bool muted
    color: "#191c24"
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 28
        spacing: 12
        Label { text: "Studio output"; color: "white"; font.pixelSize: 26 }
        Label { text: "Monitor level"; color: "white" }
        Slider { objectName: "gain"; value: gain; onMoved: gain=value; Layout.fillWidth: true }
        Label { objectName: "reading"; text: "Gain "+gain; color: "white" }
        Button {
            objectName: "mute"; text: "Mute"
            Layout.fillWidth: true
            Layout.preferredHeight: 40
            background: Rectangle { radius: 10; color: muted ? "#ba435b" : "#333743" }
            onClicked: muted=!muted
        }
        Label { objectName: "status"; visible: muted; text: "Muted"; color: "white" }
    }
}
