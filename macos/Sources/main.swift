import AppKit
import InputMethodKit

let kConnectionName = "JyutIME_Connection"
let bundleID = Bundle.main.bundleIdentifier ?? "org.jyutime.inputmethod.JyutIME"

// Warm up dictionary bundle on launch so the first keystroke is instant
_ = RustEngine.shared

final class AppDelegate: NSObject, NSApplicationDelegate {
    private static let updateCheckInterval: TimeInterval = 86_400 // 24 hours
    private var autoSyncTimer: DispatchSourceTimer?
    private let syncLock = NSLock()
    private let updateCheckLock = NSLock()
    private var lastAutoSyncAt: TimeInterval = 0
    private var isCheckingUpdates = false

    deinit {
        autoSyncTimer?.cancel()
        autoSyncTimer = nil
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        installMainMenu()
        if CommandLine.arguments.contains("--settings") {
            DispatchQueue.main.async {
                SettingsWindowController.shared.show()
            }
        }
        startBackgroundTimers()
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        SettingsWindowController.shared.show()
        return true
    }

    @objc private func openSettingsMenuAction(_ sender: Any?) {
        SettingsWindowController.shared.show()
    }

    /// Minimal menu bar so standard Edit shortcuts (Cmd+C/V/X/Z/A) and Cmd+W close work
    /// in the Settings window even under `.accessory` activation policy.
    private func installMainMenu() {
        let mainMenu = NSMenu()

        // App menu
        let appMenuItem = NSMenuItem()
        let appMenu = NSMenu(title: "JyutIME")
        let settingsItem = NSMenuItem(
            title: "開啟 JyutIME 設定…",
            action: #selector(openSettingsMenuAction(_:)),
            keyEquivalent: ","
        )
        settingsItem.target = self
        appMenu.addItem(settingsItem)
        appMenuItem.submenu = appMenu
        mainMenu.addItem(appMenuItem)

        // Edit menu (nil target routes through responder chain to active text fields)
        let editMenuItem = NSMenuItem()
        let editMenu = NSMenu(title: "編輯")
        editMenu.addItem(withTitle: "還原", action: Selector(("undo:")), keyEquivalent: "z")
        let redoItem = NSMenuItem(title: "重做", action: Selector(("redo:")), keyEquivalent: "Z")
        redoItem.keyEquivalentModifierMask = [.command, .shift]
        editMenu.addItem(redoItem)
        editMenu.addItem(NSMenuItem.separator())
        editMenu.addItem(withTitle: "剪下", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        editMenu.addItem(withTitle: "拷貝", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        editMenu.addItem(withTitle: "貼上", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        editMenu.addItem(withTitle: "全選", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        editMenuItem.submenu = editMenu
        mainMenu.addItem(editMenuItem)

        // Window menu
        let windowMenuItem = NSMenuItem()
        let windowMenu = NSMenu(title: "視窗")
        windowMenu.addItem(withTitle: "關閉視窗", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        windowMenuItem.submenu = windowMenu
        mainMenu.addItem(windowMenuItem)

        NSApp.mainMenu = mainMenu
    }

    private func startBackgroundTimers() {
        let timer = DispatchSource.makeTimerSource(queue: DispatchQueue.global(qos: .utility))
        timer.schedule(deadline: .now() + 15, repeating: .seconds(60), leeway: .seconds(15))
        timer.setEventHandler { [weak self] in
            autoreleasepool {
                self?.runAutoSyncIfDue()
                self?.runUpdateCheckIfDue()
            }
        }
        timer.resume()
        autoSyncTimer = timer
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
            UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: JyutConstants.lastSyncAtKey)
            DispatchQueue.main.async {
                NotificationCenter.default.post(name: JyutConstants.didSyncNotification, object: summary.message)
            }
        }
    }

    private func runUpdateCheckIfDue() {
        let now = Date().timeIntervalSince1970
        let lastCheck = UserDefaults.standard.double(forKey: JyutConstants.lastUpdateCheckAtKey)
        guard lastCheck <= 0 || (now - lastCheck) >= Self.updateCheckInterval else { return }

        updateCheckLock.lock()
        if isCheckingUpdates {
            updateCheckLock.unlock()
            return
        }
        isCheckingUpdates = true
        updateCheckLock.unlock()

        defer {
            updateCheckLock.lock()
            isCheckingUpdates = false
            updateCheckLock.unlock()
        }

        let result = RustEngine.shared.checkUpdates()
        guard result.error == nil || result.error?.isEmpty == true else { return }

        let defaults = UserDefaults.standard
        defaults.set(Date().timeIntervalSince1970, forKey: JyutConstants.lastUpdateCheckAtKey)
        if result.has_update, let latest = result.latest_version, !latest.isEmpty {
            defaults.set(latest, forKey: JyutConstants.latestRemoteVersionKey)
            if let urlStr = result.release_url,
               let url = URL(string: urlStr),
               url.scheme?.lowercased() == "https" {
                defaults.set(urlStr, forKey: JyutConstants.latestReleaseUrlKey)
            } else {
                defaults.removeObject(forKey: JyutConstants.latestReleaseUrlKey)
            }
        } else {
            defaults.removeObject(forKey: JyutConstants.latestRemoteVersionKey)
            defaults.removeObject(forKey: JyutConstants.latestReleaseUrlKey)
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
