import AppKit
import InputMethodKit
import IOKit
import IOKit.hidsystem

private enum CapsLockHelper {
    /// Clears the hardware CapsLock modifier lock state via documented public IOKit API.
    /// Returns true if the state was cleared successfully.
    static func clearCapsLockState() -> Bool {
        let service = IOServiceGetMatchingService(
            kIOMainPortDefault,
            IOServiceMatching(kIOHIDSystemClass)
        )
        guard service != 0 else { return false }
        defer { IOObjectRelease(service) }

        var conn: io_connect_t = 0
        let openResult = IOServiceOpen(
            service,
            mach_task_self_,
            UInt32(kIOHIDParamConnectType),
            &conn
        )
        guard openResult == KERN_SUCCESS else { return false }
        defer { IOServiceClose(conn) }

        return IOHIDSetModifierLockState(conn, Int32(kIOHIDCapsLockState), false) == KERN_SUCCESS
    }
}

@objc(JyutIMKController)
final class JyutIMKController: IMKInputController {
    private var shiftDownOnly = false
    private var shiftDownAt: TimeInterval = 0
    private var hasMarkedText = false
    private var isPredictionVisible = false
    private var lastBundleId: String = ""
    private var lastValidAnchorRect: NSRect?
    private weak var activeClient: (any IMKTextInput)?

    private static let configDidChangeNotification = Notification.Name("JyutIMEConfigDidChange")
    private static let didSyncNotification = Notification.Name("JyutIMEDidSync")

    private func syncClientApp(_ client: any IMKTextInput) {
        if let bid = client.bundleIdentifier(), bid != lastBundleId {
            lastBundleId = bid
            RustEngine.shared.setClientApp(bid)
        }
    }

    // InputMethodKit defaults to `.keyDown` only; opt into `.flagsChanged` so Shift tap works!
    override func recognizedEvents(_ sender: Any!) -> Int {
        return Int(NSEvent.EventTypeMask([.keyDown, .flagsChanged]).rawValue)
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        if let client = sender as? (any IMKTextInput) {
            activeClient = client
            lastBundleId = ""
            syncClientApp(client)
        }
        if let st = RustEngine.shared.getState()?.state {
            isPredictionVisible = st.is_prediction && !st.page_candidates.isEmpty
            ModeToastController.shared.applyTheme(st.candidate_theme)
        } else {
            isPredictionVisible = false
        }
        CandidateWindowController.shared.onSelectCandidate = { [weak self] index in
            guard let self = self, let client = self.activeClient else { return }
            if let resp = RustEngine.shared.selectCandidate(index: index) {
                self.applyResponse(resp, client: client)
            }
        }
        CandidateWindowController.shared.onPageChange = { [weak self] next in
            guard let self = self, let client = self.activeClient else { return }
            if let resp = RustEngine.shared.pageCandidates(next: next) {
                self.applyResponse(resp, client: client)
            }
        }
    }

    override func deactivateServer(_ sender: Any!) {
        RustEngine.shared.flush()
        if let client = sender as? (any IMKTextInput) {
            if let resp = RustEngine.shared.reset() {
                if hasMarkedText {
                    client.setMarkedText(
                        NSAttributedString(string: ""),
                        selectionRange: NSRange(location: 0, length: 0),
                        replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                    )
                    hasMarkedText = false
                }
                if let c = resp.commit_text {
                    client.insertText(c, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
                }
            }
        }
        isPredictionVisible = false
        CandidateWindowController.shared.hide()
        super.deactivateServer(sender)
    }

    override func commitComposition(_ sender: Any!) {
        if let client = sender as? (any IMKTextInput) {
            if let resp = RustEngine.shared.commitRaw() {
                if let pre = resp.commit_text, !pre.isEmpty {
                    client.insertText(pre, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
                }
                if hasMarkedText {
                    client.setMarkedText(
                        NSAttributedString(string: ""),
                        selectionRange: NSRange(location: 0, length: 0),
                        replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
                    )
                    hasMarkedText = false
                }
            }
        }
        isPredictionVisible = false
        CandidateWindowController.shared.hide()
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event = event, let client = sender as? (any IMKTextInput) else {
            return false
        }
        activeClient = client
        syncClientApp(client)

        let mods = event.modifierFlags.intersection([.shift, .control, .option, .command])

        // Modifier-only events: pure Left/Right Shift tap (< 350ms) and CapsLock tap (when enabled)
        if event.type == .flagsChanged {
            let isShiftKey = (event.keyCode == 56 || event.keyCode == 60)
            if isShiftKey {
                if mods == [.shift] {
                    shiftDownOnly = true
                    shiftDownAt = Date().timeIntervalSinceReferenceDate
                } else if mods.isEmpty && shiftDownOnly {
                    let held = Date().timeIntervalSinceReferenceDate - shiftDownAt
                    shiftDownOnly = false
                    if held < 0.35 {
                        let prevAscii = RustEngine.shared.getState()?.state.ascii_mode
                        if let resp = RustEngine.shared.shiftTap() {
                            applyResponse(resp, client: client)
                            if let prev = prevAscii, prev != resp.state.ascii_mode {
                                ModeToastController.shared.applyTheme(resp.state.candidate_theme)
                                ModeToastController.shared.showModeToast(
                                    ascii: resp.state.ascii_mode,
                                    at: caretRect(for: client)
                                )
                            }
                        }
                    }
                } else {
                    shiftDownOnly = false
                }
            } else if event.keyCode == 57 {
                shiftDownOnly = false
                // Only toggle on CapsLock OFF -> ON transitions so turning an existing
                // CapsLock off never triggers a spurious mode switch.
                if mods.isEmpty,
                   event.modifierFlags.contains(.capsLock),
                   let resp = RustEngine.shared.capsTap(),
                   resp.handled {
                    if CapsLockHelper.clearCapsLockState() {
                        applyResponse(resp, client: client)
                        ModeToastController.shared.applyTheme(resp.state.candidate_theme)
                        ModeToastController.shared.showModeToast(
                            ascii: resp.state.ascii_mode,
                            at: caretRect(for: client)
                        )
                    } else {
                        // Avoid leaving ascii_mode flipped while hardware CapsLock remains ON.
                        _ = RustEngine.shared.capsTap()
                    }
                }
            } else {
                shiftDownOnly = false
            }
            return false
        }

        guard event.type == .keyDown else {
            return false
        }
        shiftDownOnly = false

        let isReturnKey = (event.keyCode == 36 || event.keyCode == 76)
        let hasShortcutMod = mods.contains(.control) || mods.contains(.option) || mods.contains(.command)

        // Double-Enter protection when prediction bar is visible:
        // - Plain Enter/Return dismisses prediction UI and consumes the key (second press sends).
        // - Shift+Enter dismisses prediction UI and passes through directly to insert newline.
        if isReturnKey && !hasMarkedText && isPredictionVisible && !hasShortcutMod {
            _ = RustEngine.shared.reset()
            isPredictionVisible = false
            CandidateWindowController.shared.hide()
            return !mods.contains(.shift)
        }

        let isModeToggleShortcut = isPunctOrScriptShortcut(event, mods: mods)

        // Zero-JSON fast path when idle in ASCII mode (Terminal, VS Code, English typing).
        if !hasMarkedText && !isPredictionVisible && !isModeToggleShortcut && RustEngine.shared.isIdleAscii() {
            return false
        }

        let prevState = isModeToggleShortcut ? RustEngine.shared.getState()?.state : nil

        var modMask: Int32 = 0
        if mods.contains(.shift) { modMask |= 1 }
        if mods.contains(.control) { modMask |= 2 }
        if mods.contains(.option) { modMask |= 4 }
        if mods.contains(.command) { modMask |= 8 }

        let (kc, ch) = mapKeyEvent(event, mods: mods)
        guard let resp = RustEngine.shared.processKey(keycode: kc, ch: ch, modifiers: modMask) else {
            return false
        }

        if let prev = prevState {
            let st = resp.state
            if st.full_width_punct != prev.full_width_punct {
                ModeToastController.shared.applyTheme(st.candidate_theme)
                ModeToastController.shared.showBadgeToast(
                    label: st.full_width_punct ? "全" : "半",
                    useAccent: st.full_width_punct,
                    at: caretRect(for: client)
                )
                NotificationCenter.default.post(name: Self.configDidChangeNotification, object: nil)
            } else if st.simplified_chinese != prev.simplified_chinese {
                ModeToastController.shared.applyTheme(st.candidate_theme)
                ModeToastController.shared.showBadgeToast(
                    label: st.simplified_chinese ? "簡" : "繁",
                    useAccent: st.simplified_chinese,
                    at: caretRect(for: client)
                )
                NotificationCenter.default.post(name: Self.configDidChangeNotification, object: nil)
            }
        }

        applyResponse(resp, client: client)
        return resp.handled
    }

    private func isPunctOrScriptShortcut(_ event: NSEvent, mods: NSEvent.ModifierFlags) -> Bool {
        guard mods.contains(.control), !mods.contains(.option), !mods.contains(.command) else {
            return false
        }
        let ign = event.charactersIgnoringModifiers?.lowercased()
        let isPunct = !mods.contains(.shift) && (ign == "." || event.keyCode == 47)
        let isScript = mods.contains(.shift) && (ign == "f" || event.keyCode == 3)
        return isPunct || isScript
    }

    private func mapKeyEvent(_ event: NSEvent, mods: NSEvent.ModifierFlags) -> (Int32, String?) {
        // Under Control on macOS, `event.characters` contains ASCII control codes (e.g. \u{06} for ^F).
        // Use `charactersIgnoringModifiers` / virtual keyCode so `ime-core` receives `.` and `f`.
        if mods.contains(.control) && !mods.contains(.option) && !mods.contains(.command) {
            if let ign = event.charactersIgnoringModifiers?.lowercased(), ign == "." || ign == "f" {
                return (0, ign)
            }
            if event.keyCode == 47 { return (0, ".") }
            if event.keyCode == 3 { return (0, "f") }
        }
        switch event.keyCode {
        case 49: return (1, nil)  // Space
        case 36, 76: return (2, nil) // Return / Keypad Enter
        case 51: return (3, nil)  // BackSpace
        case 117: return (4, nil) // Forward Delete
        case 53: return (5, nil)  // Escape
        case 48: return (6, nil)  // Tab
        case 126: return (7, nil) // Up
        case 125: return (8, nil) // Down
        case 123: return (9, nil) // Left
        case 124: return (10, nil) // Right
        case 116: return (11, nil) // PageUp
        case 121: return (12, nil) // PageDown
        case 115: return (13, nil) // Home
        case 119: return (14, nil) // End
        default:
            if let chars = event.characters, !chars.isEmpty {
                let s = chars.unicodeScalars.first!
                if s.value >= 0x20 && s.value < 0x7F {
                    return (0, String(s))
                }
            }
            return (-1, nil)
        }
    }

    private func isValidCaretRect(_ r: NSRect) -> Bool {
        return r.height > 0 && r.height < 200 && r.origin.x > 1 && r.origin.y > 1
    }

    private func caretRect(for client: any IMKTextInput) -> NSRect {
        // 1. Primary IMK API (matches Squirrel — reliable across AppKit, Electron, Chrome, VS Code)
        var lineRect = NSRect.zero
        _ = client.attributes(forCharacterIndex: 0, lineHeightRectangle: &lineRect)
        if isValidCaretRect(lineRect) {
            lastValidAnchorRect = lineRect
            return lineRect
        }
        // 2. Fallback: firstRect for current selection caret
        let sel = client.selectedRange()
        if sel.location != NSNotFound {
            let r = client.firstRect(forCharacterRange: NSRange(location: sel.location, length: 0), actualRange: nil)
            if isValidCaretRect(r) {
                lastValidAnchorRect = r
                return r
            }
        }
        // 3. Reuse last valid caret rect, or mouse location as last resort (never bottom-left 0,0 / 240,240)
        if let last = lastValidAnchorRect {
            return last
        }
        let mouse = NSEvent.mouseLocation
        return NSRect(x: mouse.x, y: mouse.y, width: 1, height: 18)
    }

    private func applyResponse(_ resp: ActionResponse, client: any IMKTextInput) {
        let notFound = NSRange(location: NSNotFound, length: NSNotFound)
        if let text = resp.commit_text, !text.isEmpty {
            client.insertText(text, replacementRange: notFound)
        }

        let st = resp.state
        let showPreedit = !st.preedit.isEmpty && !st.is_prediction
        if !showPreedit {
            if hasMarkedText {
                client.setMarkedText(
                    NSAttributedString(string: ""),
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: notFound
                )
                hasMarkedText = false
            }
        } else {
            let range = NSRange(location: 0, length: st.preedit.utf16.count)
            var attrs: [NSAttributedString.Key: Any] = [
                .underlineStyle: NSUnderlineStyle.single.rawValue,
            ]
            if let imkAttrs = self.mark(forStyle: Int(kTSMHiliteSelectedRawText), at: range) as? [NSAttributedString.Key: Any] {
                for (k, v) in imkAttrs {
                    attrs[k] = v
                }
            }
            let attr = NSAttributedString(string: st.preedit, attributes: attrs)
            let selLoc = min(st.cursor_pos, st.preedit.utf16.count)
            client.setMarkedText(
                attr,
                selectionRange: NSRange(location: selLoc, length: 0),
                replacementRange: notFound
            )
            hasMarkedText = true
        }

        isPredictionVisible = st.is_prediction && !st.page_candidates.isEmpty
        if st.page_candidates.isEmpty && !showPreedit {
            CandidateWindowController.shared.hide()
        } else {
            CandidateWindowController.shared.update(state: st, anchorRect: caretRect(for: client))
        }
    }

    // Native macOS Input Source Menu (1-to-1 parity with Windows System Tray v0.5.0)
    override func menu() -> NSMenu! {
        let menu = NSMenu(title: "JyutIME")
        let state = RustEngine.shared.getState()?.state
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.5.0"

        let header = NSMenuItem(title: "JyutIME 粵拼 v\(version)", action: nil, keyEquivalent: "")
        header.isEnabled = false
        menu.addItem(header)
        menu.addItem(NSMenuItem.separator())

        let modeTitle = (state?.ascii_mode == true) ? "切換至粵語 (Shift)" : "切換至英文 (Shift)"
        let modeItem = NSMenuItem(title: modeTitle, action: #selector(toggleAscii), keyEquivalent: "")
        modeItem.target = self
        menu.addItem(modeItem)
        menu.addItem(NSMenuItem.separator())

        let simpItem = NSMenuItem(title: "簡體中文輸出 (⌃⇧F)", action: #selector(toggleSimplified), keyEquivalent: "")
        simpItem.state = (state?.simplified_chinese ?? false) ? .on : .off
        simpItem.target = self
        menu.addItem(simpItem)

        let punctItem = NSMenuItem(title: "中文全形標點 (⌃.)", action: #selector(togglePunct), keyEquivalent: "")
        punctItem.state = (state?.full_width_punct ?? true) ? .on : .off
        punctItem.target = self
        menu.addItem(punctItem)

        let jpHintItem = NSMenuItem(title: "顯示粵拼讀音提示", action: #selector(toggleJyutpingHint), keyEquivalent: "")
        jpHintItem.state = (state?.show_jyutping_hint ?? false) ? .on : .off
        jpHintItem.target = self
        menu.addItem(jpHintItem)

        menu.addItem(NSMenuItem.separator())

        let emojiItem = NSMenuItem(title: "粵語 Emoji 建議", action: #selector(toggleEmoji), keyEquivalent: "")
        emojiItem.state = (state?.emoji_enabled ?? true) ? .on : .off
        emojiItem.target = self
        menu.addItem(emojiItem)

        let predItem = NSMenuItem(title: "粵英聯想詞", action: #selector(togglePrediction), keyEquivalent: "")
        predItem.state = (state?.prediction_enabled ?? true) ? .on : .off
        predItem.target = self
        menu.addItem(predItem)

        let hkItem = NSMenuItem(title: "香港繁體字形", action: #selector(toggleHkVariants), keyEquivalent: "")
        hkItem.state = (state?.hk_variants_enabled ?? true) ? .on : .off
        hkItem.target = self
        menu.addItem(hkItem)

        menu.addItem(NSMenuItem.separator())

        let settingsItem = NSMenuItem(title: "開啟 JyutIME 設定…", action: #selector(openSettings), keyEquivalent: ",")
        settingsItem.target = self
        menu.addItem(settingsItem)

        let syncItem = NSMenuItem(title: "立即同步 Google Drive", action: #selector(syncUserDb), keyEquivalent: "")
        syncItem.target = self
        menu.addItem(syncItem)

        let reloadItem = NSMenuItem(title: "重新載入設定與詞庫", action: #selector(reloadConfigAndWords), keyEquivalent: "")
        reloadItem.target = self
        menu.addItem(reloadItem)

        let updateItem = NSMenuItem(title: "檢查更新…", action: #selector(checkUpdates), keyEquivalent: "")
        updateItem.target = self
        menu.addItem(updateItem)

        return menu
    }

    @objc private func openSettings() {
        SettingsWindowController.shared.show()
    }

    @objc private func toggleAscii() {
        if let resp = RustEngine.shared.toggleOption("ascii_mode") {
            hasMarkedText = false
            isPredictionVisible = false
            CandidateWindowController.shared.hide()
            if let client = activeClient {
                ModeToastController.shared.applyTheme(resp.state.candidate_theme)
                ModeToastController.shared.showModeToast(
                    ascii: resp.state.ascii_mode,
                    at: caretRect(for: client)
                )
            }
        }
    }

    @objc private func toggleSimplified() {
        if let resp = RustEngine.shared.toggleOption("simplified_chinese") {
            if let client = activeClient {
                ModeToastController.shared.applyTheme(resp.state.candidate_theme)
                ModeToastController.shared.showBadgeToast(
                    label: resp.state.simplified_chinese ? "簡" : "繁",
                    useAccent: resp.state.simplified_chinese,
                    at: caretRect(for: client)
                )
            }
            NotificationCenter.default.post(name: Self.configDidChangeNotification, object: nil)
        }
    }

    @objc private func togglePunct() {
        if let resp = RustEngine.shared.toggleOption("full_width_punct") {
            if let client = activeClient {
                ModeToastController.shared.applyTheme(resp.state.candidate_theme)
                ModeToastController.shared.showBadgeToast(
                    label: resp.state.full_width_punct ? "全" : "半",
                    useAccent: resp.state.full_width_punct,
                    at: caretRect(for: client)
                )
            }
            NotificationCenter.default.post(name: Self.configDidChangeNotification, object: nil)
        }
    }

    @objc private func toggleJyutpingHint() {
        if RustEngine.shared.toggleOption("show_jyutping_hint") != nil {
            NotificationCenter.default.post(name: Self.configDidChangeNotification, object: nil)
        }
    }

    @objc private func toggleEmoji() {
        if RustEngine.shared.toggleOption("emoji") != nil {
            NotificationCenter.default.post(name: Self.configDidChangeNotification, object: nil)
        }
    }

    @objc private func togglePrediction() {
        if let resp = RustEngine.shared.toggleOption("prediction") {
            isPredictionVisible = resp.state.is_prediction && !resp.state.page_candidates.isEmpty
            if !isPredictionVisible && !hasMarkedText {
                CandidateWindowController.shared.hide()
            }
            NotificationCenter.default.post(name: Self.configDidChangeNotification, object: nil)
        }
    }

    @objc private func toggleHkVariants() {
        if RustEngine.shared.toggleOption("hk_variants") != nil {
            NotificationCenter.default.post(name: Self.configDidChangeNotification, object: nil)
        }
    }

    @objc private func reloadConfigAndWords() {
        let cfgResp = RustEngine.shared.reloadConfig()
        _ = RustEngine.shared.reloadCustomWords()
        if let st = cfgResp?.state {
            isPredictionVisible = st.is_prediction && !st.page_candidates.isEmpty
            ModeToastController.shared.applyTheme(st.candidate_theme)
        }
        NotificationCenter.default.post(name: Self.configDidChangeNotification, object: nil)
    }

    @objc private func syncUserDb() {
        DispatchQueue.global(qos: .userInitiated).async {
            let summary = RustEngine.shared.syncAll()
            DispatchQueue.main.async {
                if summary.ok {
                    UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: "lastSyncAt")
                    NotificationCenter.default.post(name: Self.didSyncNotification, object: summary.message)
                }
                let alert = NSAlert()
                alert.messageText = summary.ok ? "同步完成" : "同步失敗"
                alert.informativeText = summary.message
                alert.runModal()
            }
        }
    }

    @objc private func checkUpdates() {
        let fallbackVersion = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.5.0"
        DispatchQueue.global(qos: .userInitiated).async {
            let result = RustEngine.shared.checkUpdates()
            DispatchQueue.main.async {
                let alert = NSAlert()
                if let err = result.error, !err.isEmpty {
                    alert.messageText = "檢查更新失敗"
                    alert.informativeText = err
                    alert.addButton(withTitle: "好")
                    alert.runModal()
                    return
                }
                let current = result.current_version ?? fallbackVersion
                if result.has_update, let latest = result.latest_version {
                    alert.messageText = "發現新版本 v\(latest)"
                    alert.informativeText = "目前版本為 v\(current)，是否前往下載頁面？"
                    alert.addButton(withTitle: "前往下載")
                    alert.addButton(withTitle: "稍後")
                    if alert.runModal() == .alertFirstButtonReturn,
                       let urlStr = result.release_url,
                       let url = URL(string: urlStr) {
                        NSWorkspace.shared.open(url)
                    }
                } else {
                    alert.messageText = "目前已是最新版本"
                    alert.informativeText = "JyutIME 粵拼 v\(current) 已是最新版本。"
                    alert.addButton(withTitle: "好")
                    alert.runModal()
                }
            }
        }
    }
}
