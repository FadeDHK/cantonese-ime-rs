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
    private static weak var currentActiveController: JyutIMKController?

    private var shiftDownOnly = false
    private var shiftDownAt: TimeInterval = 0
    private var hasMarkedText = false
    private var lastMarkedPreedit: String = ""
    private var lastMarkedCursorPos: Int = -1
    private var isPredictionVisible = false
    private var eatNextReturnKeyUp = false
    private var lastKnownAsciiMode = false
    private var lastKnownFullWidthPunct = true
    private var lastKnownSimplifiedChinese = false
    private var lastBundleId: String = ""
    private var lastValidAnchorRect: NSRect?
    private weak var activeClient: (any IMKTextInput)?

    private func syncClientApp(_ client: any IMKTextInput) {
        if let bid = client.bundleIdentifier(), bid != lastBundleId {
            lastBundleId = bid
            RustEngine.shared.setClientApp(bid)
        }
    }

    private func updateCachedState(_ st: CompositionState) {
        lastKnownAsciiMode = st.ascii_mode
        lastKnownFullWidthPunct = st.full_width_punct
        lastKnownSimplifiedChinese = st.simplified_chinese
    }

    private func toastAnchorRect() -> NSRect {
        if let client = activeClient {
            return caretRect(for: client)
        }
        if let last = lastValidAnchorRect {
            return last
        }
        let mouse = NSEvent.mouseLocation
        return NSRect(x: mouse.x, y: mouse.y, width: 1, height: 18)
    }

    // Opt into `.flagsChanged` (Shift/CapsLock tap) and `.keyUp` (Double-Enter web/Electron guard).
    override func recognizedEvents(_ sender: Any!) -> Int {
        return Int(NSEvent.EventTypeMask([.keyDown, .keyUp, .flagsChanged]).rawValue)
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        Self.currentActiveController = self
        lastMarkedPreedit = ""
        lastMarkedCursorPos = -1
        eatNextReturnKeyUp = false
        if let client = sender as? (any IMKTextInput) {
            activeClient = client
            lastBundleId = ""
            syncClientApp(client)
        }
        if let st = RustEngine.shared.getState()?.state {
            // Do not leak prediction menu state across apps (avoids silently eating first Enter)
            if st.is_prediction {
                if let resetResp = RustEngine.shared.reset() {
                    updateCachedState(resetResp.state)
                } else {
                    updateCachedState(st)
                }
            } else {
                updateCachedState(st)
            }
            ModeToastController.shared.applyTheme(st.candidate_theme)
        }
        isPredictionVisible = false
        CandidateWindowController.shared.onSelectCandidate = { [weak self] index in
            guard let self = self, Self.currentActiveController === self, let client = self.activeClient else { return }
            if let resp = RustEngine.shared.selectCandidate(index: index) {
                self.applyResponse(resp, client: client)
            }
        }
        CandidateWindowController.shared.onPageChange = { [weak self] next in
            guard let self = self, Self.currentActiveController === self, let client = self.activeClient else { return }
            if let resp = RustEngine.shared.pageCandidates(next: next) {
                self.applyResponse(resp, client: client)
            }
        }
        CandidateWindowController.shared.onClickOutside = { [weak self] in
            guard let self = self, Self.currentActiveController === self else { return }
            if self.hasMarkedText {
                if let resp = RustEngine.shared.commitRaw(), let client = self.activeClient {
                    self.applyResponse(resp, client: client)
                } else {
                    self.hasMarkedText = false
                    self.lastMarkedPreedit = ""
                    self.lastMarkedCursorPos = -1
                    self.isPredictionVisible = false
                    CandidateWindowController.shared.hide()
                }
            } else if self.isPredictionVisible {
                _ = RustEngine.shared.reset()
                self.isPredictionVisible = false
                CandidateWindowController.shared.hide()
            } else {
                CandidateWindowController.shared.hide()
            }
        }
    }

    override func deactivateServer(_ sender: Any!) {
        RustEngine.shared.flush()
        let notFound = NSRange(location: NSNotFound, length: NSNotFound)
        if let client = (sender as? (any IMKTextInput)) ?? activeClient {
            if let resp = RustEngine.shared.commitRaw() {
                updateCachedState(resp.state)
                if hasMarkedText {
                    client.setMarkedText(
                        NSAttributedString(string: ""),
                        selectionRange: NSRange(location: 0, length: 0),
                        replacementRange: notFound
                    )
                }
                if let c = resp.commit_text, !c.isEmpty {
                    client.insertText(c, replacementRange: notFound)
                }
            } else if hasMarkedText {
                client.setMarkedText(
                    NSAttributedString(string: ""),
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: notFound
                )
            }
        }
        hasMarkedText = false
        lastMarkedPreedit = ""
        lastMarkedCursorPos = -1
        isPredictionVisible = false
        eatNextReturnKeyUp = false
        activeClient = nil
        if Self.currentActiveController === self {
            CandidateWindowController.shared.onSelectCandidate = nil
            CandidateWindowController.shared.onPageChange = nil
            CandidateWindowController.shared.onClickOutside = nil
            CandidateWindowController.shared.hide()
            Self.currentActiveController = nil
        }
        super.deactivateServer(sender)
    }

    override func commitComposition(_ sender: Any!) {
        if let client = sender as? (any IMKTextInput) {
            let notFound = NSRange(location: NSNotFound, length: NSNotFound)
            if let resp = RustEngine.shared.commitRaw() {
                updateCachedState(resp.state)
                if let pre = resp.commit_text, !pre.isEmpty {
                    client.insertText(pre, replacementRange: notFound)
                }
                if hasMarkedText {
                    client.setMarkedText(
                        NSAttributedString(string: ""),
                        selectionRange: NSRange(location: 0, length: 0),
                        replacementRange: notFound
                    )
                }
            }
        }
        hasMarkedText = false
        lastMarkedPreedit = ""
        lastMarkedCursorPos = -1
        isPredictionVisible = false
        eatNextReturnKeyUp = false
        CandidateWindowController.shared.hide()
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event = event, let client = sender as? (any IMKTextInput) else {
            return false
        }
        if activeClient !== client {
            activeClient = client
            syncClientApp(client)
        }

        let mods = event.modifierFlags.intersection([.shift, .control, .option, .command])

        // Swallow matching Return keyUp after Double-Enter dismissed a prediction menu (web/Electron)
        if event.type == .keyUp {
            let isReturnKey = (event.keyCode == 36 || event.keyCode == 76)
            if isReturnKey && eatNextReturnKeyUp {
                eatNextReturnKeyUp = false
                return true
            }
            return false
        }

        // Modifier-only events: pure Left/Right Shift tap (< 350ms) and CapsLock tap (when enabled)
        if event.type == .flagsChanged {
            let isShiftKey = (event.keyCode == 56 || event.keyCode == 60)
            if isShiftKey {
                if mods == [.shift] {
                    shiftDownOnly = true
                    shiftDownAt = CACurrentMediaTime()
                } else if mods.isEmpty && shiftDownOnly {
                    let held = CACurrentMediaTime() - shiftDownAt
                    shiftDownOnly = false
                    if held < 0.35 {
                        let prevAscii = lastKnownAsciiMode
                        if let resp = RustEngine.shared.shiftTap() {
                            applyResponse(resp, client: client)
                            if prevAscii != resp.state.ascii_mode {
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
                   event.modifierFlags.contains(.capsLock) {
                    let prevAscii = lastKnownAsciiMode
                    if let resp = RustEngine.shared.capsTap(), resp.handled {
                        if CapsLockHelper.clearCapsLockState() {
                            applyResponse(resp, client: client)
                            if prevAscii != resp.state.ascii_mode {
                                ModeToastController.shared.applyTheme(resp.state.candidate_theme)
                                ModeToastController.shared.showModeToast(
                                    ascii: resp.state.ascii_mode,
                                    at: caretRect(for: client)
                                )
                            }
                        } else {
                            // Commit any preedit / clear marked text safely without dropping resp.commit_text.
                            applyResponse(resp, client: client)
                            if resp.state.ascii_mode != prevAscii,
                               let revertResp = RustEngine.shared.toggleOption("ascii_mode") {
                                updateCachedState(revertResp.state)
                            }
                            ModeToastController.shared.applyTheme(resp.state.candidate_theme)
                            ModeToastController.shared.showNotice(
                                "無法重設大寫鎖定",
                                anchorRect: caretRect(for: client)
                            )
                        }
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

        // Dismiss prediction menu cleanly on Cmd or Option shortcuts without stealing them.
        if (mods.contains(.command) || (mods.contains(.option) && !mods.contains(.control)))
            && isPredictionVisible && !hasMarkedText {
            _ = RustEngine.shared.reset()
            isPredictionVisible = false
            CandidateWindowController.shared.hide()
            return false
        }

        // Double-Enter protection when prediction bar is visible:
        // - Plain Enter/Return dismisses prediction UI and consumes the key (and its matching keyUp).
        // - Shift+Enter dismisses prediction UI and passes through directly to insert newline.
        if isReturnKey && !hasMarkedText && isPredictionVisible && !hasShortcutMod {
            _ = RustEngine.shared.reset()
            isPredictionVisible = false
            CandidateWindowController.shared.hide()
            if !mods.contains(.shift) {
                eatNextReturnKeyUp = true
                return true
            }
            return false
        }

        let isModeToggleShortcut = isPunctOrScriptShortcut(event, mods: mods)

        // Zero-JSON fast path when idle in ASCII mode (Terminal, VS Code, English typing).
        if !hasMarkedText && !isPredictionVisible && !isModeToggleShortcut && RustEngine.shared.isIdleAscii() {
            return false
        }

        let prevFullWidthPunct = lastKnownFullWidthPunct
        let prevSimplified = lastKnownSimplifiedChinese

        let isForgetShortcut = hasMarkedText
            && mods.contains(.control)
            && !mods.contains(.option)
            && !mods.contains(.command)
            && (event.keyCode == 51 || event.keyCode == 117)
        let beforePhrases = isForgetShortcut ? RustEngine.shared.userdbStats().phrases : nil

        var modMask: Int32 = 0
        if mods.contains(.shift) { modMask |= 1 }
        if mods.contains(.control) { modMask |= 2 }
        if mods.contains(.option) { modMask |= 4 }
        if mods.contains(.command) { modMask |= 8 }

        let (kc, ch) = mapKeyEvent(event, mods: mods)
        guard let resp = RustEngine.shared.processKey(keycode: kc, ch: ch, modifiers: modMask) else {
            return false
        }

        if isModeToggleShortcut {
            let st = resp.state
            if st.full_width_punct != prevFullWidthPunct {
                ModeToastController.shared.applyTheme(st.candidate_theme)
                ModeToastController.shared.showBadgeToast(
                    label: st.full_width_punct ? "全" : "半",
                    useAccent: st.full_width_punct,
                    at: caretRect(for: client)
                )
                NotificationCenter.default.post(name: JyutConstants.configDidChangeNotification, object: nil)
            } else if st.simplified_chinese != prevSimplified {
                ModeToastController.shared.applyTheme(st.candidate_theme)
                ModeToastController.shared.showBadgeToast(
                    label: st.simplified_chinese ? "簡" : "繁",
                    useAccent: st.simplified_chinese,
                    at: caretRect(for: client)
                )
                NotificationCenter.default.post(name: JyutConstants.configDidChangeNotification, object: nil)
            }
        }

        applyResponse(resp, client: client)

        if let before = beforePhrases, RustEngine.shared.userdbStats().phrases < before {
            ModeToastController.shared.applyTheme(resp.state.candidate_theme)
            ModeToastController.shared.showNotice("已清除記憶", anchorRect: caretRect(for: client))
        }

        return resp.handled
    }

    private func isPunctOrScriptShortcut(_ event: NSEvent, mods: NSEvent.ModifierFlags) -> Bool {
        guard mods.contains(.control), !mods.contains(.option), !mods.contains(.command) else {
            return false
        }
        let ign = event.charactersIgnoringModifiers?.lowercased()
        let isPunct = !mods.contains(.shift) && (ign == ".")
        let isScript = mods.contains(.shift) && (ign == "f")
        return isPunct || isScript
    }

    private func mapKeyEvent(_ event: NSEvent, mods: NSEvent.ModifierFlags) -> (Int32, String?) {
        // Under Control on macOS, `event.characters` contains ASCII control codes (e.g. \u{06} for ^F).
        // Use `charactersIgnoringModifiers` so `ime-core` receives `.` and `f` regardless of keyboard layout.
        if mods.contains(.control) && !mods.contains(.option) && !mods.contains(.command) {
            if let ign = event.charactersIgnoringModifiers?.lowercased(), ign == "." || ign == "f" {
                return (0, ign)
            }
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
        return r.height > 0
            && r.height < 200
            && !(r.origin.x == 0 && r.origin.y == 0)
            && r.origin.x > -10000
            && r.origin.y > -10000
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
        updateCachedState(st)
        let showPreedit = !st.preedit.isEmpty && !st.is_prediction
        if !showPreedit {
            if hasMarkedText {
                client.setMarkedText(
                    NSAttributedString(string: ""),
                    selectionRange: NSRange(location: 0, length: 0),
                    replacementRange: notFound
                )
                hasMarkedText = false
                lastMarkedPreedit = ""
                lastMarkedCursorPos = -1
            }
        } else if !hasMarkedText || lastMarkedPreedit != st.preedit || lastMarkedCursorPos != st.cursor_pos {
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
            let selLoc = max(0, min(st.cursor_pos, st.preedit.utf16.count))
            client.setMarkedText(
                attr,
                selectionRange: NSRange(location: selLoc, length: 0),
                replacementRange: notFound
            )
            hasMarkedText = true
            lastMarkedPreedit = st.preedit
            lastMarkedCursorPos = st.cursor_pos
        }

        isPredictionVisible = st.is_prediction && !st.page_candidates.isEmpty
        if st.page_candidates.isEmpty && !showPreedit {
            CandidateWindowController.shared.hide()
        } else {
            CandidateWindowController.shared.update(state: st, anchorRect: caretRect(for: client))
        }
    }

    private static func isVersion(_ remote: String, newerThan local: String) -> Bool {
        let parse: (String) -> [Int] = { raw in
            raw.trimmingCharacters(in: CharacterSet(charactersIn: "vV \t\n"))
                .split(separator: ".")
                .map { Int($0.prefix(while: { $0.isNumber })) ?? 0 }
        }
        let r = parse(remote)
        let l = parse(local)
        let count = max(r.count, l.count)
        for i in 0..<count {
            let rv = i < r.count ? r[i] : 0
            let lv = i < l.count ? l[i] : 0
            if rv != lv { return rv > lv }
        }
        return false
    }

    // Native macOS Input Source Menu (1-to-1 parity with Windows System Tray v0.5.0)
    override func menu() -> NSMenu! {
        let menu = NSMenu(title: "JyutIME")
        let state = RustEngine.shared.getState()?.state
        if let state = state {
            updateCachedState(state)
        }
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

        let settingsItem = NSMenuItem(title: "開啟 JyutIME 設定…", action: #selector(openSettings), keyEquivalent: "")
        settingsItem.target = self
        menu.addItem(settingsItem)

        let folderItem = NSMenuItem(title: "開啟設定資料夾", action: #selector(openConfigFolder), keyEquivalent: "")
        folderItem.target = self
        menu.addItem(folderItem)

        let syncItem = NSMenuItem(title: "立即同步 Google Drive", action: #selector(syncUserDb), keyEquivalent: "")
        syncItem.target = self
        menu.addItem(syncItem)

        let reloadItem = NSMenuItem(title: "重新載入設定與詞庫", action: #selector(reloadConfigAndWords), keyEquivalent: "")
        reloadItem.target = self
        menu.addItem(reloadItem)

        let hasNewUpdate: Bool = {
            guard let remote = UserDefaults.standard.string(forKey: JyutConstants.latestRemoteVersionKey),
                  !remote.isEmpty else { return false }
            return Self.isVersion(remote, newerThan: version)
        }()
        let updateTitle = hasNewUpdate ? "檢查更新… •（有新版本）" : "檢查更新…"
        let updateItem = NSMenuItem(title: updateTitle, action: #selector(checkUpdates), keyEquivalent: "")
        updateItem.target = self
        menu.addItem(updateItem)

        return menu
    }

    @objc private func openSettings() {
        SettingsWindowController.shared.show()
    }

    @objc private func openConfigFolder() {
        let dir = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)
            .first!
            .appendingPathComponent("JyutIME")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        NSWorkspace.shared.open(dir)
    }

    @objc private func toggleAscii() {
        if let resp = RustEngine.shared.toggleOption("ascii_mode") {
            if let client = activeClient {
                applyResponse(resp, client: client)
                ModeToastController.shared.applyTheme(resp.state.candidate_theme)
                ModeToastController.shared.showModeToast(
                    ascii: resp.state.ascii_mode,
                    at: caretRect(for: client)
                )
            } else {
                updateCachedState(resp.state)
                hasMarkedText = false
                lastMarkedPreedit = ""
                lastMarkedCursorPos = -1
                isPredictionVisible = false
                CandidateWindowController.shared.hide()
            }
        }
    }

    @objc private func toggleSimplified() {
        if let resp = RustEngine.shared.toggleOption("simplified_chinese") {
            updateCachedState(resp.state)
            ModeToastController.shared.applyTheme(resp.state.candidate_theme)
            ModeToastController.shared.showBadgeToast(
                label: resp.state.simplified_chinese ? "簡" : "繁",
                useAccent: resp.state.simplified_chinese,
                at: toastAnchorRect()
            )
            NotificationCenter.default.post(name: JyutConstants.configDidChangeNotification, object: nil)
        }
    }

    @objc private func togglePunct() {
        if let resp = RustEngine.shared.toggleOption("full_width_punct") {
            updateCachedState(resp.state)
            ModeToastController.shared.applyTheme(resp.state.candidate_theme)
            ModeToastController.shared.showBadgeToast(
                label: resp.state.full_width_punct ? "全" : "半",
                useAccent: resp.state.full_width_punct,
                at: toastAnchorRect()
            )
            NotificationCenter.default.post(name: JyutConstants.configDidChangeNotification, object: nil)
        }
    }

    @objc private func toggleJyutpingHint() {
        if let resp = RustEngine.shared.toggleOption("show_jyutping_hint") {
            updateCachedState(resp.state)
            CandidateWindowController.shared.refresh(state: resp.state)
            NotificationCenter.default.post(name: JyutConstants.configDidChangeNotification, object: nil)
        }
    }

    @objc private func toggleEmoji() {
        if let resp = RustEngine.shared.toggleOption("emoji") {
            updateCachedState(resp.state)
            CandidateWindowController.shared.refresh(state: resp.state)
            NotificationCenter.default.post(name: JyutConstants.configDidChangeNotification, object: nil)
        }
    }

    @objc private func togglePrediction() {
        if let resp = RustEngine.shared.toggleOption("prediction") {
            updateCachedState(resp.state)
            isPredictionVisible = resp.state.is_prediction && !resp.state.page_candidates.isEmpty
            if !isPredictionVisible && !hasMarkedText {
                CandidateWindowController.shared.hide()
            } else {
                CandidateWindowController.shared.refresh(state: resp.state)
            }
            NotificationCenter.default.post(name: JyutConstants.configDidChangeNotification, object: nil)
        }
    }

    @objc private func toggleHkVariants() {
        if let resp = RustEngine.shared.toggleOption("hk_variants") {
            updateCachedState(resp.state)
            CandidateWindowController.shared.refresh(state: resp.state)
            NotificationCenter.default.post(name: JyutConstants.configDidChangeNotification, object: nil)
        }
    }

    @objc private func reloadConfigAndWords() {
        let cfgResp = RustEngine.shared.reloadConfig()
        _ = RustEngine.shared.reloadCustomWords()
        if let st = cfgResp?.state {
            updateCachedState(st)
            isPredictionVisible = st.is_prediction && !st.page_candidates.isEmpty
            ModeToastController.shared.applyTheme(st.candidate_theme)
            CandidateWindowController.shared.refresh(state: st)
        }
        NotificationCenter.default.post(name: JyutConstants.configDidChangeNotification, object: nil)
    }

    @objc private func syncUserDb() {
        let anchor = toastAnchorRect()
        DispatchQueue.global(qos: .userInitiated).async {
            let summary = RustEngine.shared.syncAll()
            DispatchQueue.main.async {
                if summary.ok {
                    UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: JyutConstants.lastSyncAtKey)
                    NotificationCenter.default.post(name: JyutConstants.didSyncNotification, object: summary.message)
                }
                ModeToastController.shared.showNotice(
                    summary.ok ? "已同步" : "同步失敗",
                    anchorRect: anchor
                )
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
                let defaults = UserDefaults.standard
                defaults.set(Date().timeIntervalSince1970, forKey: JyutConstants.lastUpdateCheckAtKey)
                let current = result.current_version ?? fallbackVersion
                if result.has_update, let latest = result.latest_version, !latest.isEmpty {
                    defaults.set(latest, forKey: JyutConstants.latestRemoteVersionKey)
                    if let urlStr = result.release_url,
                       let url = URL(string: urlStr),
                       let scheme = url.scheme?.lowercased(),
                       scheme == "https" || scheme == "http" {
                        defaults.set(urlStr, forKey: JyutConstants.latestReleaseUrlKey)
                    } else {
                        defaults.removeObject(forKey: JyutConstants.latestReleaseUrlKey)
                    }
                    alert.messageText = "發現新版本 v\(latest)"
                    alert.informativeText = "目前版本為 v\(current)，是否前往下載頁面？"
                    alert.addButton(withTitle: "前往下載")
                    alert.addButton(withTitle: "稍後")
                    if alert.runModal() == .alertFirstButtonReturn,
                       let urlStr = result.release_url,
                       let url = URL(string: urlStr),
                       let scheme = url.scheme?.lowercased(),
                       scheme == "https" || scheme == "http" {
                        NSWorkspace.shared.open(url)
                    }
                } else {
                    defaults.removeObject(forKey: JyutConstants.latestRemoteVersionKey)
                    defaults.removeObject(forKey: JyutConstants.latestReleaseUrlKey)
                    alert.messageText = "目前已是最新版本"
                    alert.informativeText = "JyutIME 粵拼 v\(current) 已是最新版本。"
                    alert.addButton(withTitle: "好")
                    alert.runModal()
                }
            }
        }
    }
}
