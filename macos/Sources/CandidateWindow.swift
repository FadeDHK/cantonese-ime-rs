import AppKit
import CoreText

// MARK: - Design Tokens (1-to-1 parity with crates/ime-win/src/ui.rs & spec #41)

private enum CandidateThemePreset: String {
    case system
    case slate
    case nord
    case paper
    case ink

    static func from(name: String) -> CandidateThemePreset {
        switch name.lowercased() {
        case "slate": return .slate
        case "nord": return .nord
        case "paper": return .paper
        case "ink": return .ink
        default: return .system
        }
    }
}

private enum CandidateDensityPreset: String {
    case comfortable
    case compact

    static func from(name: String) -> CandidateDensityPreset {
        return name.lowercased() == "compact" ? .compact : .comfortable
    }
}

private struct DensityMetrics {
    let padX: CGFloat
    let padY: CGFloat
    let pillPX: CGFloat
    let pillGap: CGFloat
    let rowGapV: CGFloat
    let rowHExtra: CGFloat
    let preHExtra: CGFloat
    let popupRadiusGlass: CGFloat
    let popupRadiusLegacy: CGFloat
    let pillRadius: CGFloat
    let lblTxtGapH: CGFloat
    let lblTxtGapV: CGFloat
    let cmtGapH: CGFloat
    let cmtGapVMin: CGFloat
    let navH: CGFloat
    let navBtnW: CGFloat
    let navArrowW: CGFloat
    let chipPX: CGFloat
    let chipH: CGFloat
    let chipGap: CGFloat
    let accentBarW: CGFloat
    let accentBarR: CGFloat
    let vertBarRatio: CGFloat
    let toastW: CGFloat
    let toastH: CGFloat
    let toastDotD: CGFloat
    let toastDotGap: CGFloat

    static func metrics(for preset: CandidateDensityPreset) -> DensityMetrics {
        switch preset {
        case .comfortable:
            return DensityMetrics(
                padX: 12.0,
                padY: 9.0,
                pillPX: 9.0,
                pillGap: 5.0,
                rowGapV: 2.0,
                rowHExtra: 12.0,
                preHExtra: 14.0,
                popupRadiusGlass: 14.0,
                popupRadiusLegacy: 11.0,
                pillRadius: 6.0,
                lblTxtGapH: 5.0,
                lblTxtGapV: 7.0,
                cmtGapH: 5.0,
                cmtGapVMin: 12.0,
                navH: 24.0,
                navBtnW: 26.0,
                navArrowW: 20.0,
                chipPX: 6.0,
                chipH: 16.0,
                chipGap: 4.0,
                accentBarW: 3.0,
                accentBarR: 1.5,
                vertBarRatio: 0.56,
                toastW: 54.0,
                toastH: 32.0,
                toastDotD: 6.0,
                toastDotGap: 6.0
            )
        case .compact:
            return DensityMetrics(
                padX: 8.0,
                padY: 6.0,
                pillPX: 6.0,
                pillGap: 3.0,
                rowGapV: 1.0,
                rowHExtra: 7.0,
                preHExtra: 9.0,
                popupRadiusGlass: 11.0,
                popupRadiusLegacy: 8.0,
                pillRadius: 4.0,
                lblTxtGapH: 4.0,
                lblTxtGapV: 5.0,
                cmtGapH: 4.0,
                cmtGapVMin: 8.0,
                navH: 20.0,
                navBtnW: 22.0,
                navArrowW: 18.0,
                chipPX: 4.0,
                chipH: 14.0,
                chipGap: 3.0,
                accentBarW: 3.0,
                accentBarR: 1.5,
                vertBarRatio: 0.56,
                toastW: 54.0,
                toastH: 32.0,
                toastDotD: 6.0,
                toastDotGap: 6.0
            )
        }
    }
}

private struct ThemePalette {
    let isSystem: Bool
    let isDark: Bool
    let bgTop: NSColor
    let bgBot: NSColor
    let glassTintAlpha: CGFloat
    let glassOverlayTopAlpha: CGFloat
    let glassOverlayBotAlpha: CGFloat
    let legacyOverlayAlpha: CGFloat
    let border: NSColor
    let rim: NSColor
    let divider: NSColor
    let hover: NSColor
    let hovBorder: NSColor
    let vsel: NSColor
    let accent: NSColor
    let hselFg: NSColor
    let hselMuted: NSColor
    let text: NSColor
    let muted: NSColor
    let comment: NSColor
    let sheen: NSColor
    let chipBg: NSColor
    let chipBorder: NSColor
}

private func hexColor(_ rgb: UInt32, alpha: CGFloat = 1.0) -> NSColor {
    let r = CGFloat((rgb >> 16) & 0xFF) / 255.0
    let g = CGFloat((rgb >> 8) & 0xFF) / 255.0
    let b = CGFloat(rgb & 0xFF) / 255.0
    return NSColor(srgbRed: r, green: g, blue: b, alpha: alpha)
}

private func isLightColor(_ color: NSColor) -> Bool {
    guard let srgb = color.usingColorSpace(.sRGB) else { return false }
    let luma = 0.299 * (srgb.redComponent * 255.0)
        + 0.587 * (srgb.greenComponent * 255.0)
        + 0.114 * (srgb.blueComponent * 255.0)
    return luma > 160.0
}

private func currentSystemAccentColor(isDark: Bool) -> NSColor {
    if let srgb = NSColor.controlAccentColor.usingColorSpace(.sRGB) {
        return srgb
    }
    return isDark ? hexColor(0x60CDFF) : hexColor(0x0067C0)
}

private func resolveAppearanceIsDark(for view: NSView?) -> Bool {
    let appearance = view?.effectiveAppearance ?? NSApp?.effectiveAppearance
    let match = appearance?.bestMatch(from: [.darkAqua, .aqua])
    return match == .darkAqua
}

private func resolveThemePalette(preset: CandidateThemePreset, isDark: Bool) -> ThemePalette {
    let osAccent = currentSystemAccentColor(isDark: isDark)
    let autoSelFg: (NSColor) -> (NSColor, NSColor) = { accent in
        if isLightColor(accent) {
            return (hexColor(0x0D1117), hexColor(0x1E2630, alpha: 0.88))
        }
        return (hexColor(0xFFFFFF), hexColor(0xE8E8E8, alpha: 0.92))
    }

    let sheen = hexColor(0xFFFFFF, alpha: isDark ? 0.20 : 0.28)
    let chipBgAlpha: CGFloat = isDark ? 0.16 : 0.12
    let chipBorderAlpha: CGFloat = 0.30

    if isDark {
        switch preset {
        case .system:
            let (hselFg, hselMuted) = autoSelFg(osAccent)
            return ThemePalette(
                isSystem: true,
                isDark: true,
                bgTop: hexColor(0x2F2F2F),
                bgBot: hexColor(0x272727),
                glassTintAlpha: 0.0,
                glassOverlayTopAlpha: 0.06,
                glassOverlayBotAlpha: 0.12,
                legacyOverlayAlpha: 0.64,
                border: hexColor(0x5C5C5C),
                rim: hexColor(0xFFFFFF, alpha: 0.16),
                divider: hexColor(0xFFFFFF, alpha: 0.11),
                hover: hexColor(0xFFFFFF, alpha: 0.08),
                hovBorder: hexColor(0xFFFFFF, alpha: 0.10),
                vsel: hexColor(0xFFFFFF, alpha: 0.11),
                accent: osAccent,
                hselFg: hselFg,
                hselMuted: hselMuted,
                text: hexColor(0xF5F5F5),
                muted: hexColor(0xB0B0B0),
                comment: hexColor(0x929292),
                sheen: sheen,
                chipBg: osAccent.withAlphaComponent(chipBgAlpha),
                chipBorder: osAccent.withAlphaComponent(chipBorderAlpha)
            )
        case .slate:
            let accent = hexColor(0x7CC4FA)
            return ThemePalette(
                isSystem: false,
                isDark: true,
                bgTop: hexColor(0x243040),
                bgBot: hexColor(0x1C2634),
                glassTintAlpha: 0.24,
                glassOverlayTopAlpha: 0.44,
                glassOverlayBotAlpha: 0.56,
                legacyOverlayAlpha: 0.66,
                border: hexColor(0x536B8A),
                rim: hexColor(0xDCEAFF, alpha: 0.18),
                divider: hexColor(0x9DB7D8, alpha: 0.14),
                hover: hexColor(0xDCEAFF, alpha: 0.09),
                hovBorder: hexColor(0x9DB7D8, alpha: 0.16),
                vsel: hexColor(0x7CC4FA, alpha: 0.16),
                accent: accent,
                hselFg: hexColor(0x0D1117),
                hselMuted: hexColor(0x1E2630, alpha: 0.88),
                text: hexColor(0xEFF4FA),
                muted: hexColor(0xA9BACF),
                comment: hexColor(0x8499B3),
                sheen: sheen,
                chipBg: accent.withAlphaComponent(chipBgAlpha),
                chipBorder: accent.withAlphaComponent(chipBorderAlpha)
            )
        case .nord:
            let accent = hexColor(0x88C0D0)
            return ThemePalette(
                isSystem: false,
                isDark: true,
                bgTop: hexColor(0x3B4252),
                bgBot: hexColor(0x2E3440),
                glassTintAlpha: 0.26,
                glassOverlayTopAlpha: 0.48,
                glassOverlayBotAlpha: 0.58,
                legacyOverlayAlpha: 0.68,
                border: hexColor(0x616E88),
                rim: hexColor(0xECEFF4, alpha: 0.16),
                divider: hexColor(0xD8DEE9, alpha: 0.13),
                hover: hexColor(0x434C5E, alpha: 0.85),
                hovBorder: hexColor(0x616E88, alpha: 0.45),
                vsel: hexColor(0x88C0D0, alpha: 0.18),
                accent: accent,
                hselFg: hexColor(0x0D1117),
                hselMuted: hexColor(0x1E2630, alpha: 0.88),
                text: hexColor(0xECEFF4),
                muted: hexColor(0xB8C1D1),
                comment: hexColor(0x93A1B8),
                sheen: sheen,
                chipBg: accent.withAlphaComponent(chipBgAlpha),
                chipBorder: accent.withAlphaComponent(chipBorderAlpha)
            )
        case .paper:
            let accent = hexColor(0xE0A47A)
            return ThemePalette(
                isSystem: false,
                isDark: true,
                bgTop: hexColor(0x302B26),
                bgBot: hexColor(0x26211D),
                glassTintAlpha: 0.26,
                glassOverlayTopAlpha: 0.50,
                glassOverlayBotAlpha: 0.60,
                legacyOverlayAlpha: 0.70,
                border: hexColor(0x62574C),
                rim: hexColor(0xF5E9DA, alpha: 0.14),
                divider: hexColor(0xE8DCCD, alpha: 0.12),
                hover: hexColor(0xF5E9DA, alpha: 0.08),
                hovBorder: hexColor(0xE8DCCD, alpha: 0.14),
                vsel: hexColor(0xE0A47A, alpha: 0.18),
                accent: accent,
                hselFg: hexColor(0x1C1917),
                hselMuted: hexColor(0x2E2824, alpha: 0.88),
                text: hexColor(0xF5EFE6),
                muted: hexColor(0xBDB1A3),
                comment: hexColor(0x9C8E7F),
                sheen: sheen,
                chipBg: accent.withAlphaComponent(chipBgAlpha),
                chipBorder: accent.withAlphaComponent(chipBorderAlpha)
            )
        case .ink:
            let accent = hexColor(0x4CC2FF)
            return ThemePalette(
                isSystem: false,
                isDark: true,
                bgTop: hexColor(0x141414),
                bgBot: hexColor(0x0B0B0B),
                glassTintAlpha: 0.42,
                glassOverlayTopAlpha: 0.68,
                glassOverlayBotAlpha: 0.78,
                legacyOverlayAlpha: 0.76,
                border: hexColor(0x595959),
                rim: hexColor(0xFFFFFF, alpha: 0.22),
                divider: hexColor(0xFFFFFF, alpha: 0.18),
                hover: hexColor(0xFFFFFF, alpha: 0.12),
                hovBorder: hexColor(0xFFFFFF, alpha: 0.24),
                vsel: hexColor(0x4CC2FF, alpha: 0.22),
                accent: accent,
                hselFg: hexColor(0x000000),
                hselMuted: hexColor(0x141414, alpha: 0.90),
                text: hexColor(0xFFFFFF),
                muted: hexColor(0xC8C8C8),
                comment: hexColor(0xA6A6A6),
                sheen: sheen,
                chipBg: accent.withAlphaComponent(chipBgAlpha),
                chipBorder: accent.withAlphaComponent(chipBorderAlpha)
            )
        }
    } else {
        switch preset {
        case .system:
            let (hselFg, hselMuted) = autoSelFg(osAccent)
            return ThemePalette(
                isSystem: true,
                isDark: false,
                bgTop: hexColor(0xFFFFFF),
                bgBot: hexColor(0xF4F4F4),
                glassTintAlpha: 0.0,
                glassOverlayTopAlpha: 0.08,
                glassOverlayBotAlpha: 0.14,
                legacyOverlayAlpha: 0.68,
                border: hexColor(0xC8C8C8),
                rim: hexColor(0xFFFFFF, alpha: 0.75),
                divider: hexColor(0x000000, alpha: 0.09),
                hover: hexColor(0x000000, alpha: 0.05),
                hovBorder: hexColor(0x000000, alpha: 0.08),
                vsel: osAccent.withAlphaComponent(0.12),
                accent: osAccent,
                hselFg: hselFg,
                hselMuted: hselMuted,
                text: hexColor(0x1A1A1A),
                muted: hexColor(0x5F5F5F),
                comment: hexColor(0x7A7A7A),
                sheen: sheen,
                chipBg: osAccent.withAlphaComponent(chipBgAlpha),
                chipBorder: osAccent.withAlphaComponent(chipBorderAlpha)
            )
        case .slate:
            let accent = hexColor(0x2563EB)
            return ThemePalette(
                isSystem: false,
                isDark: false,
                bgTop: hexColor(0xF8FBFF),
                bgBot: hexColor(0xEBF2FA),
                glassTintAlpha: 0.22,
                glassOverlayTopAlpha: 0.46,
                glassOverlayBotAlpha: 0.58,
                legacyOverlayAlpha: 0.70,
                border: hexColor(0xB2C7E0),
                rim: hexColor(0xFFFFFF, alpha: 0.80),
                divider: hexColor(0x1E3A5F, alpha: 0.10),
                hover: hexColor(0x1E3A5F, alpha: 0.06),
                hovBorder: hexColor(0x2563EB, alpha: 0.18),
                vsel: hexColor(0x2563EB, alpha: 0.11),
                accent: accent,
                hselFg: hexColor(0xFFFFFF),
                hselMuted: hexColor(0xE6EEFF, alpha: 0.92),
                text: hexColor(0x0F172A),
                muted: hexColor(0x475569),
                comment: hexColor(0x64748B),
                sheen: sheen,
                chipBg: accent.withAlphaComponent(chipBgAlpha),
                chipBorder: accent.withAlphaComponent(chipBorderAlpha)
            )
        case .nord:
            let accent = hexColor(0x5E81AC)
            return ThemePalette(
                isSystem: false,
                isDark: false,
                bgTop: hexColor(0xF5F7FA),
                bgBot: hexColor(0xE5E9F0),
                glassTintAlpha: 0.24,
                glassOverlayTopAlpha: 0.48,
                glassOverlayBotAlpha: 0.60,
                legacyOverlayAlpha: 0.72,
                border: hexColor(0xB8C2D1),
                rim: hexColor(0xFFFFFF, alpha: 0.80),
                divider: hexColor(0x2E3440, alpha: 0.10),
                hover: hexColor(0x2E3440, alpha: 0.06),
                hovBorder: hexColor(0x5E81AC, alpha: 0.22),
                vsel: hexColor(0x5E81AC, alpha: 0.13),
                accent: accent,
                hselFg: hexColor(0xFFFFFF),
                hselMuted: hexColor(0xE5EBF2, alpha: 0.92),
                text: hexColor(0x2E3440),
                muted: hexColor(0x4C566A),
                comment: hexColor(0x6B768B),
                sheen: sheen,
                chipBg: accent.withAlphaComponent(chipBgAlpha),
                chipBorder: accent.withAlphaComponent(chipBorderAlpha)
            )
        case .paper:
            let accent = hexColor(0xB45309)
            return ThemePalette(
                isSystem: false,
                isDark: false,
                bgTop: hexColor(0xFBF8F1),
                bgBot: hexColor(0xF2ECE0),
                glassTintAlpha: 0.24,
                glassOverlayTopAlpha: 0.52,
                glassOverlayBotAlpha: 0.62,
                legacyOverlayAlpha: 0.74,
                border: hexColor(0xCFC2AC),
                rim: hexColor(0xFFFDF8, alpha: 0.82),
                divider: hexColor(0x44403C, alpha: 0.11),
                hover: hexColor(0x44403C, alpha: 0.06),
                hovBorder: hexColor(0xB45309, alpha: 0.18),
                vsel: hexColor(0xB45309, alpha: 0.11),
                accent: accent,
                hselFg: hexColor(0xFFFFFF),
                hselMuted: hexColor(0xFCEEE2, alpha: 0.92),
                text: hexColor(0x1C1917),
                muted: hexColor(0x57534E),
                comment: hexColor(0x78716C),
                sheen: sheen,
                chipBg: accent.withAlphaComponent(chipBgAlpha),
                chipBorder: accent.withAlphaComponent(chipBorderAlpha)
            )
        case .ink:
            let accent = hexColor(0x005FB8)
            return ThemePalette(
                isSystem: false,
                isDark: false,
                bgTop: hexColor(0xFFFFFF),
                bgBot: hexColor(0xF5F5F5),
                glassTintAlpha: 0.36,
                glassOverlayTopAlpha: 0.72,
                glassOverlayBotAlpha: 0.80,
                legacyOverlayAlpha: 0.80,
                border: hexColor(0x9A9A9A),
                rim: hexColor(0xFFFFFF, alpha: 1.00),
                divider: hexColor(0x000000, alpha: 0.14),
                hover: hexColor(0x000000, alpha: 0.08),
                hovBorder: hexColor(0x000000, alpha: 0.22),
                vsel: hexColor(0x005FB8, alpha: 0.13),
                accent: accent,
                hselFg: hexColor(0xFFFFFF),
                hselMuted: hexColor(0xE5F0FA, alpha: 0.94),
                text: hexColor(0x000000),
                muted: hexColor(0x3D3D3D),
                comment: hexColor(0x595959),
                sheen: sheen,
                chipBg: accent.withAlphaComponent(chipBgAlpha),
                chipBorder: accent.withAlphaComponent(chipBorderAlpha)
            )
        }
    }
}

private func withoutImplicitAnimations(_ block: () -> Void) {
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    block()
    CATransaction.commit()
}

// MARK: - Candidate Window Controller

/// Native macOS candidate panel featuring real **Liquid Glass** (`NSGlassEffectView`) on macOS 26/27+
/// with automatic `NSVisualEffectView` (`.popover`) fallback on macOS 13–25.
/// Full v0.5.0 feature parity with Windows Fluent 2 UI: 5 themes × Dark/Light,
/// 2 density presets, preedit caret + mode chips (`簡`/`半`/`聯想`), right-aligned vertical
/// Jyutping hints, top-sheen selected pills, hairline footer pagination, and scroll paging.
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

    private var cachedFontSize: CGFloat = 16
    private var preeditFont: NSFont
    private var mainFont: NSFont
    private var labelFont: NSFont
    private var commentFont: NSFont
    private var chipFont: NSFont

    private var currentThemePreset: CandidateThemePreset = .system
    private var currentDensityPreset: CandidateDensityPreset = .comfortable
    private var currentMetrics: DensityMetrics = .metrics(for: .comfortable)
    private var lastState: CompositionState?
    private var lastAnchorRect: NSRect = .zero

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
        preeditLeading = preeditLabel.leadingAnchor.constraint(equalTo: accentBar.trailingAnchor, constant: 6)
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
            self.update(state: state, anchorRect: self.lastAnchorRect)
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
        panel.orderOut(nil)
    }

    func update(state: CompositionState, anchorRect: NSRect) {
        let count = min(state.page_candidates.count, Self.maxSlots)
        let showPreedit = !state.preedit.isEmpty && !state.is_prediction
        let showPredHeader = state.is_prediction && count > 0
        let showHeader = showPreedit || showPredHeader
        if count == 0 && !showPreedit {
            hide()
            return
        }

        lastState = state
        lastAnchorRect = anchorRect

        // Sync theme & density tokens (also keep floating badge toast in sync)
        currentThemePreset = CandidateThemePreset.from(name: state.candidate_theme)
        currentDensityPreset = CandidateDensityPreset.from(name: state.candidate_density)
        currentMetrics = DensityMetrics.metrics(for: currentDensityPreset)
        ModeToastController.shared.applyTheme(state.candidate_theme)

        let isDark = resolveAppearanceIsDark(for: rootView)
        let palette = resolveThemePalette(preset: currentThemePreset, isDark: isDark)

        ensureFonts(size: state.font_size)
        let fsize = cachedFontSize
        let m = currentMetrics
        let isVertical = (state.candidate_layout == "vertical")
        let rowHeight = fsize + m.rowHExtra
        let preAreaHeight = fsize + m.preHExtra

        // Apply surface chrome (real Liquid Glass on macOS 26+, NSVisualEffectView on macOS 13–25)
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

        // Apply density spacing & orientation
        outerMinWidthConstraint.constant = isVertical ? 180 : 120
        accentLeading.constant = m.padX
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
                accentBar.isHidden = false
                preeditLabel.isHidden = false

                // Convert Rust Unicode scalar `cursor_pos` to exact UTF-16 offset for CoreText & NSString
                let nsPreedit = state.preedit as NSString
                let scalarPrefix = state.preedit.unicodeScalars.prefix(max(0, state.cursor_pos))
                let utf16Pos = max(0, min(String(scalarPrefix).utf16.count, nsPreedit.length))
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

                // Measure exact caret X via CoreText for pixel-accurate mixed CJK/ASCII placement
                let lineAttr = NSAttributedString(string: state.preedit, attributes: [.font: preeditFont])
                let ctLine = CTLineCreateWithAttributedString(lineAttr)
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

        // Ensure candidatesStack stretches cleanly in vertical mode so footer divider & pills align
        candidatesStack.setContentHuggingPriority(isVertical ? .defaultLow : .required, for: .horizontal)

        scrollContainer.layoutSubtreeIfNeeded()
        var size = outerStack.fittingSize
        if isVertical {
            size.width = max(size.width, 180)
        }
        size.width = min(max(size.width, 90), 1200)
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

// MARK: - Custom Surface, Divider, Chip, Pager & Pill Views

private final class ScrollableSurfaceView: NSView {
    var onScrollPage: ((Bool) -> Void)?
    var onAppearanceChanged: (() -> Void)?

    private let gradientLayer = CAGradientLayer()
    private let rimLayer = CAShapeLayer()
    private let topHighlightLayer = CALayer()
    private var lastScrollTime: TimeInterval = 0
    private var currentCornerRadius: CGFloat = 14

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
        withoutImplicitAnimations {
            let b = bounds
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

    func applySurface(palette: ThemePalette, cornerRadius: CGFloat, isGlassMode: Bool) {
        currentCornerRadius = cornerRadius
        let topAlpha = isGlassMode ? palette.glassOverlayTopAlpha : palette.legacyOverlayAlpha
        let botAlpha = isGlassMode ? palette.glassOverlayBotAlpha : palette.legacyOverlayAlpha
        gradientLayer.colors = [
            palette.bgTop.withAlphaComponent(topAlpha).cgColor,
            palette.bgBot.withAlphaComponent(botAlpha).cgColor,
        ]
        rimLayer.strokeColor = palette.rim.cgColor
        topHighlightLayer.backgroundColor = palette.rim.cgColor
        needsLayout = true
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        onAppearanceChanged?()
    }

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

    func configure(palette: ThemePalette, metrics: DensityMetrics) {
        heightPin.constant = metrics.chipH
        leadPin.constant = metrics.chipPX
        trailPin.constant = -metrics.chipPX
        withoutImplicitAnimations {
            layer?.backgroundColor = palette.chipBg.cgColor
            layer?.borderColor = palette.chipBorder.cgColor
            label.textColor = palette.accent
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
    private var activePalette: ThemePalette?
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

    func setEnabled(_ enabled: Bool, palette: ThemePalette) {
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
    private var activePalette: ThemePalette?
    private var tracking: NSTrackingArea?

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
        metrics: DensityMetrics,
        palette: ThemePalette,
        labelFont: NSFont,
        mainFont: NSFont,
        commentFont: NSFont
    ) {
        activePalette = palette
        isHighlightedState = highlighted
        isVerticalMode = isVertical
        currentCornerRadius = metrics.pillRadius

        heightPin.constant = rowHeight
        mainLeadingPin.constant = isVertical ? (metrics.pillPX + 2.0) : metrics.pillPX
        barWidthPin.constant = metrics.accentBarW
        barHeightPin.constant = rowHeight * metrics.vertBarRatio
        leftAccentBar.layer?.cornerRadius = metrics.accentBarR
        layer?.cornerRadius = metrics.pillRadius

        let hasComment = !item.comment.isEmpty
        commentField.isHidden = !hasComment

        // Swap horizontal vs vertical comment constraints cleanly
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

        // Foreground colors matching Windows ui.rs exactly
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
        needsLayout = true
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
/// supporting `JY`, `EN`, `全`, `半`, `繁`, `簡` and respecting the active candidate theme.
final class ModeToastController {
    static let shared = ModeToastController()

    private static let toastSize = NSSize(width: 54, height: 32)
    private let panel: NSPanel
    private let surface: ScrollableSurfaceView
    private let dotView: NSView
    private let label: NSTextField
    private var legacyEffectView: NSVisualEffectView?
    private var dismissWorkItem: DispatchWorkItem?
    private var activeThemePreset: CandidateThemePreset = .system

    private init() {
        let size = Self.toastSize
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
        dotView.layer?.cornerRadius = 3.0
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
        row.spacing = 6.0
        row.translatesAutoresizingMaskIntoConstraints = false

        surface.addSubview(row)
        NSLayoutConstraint.activate([
            dotView.widthAnchor.constraint(equalToConstant: 6.0),
            dotView.heightAnchor.constraint(equalToConstant: 6.0),
            row.centerXAnchor.constraint(equalTo: surface.centerXAnchor),
            row.centerYAnchor.constraint(equalTo: surface.centerYAnchor),
        ])

        if #available(macOS 26.0, *) {
            let glass = NSGlassEffectView(frame: NSRect(origin: .zero, size: size))
            glass.style = .regular
            glass.cornerRadius = size.height * 0.5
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
        activeThemePreset = CandidateThemePreset.from(name: themeName)
    }

    /// Backwards-compatible alias for `showModeToast(ascii:at:)`.
    func show(ascii: Bool, anchorRect: NSRect) {
        showModeToast(ascii: ascii, at: anchorRect)
    }

    func showModeToast(ascii: Bool, at anchorRect: NSRect) {
        showBadgeToast(label: ascii ? "EN" : "JY", useAccent: !ascii, at: anchorRect)
    }

    func showBadgeToast(label text: String, useAccent: Bool, at anchorRect: NSRect) {
        dismissWorkItem?.cancel()

        let size = Self.toastSize
        let isDark = resolveAppearanceIsDark(for: panel.contentView)
        let palette = resolveThemePalette(preset: activeThemePreset, isDark: isDark)

        label.stringValue = text
        withoutImplicitAnimations {
            dotView.layer?.backgroundColor = (useAccent ? palette.accent : palette.muted).cgColor
            label.textColor = useAccent ? palette.accent : palette.text

            if #available(macOS 26.0, *) {
                let r = size.height * 0.5
                if let glass = panel.contentView as? NSGlassEffectView {
                    glass.cornerRadius = r
                    glass.tintColor = palette.isSystem
                        ? nil
                        : palette.bgTop.withAlphaComponent(palette.glassTintAlpha)
                }
                surface.applySurface(palette: palette, cornerRadius: r, isGlassMode: true)
            } else {
                let r = size.height * 0.5
                legacyEffectView?.layer?.cornerRadius = r
                legacyEffectView?.layer?.borderColor = palette.border.cgColor
                surface.applySurface(palette: palette, cornerRadius: r, isGlassMode: false)
            }
        }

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
