import QtQuick

Rectangle {
    id: root
    width: 1280
    height: 800
    color: "#000000"
    required property int count
    required property string mode
    property real phase: 0
    Item {
        x: 40
        y: 50 + (root.mode === "group" ? 12 * root.phase : 0)
        Repeater {
            model: root.count
            Rectangle {
                required property int index
                x: (index % 40) * 30
                y: Math.floor(index / 40) * 27
                   + (root.mode === "individual" ? 12 * (index % 2 ? 1 - root.phase : root.phase) : 0)
                width: 26
                height: 23
                radius: 5
                antialiasing: true
                color: "#ae99ff"
            }
        }
    }
}
