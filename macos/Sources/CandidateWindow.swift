import AppKit

/// Native macOS candidate panel featuring real **Liquid Glass** (`NSGlassEffectView`) on macOS 26/27+
/// with automatic `NSVisualEffectView` (`.popover`) fallback on macOS 13–25.
/// Supports horizontal & vertical layouts, dynamic font sizing, hover highlight,
/// clickable pager buttons, page counter (`1/N`), and trackpad/mouse wheel paging.
final class CandidateWindowController {
    static let shared = CandidateWindowController()
    private static let maxSlots = 8

    private let panel: NSPanel
    private let rootView: NSView
    private let scrollContainer: ScrollableContainerView
    private let outerStack: NSStackView
    private let preeditRow: NSView
    private let preeditLabel: NSTextField
    private let divider: NSView
    private let contentStack: NSStackView
    private let candidatesStack: NSStackView
    private let pagerBar: NSStackView
    private let prevButton: ClickablePagerButton
    private let pageLabel: NSTextField
    private let nextButton: ClickablePagerButton
    private var pillPool: [ClickablePillView] = []
    private var legacyEffectView: NSVisualEffectView?

    var onSelectCandidate: ((String) -> Void)?
    var onPageChange: ((Bool) -> Void)?

    private var cachedFontSize: CGFloat = 16
    private var preeditFont: NSFont
    private var mainFont: NSFont
    private var labelFont: NSFont
    private var commentFont: NSFont

    private init() {
        preeditFont = NSFont(name: "PingFangHK-Medium", size: 13) ?? NSFont.systemFont(ofSize: 13, weight: .medium)
        mainFont = NSFont(name: "PingFangHK-Regular", size: 16) ?? NSFont.systemFont(ofSize: 16)
        labelFont = NSFont(name: "PingFangHK-Regular", size: 12) ?? NSFont.systemFont(ofSize: 12)
        commentFont = NSFont(name: "PingFangHK-Regular", size: 12) ?? NSFont.systemFont(ofSize: 12)

        panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 220, height: 42),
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

        preeditRow = NSView()
        preeditRow.translatesAutoresizingMaskIntoConstraints = false
        preeditLabel = NSTextField(labelWithString: "")
        preeditLabel.font = preeditFont
        preeditLabel.textColor = .labelColor
        preeditLabel.translatesAutoresizingMaskIntoConstraints = false
        preeditRow.addSubview(preeditLabel)
        NSLayoutConstraint.activate([
            preeditLabel.leadingAnchor.constraint(equalTo: preeditRow.leadingAnchor, constant: 14),
            preeditLabel.trailingAnchor.constraint(lessThanOrEqualTo: preeditRow.trailingAnchor, constant: -14),
            preeditLabel.topAnchor.constraint(equalTo: preeditRow.topAnchor, constant: 7),
            preeditLabel.bottomAnchor.constraint(equalTo: preeditRow.bottomAnchor, constant: -4),
        ])

        divider = NSView()
        divider.wantsLayer = true
        divider.layer?.backgroundColor = NSColor.separatorColor.withAlphaComponent(0.35).cgColor
        divider.translatesAutoresizingMaskIntoConstraints = false
        divider.heightAnchor.constraint(equalToConstant: 0.5).isActive = true

        candidatesStack = NSStackView()
        candidatesStack.orientation = .horizontal
        candidatesStack.alignment = .centerY
        candidatesStack.spacing = 4
        candidatesStack.translatesAutoresizingMaskIntoConstraints = false

        for _ in 0..<Self.maxSlots {
            let pill = ClickablePillView()
            pill.isHidden = true
            pillPool.append(pill)
            candidatesStack.addArrangedSubview(pill)
        }

        prevButton = ClickablePagerButton(symbol: "‹", font: labelFont)
        nextButton = ClickablePagerButton(symbol: "›", font: labelFont)
        pageLabel = NSTextField(labelWithString: "")
        pageLabel.font = NSFont.monospacedDigitSystemFont(ofSize: 10, weight: .medium)
        pageLabel.textColor = .tertiaryLabelColor
        pageLabel.alignment = .center

        pagerBar = NSStackView(views: [prevButton, pageLabel, nextButton])
        pagerBar.orientation = .horizontal
        pagerBar.alignment = .centerY
        pagerBar.spacing = 2
        pagerBar.isHidden = true

        contentStack = NSStackView(views: [candidatesStack, pagerBar])
        contentStack.orientation = .horizontal
        contentStack.alignment = .centerY
        contentStack.spacing = 6
        contentStack.edgeInsets = NSEdgeInsets(top: 6, left: 8, bottom: 6, right: 8)
        contentStack.translatesAutoresizingMaskIntoConstraints = false

        outerStack = NSStackView(views: [preeditRow, divider, contentStack])
        outerStack.orientation = .vertical
        outerStack.alignment = .leading
        outerStack.spacing = 0
        outerStack.translatesAutoresizingMaskIntoConstraints = false

        scrollContainer = ScrollableContainerView(frame: .zero)
        scrollContainer.translatesAutoresizingMaskIntoConstraints = false
        scrollContainer.addSubview(outerStack)
        NSLayoutConstraint.activate([
            outerStack.leadingAnchor.constraint(equalTo: scrollContainer.leadingAnchor),
            outerStack.trailingAnchor.constraint(equalTo: scrollContainer.trailingAnchor),
            outerStack.topAnchor.constraint(equalTo: scrollContainer.topAnchor),
            outerStack.bottomAnchor.constraint(equalTo: scrollContainer.bottomAnchor),
            divider.widthAnchor.constraint(equalTo: outerStack.widthAnchor),
        ])

        if #available(macOS 26.0, *) {
            let glass = NSGlassEffectView(frame: .zero)
            glass.style = .regular
            glass.cornerRadius = 15
            glass.tintColor = nil
            if #available(macOS 27.0, *) {
                glass.effectIsInteractive = true
            }
            glass.contentView = scrollContainer
            rootView = glass
        } else {
            let ev = NSVisualEffectView(frame: .zero)
            ev.material = .popover
            ev.blendingMode = .behindWindow
            ev.state = .active
            ev.wantsLayer = true
            ev.layer?.cornerRadius = 12
            ev.layer?.masksToBounds = true
            ev.layer?.borderWidth = 0.5
            ev.layer?.borderColor = NSColor.separatorColor.cgColor
            ev.addSubview(scrollContainer)
            NSLayoutConstraint.activate([
                scrollContainer.leadingAnchor.constraint(equalTo: ev.leadingAnchor),
                scrollContainer.trailingAnchor.constraint(equalTo: ev.trailingAnchor),
                scrollContainer.topAnchor.constraint(equalTo: ev.topAnchor),
                scrollContainer.bottomAnchor.constraint(equalTo: ev.bottomAnchor),
            ])
            legacyEffectView = ev
            rootView = ev
        }

        panel.contentView = rootView

        for pill in pillPool {
            pill.onClick = { [weak self] key in
                self?.onSelectCandidate?(key)
            }
        }
        prevButton.onClick = { [weak self] in
            self?.onPageChange?(false)
        }
        nextButton.onClick = { [weak self] in
            self?.onPageChange?(true)
        }
        scrollContainer.onScrollPage = { [weak self] next in
            self?.onPageChange?(next)
        }
    }

    private func ensureFonts(size: Int) {
        let clamped = CGFloat(max(13, min(24, size)))
        guard clamped != cachedFontSize else { return }
        cachedFontSize = clamped
        let smallSize = max(10, clamped - 4)
        let preSize = max(11, clamped - 3)
        preeditFont = NSFont(name: "PingFangHK-Medium", size: preSize) ?? NSFont.systemFont(ofSize: preSize, weight: .medium)
        mainFont = NSFont(name: "PingFangHK-Regular", size: clamped) ?? NSFont.systemFont(ofSize: clamped)
        labelFont = NSFont(name: "PingFangHK-Regular", size: smallSize) ?? NSFont.systemFont(ofSize: smallSize)
        commentFont = NSFont(name: "PingFangHK-Regular", size: smallSize) ?? NSFont.systemFont(ofSize: smallSize)
        prevButton.updateFont(labelFont)
        nextButton.updateFont(labelFont)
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

        ensureFonts(size: state.font_size)
        let isVertical = (state.candidate_layout == "vertical")

        divider.layer?.backgroundColor = NSColor.separatorColor.withAlphaComponent(0.35).cgColor
        if #available(macOS 26.0, *) {
            if let glass = rootView as? NSGlassEffectView {
                glass.cornerRadius = isVertical ? 16 : 15
            }
        } else {
            legacyEffectView?.layer?.borderColor = NSColor.separatorColor.cgColor
        }

        if isVertical {
            candidatesStack.orientation = .vertical
            candidatesStack.alignment = .leading
            candidatesStack.spacing = 2
            contentStack.orientation = .vertical
            contentStack.alignment = .leading
            contentStack.spacing = 4
            contentStack.edgeInsets = NSEdgeInsets(top: 6, left: 7, bottom: 7, right: 7)
        } else {
            candidatesStack.orientation = .horizontal
            candidatesStack.alignment = .centerY
            candidatesStack.spacing = 4
            contentStack.orientation = .horizontal
            contentStack.alignment = .centerY
            contentStack.spacing = 6
            contentStack.edgeInsets = NSEdgeInsets(top: 6, left: 8, bottom: 6, right: 8)
        }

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
        contentStack.isHidden = (count == 0)

        let totalPages = max(state.total_pages, (state.has_prev_page || state.has_next_page) ? 2 : 1)
        let showPager = (count > 0 && (state.has_prev_page || state.has_next_page || totalPages > 1))
        pagerBar.isHidden = !showPager
        if showPager {
            prevButton.setEnabled(state.has_prev_page)
            nextButton.setEnabled(state.has_next_page)
            pageLabel.stringValue = "\(state.page_no + 1)/\(totalPages)"
        }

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
                    commentFont: commentFont,
                    cornerRadius: isVertical ? 9 : 10
                )
                pill.isHidden = false
            } else {
                pill.isHidden = true
            }
        }

        scrollContainer.layoutSubtreeIfNeeded()
        var size = outerStack.fittingSize
        if isVertical {
            size.width = max(size.width, 168)
        }
        let origin = clampedOrigin(anchor: anchorRect, size: size)
        panel.setFrame(NSRect(origin: origin, size: size), display: true)
        panel.orderFront(nil)
    }

    private func clampedOrigin(anchor: NSRect, size: NSSize) -> NSPoint {
        let screen = NSScreen.screens.first(where: { $0.frame.contains(anchor.origin) })
            ?? NSScreen.main
        let vf = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        var x = anchor.origin.x
        var y = anchor.origin.y - size.height - 5
        if y < vf.minY + 4 {
            y = anchor.maxY + 5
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

private final class ScrollableContainerView: NSView {
    var onScrollPage: ((Bool) -> Void)?
    private var lastScrollTime: TimeInterval = 0

    override func scrollWheel(with event: NSEvent) {
        let delta = abs(event.scrollingDeltaY) >= abs(event.scrollingDeltaX)
            ? event.scrollingDeltaY
            : event.scrollingDeltaX
        guard abs(delta) >= 2.0 else { return }
        let now = Date().timeIntervalSinceReferenceDate
        guard now - lastScrollTime >= 0.12 else { return }
        lastScrollTime = now
        onScrollPage?(delta < 0)
    }
}

private final class ClickablePagerButton: NSView {
    private let label: NSTextField
    private var isEnabled = false
    private var isHovered = false
    private var tracking: NSTrackingArea?
    var onClick: (() -> Void)?

    init(symbol: String, font: NSFont) {
        label = NSTextField(labelWithString: symbol)
        label.font = font
        label.alignment = .center
        label.textColor = .tertiaryLabelColor
        label.translatesAutoresizingMaskIntoConstraints = false
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 6
        addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 5),
            label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -5),
            label.topAnchor.constraint(equalTo: topAnchor, constant: 2),
            label.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -2),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func updateFont(_ font: NSFont) {
        label.font = font
    }

    func setEnabled(_ enabled: Bool) {
        isEnabled = enabled
        updateVisual()
    }

    private func updateVisual() {
        if !isEnabled {
            label.textColor = .quaternaryLabelColor
            layer?.backgroundColor = NSColor.clear.cgColor
        } else if isHovered {
            label.textColor = .labelColor
            layer?.backgroundColor = NSColor.labelColor.withAlphaComponent(0.10).cgColor
        } else {
            label.textColor = .secondaryLabelColor
            layer?.backgroundColor = NSColor.clear.cgColor
        }
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let t = tracking { removeTrackingArea(t) }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) {
        isHovered = true
        updateVisual()
    }

    override func mouseExited(with event: NSEvent) {
        isHovered = false
        updateVisual()
    }

    override func mouseDown(with event: NSEvent) {
        if isEnabled {
            onClick?()
        }
    }
}

private final class ClickablePillView: NSView {
    var labelKey: String = ""
    var onClick: ((String) -> Void)?
    private let textField: NSTextField
    private var isHighlightedState = false
    private var isHovered = false
    private var tracking: NSTrackingArea?

    override init(frame frameRect: NSRect) {
        textField = NSTextField(labelWithString: "")
        textField.translatesAutoresizingMaskIntoConstraints = false
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 10
        addSubview(textField)
        NSLayoutConstraint.activate([
            textField.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            textField.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            textField.topAnchor.constraint(equalTo: topAnchor, constant: 3),
            textField.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -3),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func updateBackground() {
        if isHighlightedState {
            layer?.backgroundColor = NSColor.controlAccentColor.cgColor
        } else if isHovered {
            layer?.backgroundColor = NSColor.labelColor.withAlphaComponent(0.09).cgColor
        } else {
            layer?.backgroundColor = NSColor.clear.cgColor
        }
    }

    func configure(
        item: CandidateItem,
        highlighted: Bool,
        labelFont: NSFont,
        mainFont: NSFont,
        commentFont: NSFont,
        cornerRadius: CGFloat
    ) {
        labelKey = item.label
        layer?.cornerRadius = cornerRadius
        isHighlightedState = highlighted
        updateBackground()

        let attr = NSMutableAttributedString()
        let labelColor: NSColor = highlighted
            ? NSColor.white.withAlphaComponent(0.88)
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

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let t = tracking { removeTrackingArea(t) }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) {
        isHovered = true
        updateBackground()
    }

    override func mouseExited(with event: NSEvent) {
        isHovered = false
        updateBackground()
    }

    override func mouseDown(with event: NSEvent) {
        onClick?(labelKey)
    }
}

/// Compact **Liquid Glass** toast pill (`JY` / `EN`) shown briefly on Shift mode toggle.
final class ModeToastController {
    static let shared = ModeToastController()

    private let panel: NSPanel
    private let label: NSTextField
    private var legacyEffectView: NSVisualEffectView?
    private var dismissWorkItem: DispatchWorkItem?

    private init() {
        let size = NSSize(width: 50, height: 34)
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

        let holder = NSView(frame: NSRect(origin: .zero, size: size))
        label = NSTextField(labelWithString: "JY")
        let baseFont = NSFont.systemFont(ofSize: 13.5, weight: .bold)
        if let desc = baseFont.fontDescriptor.withDesign(.rounded),
           let rounded = NSFont(descriptor: desc, size: 13.5) {
            label.font = rounded
        } else {
            label.font = baseFont
        }
        label.textColor = .labelColor
        label.alignment = .center
        label.translatesAutoresizingMaskIntoConstraints = false

        holder.addSubview(label)
        NSLayoutConstraint.activate([
            label.centerXAnchor.constraint(equalTo: holder.centerXAnchor),
            label.centerYAnchor.constraint(equalTo: holder.centerYAnchor),
        ])

        if #available(macOS 26.0, *) {
            let glass = NSGlassEffectView(frame: NSRect(origin: .zero, size: size))
            glass.style = .regular
            glass.cornerRadius = 17
            glass.contentView = holder
            panel.contentView = glass
        } else {
            let ev = NSVisualEffectView(frame: NSRect(origin: .zero, size: size))
            ev.material = .popover
            ev.blendingMode = .behindWindow
            ev.state = .active
            ev.wantsLayer = true
            ev.layer?.cornerRadius = 12
            ev.layer?.masksToBounds = true
            ev.layer?.borderWidth = 0.5
            ev.layer?.borderColor = NSColor.separatorColor.cgColor
            ev.addSubview(holder)
            holder.translatesAutoresizingMaskIntoConstraints = false
            NSLayoutConstraint.activate([
                holder.leadingAnchor.constraint(equalTo: ev.leadingAnchor),
                holder.trailingAnchor.constraint(equalTo: ev.trailingAnchor),
                holder.topAnchor.constraint(equalTo: ev.topAnchor),
                holder.bottomAnchor.constraint(equalTo: ev.bottomAnchor),
            ])
            legacyEffectView = ev
            panel.contentView = ev
        }
    }

    func show(ascii: Bool, anchorRect: NSRect) {
        dismissWorkItem?.cancel()
        label.stringValue = ascii ? "EN" : "JY"
        if #unavailable(macOS 26.0) {
            legacyEffectView?.layer?.borderColor = NSColor.separatorColor.cgColor
        }

        let size = NSSize(width: 50, height: 34)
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
                ctx.duration = 0.24
                self.panel.animator().alphaValue = 0.0
            }, completionHandler: { [weak self] in
                self?.panel.orderOut(nil)
            })
        }
        dismissWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.58, execute: work)
    }
}
