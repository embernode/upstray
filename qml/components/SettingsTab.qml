import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Configuration: startup and notification behaviour, where the NUT server is,
// and which of its devices to watch.
Item {
    id: root

    required property var theme
    property QtObject backend: null

    readonly property string saveIcon: "M5 3h11l3 3v15H5z M8 3v5h6V3 M8 21v-6h8v6"

    // Why the last network save was refused; empty when it was accepted.
    property string networkError: ""

    function saveNetwork() {
        if (!backend)
            return
        networkError = backend.save_network_settings(hostField.text, portField.text)
        if (networkError.length > 0)
            return
        // The backend normalises; show what it stored.
        hostField.text = backend.nut_host
        portField.text = backend.nut_port
    }

    // Scrolls a control reached with Tab into view.
    function reveal(item) {
        var ancestor = item
        while (ancestor && ancestor !== content)
            ancestor = ancestor.parent
        if (!ancestor)
            return
        var margin = 12
        var top = item.mapToItem(content, 0, 0).y
        var bottom = top + item.height
        if (top < scroller.contentY)
            scroller.contentY = Math.max(0, top - margin)
        else if (bottom > scroller.contentY + scroller.height)
            scroller.contentY = Math.min(scroller.contentHeight - scroller.height,
                                         bottom + margin - scroller.height)
    }

    Connections {
        target: root.Window.window
        function onActiveFocusItemChanged() {
            root.reveal(root.Window.activeFocusItem)
        }
    }

    Flickable {
        id: scroller
        anchors.fill: parent
        contentWidth: width
        contentHeight: content.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds

        // Travel per wheel notch.
        readonly property real wheelStep: 130

        ScrollBar.vertical: ScrollBar {
            id: scrollBar
            policy: ScrollBar.AsNeeded
        }


        readonly property real gutter: scrollBar.visible ? scrollBar.width : 0

        ColumnLayout {
            id: content
            width: scroller.width
            spacing: 0

            // ---- general ----
            SectionHeading {
                Layout.leftMargin: 18
                Layout.topMargin: 18
                Layout.bottomMargin: 12
                theme: root.theme
                text: qsTr("General")
            }

            Card {
                Layout.fillWidth: true
                Layout.leftMargin: 18
                Layout.rightMargin: 18 + scroller.gutter
                Layout.preferredHeight: generalRows.implicitHeight + 8
                theme: root.theme

                ColumnLayout {
                    id: generalRows
                    anchors.fill: parent
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    anchors.topMargin: 4
                    anchors.bottomMargin: 4
                    spacing: 0

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 60
                        spacing: 12

                        ColumnLayout {
                            spacing: 2

                            Text {
                                text: qsTr("Auto-start with system")
                                color: root.theme.textPrimary
                                font.family: root.theme.fontSans
                                font.pixelSize: 14
                                font.weight: Font.DemiBold
                            }
                            Text {
                                text: qsTr("Launch monitor on login")
                                color: root.theme.textMuted
                                font.family: root.theme.fontSans
                                font.pixelSize: 12
                            }
                        }

                        Item { Layout.fillWidth: true }

                        ToggleSwitch {
                            Layout.alignment: Qt.AlignVCenter
                            theme: root.theme
                            Accessible.name: qsTr("Auto-start with system")
                            checked: root.backend ? root.backend.autostart_enabled : false
                            onToggleRequested: {
                                if (root.backend)
                                    root.backend.set_autostart(!root.backend.autostart_enabled)
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: root.theme.divider
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 60
                        spacing: 12

                        ColumnLayout {
                            spacing: 2

                            Text {
                                text: qsTr("Notifications")
                                color: root.theme.textPrimary
                                font.family: root.theme.fontSans
                                font.pixelSize: 14
                                font.weight: Font.DemiBold
                            }
                            Text {
                                text: qsTr("Alert on power events")
                                color: root.theme.textMuted
                                font.family: root.theme.fontSans
                                font.pixelSize: 12
                            }
                        }

                        Item { Layout.fillWidth: true }

                        ToggleSwitch {
                            Layout.alignment: Qt.AlignVCenter
                            theme: root.theme
                            Accessible.name: qsTr("Notifications")
                            checked: root.backend ? root.backend.notifications_enabled : true
                            onToggleRequested: {
                                if (root.backend)
                                    root.backend.set_notifications(!root.backend.notifications_enabled)
                            }
                        }
                    }
                }
            }

            // ---- nut server ----
            SectionHeading {
                Layout.leftMargin: 18
                Layout.topMargin: 22
                Layout.bottomMargin: 12
                theme: root.theme
                text: qsTr("NUT Server")
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 18
                Layout.rightMargin: 18 + scroller.gutter
                spacing: 10

                ThemedField {
                    id: hostField
                    Layout.fillWidth: true
                    Layout.preferredWidth: 2
                    theme: root.theme
                    label: qsTr("Host")
                    placeholder: "localhost"
                    text: root.backend ? root.backend.nut_host : "localhost"
                    onAccepted: root.saveNetwork()
                }

                ThemedField {
                    id: portField
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    theme: root.theme
                    label: qsTr("Port")
                    placeholder: "3493"
                    inputHints: Qt.ImhDigitsOnly
                    text: root.backend ? root.backend.nut_port : "3493"
                    onAccepted: root.saveNetwork()
                }
            }

            ThemedButton {
                Layout.alignment: Qt.AlignRight
                Layout.topMargin: 12
                Layout.rightMargin: 18 + scroller.gutter
                theme: root.theme
                text: qsTr("Save Network Settings")
                iconPath: root.saveIcon
                onClicked: root.saveNetwork()
            }

            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 18
                Layout.rightMargin: 18 + scroller.gutter
                Layout.topMargin: 8
                text: root.networkError.length > 0
                      ? root.networkError
                      : qsTr("The connection reconnects automatically after saving.")
                color: root.networkError.length > 0 ? root.theme.lowBattery
                                                    : root.theme.textMuted
                font.family: root.theme.fontSans
                font.pixelSize: 11
                wrapMode: Text.WordWrap
            }

            // ---- device ----
            SectionHeading {
                Layout.leftMargin: 18
                Layout.topMargin: 22
                Layout.bottomMargin: 12
                theme: root.theme
                text: qsTr("UPS Device")
            }

            Text {
                Layout.leftMargin: 18
                Layout.bottomMargin: 6
                text: qsTr("Device to monitor")
                color: root.theme.textMuted
                font.family: root.theme.fontSans
                font.pixelSize: 12
                font.weight: Font.Medium
            }

            ThemedCombo {
                id: upsCombo
                Layout.fillWidth: true
                Layout.leftMargin: 18
                Layout.rightMargin: 18 + scroller.gutter
                theme: root.theme

                Accessible.name: qsTr("Device to monitor")

                // The device this control shows, by name; empty means Auto. The
                // index cannot hold it: replacing the model resets the index.
                property string selected: root.backend ? root.backend.ups_name : ""

                model: {
                    var list = [qsTr("Auto (first device)")]
                    if (root.backend && root.backend.available_ups.length > 0)
                        list = list.concat(root.backend.available_ups.split(","))
                    // Keep the chosen device visible even when the live list is
                    // empty (disconnected / before first poll), so saving does
                    // not silently fall back to Auto.
                    if (selected.length > 0 && list.indexOf(selected) === -1)
                        list.push(selected)
                    return list
                }

                function showSelected() {
                    currentIndex = selected.length === 0 ? 0 : model.indexOf(selected)
                }

                Component.onCompleted: showSelected()
                onModelChanged: {
                    // An open list keeps its old highlight, which Enter would
                    // then activate past the end of a shorter one.
                    popup.close()
                    showSelected()
                }
                onSelectedChanged: showSelected()
                onActivated: function(index) {
                    selected = index === 0 ? "" : textAt(index)
                }

                Connections {
                    target: root.backend
                    function onUps_nameChanged() {
                        upsCombo.selected = root.backend.ups_name
                    }
                }
            }

            ThemedButton {
                Layout.alignment: Qt.AlignRight
                Layout.topMargin: 12
                Layout.rightMargin: 18 + scroller.gutter
                Layout.bottomMargin: 22
                theme: root.theme
                text: qsTr("Save Device")
                iconPath: root.saveIcon
                onClicked: {
                    if (!root.backend)
                        return
                    root.backend.save_ups_name(upsCombo.selected)
                    upsCombo.selected = root.backend.ups_name
                }
            }
        }
    }

    // Wheel scrolling goes through MouseArea, not WheelHandler: verified with a
    // probe racing the two, WheelHandler receives no wheel events at all on this
    // setup while MouseArea does. Without this, scrolling falls back to
    // Flickable's built-in handling, which is only a few pixels per detent.
    //
    // acceptedButtons is NoButton so this takes the wheel only and lets clicks
    // through to whatever is underneath.
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.NoButton
        onWheel: function (wheel) {
            const limit = Math.max(0, scroller.contentHeight - scroller.height)
            // angleDelta is eighths of a degree, 120 to a detent. A
            // high-resolution wheel sends fractions of that which sum to 120 per
            // detent, so scaling proportionally gives one step per detent either
            // way. pixelDelta is the fallback for devices that send only that.
            const delta = wheel.angleDelta.y !== 0
                        ? (wheel.angleDelta.y / 120) * scroller.wheelStep
                        : wheel.pixelDelta.y
            scroller.contentY = Math.max(0, Math.min(limit, scroller.contentY - delta))
        }
    }

}
