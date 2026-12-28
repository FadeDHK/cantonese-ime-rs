import AppKit
import SwiftUI

// MARK: - Shared App Constants

enum JyutConstants {
    static let didSyncNotification = Notification.Name("JyutIMEDidSync")
    static let configDidChangeNotification = Notification.Name("JyutIMEConfigDidChange")
    static let lastSyncAtKey = "lastSyncAt"
    static let lastUpdateCheckAtKey = "lastUpdateCheckAt"
    static let latestRemoteVersionKey = "latestRemoteVersion"
    static let latestReleaseUrlKey = "latestReleaseUrl"
    static let appBundleID = "org.jyutime.inputmethod.JyutIME"
}

// MARK: - Theme & Density Presets (Single Source of Truth)

enum JyutThemePreset: String, CaseIterable, Identifiable {
    case system
    case slate
    case nord
    case paper
    case ink

    var id: String { rawValue }

    static func from(name: String) -> JyutThemePreset {
        switch name.lowercased() {
        case "slate": return .slate
        case "nord": return .nord
        case "paper": return .paper
        case "ink": return .ink
        default: return .system
        }
    }

    var displayName: String {
        switch self {
        case .system: return "跟隨系統"
        case .slate: return "石板深藍"
        case .nord: return "北歐極光"
        case .paper: return "紙墨清雅"
        case .ink: return "純黑高對比"
        }
    }
}

enum JyutDensityPreset: String, CaseIterable, Identifiable {
    case comfortable
    case compact

    var id: String { rawValue }

    static func from(name: String) -> JyutDensityPreset {
        return name.lowercased() == "compact" ? .compact : .comfortable
    }

    var displayName: String {
        switch self {
        case .comfortable: return "舒適"
        case .compact: return "緊湊"
        }
    }
}

// MARK: - Shared Density Metrics

struct JyutDensityMetrics: Equatable {
    let padX: CGFloat
    let padY: CGFloat
    let pillPX: CGFloat
    let pillPY: CGFloat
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

    /// Alias for SwiftUI legacy/solid preview corners (matches CandidateWindow legacy radius).
    var popupRadius: CGFloat { popupRadiusLegacy }

    /// Alias for Settings preview horizontal row height addition.
    var rowHAdd: CGFloat { rowHExtra }

    static func metrics(for preset: JyutDensityPreset) -> JyutDensityMetrics {
        switch preset {
        case .comfortable:
            return JyutDensityMetrics(
                padX: 12.0,
                padY: 9.0,
                pillPX: 9.0,
                pillPY: 4.0,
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
            return JyutDensityMetrics(
                padX: 8.0,
                padY: 6.0,
                pillPX: 6.0,
                pillPY: 2.0,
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

    static func resolve(_ densityId: String) -> JyutDensityMetrics {
        metrics(for: JyutDensityPreset.from(name: densityId))
    }
}

// MARK: - Shared Theme Palette (NSColor + SwiftUI.Color)

struct JyutThemePalette {
    let preset: JyutThemePreset
    let isSystem: Bool
    let isDark: Bool

    // Surface & glass tint parameters
    let bgTop: NSColor
    let bgBot: NSColor
    let glassTintAlpha: CGFloat
    let glassOverlayTopAlpha: CGFloat
    let glassOverlayBotAlpha: CGFloat
    let legacyOverlayAlpha: CGFloat

    // Borders & chrome (authoritative single source of truth)
    let border: NSColor
    let borderSolid: NSColor
    let rim: NSColor
    let rimAlpha: CGFloat
    let divider: NSColor
    let hover: NSColor
    let hovBorder: NSColor
    let vsel: NSColor

    // Accent & text hierarchy
    let accent: NSColor
    let hselFg: NSColor
    let hselMuted: NSColor
    let text: NSColor
    let muted: NSColor
    let comment: NSColor
    let sheen: NSColor
    let sheenAlpha: Double
    let chipBg: NSColor
    let chipBorder: NSColor
    let chipText: NSColor

    // SwiftUI.Color accessors (used by SettingsWindow & live preview studio)
    var bgTopColor: Color { Color(nsColor: bgTop) }
    var bgBotColor: Color { Color(nsColor: bgBot) }
    var borderColor: Color { Color(nsColor: border) }
    var borderSolidColor: Color { Color(nsColor: borderSolid) }
    var rimColor: Color { Color(nsColor: rim) }
    var dividerColor: Color { Color(nsColor: divider) }
    var hoverFillColor: Color { Color(nsColor: hover) }
    var hoverBorderColor: Color { Color(nsColor: hovBorder) }
    var vselColor: Color { Color(nsColor: vsel) }
    var accentColor: Color { Color(nsColor: accent) }
    var hselFgColor: Color { Color(nsColor: hselFg) }
    var hselMutedColor: Color { Color(nsColor: hselMuted) }
    var textColor: Color { Color(nsColor: text) }
    var mutedColor: Color { Color(nsColor: muted) }
    var commentColor: Color { Color(nsColor: comment) }
    var sheenColor: Color { Color(nsColor: sheen) }
    var chipBgColor: Color { Color(nsColor: chipBg) }
    var chipBorderColor: Color { Color(nsColor: chipBorder) }
    var chipTextColor: Color { Color(nsColor: chipText) }
}

// MARK: - Token Resolver

enum JyutThemeTokens {
    static func hexColor(_ rgb: UInt32, alpha: CGFloat = 1.0) -> NSColor {
        let r = CGFloat((rgb >> 16) & 0xFF) / 255.0
        let g = CGFloat((rgb >> 8) & 0xFF) / 255.0
        let b = CGFloat(rgb & 0xFF) / 255.0
        return NSColor(srgbRed: r, green: g, blue: b, alpha: alpha)
    }

    static func isLightColor(_ color: NSColor) -> Bool {
        guard let srgb = color.usingColorSpace(.sRGB) else { return false }
        let luma = 0.299 * (srgb.redComponent * 255.0)
            + 0.587 * (srgb.greenComponent * 255.0)
            + 0.114 * (srgb.blueComponent * 255.0)
        return luma > 160.0
    }

    static func currentSystemAccentColor(isDark: Bool) -> NSColor {
        if let srgb = NSColor.controlAccentColor.usingColorSpace(.sRGB) {
            return srgb
        }
        return isDark ? hexColor(0x60CDFF) : hexColor(0x0067C0)
    }

    static func metrics(for preset: JyutDensityPreset) -> JyutDensityMetrics {
        JyutDensityMetrics.metrics(for: preset)
    }

    static func metrics(densityId: String) -> JyutDensityMetrics {
        JyutDensityMetrics.resolve(densityId)
    }

    static func resolve(themeId: String, isDark: Bool) -> JyutThemePalette {
        resolve(preset: JyutThemePreset.from(name: themeId), isDark: isDark)
    }

    static func resolveCandidatePalette(
        themeId: String,
        densityId: String,
        isDark: Bool
    ) -> (palette: JyutThemePalette, metrics: JyutDensityMetrics) {
        (
            palette: resolve(themeId: themeId, isDark: isDark),
            metrics: metrics(densityId: densityId)
        )
    }

    static func resolve(preset: JyutThemePreset, isDark: Bool) -> JyutThemePalette {
        let osAccent = currentSystemAccentColor(isDark: isDark)
        let autoSelFg: (NSColor) -> (NSColor, NSColor) = { accent in
            if isLightColor(accent) {
                return (hexColor(0x0D1117), hexColor(0x1E2630, alpha: 0.88))
            }
            return (hexColor(0xFFFFFF), hexColor(0xE8E8E8, alpha: 0.92))
        }

        let sheenAlpha: Double = isDark ? 0.20 : 0.28
        let sheen = hexColor(0xFFFFFF, alpha: CGFloat(sheenAlpha))
        let chipBgAlpha: CGFloat = isDark ? 0.16 : 0.12
        let chipBorderAlpha: CGFloat = 0.30

        if isDark {
            switch preset {
            case .system:
                let (hselFg, hselMuted) = autoSelFg(osAccent)
                let rimAlpha: CGFloat = 0.14
                return JyutThemePalette(
                    preset: .system,
                    isSystem: true,
                    isDark: true,
                    bgTop: hexColor(0x2F2F2F),
                    bgBot: hexColor(0x272727),
                    glassTintAlpha: 0.0,
                    glassOverlayTopAlpha: 0.14,
                    glassOverlayBotAlpha: 0.22,
                    legacyOverlayAlpha: 0.68,
                    border: hexColor(0x545454),
                    borderSolid: hexColor(0x4C4C4C),
                    rim: hexColor(0xFFFFFF, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
                    divider: hexColor(0xFFFFFF, alpha: 0.12),
                    hover: hexColor(0xFFFFFF, alpha: 0.08),
                    hovBorder: hexColor(0xFFFFFF, alpha: 0.11),
                    vsel: hexColor(0xFFFFFF, alpha: 0.11),
                    accent: osAccent,
                    hselFg: hselFg,
                    hselMuted: hselMuted,
                    text: hexColor(0xF5F5F5),
                    muted: hexColor(0xC4C4C4),
                    comment: hexColor(0xB0B0B0),
                    sheen: sheen,
                    sheenAlpha: sheenAlpha,
                    chipBg: osAccent.withAlphaComponent(chipBgAlpha),
                    chipBorder: osAccent.withAlphaComponent(chipBorderAlpha),
                    chipText: osAccent
                )
            case .slate:
                let accent = hexColor(0x7CC4FA)
                let rimAlpha: CGFloat = 0.16
                return JyutThemePalette(
                    preset: .slate,
                    isSystem: false,
                    isDark: true,
                    bgTop: hexColor(0x243040),
                    bgBot: hexColor(0x1C2634),
                    glassTintAlpha: 0.20,
                    glassOverlayTopAlpha: 0.24,
                    glassOverlayBotAlpha: 0.34,
                    legacyOverlayAlpha: 0.66,
                    border: hexColor(0x4A6280),
                    borderSolid: hexColor(0x425772),
                    rim: hexColor(0xDCEAFF, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
                    divider: hexColor(0x9DB7D8, alpha: 0.14),
                    hover: hexColor(0xDCEAFF, alpha: 0.09),
                    hovBorder: hexColor(0x9DB7D8, alpha: 0.16),
                    vsel: hexColor(0x7CC4FA, alpha: 0.16),
                    accent: accent,
                    hselFg: hexColor(0x0D1117),
                    hselMuted: hexColor(0x1E2630, alpha: 0.88),
                    text: hexColor(0xEFF4FA),
                    muted: hexColor(0xB4C4D8),
                    comment: hexColor(0x94A8C0),
                    sheen: sheen,
                    sheenAlpha: sheenAlpha,
                    chipBg: accent.withAlphaComponent(chipBgAlpha),
                    chipBorder: accent.withAlphaComponent(chipBorderAlpha),
                    chipText: accent
                )
            case .nord:
                let accent = hexColor(0x88C0D0)
                let rimAlpha: CGFloat = 0.14
                return JyutThemePalette(
                    preset: .nord,
                    isSystem: false,
                    isDark: true,
                    bgTop: hexColor(0x3B4252),
                    bgBot: hexColor(0x2E3440),
                    glassTintAlpha: 0.22,
                    glassOverlayTopAlpha: 0.26,
                    glassOverlayBotAlpha: 0.36,
                    legacyOverlayAlpha: 0.68,
                    border: hexColor(0x5A667E),
                    borderSolid: hexColor(0x505B72),
                    rim: hexColor(0xECEFF4, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
                    divider: hexColor(0xD8DEE9, alpha: 0.13),
                    hover: hexColor(0x434C5E, alpha: 0.85),
                    hovBorder: hexColor(0x616E88, alpha: 0.45),
                    vsel: hexColor(0x88C0D0, alpha: 0.18),
                    accent: accent,
                    hselFg: hexColor(0x0D1117),
                    hselMuted: hexColor(0x1E2630, alpha: 0.88),
                    text: hexColor(0xECEFF4),
                    muted: hexColor(0xC0C9D8),
                    comment: hexColor(0x9DAAC0),
                    sheen: sheen,
                    sheenAlpha: sheenAlpha,
                    chipBg: accent.withAlphaComponent(chipBgAlpha),
                    chipBorder: accent.withAlphaComponent(chipBorderAlpha),
                    chipText: accent
                )
            case .paper:
                let accent = hexColor(0xE0A47A)
                let rimAlpha: CGFloat = 0.12
                return JyutThemePalette(
                    preset: .paper,
                    isSystem: false,
                    isDark: true,
                    bgTop: hexColor(0x302B26),
                    bgBot: hexColor(0x26211D),
                    glassTintAlpha: 0.20,
                    glassOverlayTopAlpha: 0.26,
                    glassOverlayBotAlpha: 0.36,
                    legacyOverlayAlpha: 0.70,
                    border: hexColor(0x5A5045),
                    borderSolid: hexColor(0x50473E),
                    rim: hexColor(0xF5E9DA, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
                    divider: hexColor(0xE8DCCD, alpha: 0.12),
                    hover: hexColor(0xF5E9DA, alpha: 0.08),
                    hovBorder: hexColor(0xE8DCCD, alpha: 0.14),
                    vsel: hexColor(0xE0A47A, alpha: 0.18),
                    accent: accent,
                    hselFg: hexColor(0x1C1917),
                    hselMuted: hexColor(0x2E2824, alpha: 0.88),
                    text: hexColor(0xF5EFE6),
                    muted: hexColor(0xC5B9AB),
                    comment: hexColor(0xA89A8B),
                    sheen: sheen,
                    sheenAlpha: sheenAlpha,
                    chipBg: accent.withAlphaComponent(chipBgAlpha),
                    chipBorder: accent.withAlphaComponent(chipBorderAlpha),
                    chipText: accent
                )
            case .ink:
                let accent = hexColor(0x4CC2FF)
                let rimAlpha: CGFloat = 0.20
                return JyutThemePalette(
                    preset: .ink,
                    isSystem: false,
                    isDark: true,
                    bgTop: hexColor(0x141414),
                    bgBot: hexColor(0x0B0B0B),
                    glassTintAlpha: 0.30,
                    glassOverlayTopAlpha: 0.36,
                    glassOverlayBotAlpha: 0.46,
                    legacyOverlayAlpha: 0.76,
                    border: hexColor(0x4E4E4E),
                    borderSolid: hexColor(0x424242),
                    rim: hexColor(0xFFFFFF, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
                    divider: hexColor(0xFFFFFF, alpha: 0.18),
                    hover: hexColor(0xFFFFFF, alpha: 0.12),
                    hovBorder: hexColor(0xFFFFFF, alpha: 0.24),
                    vsel: hexColor(0x4CC2FF, alpha: 0.22),
                    accent: accent,
                    hselFg: hexColor(0x000000),
                    hselMuted: hexColor(0x141414, alpha: 0.90),
                    text: hexColor(0xFFFFFF),
                    muted: hexColor(0xD0D0D0),
                    comment: hexColor(0xB4B4B4),
                    sheen: sheen,
                    sheenAlpha: sheenAlpha,
                    chipBg: accent.withAlphaComponent(chipBgAlpha),
                    chipBorder: accent.withAlphaComponent(chipBorderAlpha),
                    chipText: accent
                )
            }
        } else {
            switch preset {
            case .system:
                let (hselFg, hselMuted) = autoSelFg(osAccent)
                let rimAlpha: CGFloat = 0.80
                return JyutThemePalette(
                    preset: .system,
                    isSystem: true,
                    isDark: false,
                    bgTop: hexColor(0xFFFFFF),
                    bgBot: hexColor(0xF4F4F4),
                    glassTintAlpha: 0.0,
                    glassOverlayTopAlpha: 0.10,
                    glassOverlayBotAlpha: 0.18,
                    legacyOverlayAlpha: 0.68,
                    border: hexColor(0xCECECE),
                    borderSolid: hexColor(0xD2D2D2),
                    rim: hexColor(0xFFFFFF, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
                    divider: hexColor(0x000000, alpha: 0.09),
                    hover: hexColor(0x000000, alpha: 0.05),
                    hovBorder: hexColor(0x000000, alpha: 0.08),
                    vsel: osAccent.withAlphaComponent(0.12),
                    accent: osAccent,
                    hselFg: hselFg,
                    hselMuted: hselMuted,
                    text: hexColor(0x1A1A1A),
                    muted: hexColor(0x5A5A5A),
                    comment: hexColor(0x707070),
                    sheen: sheen,
                    sheenAlpha: sheenAlpha,
                    chipBg: osAccent.withAlphaComponent(chipBgAlpha),
                    chipBorder: osAccent.withAlphaComponent(chipBorderAlpha),
                    chipText: osAccent
                )
            case .slate:
                let accent = hexColor(0x2563EB)
                let rimAlpha: CGFloat = 0.84
                return JyutThemePalette(
                    preset: .slate,
                    isSystem: false,
                    isDark: false,
                    bgTop: hexColor(0xF8FBFF),
                    bgBot: hexColor(0xEBF2FA),
                    glassTintAlpha: 0.18,
                    glassOverlayTopAlpha: 0.24,
                    glassOverlayBotAlpha: 0.34,
                    legacyOverlayAlpha: 0.70,
                    border: hexColor(0xB8CBE2),
                    borderSolid: hexColor(0xC0D2E6),
                    rim: hexColor(0xFFFFFF, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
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
                    sheenAlpha: sheenAlpha,
                    chipBg: accent.withAlphaComponent(chipBgAlpha),
                    chipBorder: accent.withAlphaComponent(chipBorderAlpha),
                    chipText: accent
                )
            case .nord:
                let accent = hexColor(0x5E81AC)
                let rimAlpha: CGFloat = 0.84
                return JyutThemePalette(
                    preset: .nord,
                    isSystem: false,
                    isDark: false,
                    bgTop: hexColor(0xF5F7FA),
                    bgBot: hexColor(0xE5E9F0),
                    glassTintAlpha: 0.20,
                    glassOverlayTopAlpha: 0.26,
                    glassOverlayBotAlpha: 0.36,
                    legacyOverlayAlpha: 0.72,
                    border: hexColor(0xBEC8D6),
                    borderSolid: hexColor(0xC5CEDB),
                    rim: hexColor(0xFFFFFF, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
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
                    sheenAlpha: sheenAlpha,
                    chipBg: accent.withAlphaComponent(chipBgAlpha),
                    chipBorder: accent.withAlphaComponent(chipBorderAlpha),
                    chipText: accent
                )
            case .paper:
                let accent = hexColor(0xB45309)
                let rimAlpha: CGFloat = 0.86
                return JyutThemePalette(
                    preset: .paper,
                    isSystem: false,
                    isDark: false,
                    bgTop: hexColor(0xFBF8F1),
                    bgBot: hexColor(0xF2ECE0),
                    glassTintAlpha: 0.20,
                    glassOverlayTopAlpha: 0.26,
                    glassOverlayBotAlpha: 0.36,
                    legacyOverlayAlpha: 0.74,
                    border: hexColor(0xD4C8B4),
                    borderSolid: hexColor(0xD8CCB9),
                    rim: hexColor(0xFFFDF8, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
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
                    sheenAlpha: sheenAlpha,
                    chipBg: accent.withAlphaComponent(chipBgAlpha),
                    chipBorder: accent.withAlphaComponent(chipBorderAlpha),
                    chipText: accent
                )
            case .ink:
                let accent = hexColor(0x005FB8)
                let rimAlpha: CGFloat = 0.96
                return JyutThemePalette(
                    preset: .ink,
                    isSystem: false,
                    isDark: false,
                    bgTop: hexColor(0xFFFFFF),
                    bgBot: hexColor(0xF5F5F5),
                    glassTintAlpha: 0.26,
                    glassOverlayTopAlpha: 0.34,
                    glassOverlayBotAlpha: 0.44,
                    legacyOverlayAlpha: 0.80,
                    border: hexColor(0xA6A6A6),
                    borderSolid: hexColor(0xB0B0B0),
                    rim: hexColor(0xFFFFFF, alpha: rimAlpha),
                    rimAlpha: rimAlpha,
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
                    sheenAlpha: sheenAlpha,
                    chipBg: accent.withAlphaComponent(chipBgAlpha),
                    chipBorder: accent.withAlphaComponent(chipBorderAlpha),
                    chipText: accent
                )
            }
        }
    }
}

func resolveCandidatePalette(
    themeId: String,
    densityId: String,
    isDark: Bool
) -> (palette: JyutThemePalette, metrics: JyutDensityMetrics) {
    JyutThemeTokens.resolveCandidatePalette(themeId: themeId, densityId: densityId, isDark: isDark)
}
