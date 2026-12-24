import AppKit
import InputMethodKit

let kConnectionName = "JyutIME_Connection"
let bundleID = Bundle.main.bundleIdentifier ?? "org.jyutime.inputmethod.JyutIME"

// Warm up dictionary bundle on launch so the first keystroke is instant
_ = RustEngine.shared

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        if CommandLine.arguments.contains("--settings") {
            DispatchQueue.main.async {
                SettingsWindowController.shared.show()
            }
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        SettingsWindowController.shared.show()
        return true
    }
}

let server = IMKServer(name: kConnectionName, bundleIdentifier: bundleID)
_ = server

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory)
app.run()
