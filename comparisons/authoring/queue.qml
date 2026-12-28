import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
Rectangle {
    required property var files
    signal opened(string name)
    color: "#f4f6fa"
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 24
        spacing: 10
        Label { text: "Export queue"; font.pixelSize: 26 }
        Repeater {
            model: files
            Button {
                required property string modelData
                objectName: modelData
                text: modelData
                Layout.fillWidth: true
                Layout.preferredHeight: 44
                background: Rectangle {
                    radius: 8
                    border.color: "#ccc"
                    color: parent.activeFocus ? "#bed9ff" : "white"
                }
                onClicked: opened(modelData)
            }
        }
        Item { Layout.fillHeight: true }
    }
}
