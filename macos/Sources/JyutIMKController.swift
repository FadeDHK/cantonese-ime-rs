import AppKit
import InputMethodKit

@objc(JyutIMKController)
final class JyutIMKController: IMKInputController {
    private var shiftDownOnly = false
    private var shiftDownAt: TimeInterval = 0
    private var hasMarkedText = false
    private var lastBundleId: String = ""
    private var lastValidAnchorRect: NSRect?
    private weak var activeClient: (any IMKTextInput)?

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
        CandidateWindowController.shared.onSelectCandidate = { [weak self] digit in
            guard let self = self, let client = self.activeClient else { return }
            if let resp = RustEngine.shared.processKey(keycode: 0, ch: digit, modifiers: 0) {
                self.applyResponse(resp, client: client)
            }
        }
        CandidateWindowController.shared.onPageChange = { [weak self] next in
            guard let self = self, let client = self.activeClient else { return }
            let kc: Int32 = next ? 12 : 11
            if let resp = RustEngine.shared.processKey(keycode: kc, ch: nil, modifiers: 0) {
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
        CandidateWindowController.shared.hide()
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event = event, let client = sender as? (any IMKTextInput) else {
            return false
        }
        activeClient = client
        syncClientApp(client)

        // Pure Left/Right Shift tap (< 350ms) toggles Chinese / English
        if event.type == .flagsChanged {
            let mods = event.modifierFlags.intersection([.shift, .control, .option, .command])
            let isShiftKey = (event.keyCode == 56 || event.keyCode == 60)
            if isShiftKey {
                if mods == [.shift] {
                    shiftDownOnly = true
                    shiftDownAt = Date().timeIntervalSinceReferenceDate
                } else if mods.isEmpty && shiftDownOnly {
                    let held = Date().timeIntervalSinceReferenceDate - shiftDownAt
                    shiftDownOnly = false
                    if held < 0.35, let resp = RustEngine.shared.shiftTap() {
                        applyResponse(resp, client: client)
                        ModeToastController.shared.show(ascii: resp.state.ascii_mode, anchorRect: caretRect(for: client))
                    }
                } else {
                    shiftDownOnly = false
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

        // Zero-JSON fast path when idle in ASCII mode (Terminal, VS Code, English typing).
        if !hasMarkedText && RustEngine.shared.isIdleAscii() {
            return false
        }

        var modMask: Int32 = 0
        if event.modifierFlags.contains(.shift) { modMask |= 1 }
        if event.modifierFlags.contains(.control) { modMask |= 2 }
        if event.modifierFlags.contains(.option) { modMask |= 4 }
        if event.modifierFlags.contains(.command) { modMask |= 8 }

        let (kc, ch) = mapKeyEvent(event)
        guard let resp = RustEngine.shared.processKey(keycode: kc, ch: ch, modifiers: modMask) else {
            return false
        }
        applyResponse(resp, client: client)
        return resp.handled
    }

    private func mapKeyEvent(_ event: NSEvent) -> (Int32, String?) {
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

        if st.page_candidates.isEmpty && !showPreedit {
            CandidateWindowController.shared.hide()
        } else {
            CandidateWindowController.shared.update(state: st, anchorRect: caretRect(for: client))
        }
    }

    // Native macOS menu bar extra options
    override func menu() -> NSMenu! {
        let menu = NSMenu(title: "JyutIME")
        let state = RustEngine.shared.getState()?.state

        let modeTitle = (state?.ascii_mode == true) ? "切換至粵語 (Shift)" : "切換至英文 (Shift)"
        menu.addItem(withTitle: modeTitle, action: #selector(toggleAscii), keyEquivalent: "")
        menu.addItem(NSMenuItem.separator())

        let emojiItem = NSMenuItem(title: "粵語 Emoji 建議", action: #selector(toggleEmoji), keyEquivalent: "")
        emojiItem.state = (state?.emoji_enabled ?? true) ? .on : .off
        menu.addItem(emojiItem)

        let predItem = NSMenuItem(title: "粵英聯想詞", action: #selector(togglePrediction), keyEquivalent: "")
        predItem.state = (state?.prediction_enabled ?? true) ? .on : .off
        menu.addItem(predItem)

        let hkItem = NSMenuItem(title: "香港繁體字形", action: #selector(toggleHkVariants), keyEquivalent: "")
        hkItem.state = (state?.hk_variants_enabled ?? true) ? .on : .off
        menu.addItem(hkItem)

        menu.addItem(NSMenuItem.separator())
        menu.addItem(withTitle: "立即同步", action: #selector(syncUserDb), keyEquivalent: "")
        menu.addItem(withTitle: "設定…", action: #selector(openSettings), keyEquivalent: ",")
        return menu
    }

    @objc private func openSettings() {
        SettingsWindowController.shared.show()
    }

    @objc private func toggleAscii() {
        if let resp = RustEngine.shared.toggleOption("ascii_mode") {
            hasMarkedText = false
            CandidateWindowController.shared.hide()
            if let client = activeClient {
                ModeToastController.shared.show(ascii: resp.state.ascii_mode, anchorRect: caretRect(for: client))
            }
        }
    }

    @objc private func toggleEmoji() {
        _ = RustEngine.shared.toggleOption("emoji")
    }

    @objc private func togglePrediction() {
        _ = RustEngine.shared.toggleOption("prediction")
    }

    @objc private func toggleHkVariants() {
        _ = RustEngine.shared.toggleOption("hk_variants")
    }

    @objc private func syncUserDb() {
        DispatchQueue.global(qos: .userInitiated).async {
            let summary = RustEngine.shared.syncAll()
            DispatchQueue.main.async {
                let alert = NSAlert()
                alert.messageText = summary.ok ? "同步完成" : "同步失敗"
                alert.informativeText = summary.message
                alert.runModal()
            }
        }
    }
}
