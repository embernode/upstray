import QtQuick
import QtTest
import "../../qml"
import "../../qml/components"

Item {
    id: top
    width: 460
    height: 550

    Theme { id: appTheme }

    // Stands in for the Rust Backend with the same properties and invokables.
    QtObject {
        id: fake
        property string nut_host: "localhost"
        property string nut_port: "3493"
        property string ups_name: ""
        property string available_ups: "a,b"
        property bool autostart_enabled: false
        property bool notifications_enabled: true

        property string networkError: ""
        function save_network_settings(host, port) {
            if (networkError.length === 0) {
                nut_host = host
                nut_port = port
            }
            return networkError
        }
        function save_ups_name(name) { ups_name = name }
        function set_autostart(on) { autostart_enabled = on }
        function set_notifications(on) { notifications_enabled = on }
    }

    Component { id: settingsComponent; SettingsTab { theme: appTheme; backend: fake; width: 460; height: 550 } }
    Component { id: tabsComponent; TabStrip { theme: appTheme; width: 460 } }
    Component { id: titleComponent; TitleBar { theme: appTheme; width: 460 } }
    Component { id: monitorComponent; MonitorTab { theme: appTheme; width: 460; height: 300 } }
    Component { id: signalSpy; SignalSpy {} }

    function find(node, matches) {
        if (matches(node))
            return node
        var kids = node.children || []
        for (var i = 0; i < kids.length; i++) {
            var hit = find(kids[i], matches)
            if (hit)
                return hit
        }
        return null
    }

    function named(node, name) {
        return find(node, n => n.Accessible.name === name && n.activeFocusOnTab)
    }

    TestCase {
        name: "Components"
        when: windowShown

        property var settings: null

        function init() {
            fake.ups_name = ""
            fake.available_ups = "a,b"
            fake.nut_host = "localhost"
            fake.nut_port = "3493"
            fake.networkError = ""
            settings = createTemporaryObject(settingsComponent, top)
        }

        function combo() { return find(settings, n => n.popup !== undefined) }
        function button(text) { return find(settings, n => n.text === text && n.clicked !== undefined) }
        function field(label) { return find(settings, n => n.label === label) }

        // Picks a device the way a user does, so `activated` fires.
        function pick(name) {
            combo().forceActiveFocus()
            for (var i = 0; i < combo().count && combo().currentText !== name; i++)
                keyClick(Qt.Key_Down)
            compare(combo().currentText, name)
        }

        function test_device_list_change_with_popup_open_keeps_saved_device() {
            fake.ups_name = "b"
            combo().popup.open()
            tryCompare(combo().popup, "opened", true)
            fake.available_ups = ""
            combo().popup.close()
            tryCompare(combo().popup, "visible", false)
            compare(combo().currentText, "b")
            button("Save Device").clicked()
            compare(fake.ups_name, "b")
        }

        function test_enter_after_the_list_shrinks_keeps_the_device() {
            fake.ups_name = "b"
            combo().forceActiveFocus()
            keyClick(Qt.Key_Space)
            tryCompare(combo().popup, "opened", true)
            fake.available_ups = ""
            keyClick(Qt.Key_Return)
            tryCompare(combo().popup, "visible", false)
            compare(combo().selected, "b")
            compare(combo().currentText, "b")
        }

        function test_unsaved_device_pick_survives_a_reconnect() {
            pick("b")
            fake.available_ups = ""
            compare(combo().currentText, "b")
            fake.available_ups = "a,b"
            compare(combo().currentText, "b")
            button("Save Device").clicked()
            compare(fake.ups_name, "b")
        }

        function test_auto_can_be_picked_again() {
            fake.ups_name = "a"
            compare(combo().currentText, "a")
            combo().forceActiveFocus()
            keyClick(Qt.Key_Up)
            compare(combo().currentIndex, 0)
            button("Save Device").clicked()
            compare(fake.ups_name, "")
        }

        function test_rejected_network_settings_stay_and_explain() {
            fake.networkError = "Port must be a number from 1 to 65535."
            field("Host").text = "nas.local"
            field("Port").text = "abc"
            button("Save Network Settings").clicked()
            compare(field("Host").text, "nas.local")
            compare(field("Port").text, "abc")
            verify(find(settings, n => n.text === fake.networkError && n.visible))

            fake.networkError = ""
            field("Port").text = "3493"
            button("Save Network Settings").clicked()
            compare(fake.nut_host, "nas.local")
            verify(!find(settings, n => n.text === "Port must be a number from 1 to 65535."))
        }

        function test_settings_controls_are_named() {
            verify(named(settings, "Auto-start with system"))
            verify(named(settings, "Notifications"))
            verify(named(settings, "Host"))
            verify(named(settings, "Port"))
            verify(named(settings, "Device to monitor"))
        }

        function test_focused_control_scrolls_into_view() {
            settings.height = 200
            var flick = find(settings, n => n.contentY !== undefined)
            var save = button("Save Device")
            save.forceActiveFocus(Qt.TabFocusReason)
            var y = save.mapToItem(flick, 0, 0).y
            verify(y >= 0 && y + save.height <= flick.height, "button at y " + y)
        }

        function test_tabs_work_from_the_keyboard() {
            var tabs = createTemporaryObject(tabsComponent, top)
            var tab = named(tabs, "Settings")
            verify(tab)
            tab.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Space)
            compare(tabs.currentIndex, 2)
        }

        function test_window_buttons_work_from_the_keyboard() {
            var bar = createTemporaryObject(titleComponent, top)
            var closed = createTemporaryObject(signalSpy, top, { target: bar, signalName: "closeRequested" })
            verify(named(bar, "Minimise"))
            var close = named(bar, "Close")
            verify(close)
            close.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Return)
            compare(closed.count, 1)
        }

        function test_unknown_load_is_left_out_beside_known_watts() {
            var monitor = createTemporaryObject(monitorComponent, top, { powerWatts: "210 W" })
            verify(find(monitor, n => n.text === "210 W"))
        }
    }
}
