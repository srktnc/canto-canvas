import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
Rectangle {
    required property bool alerts
    required property bool sync
    color: "#191c24"
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 24
        spacing: 12
        Label { text: "Preferences"; color: "white"; font.pixelSize: 26 }
        GridLayout {
            columns: parent.width <= 432 ? 1 : 2
            columnSpacing: 8
            rowSpacing: 8
            component Toggle: Button {
                Layout.fillWidth: true
                Layout.preferredHeight: 44
                checkable: true
                background: Rectangle { radius: 10; color: parent.checked ? "#21534e" : "#333743" }
            }
            Toggle { objectName: "alerts"; text: "Notifications"; checked: alerts; onClicked: alerts=!alerts }
            Toggle { objectName: "sync"; text: "Sync changes"; checked: sync; onClicked: sync=!sync }
        }
        Label { objectName: "info"; visible: sync; text: "Sync enabled"; color: "white" }
        Item { Layout.fillHeight: true }
    }
}
