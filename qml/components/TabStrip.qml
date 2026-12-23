import QtQuick

// Tab selector: icon and label per tab, with an accent underline on the active
// one and a hairline separating the strip from the content below.
//
// `currentIndex` is the handle the tray menu uses to jump straight to Settings,
// so it must stay readable and writable from outside.
Item {
    id: root

    required property var theme
    property int currentIndex: 0

    implicitHeight: 45

    readonly property var _tabs: [
        {
            label: qsTr("Monitor"),
            // Shifted down 3 units from the design's path: the gauge arc
            // occupies only the upper part of the 24x24 box (ink y 4-14,
            // centre 9), so centring the box left the glyph riding high
            // against the label. The other two icons are already centred.
            path: "M4 16a8 8 0 0 1 16 0 M12 16l4-3",
            filled: false
        },
        {
            label: qsTr("Details"),
            path: "M4 12h4v8h-4z M10 7h4v13h-4z M16 4h4v16h-4z",
            filled: true
        },
        {
            label: qsTr("Settings"),
            path: "M13 2 4 14h6l-1 8 9-12h-6l1-8z",
            filled: true
        }
    ]

    Row {
        anchors.fill: parent
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        spacing: 2

        Repeater {
            model: root._tabs

            delegate: Item {
                id: tab
                required property int index
                required property var modelData

                width: (root.width - 32 - 4) / 3
                height: root.height

                readonly property bool active: root.currentIndex === tab.index

                function select() { root.currentIndex = tab.index }

                activeFocusOnTab: true
                Accessible.role: Accessible.PageTab
                Accessible.name: tab.modelData.label
                Accessible.selected: tab.active
                Accessible.onPressAction: tab.select()
                Keys.onSpacePressed: tab.select()
                Keys.onReturnPressed: tab.select()
                Keys.onEnterPressed: tab.select()

                // Focus ring, so a keyboard user can see where they are.
                Rectangle {
                    anchors.fill: parent
                    anchors.margins: 4
                    radius: 7
                    color: "transparent"
                    border.width: 2
                    border.color: root.theme.accent
                    visible: tab.activeFocus
                }

                readonly property color tint: tab.active
                    ? root.theme.textPrimary
                    : root.theme.textMuted

                Row {
                    anchors.centerIn: parent
                    spacing: 7

                    TabIcon {
                        anchors.verticalCenter: parent.verticalCenter
                        pathData: tab.modelData.path
                        filled: tab.modelData.filled
                        iconColor: tab.tint
                        Behavior on iconColor { ColorAnimation { duration: 120 } }
                    }

                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: tab.modelData.label
                        color: tab.tint
                        font.family: root.theme.fontSans
                        // The design specifies 12.5px; pixelSize is an int, so
                        // this rounds up rather than silently failing to apply.
                        font.pixelSize: 13
                        font.weight: tab.active ? Font.Bold : Font.DemiBold
                        Behavior on color { ColorAnimation { duration: 120 } }
                    }
                }

                Rectangle {
                    anchors.bottom: parent.bottom
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.leftMargin: 12
                    anchors.rightMargin: 12
                    height: 2
                    radius: 2
                    color: tab.active ? root.theme.accent : "transparent"
                }

                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: tab.select()
                }
            }
        }
    }

    Rectangle {
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        height: 1
        color: root.theme.divider
    }
}
