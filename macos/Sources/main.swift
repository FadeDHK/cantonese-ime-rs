import AppKit
import InputMethodKit

let kConnectionName = "JyutIME_Connection"
let bundleID = Bundle.main.bundleIdentifier ?? "org.jyutime.inputmethod.JyutIME"

// Warm up dictionary bundle on launch so the first keystroke is instant
_ = RustEngine.shared

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var autoSyncTimer: Timer?
    private let syncLock = NSLock()
    private var lastAutoSyncAt: TimeInterval = 0

    func applicationDidFinishLaunching(_ notification: Notification) {
        if CommandLine.arguments.contains("--settings") {
            DispatchQueue.main.async {
                SettingsWindowController.shared.show()
            }
        }
        startAutoSyncTimer()
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        SettingsWindowController.shared.show()
        return true
    }

    private func startAutoSyncTimer() {
        // Trigger initial background sync shortly after launch, then check every 60s
        DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + 15) { [weak self] in
            self?.runAutoSyncIfDue()
        }
        autoSyncTimer = Timer.scheduledTimer(withTimeInterval: 60, repeats: true) { [weak self] _ in
            DispatchQueue.global(qos: .utility).async {
                self?.runAutoSyncIfDue()
            }
        }
    }

    private func runAutoSyncIfDue() {
        let cfg = JyutConfig.load()
        guard cfg.auto_sync_enabled else { return }
        let hasCloud = RustEngine.shared.gdriveStatus().connected
        let hasFolder = (cfg.sync_dir?.isEmpty == false)
        guard hasCloud || hasFolder else { return }

        let now = Date().timeIntervalSince1970
        let interval = TimeInterval(max(60, cfg.auto_sync_interval_secs))
        syncLock.lock()
        let shouldRun = (now - lastAutoSyncAt) >= interval
        if shouldRun {
            lastAutoSyncAt = now
        }
        syncLock.unlock()
        guard shouldRun else { return }

        let summary = RustEngine.shared.syncAll()
        if summary.ok {
            UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: "lastSyncAt")
            DispatchQueue.main.async {
                NotificationCenter.default.post(name: Notification.Name("JyutIMEDidSync"), object: summary.message)
            }
        }
    }
}

let server = IMKServer(name: kConnectionName, bundleIdentifier: bundleID)
_ = server

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory)
app.run()
