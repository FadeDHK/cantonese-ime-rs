import AppKit

/// Native macOS frosted-glass horizontal candidate panel (`NSVisualEffectView` `.popover`)
/// backed by a fixed 8-slot view pool (zero view creation / AutoLayout churn per keystroke).
final class CandidateWindowController {
    static let shared = CandidateWindowController()
    private static let maxSlots = 8

    private let panel: NSPanel
    private let effectView: NSVisualEffectView
    private let outerStack: NSStackView
    private let preeditRow: NSView
    private let preeditLabel: NSTextField
    private let divider: NSView
    private let stackView: NSStackView
    private let prevArrow: NSTextField
    private let nextArrow: NSTextField
    private var pillPool: [ClickablePillView] = []
    var onSelectCandidate: ((String) -> Void)?

    private let preeditFont = NSFont(name: "PingFangHK-Medium", size: 13) ?? NSFont.systemFont(ofSize: 13, weight: .medium)
    private let mainFont = NSFont(name: "PingFangHK-Regular", size: 16) ?? NSFont.systemFont(ofSize: 16)
    private let labelFont = NSFont(name: "PingFangHK-Regular", size: 12) ?? NSFont.systemFont(ofSize: 12)
    private let commentFont = NSFont(name: "PingFangHK-Regular", size: 12) ?? NSFont.systemFont(ofSize: 12)

    private init() {
        panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 200, height: 36),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        panel.level = .popUpMenu
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.hidesOnDeactivate = false

        effectView = NSVisualEffectView(frame: .zero)
        effectView.material = .popover
        effectView.blendingMode = .behindWindow
        effectView.state = .active
        effectView.wantsLayer = true
        effectView.layer?.cornerRadius = 10
        effectView.layer?.masksToBounds = true
        effectView.layer?.borderWidth = 0.5
        effectView.layer?.borderColor = NSColor.separatorColor.cgColor

        preeditRow = NSView()
        preeditRow.translatesAutoresizingMaskIntoConstraints = false
        preeditLabel = NSTextField(labelWithString: "")
        preeditLabel.font = preeditFont
        preeditLabel.textColor = .labelColor
        preeditLabel.translatesAutoresizingMaskIntoConstraints = false
        preeditRow.addSubview(preeditLabel)
        NSLayoutConstraint.activate([
            preeditLabel.leadingAnchor.constraint(equalTo: preeditRow.leadingAnchor, constant: 12),
            preeditLabel.trailingAnchor.constraint(lessThanOrEqualTo: preeditRow.trailingAnchor, constant: -12),
            preeditLabel.topAnchor.constraint(equalTo: preeditRow.topAnchor, constant: 5),
            preeditLabel.bottomAnchor.constraint(equalTo: preeditRow.bottomAnchor, constant: -3),
        ])

        divider = NSView()
        divider.wantsLayer = true
        divider.layer?.backgroundColor = NSColor.separatorColor.withAlphaComponent(0.6).cgColor
        divider.translatesAutoresizingMaskIntoConstraints = false
        divider.heightAnchor.constraint(equalToConstant: 0.5).isActive = true

        stackView = NSStackView()
        stackView.orientation = .horizontal
        stackView.alignment = .centerY
        stackView.spacing = 4
        stackView.edgeInsets = NSEdgeInsets(top: 5, left: 8, bottom: 5, right: 8)
        stackView.translatesAutoresizingMaskIntoConstraints = false

        prevArrow = NSTextField(labelWithString: "‹")
        prevArrow.font = labelFont
        prevArrow.textColor = .tertiaryLabelColor
        prevArrow.alignment = .center
        prevArrow.isHidden = true

        nextArrow = NSTextField(labelWithString: "›")
        nextArrow.font = labelFont
        nextArrow.textColor = .tertiaryLabelColor
        nextArrow.alignment = .center
        nextArrow.isHidden = true

        stackView.addArrangedSubview(prevArrow)
        for _ in 0..<Self.maxSlots {
            let pill = ClickablePillView()
            pill.isHidden = true
            pillPool.append(pill)
            stackView.addArrangedSubview(pill)
        }
        stackView.addArrangedSubview(nextArrow)

        outerStack = NSStackView(views: [preeditRow, divider, stackView])
        outerStack.orientation = .vertical
        outerStack.alignment = .leading
        outerStack.spacing = 0
        outerStack.translatesAutoresizingMaskIntoConstraints = false

        effectView.addSubview(outerStack)
        NSLayoutConstraint.activate([
            outerStack.leadingAnchor.constraint(equalTo: effectView.leadingAnchor),
            outerStack.trailingAnchor.constraint(equalTo: effectView.trailingAnchor),
            outerStack.topAnchor.constraint(equalTo: effectView.topAnchor),
            outerStack.bottomAnchor.constraint(equalTo: effectView.bottomAnchor),
            divider.widthAnchor.constraint(equalTo: outerStack.widthAnchor),
        ])

        panel.contentView = effectView

        for pill in pillPool {
            pill.onClick = { [weak self] key in
                self?.onSelectCandidate?(key)
            }
        }
    }

    func hide() {
        panel.orderOut(nil)
    }

    func update(state: CompositionState, anchorRect: NSRect) {
        let count = state.page_candidates.count
        let showPreedit = !state.preedit.isEmpty && !state.is_prediction
        if count == 0 && !showPreedit {
            hide()
            return
        }

        // Update border tint for current system appearance
        effectView.layer?.borderColor = NSColor.separatorColor.cgColor
        divider.layer?.backgroundColor = NSColor.separatorColor.withAlphaComponent(0.6).cgColor

        if showPreedit {
            let attr = NSMutableAttributedString()
            let full = state.preedit as NSString
            let cur = max(0, min(state.cursor_pos, full.length))
            let before = full.substring(to: cur)
            let after = full.substring(from: cur)
            attr.append(NSAttributedString(string: before, attributes: [
                .font: preeditFont,
                .foregroundColor: NSColor.labelColor,
            ]))
            if cur < full.length {
                attr.append(NSAttributedString(string: "│", attributes: [
                    .font: preeditFont,
                    .foregroundColor: NSColor.controlAccentColor,
                ]))
                attr.append(NSAttributedString(string: after, attributes: [
                    .font: preeditFont,
                    .foregroundColor: NSColor.secondaryLabelColor,
                ]))
            }
            preeditLabel.attributedStringValue = attr
            preeditRow.isHidden = false
        } else {
            preeditRow.isHidden = true
        }

        divider.isHidden = !(showPreedit && count > 0)
        stackView.isHidden = (count == 0)

        prevArrow.isHidden = !state.has_prev_page
        nextArrow.isHidden = !state.has_next_page

        for idx in 0..<Self.maxSlots {
            let pill = pillPool[idx]
            if idx < count {
                let item = state.page_candidates[idx]
                let isHilited = (idx == state.highlighted_index)
                pill.configure(
                    item: item,
                    highlighted: isHilited,
                    labelFont: labelFont,
                    mainFont: mainFont,
                    commentFont: commentFont
                )
                pill.isHidden = false
            } else {
                pill.isHidden = true
            }
        }

        effectView.layoutSubtreeIfNeeded()
        let size = effectView.fittingSize
        let origin = clampedOrigin(anchor: anchorRect, size: size)
        panel.setFrame(NSRect(origin: origin, size: size), display: true)
        panel.orderFront(nil)
    }

    private func clampedOrigin(anchor: NSRect, size: NSSize) -> NSPoint {
        let screen = NSScreen.screens.first(where: { $0.frame.contains(anchor.origin) })
            ?? NSScreen.main
        let vf = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        var x = anchor.origin.x
        var y = anchor.origin.y - size.height - 4
        if y < vf.minY + 4 {
            y = anchor.maxY + 4
        }
        if x + size.width > vf.maxX - 4 {
            x = vf.maxX - size.width - 4
        }
        if x < vf.minX + 4 {
            x = vf.minX + 4
        }
        return NSPoint(x: x, y: y)
    }
}

private final class ClickablePillView: NSView {
    var labelKey: String = ""
    var onClick: ((String) -> Void)?
    private let textField: NSTextField

    override init(frame frameRect: NSRect) {
        textField = NSTextField(labelWithString: "")
        textField.translatesAutoresizingMaskIntoConstraints = false
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 6
        addSubview(textField)
        NSLayoutConstraint.activate([
            textField.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 6),
            textField.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6),
            textField.topAnchor.constraint(equalTo: topAnchor, constant: 2),
            textField.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -2),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func configure(
        item: CandidateItem,
        highlighted: Bool,
        labelFont: NSFont,
        mainFont: NSFont,
        commentFont: NSFont
    ) {
        labelKey = item.label
        layer?.backgroundColor = highlighted
            ? NSColor.controlAccentColor.cgColor
            : NSColor.clear.cgColor

        let attr = NSMutableAttributedString()
        let labelColor: NSColor = highlighted
            ? NSColor.white.withAlphaComponent(0.85)
            : .secondaryLabelColor
        let textColor: NSColor = highlighted ? .white : .labelColor
        let commentColor: NSColor = highlighted
            ? NSColor.white.withAlphaComponent(0.85)
            : .tertiaryLabelColor

        attr.append(NSAttributedString(string: "\(item.label) ", attributes: [
            .font: labelFont,
            .foregroundColor: labelColor,
        ]))
        attr.append(NSAttributedString(string: item.text, attributes: [
            .font: mainFont,
            .foregroundColor: textColor,
        ]))
        if !item.comment.isEmpty {
            attr.append(NSAttributedString(string: " \(item.comment)", attributes: [
                .font: commentFont,
                .foregroundColor: commentColor,
            ]))
        }
        textField.attributedStringValue = attr
    }

    override func mouseDown(with event: NSEvent) {
        onClick?(labelKey)
    }
}

/// Compact frosted-glass toast (`粵` / `英`) shown briefly on Shift mode toggle.
final class ModeToastController {
    static let shared = ModeToastController()

    private let panel: NSPanel
    private let effectView: NSVisualEffectView
    private let label: NSTextField
    private var dismissWorkItem: DispatchWorkItem?

    private init() {
        let size = NSSize(width: 40, height: 32)
        panel = NSPanel(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        panel.level = .popUpMenu
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.hidesOnDeactivate = false

        effectView = NSVisualEffectView(frame: NSRect(origin: .zero, size: size))
        effectView.material = .popover
        effectView.blendingMode = .behindWindow
        effectView.state = .active
        effectView.wantsLayer = true
        effectView.layer?.cornerRadius = 8
        effectView.layer?.masksToBounds = true
        effectView.layer?.borderWidth = 0.5
        effectView.layer?.borderColor = NSColor.separatorColor.cgColor

        label = NSTextField(labelWithString: "粵")
        label.font = NSFont(name: "PingFangHK-Semibold", size: 15) ?? NSFont.boldSystemFont(ofSize: 15)
        label.textColor = .labelColor
        label.alignment = .center
        label.translatesAutoresizingMaskIntoConstraints = false

        effectView.addSubview(label)
        NSLayoutConstraint.activate([
            label.centerXAnchor.constraint(equalTo: effectView.centerXAnchor),
            label.centerYAnchor.constraint(equalTo: effectView.centerYAnchor),
        ])
        panel.contentView = effectView
    }

    func show(ascii: Bool, anchorRect: NSRect) {
        dismissWorkItem?.cancel()
        label.stringValue = ascii ? "英" : "粵"
        effectView.layer?.borderColor = NSColor.separatorColor.cgColor

        let size = NSSize(width: 40, height: 32)
        let screen = NSScreen.screens.first(where: { $0.frame.contains(anchorRect.origin) })
            ?? NSScreen.main
        let vf = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        var x = anchorRect.origin.x
        var y = anchorRect.maxY + 6
        if y + size.height > vf.maxY - 4 {
            y = anchorRect.origin.y - size.height - 6
        }
        x = max(vf.minX + 4, min(x, vf.maxX - size.width - 4))
        panel.setFrame(NSRect(origin: NSPoint(x: x, y: y), size: size), display: true)
        panel.alphaValue = 1.0
        panel.orderFront(nil)

        let work = DispatchWorkItem { [weak self] in
            guard let self = self else { return }
            NSAnimationContext.runAnimationGroup({ ctx in
                ctx.duration = 0.22
                self.panel.animator().alphaValue = 0.0
            }, completionHandler: { [weak self] in
                self?.panel.orderOut(nil)
            })
        }
        dismissWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.55, execute: work)
    }
}
