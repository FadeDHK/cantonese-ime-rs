import AppKit
import CoreText

private func resolveAppearanceIsDark(for view: NSView?) -> Bool {
    let appearance = view?.effectiveAppearance ?? NSApp?.effectiveAppearance
    let match = appearance?.bestMatch(from: [.darkAqua, .aqua])
    return match == .darkAqua
}

private func withoutImplicitAnimations(_ block: () -> Void) {
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    block()
    CATransaction.commit()
}

private func bestScreen(for rect: NSRect) -> NSScreen? {
    let screens = NSScreen.screens
    if let exact = screens.first(where: { $0.frame.contains(rect.origin) }) {
        return exact
    }
    if let intersecting = screens.first(where: { $0.frame.intersects(rect) }) {
        return intersecting
    }
    let target = NSPoint(x: rect.midX, y: rect.midY)
    return screens.min(by: { a, b in
        squaredDistance(from: target, to: a.frame) < squaredDistance(from: target, to: b.frame)
    }) ?? NSScreen.main ?? screens.first
}

private func squaredDistance(from point: NSPoint, to rect: NSRect) -> CGFloat {
    let cx = max(rect.minX, min(point.x, rect.maxX))
    let cy = max(rect.minY, min(point.y, rect.maxY))
    let dx = point.x - cx
    let dy = point.y - cy
    return dx * dx + dy * dy
}

// MARK: - Candidate Window Controller

/// Native macOS candidate panel featuring real **Liquid Glass** (`NSGlassEffectView`) on macOS 26/27+
/// with automatic `NSVisualEffectView` (`.popover`) fallback on macOS 13–25.
/// Uses `JyutThemeTokens` / `JyutThemePalette` / `JyutDensityMetrics` as the single source of truth.
final class CandidateWindowController {
    static let shared = CandidateWindowController()
    private static let maxSlots = 9

    private let panel: NSPanel
    private let rootView: NSView
    private let scrollContainer: ScrollableSurfaceView
    private let outerStack: NSStackView
    private var outerMinWidthConstraint: NSLayoutConstraint!

    // Header
    private let preeditRow: NSView
    private let accentBar: NSView
    private let preeditLabel: NSTextField
    private let caretBar: NSView
    private let predictionChip: StatusChipView
    private let rightChipsStack: NSStackView
    private let simpChip: StatusChipView
    private let halfPunctChip: StatusChipView
    private let headerDivider: InsetDividerView

    // Dynamic header constraints
    private var accentLeading: NSLayoutConstraint!
    private var preeditLeading: NSLayoutConstraint!
    private var preeditTop: NSLayoutConstraint!
    private var preeditBottom: NSLayoutConstraint!
    private var predChipLeading: NSLayoutConstraint!
    private var rightChipsTrailing: NSLayoutConstraint!
    private var rightChipsLeadingFromPreedit: NSLayoutConstraint!
    private var rightChipsLeadingFromPred: NSLayoutConstraint!
    private var caretLeading: NSLayoutConstraint!

    // Content & Footer
    private let contentStack: NSStackView
    private let candidatesStack: NSStackView
    private let footerDivider: InsetDividerView
    private let pagerBar: NSStackView
    private let prevButton: ClickablePagerButton
    private let pageLabel: NSTextField
    private let nextButton: ClickablePagerButton
    private var footerDividerWidthPin: NSLayoutConstraint!
    private var candidatesVertWidthPin: NSLayoutConstraint!
    private var pillPool: [ClickablePillView] = []
    private var pillVerticalTrailPins: [NSLayoutConstraint] = []
    private var legacyEffectView: NSVisualEffectView?

    /// Invoked with the 0-based page index of the clicked candidate.
    var onSelectCandidate: ((Int) -> Void)?
    /// Invoked with `true` for next page, `false` for previous page.
    var onPageChange: ((Bool) -> Void)?
    /// Invoked when the user clicks outside the visible candidate/prediction panel.
    var onClickOutside: (() -> Void)?

    private var clickOutsideMonitor: Any?

    private var cachedFontSize: CGFloat = 16
    private var preeditFont: NSFont
    private var mainFont: NSFont
    private var labelFont: NSFont
    private var commentFont: NSFont
    private var chipFont: NSFont

    private var currentThemePreset: JyutThemePreset = .system
    private var currentDensityPreset: JyutDensityPreset = .comfortable
    private var currentMetrics: JyutDensityMetrics = JyutThemeTokens.metrics(for: .comfortable)

    // State diff caches to avoid redundant theme/surface/constraint rebuilds per keystroke
    private var lastState: CompositionState?
    private var lastAnchorRect: NSRect = .zero
    private var lastThemeKey: String = ""
    private var lastDensityKey: String = ""
    private var lastFontSize: Int = -1
    private var lastIsDark: Bool?
    private var lastIsVertical: Bool?
    private var lastShowHeader: Bool?
    private var lastCount: Int = -1

    private init() {
        preeditFont = NSFont(name: "PingFangHK-Semibold", size: 14.5) ?? NSFont.systemFont(ofSize: 14.5, weight: .semibold)
        mainFont = NSFont(name: "PingFangHK-Regular", size: 16) ?? NSFont.systemFont(ofSize: 16)
        labelFont = NSFont.monospacedDigitSystemFont(ofSize: 12.5, weight: .semibold)
        commentFont = NSFont(name: "PingFangHK-Regular", size: 12.5) ?? NSFont.systemFont(ofSize: 12.5)
        chipFont = NSFont(name: "PingFangHK-Semibold", size: 10.0) ?? NSFont.systemFont(ofSize: 10.0, weight: .semibold)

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

        // --- Preedit / Prediction header bar ---
        preeditRow = NSView()
        preeditRow.translatesAutoresizingMaskIntoConstraints = false

        accentBar = NSView()
        accentBar.wantsLayer = true
        accentBar.layer?.cornerRadius = 1.5
        accentBar.translatesAutoresizingMaskIntoConstraints = false

        preeditLabel = NSTextField(labelWithString: "")
        preeditLabel.font = preeditFont
        preeditLabel.lineBreakMode = .byClipping
        preeditLabel.translatesAutoresizingMaskIntoConstraints = false
        preeditLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

        caretBar = NSView()
        caretBar.wantsLayer = true
        caretBar.layer?.cornerRadius = 0.75
        caretBar.isHidden = true
        caretBar.translatesAutoresizingMaskIntoConstraints = false

        predictionChip = StatusChipView(text: "聯想", font: chipFont)
        predictionChip.isHidden = true
        predictionChip.translatesAutoresizingMaskIntoConstraints = false

        simpChip = StatusChipView(text: "簡", font: chipFont)
        simpChip.isHidden = true
        halfPunctChip = StatusChipView(text: "半", font: chipFont)
        halfPunctChip.isHidden = true

        rightChipsStack = NSStackView(views: [simpChip, halfPunctChip])
        rightChipsStack.orientation = .horizontal
        rightChipsStack.alignment = .centerY
        rightChipsStack.spacing = 4
        rightChipsStack.translatesAutoresizingMaskIntoConstraints = false
        rightChipsStack.setContentHuggingPriority(.required, for: .horizontal)
        rightChipsStack.setContentCompressionResistancePriority(.required, for: .horizontal)

        preeditRow.addSubview(accentBar)
        preeditRow.addSubview(preeditLabel)
        preeditRow.addSubview(caretBar)
        preeditRow.addSubview(predictionChip)
        preeditRow.addSubview(rightChipsStack)

        accentLeading = accentBar.leadingAnchor.constraint(equalTo: preeditRow.leadingAnchor, constant: 12)
        preeditLeading = preeditLabel.leadingAnchor.constraint(equalTo: preeditRow.leadingAnchor, constant: 12)
        accentBar.isHidden = true
        preeditTop = preeditLabel.topAnchor.constraint(equalTo: preeditRow.topAnchor, constant: 8)
        preeditBottom = preeditLabel.bottomAnchor.constraint(equalTo: preeditRow.bottomAnchor, constant: -6)
        predChipLeading = predictionChip.leadingAnchor.constraint(equalTo: preeditRow.leadingAnchor, constant: 12)
        rightChipsTrailing = rightChipsStack.trailingAnchor.constraint(equalTo: preeditRow.trailingAnchor, constant: -12)
        rightChipsLeadingFromPreedit = rightChipsStack.leadingAnchor.constraint(greaterThanOrEqualTo: preeditLabel.trailingAnchor, constant: 12)
        rightChipsLeadingFromPred = rightChipsStack.leadingAnchor.constraint(greaterThanOrEqualTo: predictionChip.trailingAnchor, constant: 12)
        caretLeading = caretBar.leadingAnchor.constraint(equalTo: preeditLabel.leadingAnchor, constant: 0)

        NSLayoutConstraint.activate([
            accentLeading,
            accentBar.widthAnchor.constraint(equalToConstant: 3),
            accentBar.heightAnchor.constraint(equalToConstant: 12),
            accentBar.centerYAnchor.constraint(equalTo: preeditLabel.centerYAnchor),

            preeditLeading,
            preeditTop,
            preeditBottom,

            caretLeading,
            caretBar.widthAnchor.constraint(equalToConstant: 1.5),
            caretBar.heightAnchor.constraint(equalTo: preeditLabel.heightAnchor, constant: -2),
            caretBar.centerYAnchor.constraint(equalTo: preeditLabel.centerYAnchor),

            predChipLeading,
            predictionChip.centerYAnchor.constraint(equalTo: preeditRow.centerYAnchor),

            rightChipsTrailing,
            rightChipsStack.centerYAnchor.constraint(equalTo: preeditRow.centerYAnchor),
            preeditRow.heightAnchor.constraint(greaterThanOrEqualToConstant: 24),
        ])

        headerDivider = InsetDividerView()
        headerDivider.translatesAutoresizingMaskIntoConstraints = false

        // --- Candidates + Pager ---
        candidatesStack = NSStackView()
        candidatesStack.orientation = .horizontal
        candidatesStack.alignment = .centerY
        candidatesStack.spacing = 5
        candidatesStack.translatesAutoresizingMaskIntoConstraints = false

        for idx in 0..<Self.maxSlots {
            let pill = ClickablePillView(slotIndex: idx)
            pill.isHidden = true
            pill.translatesAutoresizingMaskIntoConstraints = false
            pillPool.append(pill)
            candidatesStack.addArrangedSubview(pill)
            let trailPin = pill.trailingAnchor.constraint(equalTo: candidatesStack.trailingAnchor)
            trailPin.isActive = false
            pillVerticalTrailPins.append(trailPin)
        }

        footerDivider = InsetDividerView()
        footerDivider.isHidden = true
        footerDivider.translatesAutoresizingMaskIntoConstraints = false

        prevButton = ClickablePagerButton(symbol: "‹", font: labelFont)
        nextButton = ClickablePagerButton(symbol: "›", font: labelFont)
        pageLabel = NSTextField(labelWithString: "")
        pageLabel.font = NSFont.monospacedDigitSystemFont(ofSize: 10.5, weight: .medium)
        pageLabel.alignment = .center
        pageLabel.setContentHuggingPriority(.required, for: .horizontal)

        pagerBar = NSStackView(views: [prevButton, pageLabel, nextButton])
        pagerBar.orientation = .horizontal
        pagerBar.alignment = .centerY
        pagerBar.spacing = 2
        pagerBar.isHidden = true
        pagerBar.translatesAutoresizingMaskIntoConstraints = false

        contentStack = NSStackView(views: [candidatesStack, footerDivider, pagerBar])
        contentStack.orientation = .horizontal
        contentStack.alignment = .centerY
        contentStack.spacing = 5
        contentStack.edgeInsets = NSEdgeInsets(top: 6, left: 12, bottom: 9, right: 12)
        contentStack.translatesAutoresizingMaskIntoConstraints = false

        outerStack = NSStackView(views: [preeditRow, headerDivider, contentStack])
        outerStack.orientation = .vertical
        outerStack.alignment = .leading
        outerStack.spacing = 0
        outerStack.translatesAutoresizingMaskIntoConstraints = false
        outerMinWidthConstraint = outerStack.widthAnchor.constraint(greaterThanOrEqualToConstant: 120)

        scrollContainer = ScrollableSurfaceView(frame: .zero)
        scrollContainer.translatesAutoresizingMaskIntoConstraints = false
        scrollContainer.addSubview(outerStack)

        NSLayoutConstraint.activate([
            outerStack.leadingAnchor.constraint(equalTo: scrollContainer.leadingAnchor),
            outerStack.trailingAnchor.constraint(equalTo: scrollContainer.trailingAnchor),
            outerStack.topAnchor.constraint(equalTo: scrollContainer.topAnchor),
            outerStack.bottomAnchor.constraint(equalTo: scrollContainer.bottomAnchor),
            outerMinWidthConstraint,

            preeditRow.widthAnchor.constraint(equalTo: outerStack.widthAnchor),
            headerDivider.widthAnchor.constraint(equalTo: outerStack.widthAnchor),
            contentStack.widthAnchor.constraint(equalTo: outerStack.widthAnchor),
        ])
        footerDividerWidthPin = footerDivider.widthAnchor.constraint(equalTo: candidatesStack.widthAnchor)
        candidatesVertWidthPin = candidatesStack.widthAnchor.constraint(equalTo: outerStack.widthAnchor, constant: -24)
        candidatesVertWidthPin.priority = NSLayoutConstraint.Priority(999)

        if #available(macOS 26.0, *) {
            let glass = NSGlassEffectView(frame: .zero)
            glass.style = .regular
            glass.cornerRadius = currentMetrics.popupRadiusGlass
            glass.tintColor = nil
            if #available(macOS 27.0, *) {
                // Disable native lensing hover distortion so ClickablePillView owns hover cleanly
                glass.effectIsInteractive = false
            }
            glass.contentView = scrollContainer
            rootView = glass
        } else {
            let ev = NSVisualEffectView(frame: .zero)
            ev.material = .popover
            ev.blendingMode = .behindWindow
            ev.state = .active
            ev.wantsLayer = true
            ev.layer?.cornerRadius = currentMetrics.popupRadiusLegacy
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
            pill.onClick = { [weak self] idx in
                self?.onSelectCandidate?(idx)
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
        scrollContainer.onAppearanceChanged = { [weak self] in
            guard let self = self, self.panel.isVisible, let state = self.lastState else { return }
            self.lastIsDark = nil
            self.update(state: state, anchorRect: self.lastAnchorRect)
        }
    }

    deinit {
        removeClickOutsideMonitor()
    }

    private func installClickOutsideMonitor() {
        guard clickOutsideMonitor == nil else { return }
        clickOutsideMonitor = NSEvent.addGlobalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown]
        ) { [weak self] _ in
            guard let self = self, self.panel.isVisible else { return }
            if !self.panel.frame.contains(NSEvent.mouseLocation) {
                self.onClickOutside?()
            }
        }
    }

    private func removeClickOutsideMonitor() {
        if let monitor = clickOutsideMonitor {
            NSEvent.removeMonitor(monitor)
            clickOutsideMonitor = nil
        }
    }

    private func ensureFonts(size: Int) {
        let clamped = CGFloat(max(13, min(24, size)))
        guard clamped != cachedFontSize else { return }
        cachedFontSize = clamped
        let smallSize = max(10.0, clamped - 3.5)
        let preSize = max(11.5, clamped - 1.5)
        preeditFont = NSFont(name: "PingFangHK-Semibold", size: preSize) ?? NSFont.systemFont(ofSize: preSize, weight: .semibold)
        mainFont = NSFont(name: "PingFangHK-Regular", size: clamped) ?? NSFont.systemFont(ofSize: clamped)
        labelFont = NSFont.monospacedDigitSystemFont(ofSize: smallSize, weight: .semibold)
        commentFont = NSFont(name: "PingFangHK-Regular", size: smallSize) ?? NSFont.systemFont(ofSize: smallSize)
        prevButton.updateFont(labelFont)
        nextButton.updateFont(labelFont)
        pageLabel.font = NSFont.monospacedDigitSystemFont(ofSize: max(10.0, smallSize - 1.5), weight: .medium)
    }

    func hide() {
        removeClickOutsideMonitor()
        panel.orderOut(nil)
    }

    /// Re-renders an already-visible candidate panel when config (theme/density/hint/font) changes externally.
    func refresh(state: CompositionState) {
        guard panel.isVisible else { return }
        lastThemeKey = ""
        lastDensityKey = ""
        lastFontSize = -1
        lastIsDark = nil
        update(state: state, anchorRect: lastAnchorRect)
    }

    func update(state: CompositionState, anchorRect: NSRect) {
        let count = min(state.page_candidates.count, Self.maxSlots)
        let showPreedit = !state.preedit.isEmpty && !state.is_prediction
        let showPredHeader = state.is_prediction && count > 0
        let showHeader = showPreedit || showPredHeader
        if count == 0 && !showPreedit {
            lastState = state
            hide()
            return
        }

        let isDark = resolveAppearanceIsDark(for: rootView)
        if panel.isVisible && lastState == state && lastIsDark == isDark {
            if anchorRect != lastAnchorRect {
                lastAnchorRect = anchorRect
                let origin = clampedOrigin(anchor: anchorRect, size: panel.frame.size)
                panel.setFrameOrigin(origin)
            }
            return
        }

        let themeKey = state.candidate_theme.lowercased()
        let densityKey = state.candidate_density.lowercased()
        let isVertical = (state.candidate_layout == "vertical")
        let themeOrAppearanceChanged = (themeKey != lastThemeKey || isDark != lastIsDark)
        let densityChanged = (densityKey != lastDensityKey)
        let fontChanged = (state.font_size != lastFontSize)
        let layoutChanged = (
            densityChanged
            || fontChanged
            || isVertical != lastIsVertical
            || showHeader != lastShowHeader
            || count != lastCount
        )

        lastState = state
        lastAnchorRect = anchorRect

        if themeOrAppearanceChanged || densityChanged {
            currentThemePreset = JyutThemePreset.from(name: themeKey)
            currentDensityPreset = JyutDensityPreset.from(name: densityKey)
            currentMetrics = JyutThemeTokens.metrics(for: currentDensityPreset)
            if themeKey != lastThemeKey {
                ModeToastController.shared.applyTheme(themeKey)
            }
        }

        let palette = JyutThemeTokens.resolve(preset: currentThemePreset, isDark: isDark)
        let m = currentMetrics

        if fontChanged {
            ensureFonts(size: state.font_size)
        }
        let fsize = cachedFontSize
        let rowHeight = fsize + m.rowHExtra
        let preAreaHeight = fsize + m.preHExtra

        // Apply surface chrome only when theme, density, or appearance changed
        if themeOrAppearanceChanged || densityChanged {
            withoutImplicitAnimations {
                let cornerRadius: CGFloat
                if #available(macOS 26.0, *) {
                    cornerRadius = m.popupRadiusGlass
                    if let glass = rootView as? NSGlassEffectView {
                        glass.cornerRadius = cornerRadius
                        glass.tintColor = palette.isSystem
                            ? nil
                            : palette.bgTop.withAlphaComponent(palette.glassTintAlpha)
                    }
                    scrollContainer.applySurface(
                        palette: palette,
                        cornerRadius: cornerRadius,
                        isGlassMode: true
                    )
                } else {
                    cornerRadius = m.popupRadiusLegacy
                    legacyEffectView?.layer?.cornerRadius = cornerRadius
                    legacyEffectView?.layer?.borderWidth = 1.0
                    legacyEffectView?.layer?.borderColor = palette.border.cgColor
                    scrollContainer.applySurface(
                        palette: palette,
                        cornerRadius: cornerRadius,
                        isGlassMode: false
                    )
                }

                accentBar.layer?.backgroundColor = palette.accent.cgColor
                accentBar.layer?.cornerRadius = m.accentBarR
                caretBar.layer?.backgroundColor = palette.accent.cgColor
                headerDivider.apply(color: palette.divider, insetX: m.padX)
                footerDivider.apply(color: palette.divider, insetX: 0)
                pageLabel.textColor = palette.muted
            }
            lastThemeKey = themeKey
            lastIsDark = isDark
        }

        // Apply density spacing & orientation only when layout shape changed
        if layoutChanged {
            outerMinWidthConstraint.constant = isVertical ? 180 : 120
            accentLeading.constant = m.padX
            preeditLeading.constant = m.padX
            predChipLeading.constant = m.padX
            rightChipsTrailing.constant = -m.padX
            rightChipsStack.spacing = m.chipGap

            let preTopPad = max(4.0, (preAreaHeight - (fsize + 2.0)) * 0.5)
            preeditTop.constant = showPreedit ? preTopPad : 4.0
            preeditBottom.constant = showPreedit ? max(3.0, preTopPad - 2.0) : 4.0

            for (idx, pin) in pillVerticalTrailPins.enumerated() {
                pin.isActive = isVertical && idx < count
            }
            candidatesVertWidthPin.constant = -2.0 * m.padX
            candidatesVertWidthPin.isActive = isVertical && count > 0

            if isVertical {
                candidatesStack.orientation = .vertical
                candidatesStack.alignment = .leading
                candidatesStack.spacing = m.rowGapV
                contentStack.orientation = .vertical
                contentStack.alignment = .trailing
                contentStack.spacing = 4
                contentStack.edgeInsets = NSEdgeInsets(
                    top: showHeader ? 4 : m.padY,
                    left: m.padX,
                    bottom: m.padY,
                    right: m.padX
                )
                pagerBar.spacing = 4
                prevButton.setMinSize(width: m.navBtnW, height: m.navH, cornerRadius: 4)
                nextButton.setMinSize(width: m.navBtnW, height: m.navH, cornerRadius: 4)
            } else {
                candidatesStack.orientation = .horizontal
                candidatesStack.alignment = .centerY
                candidatesStack.spacing = m.pillGap
                contentStack.orientation = .horizontal
                contentStack.alignment = .centerY
                contentStack.spacing = 4
                contentStack.edgeInsets = NSEdgeInsets(
                    top: showHeader ? 4 : m.padY,
                    left: m.padX,
                    bottom: m.padY,
                    right: m.padX
                )
                pagerBar.spacing = 2
                prevButton.setMinSize(width: m.navArrowW, height: rowHeight, cornerRadius: 5)
                nextButton.setMinSize(width: m.navArrowW, height: rowHeight, cornerRadius: 5)
            }

            candidatesStack.setContentHuggingPriority(isVertical ? .defaultLow : .required, for: .horizontal)

            lastDensityKey = densityKey
            lastFontSize = state.font_size
            lastIsVertical = isVertical
            lastShowHeader = showHeader
            lastCount = count
        }

        // Header content: Preedit + caret bar OR `聯想` prediction chip + right-aligned `簡`/`半` chips
        let hasSimp = state.simplified_chinese
        let hasHalf = !state.full_width_punct
        let hasRightChips = hasSimp || hasHalf

        simpChip.isHidden = !hasSimp
        halfPunctChip.isHidden = !hasHalf
        simpChip.configure(palette: palette, metrics: m)
        halfPunctChip.configure(palette: palette, metrics: m)
        rightChipsStack.isHidden = !hasRightChips

        rightChipsLeadingFromPreedit.isActive = false
        rightChipsLeadingFromPred.isActive = false

        if showHeader {
            preeditRow.isHidden = false
            if showPredHeader {
                accentBar.isHidden = true
                preeditLabel.stringValue = ""
                preeditLabel.isHidden = true
                caretBar.isHidden = true
                predictionChip.isHidden = false
                predictionChip.configure(palette: palette, metrics: m)
                rightChipsLeadingFromPred.constant = hasRightChips ? 12 : 4
                rightChipsLeadingFromPred.isActive = true
            } else {
                predictionChip.isHidden = true
                accentBar.isHidden = true
                preeditLabel.isHidden = false

                // `cursor_pos` from Rust is always in UTF-16 code units; index NSString directly
                // so non-BMP chars (emoji / CJK Ext-B) never shift the caret.
                let nsPreedit = state.preedit as NSString
                let utf16Pos = max(0, min(state.cursor_pos, nsPreedit.length))
                let before = nsPreedit.substring(to: utf16Pos)
                let after = nsPreedit.substring(from: utf16Pos)

                let attr = NSMutableAttributedString()
                if !before.isEmpty {
                    attr.append(NSAttributedString(string: before, attributes: [
                        .font: preeditFont,
                        .foregroundColor: palette.text,
                    ]))
                }
                if !after.isEmpty {
                    attr.append(NSAttributedString(string: after, attributes: [
                        .font: preeditFont,
                        .foregroundColor: palette.muted,
                    ]))
                }
                preeditLabel.attributedStringValue = attr

                // Reuse the already-built attributed string for exact CoreText caret offset
                let ctLine = CTLineCreateWithAttributedString(attr)
                let caretOffset = CTLineGetOffsetForStringIndex(ctLine, utf16Pos, nil)
                // NSTextField label adds 2pt internal horizontal inset on left
                caretLeading.constant = max(0, CGFloat(caretOffset) + 1.5)
                caretBar.isHidden = false

                rightChipsLeadingFromPreedit.constant = hasRightChips ? 12 : 4
                rightChipsLeadingFromPreedit.isActive = true
            }
        } else {
            preeditRow.isHidden = true
            caretBar.isHidden = true
        }

        headerDivider.isHidden = !(showHeader && count > 0)
        contentStack.isHidden = (count == 0)

        // Pagination
        let totalPages = max(state.total_pages, (state.has_prev_page || state.has_next_page) ? 2 : 1)
        let showPager = (count > 0 && (state.has_prev_page || state.has_next_page || totalPages > 1))
        let showFooterDiv = showPager && isVertical
        pagerBar.isHidden = !showPager
        footerDivider.isHidden = !showFooterDiv
        footerDividerWidthPin.isActive = showFooterDiv
        if showPager {
            prevButton.setEnabled(state.has_prev_page, palette: palette)
            nextButton.setEnabled(state.has_next_page, palette: palette)
            pageLabel.stringValue = "\(state.page_no + 1) / \(totalPages)"
        }

        // Candidate pills
        for idx in 0..<Self.maxSlots {
            let pill = pillPool[idx]
            if idx < count {
                let item = state.page_candidates[idx]
                let isHilited = (idx == state.highlighted_index)
                pill.configure(
                    item: item,
                    highlighted: isHilited,
                    isVertical: isVertical,
                    rowHeight: rowHeight,
                    metrics: m,
                    palette: palette,
                    labelFont: labelFont,
                    mainFont: mainFont,
                    commentFont: commentFont
                )
                pill.isHidden = false
            } else {
                pill.isHidden = true
            }
        }

        scrollContainer.layoutSubtreeIfNeeded()
        var size = outerStack.fittingSize
        if isVertical {
            size.width = max(size.width, 180)
        }
        size.width = min(max(size.width, 90), 1200)
        let origin = clampedOrigin(anchor: anchorRect, size: size)
        panel.setFrame(NSRect(origin: origin, size: size), display: true)
        panel.orderFront(nil)
        installClickOutsideMonitor()
    }

    private func clampedOrigin(anchor: NSRect, size: NSSize) -> NSPoint {
        let vf = bestScreen(for: anchor)?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        var x = anchor.origin.x
        var y = anchor.origin.y - size.height - 5
        if y < vf.minY + 4 {
            y = anchor.maxY + 5
        }
        x = max(vf.minX + 4, min(x, vf.maxX - size.width - 4))
        y = max(vf.minY + 4, min(y, vf.maxY - size.height - 4))
        return NSPoint(x: x, y: y)
    }
}

// MARK: - Custom Surface, Divider, Chip, Pager & Pill Views

private final class ScrollableSurfaceView: NSView {
    var onScrollPage: ((Bool) -> Void)?
    var onAppearanceChanged: (() -> Void)?

    private let gradientLayer = CAGradientLayer()
    private let rimLayer = CAShapeLayer()
    private let topHighlightLayer = CALayer()
    private var lastScrollTime: TimeInterval = 0
    private var accumulatedScrollDelta: CGFloat = 0
    private var currentCornerRadius: CGFloat = 14
    private var lastPathBounds: CGRect = .zero
    private var lastPathRadius: CGFloat = -1

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.masksToBounds = true
        gradientLayer.startPoint = CGPoint(x: 0.5, y: 1.0) // top in AppKit coords
        gradientLayer.endPoint = CGPoint(x: 0.5, y: 0.0)   // bottom
        gradientLayer.zPosition = -1
        rimLayer.fillColor = NSColor.clear.cgColor
        rimLayer.lineWidth = 1.0
        rimLayer.zPosition = 10
        topHighlightLayer.zPosition = 10
        layer?.insertSublayer(gradientLayer, at: 0)
        layer?.addSublayer(rimLayer)
        layer?.addSublayer(topHighlightLayer)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
        let b = bounds
        guard b != lastPathBounds || currentCornerRadius != lastPathRadius else { return }
        lastPathBounds = b
        lastPathRadius = currentCornerRadius

        withoutImplicitAnimations {
            gradientLayer.frame = b
            layer?.cornerRadius = currentCornerRadius
            let insetRect = b.insetBy(dx: 0.5, dy: 0.5)
            let rimRadius = max(1.0, currentCornerRadius - 0.5)
            rimLayer.frame = b
            rimLayer.path = CGPath(
                roundedRect: insetRect,
                cornerWidth: rimRadius,
                cornerHeight: rimRadius,
                transform: nil
            )
            let topInset = min(rimRadius, b.width * 0.4)
            topHighlightLayer.frame = CGRect(
                x: topInset,
                y: max(0, b.height - 1.0),
                width: max(0, b.width - topInset * 2.0),
                height: 1.0
            )
        }
    }

    func applySurface(palette: JyutThemePalette, cornerRadius: CGFloat, isGlassMode: Bool) {
        let radiusChanged = (currentCornerRadius != cornerRadius)
        currentCornerRadius = cornerRadius
        let topAlpha = isGlassMode ? palette.glassOverlayTopAlpha : palette.legacyOverlayAlpha
        let botAlpha = isGlassMode ? palette.glassOverlayBotAlpha : palette.legacyOverlayAlpha
        gradientLayer.colors = [
            palette.bgTop.withAlphaComponent(topAlpha).cgColor,
            palette.bgBot.withAlphaComponent(botAlpha).cgColor,
        ]
        rimLayer.strokeColor = palette.rim.cgColor
        topHighlightLayer.backgroundColor = palette.rim.cgColor
        if radiusChanged {
            needsLayout = true
        }
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        onAppearanceChanged?()
    }

    override func scrollWheel(with event: NSEvent) {
        // Ignore inertial trackpad momentum so a single flick doesn't fly through multiple pages
        if !event.momentumPhase.isEmpty {
            return
        }
        if event.phase.contains(.began) || event.phase.contains(.ended) || event.phase.contains(.cancelled) {
            accumulatedScrollDelta = 0
        }

        let delta = abs(event.scrollingDeltaY) >= abs(event.scrollingDeltaX)
            ? event.scrollingDeltaY
            : event.scrollingDeltaX
        let now = CACurrentMediaTime()

        if event.hasPreciseScrollingDeltas {
            accumulatedScrollDelta += delta
            if abs(accumulatedScrollDelta) >= 20.0, now - lastScrollTime >= 0.10 {
                let goNext = accumulatedScrollDelta < 0
                accumulatedScrollDelta = 0
                lastScrollTime = now
                onScrollPage?(goNext)
            }
        } else {
            guard abs(delta) >= 0.5, now - lastScrollTime >= 0.12 else { return }
            lastScrollTime = now
            onScrollPage?(delta < 0)
        }
    }
}

private final class InsetDividerView: NSView {
    private let line = NSView()
    private var leadingPin: NSLayoutConstraint!
    private var trailingPin: NSLayoutConstraint!

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        translatesAutoresizingMaskIntoConstraints = false
        line.wantsLayer = true
        line.translatesAutoresizingMaskIntoConstraints = false
        addSubview(line)
        leadingPin = line.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12)
        trailingPin = line.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12)
        NSLayoutConstraint.activate([
            heightAnchor.constraint(equalToConstant: 1.0),
            leadingPin,
            trailingPin,
            line.centerYAnchor.constraint(equalTo: centerYAnchor),
            line.heightAnchor.constraint(equalToConstant: 0.75),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func apply(color: NSColor, insetX: CGFloat) {
        leadingPin.constant = insetX
        trailingPin.constant = -insetX
        line.layer?.backgroundColor = color.cgColor
    }
}

private final class StatusChipView: NSView {
    private let label: NSTextField
    private var heightPin: NSLayoutConstraint!
    private var leadPin: NSLayoutConstraint!
    private var trailPin: NSLayoutConstraint!

    init(text: String, font: NSFont) {
        label = NSTextField(labelWithString: text)
        label.font = font
        label.alignment = .center
        label.translatesAutoresizingMaskIntoConstraints = false
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 3.0
        layer?.borderWidth = 1.0
        translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)
        heightPin = heightAnchor.constraint(equalToConstant: 16)
        leadPin = label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 6)
        trailPin = label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -6)
        NSLayoutConstraint.activate([
            heightPin,
            leadPin,
            trailPin,
            label.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func configure(palette: JyutThemePalette, metrics: JyutDensityMetrics) {
        if heightPin.constant != metrics.chipH { heightPin.constant = metrics.chipH }
        if leadPin.constant != metrics.chipPX { leadPin.constant = metrics.chipPX }
        if trailPin.constant != -metrics.chipPX { trailPin.constant = -metrics.chipPX }
        withoutImplicitAnimations {
            layer?.backgroundColor = palette.chipBg.cgColor
            layer?.borderColor = palette.chipBorder.cgColor
            label.textColor = palette.chipText
        }
    }
}

private final class ClickablePagerButton: NSView {
    private let label: NSTextField
    private var widthPin: NSLayoutConstraint!
    private var heightPin: NSLayoutConstraint!
    private var isEnabled = false
    private var isHovered = false
    private var tracking: NSTrackingArea?
    private var activePalette: JyutThemePalette?
    var onClick: (() -> Void)?

    init(symbol: String, font: NSFont) {
        label = NSTextField(labelWithString: symbol)
        label.font = font
        label.alignment = .center
        label.translatesAutoresizingMaskIntoConstraints = false
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 5
        translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)
        widthPin = widthAnchor.constraint(equalToConstant: 20)
        heightPin = heightAnchor.constraint(equalToConstant: 24)
        NSLayoutConstraint.activate([
            widthPin,
            heightPin,
            label.centerXAnchor.constraint(equalTo: centerXAnchor),
            label.centerYAnchor.constraint(equalTo: centerYAnchor, constant: -0.5),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func updateFont(_ font: NSFont) {
        label.font = font
    }

    func setMinSize(width: CGFloat, height: CGFloat, cornerRadius: CGFloat) {
        widthPin.constant = width
        heightPin.constant = height
        layer?.cornerRadius = cornerRadius
    }

    func setEnabled(_ enabled: Bool, palette: JyutThemePalette) {
        isEnabled = enabled
        activePalette = palette
        updateVisual()
    }

    private func updateVisual() {
        guard let pal = activePalette else { return }
        withoutImplicitAnimations {
            if !isEnabled {
                label.textColor = pal.muted.withAlphaComponent(0.32)
                layer?.backgroundColor = NSColor.clear.cgColor
                layer?.borderWidth = 0
            } else if isHovered {
                label.textColor = pal.text
                layer?.backgroundColor = pal.hover.cgColor
                layer?.borderWidth = 1.0
                layer?.borderColor = pal.hovBorder.cgColor
            } else {
                label.textColor = pal.muted
                layer?.backgroundColor = NSColor.clear.cgColor
                layer?.borderWidth = 0
            }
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
    let slotIndex: Int
    var onClick: ((Int) -> Void)?

    private let mainField: NSTextField
    private let commentField: NSTextField
    private let leftAccentBar: NSView
    private let topSheenLayer = CALayer()

    private var heightPin: NSLayoutConstraint!
    private var mainLeadingPin: NSLayoutConstraint!
    private var commentLeadingH: NSLayoutConstraint!
    private var commentLeadingV: NSLayoutConstraint!
    private var commentTrailingPin: NSLayoutConstraint!
    private var mainTrailingNoComment: NSLayoutConstraint!
    private var mainTrailingVertNoComment: NSLayoutConstraint!
    private var barWidthPin: NSLayoutConstraint!
    private var barHeightPin: NSLayoutConstraint!

    private var isHighlightedState = false
    private var isVerticalMode = false
    private var isHovered = false
    private var currentCornerRadius: CGFloat = 6
    private var activePalette: JyutThemePalette?
    private var tracking: NSTrackingArea?

    // Cached layout state to avoid tearing down/reactivating constraints unnecessarily
    private var lastLayoutVertical: Bool?
    private var lastLayoutHasComment: Bool?
    private var lastLayoutRowHeight: CGFloat = -1
    private var lastLayoutMetrics: JyutDensityMetrics?

    init(slotIndex: Int) {
        self.slotIndex = slotIndex
        mainField = NSTextField(labelWithString: "")
        mainField.lineBreakMode = .byClipping
        mainField.translatesAutoresizingMaskIntoConstraints = false
        mainField.setContentHuggingPriority(.required, for: .horizontal)
        mainField.setContentCompressionResistancePriority(.required, for: .horizontal)

        commentField = NSTextField(labelWithString: "")
        commentField.lineBreakMode = .byClipping
        commentField.translatesAutoresizingMaskIntoConstraints = false
        commentField.setContentHuggingPriority(.required, for: .horizontal)
        commentField.setContentCompressionResistancePriority(.required, for: .horizontal)

        leftAccentBar = NSView()
        leftAccentBar.wantsLayer = true
        leftAccentBar.layer?.cornerRadius = 1.5
        leftAccentBar.isHidden = true
        leftAccentBar.translatesAutoresizingMaskIntoConstraints = false

        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = currentCornerRadius
        layer?.addSublayer(topSheenLayer)
        topSheenLayer.isHidden = true

        addSubview(leftAccentBar)
        addSubview(mainField)
        addSubview(commentField)

        heightPin = heightAnchor.constraint(equalToConstant: 28)
        mainLeadingPin = mainField.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 9)
        commentLeadingH = commentField.leadingAnchor.constraint(equalTo: mainField.trailingAnchor, constant: 5)
        commentLeadingV = commentField.leadingAnchor.constraint(greaterThanOrEqualTo: mainField.trailingAnchor, constant: 12)
        commentTrailingPin = commentField.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -9)
        mainTrailingNoComment = mainField.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -9)
        mainTrailingVertNoComment = mainField.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -9)
        barWidthPin = leftAccentBar.widthAnchor.constraint(equalToConstant: 3)
        barHeightPin = leftAccentBar.heightAnchor.constraint(equalToConstant: 16)

        NSLayoutConstraint.activate([
            heightPin,
            leftAccentBar.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 2),
            leftAccentBar.centerYAnchor.constraint(equalTo: centerYAnchor),
            barWidthPin,
            barHeightPin,

            mainLeadingPin,
            mainField.centerYAnchor.constraint(equalTo: centerYAnchor),
            commentField.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
        withoutImplicitAnimations {
            let sheenInset = min(currentCornerRadius, bounds.width * 0.45)
            topSheenLayer.frame = CGRect(
                x: sheenInset,
                y: max(0, bounds.height - 1.25),
                width: max(0, bounds.width - sheenInset * 2.0),
                height: 1.0
            )
        }
    }

    private func updateBackground() {
        guard let pal = activePalette else { return }
        withoutImplicitAnimations {
            if isHighlightedState {
                layer?.backgroundColor = (isVerticalMode ? pal.vsel : pal.accent).cgColor
                layer?.borderWidth = 0
                leftAccentBar.isHidden = !isVerticalMode
                leftAccentBar.layer?.backgroundColor = pal.accent.cgColor
                topSheenLayer.isHidden = isVerticalMode
                topSheenLayer.backgroundColor = pal.sheen.cgColor
            } else if isHovered {
                layer?.backgroundColor = pal.hover.cgColor
                layer?.borderWidth = 1.0
                layer?.borderColor = pal.hovBorder.cgColor
                leftAccentBar.isHidden = true
                topSheenLayer.isHidden = true
            } else {
                layer?.backgroundColor = NSColor.clear.cgColor
                layer?.borderWidth = 0
                leftAccentBar.isHidden = true
                topSheenLayer.isHidden = true
            }
        }
    }

    func configure(
        item: CandidateItem,
        highlighted: Bool,
        isVertical: Bool,
        rowHeight: CGFloat,
        metrics: JyutDensityMetrics,
        palette: JyutThemePalette,
        labelFont: NSFont,
        mainFont: NSFont,
        commentFont: NSFont
    ) {
        activePalette = palette
        isHighlightedState = highlighted
        isVerticalMode = isVertical
        currentCornerRadius = metrics.pillRadius

        let hasComment = !item.comment.isEmpty
        if lastLayoutMetrics != metrics || lastLayoutRowHeight != rowHeight || lastLayoutVertical != isVertical {
            heightPin.constant = rowHeight
            mainLeadingPin.constant = isVertical ? (metrics.pillPX + 2.0) : metrics.pillPX
            barWidthPin.constant = metrics.accentBarW
            barHeightPin.constant = rowHeight * metrics.vertBarRatio
            leftAccentBar.layer?.cornerRadius = metrics.accentBarR
            layer?.cornerRadius = metrics.pillRadius
        }

        if lastLayoutVertical != isVertical || lastLayoutHasComment != hasComment || lastLayoutMetrics != metrics {
            commentField.isHidden = !hasComment

            commentLeadingH.isActive = false
            commentLeadingV.isActive = false
            commentTrailingPin.isActive = false
            mainTrailingNoComment.isActive = false
            mainTrailingVertNoComment.isActive = false

            if hasComment {
                if isVertical {
                    commentLeadingV.constant = metrics.cmtGapVMin
                    commentLeadingV.isActive = true
                } else {
                    commentLeadingH.constant = metrics.cmtGapH
                    commentLeadingH.isActive = true
                }
                commentTrailingPin.constant = -metrics.pillPX
                commentTrailingPin.isActive = true
            } else {
                if isVertical {
                    mainTrailingVertNoComment.constant = -metrics.pillPX
                    mainTrailingVertNoComment.isActive = true
                } else {
                    mainTrailingNoComment.constant = -metrics.pillPX
                    mainTrailingNoComment.isActive = true
                }
            }

            lastLayoutVertical = isVertical
            lastLayoutHasComment = hasComment
            lastLayoutRowHeight = rowHeight
            lastLayoutMetrics = metrics
        }

        // Foreground colors matching Windows ui.rs
        let lblColor: NSColor
        let txtColor: NSColor
        let cmtColor: NSColor
        if highlighted {
            if isVertical {
                lblColor = palette.accent
                txtColor = palette.text
                cmtColor = palette.comment
            } else {
                lblColor = palette.hselMuted
                txtColor = palette.hselFg
                cmtColor = palette.hselMuted
            }
        } else {
            lblColor = palette.muted
            txtColor = palette.text
            cmtColor = palette.comment
        }

        let gapStr = isVertical ? "  " : " "
        let attr = NSMutableAttributedString()
        attr.append(NSAttributedString(string: "\(item.label)\(gapStr)", attributes: [
            .font: labelFont,
            .foregroundColor: lblColor,
        ]))
        attr.append(NSAttributedString(string: item.text, attributes: [
            .font: mainFont,
            .foregroundColor: txtColor,
        ]))
        mainField.attributedStringValue = attr

        if hasComment {
            commentField.attributedStringValue = NSAttributedString(string: item.comment, attributes: [
                .font: commentFont,
                .foregroundColor: cmtColor,
            ])
        } else {
            commentField.stringValue = ""
        }

        updateBackground()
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
        onClick?(slotIndex)
    }
}

// MARK: - Generic Floating Badge Toast Controller

/// Compact **Liquid Glass** floating badge toast (`54×32` pill with left `6×6` accent dot + bold glyph)
/// supporting `JY`, `EN`, `全`, `半`, `繁`, `簡` and dynamic-width notices such as `"已清除記憶"` / `"已同步"`.
final class ModeToastController {
    static let shared = ModeToastController()

    private static let defaultMetrics = JyutThemeTokens.metrics(for: .comfortable)
    private let panel: NSPanel
    private let surface: ScrollableSurfaceView
    private let dotView: NSView
    private let label: NSTextField
    private var legacyEffectView: NSVisualEffectView?
    private var dismissWorkItem: DispatchWorkItem?
    private var toastGeneration: UInt64 = 0
    private var activeThemePreset: JyutThemePreset = .system

    private init() {
        let m = Self.defaultMetrics
        let size = NSSize(width: m.toastW, height: m.toastH)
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

        surface = ScrollableSurfaceView(frame: NSRect(origin: .zero, size: size))
        surface.autoresizingMask = [.width, .height]

        dotView = NSView()
        dotView.wantsLayer = true
        dotView.layer?.cornerRadius = m.toastDotD * 0.5
        dotView.translatesAutoresizingMaskIntoConstraints = false

        label = NSTextField(labelWithString: "JY")
        let baseFont = NSFont.systemFont(ofSize: 13.5, weight: .bold)
        if let desc = baseFont.fontDescriptor.withDesign(.rounded),
           let rounded = NSFont(descriptor: desc, size: 13.5) {
            label.font = rounded
        } else {
            label.font = baseFont
        }
        label.alignment = .center
        label.translatesAutoresizingMaskIntoConstraints = false

        let row = NSStackView(views: [dotView, label])
        row.orientation = .horizontal
        row.alignment = .centerY
        row.spacing = m.toastDotGap
        row.translatesAutoresizingMaskIntoConstraints = false

        surface.addSubview(row)
        NSLayoutConstraint.activate([
            dotView.widthAnchor.constraint(equalToConstant: m.toastDotD),
            dotView.heightAnchor.constraint(equalToConstant: m.toastDotD),
            row.centerXAnchor.constraint(equalTo: surface.centerXAnchor),
            row.centerYAnchor.constraint(equalTo: surface.centerYAnchor),
        ])

        if #available(macOS 26.0, *) {
            let glass = NSGlassEffectView(frame: NSRect(origin: .zero, size: size))
            glass.style = .regular
            glass.cornerRadius = size.height * 0.5
            if #available(macOS 27.0, *) {
                glass.effectIsInteractive = false
            }
            glass.contentView = surface
            panel.contentView = glass
        } else {
            let ev = NSVisualEffectView(frame: NSRect(origin: .zero, size: size))
            ev.material = .popover
            ev.blendingMode = .behindWindow
            ev.state = .active
            ev.wantsLayer = true
            ev.layer?.cornerRadius = size.height * 0.5
            ev.layer?.masksToBounds = true
            ev.layer?.borderWidth = 1.0
            ev.layer?.borderColor = NSColor.separatorColor.cgColor
            surface.translatesAutoresizingMaskIntoConstraints = false
            ev.addSubview(surface)
            NSLayoutConstraint.activate([
                surface.leadingAnchor.constraint(equalTo: ev.leadingAnchor),
                surface.trailingAnchor.constraint(equalTo: ev.trailingAnchor),
                surface.topAnchor.constraint(equalTo: ev.topAnchor),
                surface.bottomAnchor.constraint(equalTo: ev.bottomAnchor),
            ])
            legacyEffectView = ev
            panel.contentView = ev
        }
    }

    func applyTheme(_ themeName: String) {
        activeThemePreset = JyutThemePreset.from(name: themeName)
    }

    /// Backwards-compatible alias for `showModeToast(ascii:at:)`.
    func show(ascii: Bool, anchorRect: NSRect) {
        showModeToast(ascii: ascii, at: anchorRect)
    }

    func showModeToast(ascii: Bool, at anchorRect: NSRect) {
        showBadgeToast(label: ascii ? "EN" : "JY", useAccent: !ascii, at: anchorRect)
    }

    func showNotice(_ text: String, anchorRect: NSRect, duration: TimeInterval = 1.1) {
        presentToast(label: text, useAccent: true, at: anchorRect, duration: duration)
    }

    func showBadgeToast(label text: String, useAccent: Bool, at anchorRect: NSRect) {
        presentToast(label: text, useAccent: useAccent, at: anchorRect, duration: 0.58)
    }

    private func presentToast(label text: String, useAccent: Bool, at anchorRect: NSRect, duration: TimeInterval) {
        dismissWorkItem?.cancel()
        toastGeneration &+= 1
        let gen = toastGeneration

        let m = Self.defaultMetrics
        let isDark = resolveAppearanceIsDark(for: panel.contentView)
        let palette = JyutThemeTokens.resolve(preset: activeThemePreset, isDark: isDark)

        label.stringValue = text
        label.sizeToFit()
        let contentW = ceil(label.intrinsicContentSize.width + m.toastDotD + m.toastDotGap + 24.0)
        let size = NSSize(width: max(m.toastW, contentW), height: m.toastH)

        withoutImplicitAnimations {
            dotView.layer?.backgroundColor = (useAccent ? palette.accent : palette.muted).cgColor
            label.textColor = useAccent ? palette.accent : palette.text

            let r = size.height * 0.5
            if #available(macOS 26.0, *) {
                if let glass = panel.contentView as? NSGlassEffectView {
                    glass.cornerRadius = r
                    glass.tintColor = palette.isSystem
                        ? nil
                        : palette.bgTop.withAlphaComponent(palette.glassTintAlpha)
                }
                surface.applySurface(palette: palette, cornerRadius: r, isGlassMode: true)
            } else {
                legacyEffectView?.layer?.cornerRadius = r
                legacyEffectView?.layer?.borderColor = palette.border.cgColor
                surface.applySurface(palette: palette, cornerRadius: r, isGlassMode: false)
            }
        }

        let vf = bestScreen(for: anchorRect)?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        var x = anchorRect.origin.x
        var y = anchorRect.maxY + 6
        if y + size.height > vf.maxY - 4 {
            y = anchorRect.origin.y - size.height - 6
        }
        x = max(vf.minX + 4, min(x, vf.maxX - size.width - 4))
        y = max(vf.minY + 4, min(y, vf.maxY - size.height - 4))
        panel.setFrame(NSRect(origin: NSPoint(x: x, y: y), size: size), display: true)
        panel.alphaValue = 1.0
        panel.orderFront(nil)

        let work = DispatchWorkItem { [weak self] in
            guard let self = self, self.toastGeneration == gen else { return }
            NSAnimationContext.runAnimationGroup({ ctx in
                ctx.duration = 0.24
                self.panel.animator().alphaValue = 0.0
            }, completionHandler: { [weak self] in
                guard let self = self, self.toastGeneration == gen else { return }
                self.panel.orderOut(nil)
            })
        }
        dismissWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + duration, execute: work)
    }
}
