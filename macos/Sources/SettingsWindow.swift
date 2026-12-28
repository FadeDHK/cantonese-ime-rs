import AppKit
import SwiftUI
import UniformTypeIdentifiers

// MARK: - Config & Normalization

struct AppOptionConfig: Codable, Equatable {
    var ascii_mode: Bool
}

enum JyutConfigNormalization {
    static let validThemes: [(id: String, label: String)] = [
        ("system", "跟隨系統"),
        ("slate", "石板深藍"),
        ("nord", "北歐極光"),
        ("paper", "紙墨清雅"),
        ("ink", "純黑高對比"),
    ]

    static func theme(_ raw: String) -> String {
        switch raw {
        case "slate", "nord", "paper", "ink":
            return raw
        default:
            return "system"
        }
    }

    static func density(_ raw: String) -> String {
        raw == "compact" ? "compact" : "comfortable"
    }

    static func layout(_ raw: String) -> String {
        raw == "vertical" ? "vertical" : "horizontal"
    }
}

struct JyutConfig: Codable, Equatable {
    var page_size: Int = 8
    var emoji_enabled: Bool = true
    var prediction_enabled: Bool = true
    var hk_variants_enabled: Bool = true
    var shift_switch: Bool = true
    var auto_space_ttl_secs: Int = 10
    var candidate_layout: String = "horizontal"
    var candidate_theme: String = "system"
    var candidate_density: String = "comfortable"
    var font_size: Int = 16
    var full_width_punct: Bool = true
    var simplified_chinese: Bool = false
    var show_jyutping_hint: Bool = false
    var caps_lock_switch: Bool = false
    var win_backdrop_acrylic: Bool = false
    var sync_dir: String? = nil
    var device_id: String = "mac-main"
    var auto_sync_enabled: Bool = true
    var auto_sync_interval_secs: Int = 300
    var gdrive_client_id: String? = nil
    var gdrive_client_secret: String? = nil
    var updated_at: Int64 = 0
    var app_options: [String: AppOptionConfig] = JyutConfig.defaultAppOptions

    init() {}

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        page_size = max(5, min(8, try c.decodeIfPresent(Int.self, forKey: .page_size) ?? 8))
        emoji_enabled = try c.decodeIfPresent(Bool.self, forKey: .emoji_enabled) ?? true
        prediction_enabled = try c.decodeIfPresent(Bool.self, forKey: .prediction_enabled) ?? true
        hk_variants_enabled = try c.decodeIfPresent(Bool.self, forKey: .hk_variants_enabled) ?? true
        shift_switch = try c.decodeIfPresent(Bool.self, forKey: .shift_switch) ?? true
        auto_space_ttl_secs = max(3, min(30, try c.decodeIfPresent(Int.self, forKey: .auto_space_ttl_secs) ?? 10))
        let rawLayout = try c.decodeIfPresent(String.self, forKey: .candidate_layout) ?? "horizontal"
        candidate_layout = JyutConfigNormalization.layout(rawLayout)
        let rawTheme = try c.decodeIfPresent(String.self, forKey: .candidate_theme) ?? "system"
        candidate_theme = JyutConfigNormalization.theme(rawTheme)
        let rawDensity = try c.decodeIfPresent(String.self, forKey: .candidate_density) ?? "comfortable"
        candidate_density = JyutConfigNormalization.density(rawDensity)
        font_size = max(13, min(24, try c.decodeIfPresent(Int.self, forKey: .font_size) ?? 16))
        full_width_punct = try c.decodeIfPresent(Bool.self, forKey: .full_width_punct) ?? true
        simplified_chinese = try c.decodeIfPresent(Bool.self, forKey: .simplified_chinese) ?? false
        show_jyutping_hint = try c.decodeIfPresent(Bool.self, forKey: .show_jyutping_hint) ?? false
        caps_lock_switch = try c.decodeIfPresent(Bool.self, forKey: .caps_lock_switch) ?? false
        win_backdrop_acrylic = try c.decodeIfPresent(Bool.self, forKey: .win_backdrop_acrylic) ?? false
        sync_dir = try c.decodeIfPresent(String.self, forKey: .sync_dir)
        device_id = try c.decodeIfPresent(String.self, forKey: .device_id) ?? "mac-main"
        auto_sync_enabled = try c.decodeIfPresent(Bool.self, forKey: .auto_sync_enabled) ?? true
        auto_sync_interval_secs = try c.decodeIfPresent(Int.self, forKey: .auto_sync_interval_secs) ?? 300
        gdrive_client_id = try c.decodeIfPresent(String.self, forKey: .gdrive_client_id)
        gdrive_client_secret = try c.decodeIfPresent(String.self, forKey: .gdrive_client_secret)
        updated_at = try c.decodeIfPresent(Int64.self, forKey: .updated_at) ?? 0
        app_options = try c.decodeIfPresent([String: AppOptionConfig].self, forKey: .app_options) ?? JyutConfig.defaultAppOptions
    }

    static let defaultAppOptions: [String: AppOptionConfig] = [
        "com.apple.Terminal": AppOptionConfig(ascii_mode: true),
        "com.googlecode.iterm2": AppOptionConfig(ascii_mode: true),
        "dev.warp.Warp-Stable": AppOptionConfig(ascii_mode: true),
        "com.mitchellh.ghostty": AppOptionConfig(ascii_mode: true),
        "org.alacritty": AppOptionConfig(ascii_mode: true),
        "net.kovidgoyal.kitty": AppOptionConfig(ascii_mode: true),
        "com.microsoft.VSCode": AppOptionConfig(ascii_mode: true),
        "com.todesktop.230313mzl4w4u92": AppOptionConfig(ascii_mode: true),
        "com.apple.dt.Xcode": AppOptionConfig(ascii_mode: true),
        "com.apple.Spotlight": AppOptionConfig(ascii_mode: true),
        "com.raycast.macos": AppOptionConfig(ascii_mode: true),
        "com.runningwithcrayons.Alfred": AppOptionConfig(ascii_mode: true),
        "org.vim.MacVim": AppOptionConfig(ascii_mode: true),
        "windowsterminal.exe": AppOptionConfig(ascii_mode: true),
        "cmd.exe": AppOptionConfig(ascii_mode: true),
        "powershell.exe": AppOptionConfig(ascii_mode: true),
        "pwsh.exe": AppOptionConfig(ascii_mode: true),
        "code.exe": AppOptionConfig(ascii_mode: true),
        "cursor.exe": AppOptionConfig(ascii_mode: true),
        "wezterm-gui.exe": AppOptionConfig(ascii_mode: true),
        "alacritty.exe": AppOptionConfig(ascii_mode: true),
        "wt.exe": AppOptionConfig(ascii_mode: true),
        "git-bash.exe": AppOptionConfig(ascii_mode: true),
        "idea64.exe": AppOptionConfig(ascii_mode: true),
        "nvim.exe": AppOptionConfig(ascii_mode: true),
        "mstsc.exe": AppOptionConfig(ascii_mode: true),
    ]

    static var userDir: URL {
        let dir = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)
            .first!
            .appendingPathComponent("JyutIME")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    static var configURL: URL {
        userDir.appendingPathComponent("config.json")
    }

    static var customWordsURL: URL {
        userDir.appendingPathComponent("custom_words.json")
    }

    static func load() -> JyutConfig {
        let url = configURL
        guard let data = try? Data(contentsOf: url),
              let cfg = try? JSONDecoder().decode(JyutConfig.self, from: data) else {
            return JyutConfig()
        }
        return cfg
    }

    mutating func save() {
        updated_at = Int64(Date().timeIntervalSince1970)
        font_size = max(13, min(24, font_size))
        page_size = max(5, min(8, page_size))
        auto_space_ttl_secs = max(3, min(30, auto_space_ttl_secs))
        candidate_layout = JyutConfigNormalization.layout(candidate_layout)
        candidate_theme = JyutConfigNormalization.theme(candidate_theme)
        candidate_density = JyutConfigNormalization.density(candidate_density)

        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        guard let data = try? encoder.encode(self) else { return }
        let url = Self.configURL
        let tmp = url.appendingPathExtension("tmp")
        do {
            try data.write(to: tmp, options: .atomic)
            if FileManager.default.fileExists(atPath: url.path) {
                _ = try FileManager.default.replaceItemAt(url, withItemAt: tmp)
            } else {
                try FileManager.default.moveItem(at: tmp, to: url)
            }
            _ = RustEngine.shared.reloadConfig()
        } catch {
            try? data.write(to: url, options: .atomic)
            _ = RustEngine.shared.reloadConfig()
        }
    }
}

struct CustomWordItem: Codable, Equatable, Identifiable {
    var code: String
    var text: String
    var weight: Int = 500_000
    var updated_at: Int64 = 0
    var deleted: Bool = false

    var id: String { "\(code)\t\(text)" }
}

struct CustomWordsFile: Codable {
    var entries: [CustomWordItem] = []

    static func load() -> CustomWordsFile {
        let url = JyutConfig.customWordsURL
        guard let data = try? Data(contentsOf: url),
              let cw = try? JSONDecoder().decode(CustomWordsFile.self, from: data) else {
            return CustomWordsFile()
        }
        return cw
    }

    func save() {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        guard let data = try? encoder.encode(self) else { return }
        let url = JyutConfig.customWordsURL
        let tmp = url.appendingPathExtension("tmp")
        do {
            try data.write(to: tmp, options: .atomic)
            if FileManager.default.fileExists(atPath: url.path) {
                _ = try FileManager.default.replaceItemAt(url, withItemAt: tmp)
            } else {
                try FileManager.default.moveItem(at: tmp, to: url)
            }
            _ = RustEngine.shared.reloadCustomWords()
        } catch {
            try? data.write(to: url, options: .atomic)
            _ = RustEngine.shared.reloadCustomWords()
        }
    }
}

// MARK: - Navigation, Backdrop, Toast & Theme Tokens

enum SettingsSection: String, CaseIterable, Identifiable {
    case appearance = "外觀與主題"
    case typing = "輸入與智能"
    case sync = "雲端同步"
    case customWords = "自訂詞條"
    case userDb = "學習詞庫"
    case apps = "預設英文程式"

    var id: String { rawValue }

    var symbol: String {
        switch self {
        case .appearance: return "paintpalette"
        case .typing: return "keyboard"
        case .sync: return "icloud"
        case .customWords: return "text.badge.plus"
        case .userDb: return "books.vertical"
        case .apps: return "square.grid.2x2"
        }
    }
}

enum PreviewBackdrop: String, CaseIterable, Identifiable {
    case dark = "深色桌面"
    case light = "淺色桌面"
    case wallpaper = "彩色桌布"

    var id: String { rawValue }
}

enum UserDbFilter: Int, CaseIterable, Identifiable {
    case all = 0
    case phrases = 1
    case bigrams = 2

    var id: Int { rawValue }

    var label: String {
        switch self {
        case .all: return "全部"
        case .phrases: return "常用詞"
        case .bigrams: return "語境 Bigram"
        }
    }

    var filterBigramArg: Bool? {
        switch self {
        case .all: return nil
        case .phrases: return false
        case .bigrams: return true
        }
    }
}

enum SettingsToastKind {
    case info
    case success
    case error

    var symbol: String {
        switch self {
        case .info: return "info.circle.fill"
        case .success: return "checkmark.circle.fill"
        case .error: return "exclamationmark.triangle.fill"
        }
    }

    var tint: Color {
        switch self {
        case .info: return .accentColor
        case .success: return Color(red: 0.20, green: 0.72, blue: 0.34)
        case .error: return Color(red: 0.90, green: 0.28, blue: 0.26)
        }
    }
}

struct SettingsToast: Equatable {
    let id = UUID()
    let message: String
    let kind: SettingsToastKind
}

struct PreviewThemeTokens {
    let bgTop: Color
    let bgBot: Color
    let borderSolid: Color
    let rim: Color
    let divider: Color
    let hoverFill: Color
    let hoverBorder: Color
    let vsel: Color
    let accent: Color
    let hselFg: Color
    let hselMuted: Color
    let text: Color
    let muted: Color
    let comment: Color
    let chipBg: Color
    let chipBorder: Color
    let chipText: Color
    let sheenAlpha: Double

    static func rgb(_ r: Int, _ g: Int, _ b: Int, _ a: Double = 1.0) -> Color {
        Color(.sRGB, red: Double(r) / 255.0, green: Double(g) / 255.0, blue: Double(b) / 255.0, opacity: a)
    }

    static func systemAccentColor() -> (color: Color, isLight: Bool) {
        let ns = NSColor.controlAccentColor.usingColorSpace(.sRGB)
            ?? NSColor(srgbRed: 0.0, green: 0.48, blue: 1.0, alpha: 1.0)
        let r = Double(ns.redComponent)
        let g = Double(ns.greenComponent)
        let b = Double(ns.blueComponent)
        let lum = 0.299 * r + 0.587 * g + 0.114 * b
        return (Color(.sRGB, red: r, green: g, blue: b, opacity: 1.0), lum > 0.62)
    }

    static func resolve(themeId: String, isDark: Bool) -> PreviewThemeTokens {
        func makeChip(_ accent: Color, dark: Bool) -> (Color, Color, Color) {
            (accent.opacity(dark ? 0.16 : 0.12), accent.opacity(0.30), accent)
        }

        if isDark {
            switch themeId {
            case "slate":
                let accent = rgb(0x7C, 0xC4, 0xFA)
                let (cBg, cBd, cFg) = makeChip(accent, dark: true)
                return PreviewThemeTokens(
                    bgTop: rgb(0x24, 0x30, 0x40),
                    bgBot: rgb(0x1C, 0x26, 0x34),
                    borderSolid: rgb(0x3B, 0x4E, 0x66),
                    rim: rgb(0xDC, 0xEA, 0xFF, 0.12),
                    divider: rgb(0x9D, 0xB7, 0xD8, 0.14),
                    hoverFill: rgb(0xDC, 0xEA, 0xFF, 0.09),
                    hoverBorder: rgb(0x9D, 0xB7, 0xD8, 0.16),
                    vsel: rgb(0x7C, 0xC4, 0xFA, 0.16),
                    accent: accent,
                    hselFg: rgb(0x0D, 0x11, 0x17),
                    hselMuted: rgb(0x1E, 0x26, 0x30, 0.88),
                    text: rgb(0xEF, 0xF4, 0xFA),
                    muted: rgb(0xA9, 0xBA, 0xCF),
                    comment: rgb(0x84, 0x99, 0xB3),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.20
                )
            case "nord":
                let accent = rgb(0x88, 0xC0, 0xD0)
                let (cBg, cBd, cFg) = makeChip(accent, dark: true)
                return PreviewThemeTokens(
                    bgTop: rgb(0x3B, 0x42, 0x52),
                    bgBot: rgb(0x2E, 0x34, 0x40),
                    borderSolid: rgb(0x4C, 0x56, 0x6A),
                    rim: rgb(0xEC, 0xEF, 0xF4, 0.11),
                    divider: rgb(0xD8, 0xDE, 0xE9, 0.13),
                    hoverFill: rgb(0x43, 0x4C, 0x5E, 0.85),
                    hoverBorder: rgb(0x61, 0x6E, 0x88, 0.45),
                    vsel: rgb(0x88, 0xC0, 0xD0, 0.18),
                    accent: accent,
                    hselFg: rgb(0x0D, 0x11, 0x17),
                    hselMuted: rgb(0x1E, 0x26, 0x30, 0.88),
                    text: rgb(0xEC, 0xEF, 0xF4),
                    muted: rgb(0xB8, 0xC1, 0xD1),
                    comment: rgb(0x93, 0xA1, 0xB8),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.20
                )
            case "paper":
                let accent = rgb(0xE0, 0xA4, 0x7A)
                let (cBg, cBd, cFg) = makeChip(accent, dark: true)
                return PreviewThemeTokens(
                    bgTop: rgb(0x30, 0x2B, 0x26),
                    bgBot: rgb(0x26, 0x21, 0x1D),
                    borderSolid: rgb(0x4A, 0x42, 0x3A),
                    rim: rgb(0xF5, 0xE9, 0xDA, 0.10),
                    divider: rgb(0xE8, 0xDC, 0xCD, 0.12),
                    hoverFill: rgb(0xF5, 0xE9, 0xDA, 0.08),
                    hoverBorder: rgb(0xE8, 0xDC, 0xCD, 0.14),
                    vsel: rgb(0xE0, 0xA4, 0x7A, 0.18),
                    accent: accent,
                    hselFg: rgb(0x1C, 0x19, 0x17),
                    hselMuted: rgb(0x2E, 0x28, 0x24, 0.88),
                    text: rgb(0xF5, 0xEF, 0xE6),
                    muted: rgb(0xBD, 0xB1, 0xA3),
                    comment: rgb(0x9C, 0x8E, 0x7F),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.20
                )
            case "ink":
                let accent = rgb(0x4C, 0xC2, 0xFF)
                let (cBg, cBd, cFg) = makeChip(accent, dark: true)
                return PreviewThemeTokens(
                    bgTop: rgb(0x14, 0x14, 0x14),
                    bgBot: rgb(0x0B, 0x0B, 0x0B),
                    borderSolid: rgb(0x38, 0x38, 0x38),
                    rim: Color.white.opacity(0.18),
                    divider: Color.white.opacity(0.18),
                    hoverFill: Color.white.opacity(0.12),
                    hoverBorder: Color.white.opacity(0.24),
                    vsel: rgb(0x4C, 0xC2, 0xFF, 0.22),
                    accent: accent,
                    hselFg: .black,
                    hselMuted: rgb(0x14, 0x14, 0x14, 0.90),
                    text: .white,
                    muted: rgb(0xC8, 0xC8, 0xC8),
                    comment: rgb(0xA6, 0xA6, 0xA6),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.20
                )
            default:
                let sys = systemAccentColor()
                let accent = sys.color
                let hselFg = sys.isLight ? rgb(0x0D, 0x11, 0x17) : .white
                let hselMuted = sys.isLight ? rgb(0x1E, 0x26, 0x30, 0.88) : rgb(0xE8, 0xE8, 0xE8, 0.92)
                let (cBg, cBd, cFg) = makeChip(accent, dark: true)
                return PreviewThemeTokens(
                    bgTop: rgb(0x2F, 0x2F, 0x2F),
                    bgBot: rgb(0x27, 0x27, 0x27),
                    borderSolid: rgb(0x45, 0x45, 0x45),
                    rim: Color.white.opacity(0.11),
                    divider: Color.white.opacity(0.11),
                    hoverFill: Color.white.opacity(0.08),
                    hoverBorder: Color.white.opacity(0.10),
                    vsel: Color.white.opacity(0.11),
                    accent: accent,
                    hselFg: hselFg,
                    hselMuted: hselMuted,
                    text: rgb(0xF5, 0xF5, 0xF5),
                    muted: rgb(0xB0, 0xB0, 0xB0),
                    comment: rgb(0x92, 0x92, 0x92),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.20
                )
            }
        } else {
            switch themeId {
            case "slate":
                let accent = rgb(0x25, 0x63, 0xEB)
                let (cBg, cBd, cFg) = makeChip(accent, dark: false)
                return PreviewThemeTokens(
                    bgTop: rgb(0xF8, 0xFB, 0xFF),
                    bgBot: rgb(0xEB, 0xF2, 0xFA),
                    borderSolid: rgb(0xC4, 0xD4, 0xE8),
                    rim: Color.white.opacity(0.88),
                    divider: rgb(0x1E, 0x3A, 0x5F, 0.10),
                    hoverFill: rgb(0x1E, 0x3A, 0x5F, 0.06),
                    hoverBorder: rgb(0x25, 0x63, 0xEB, 0.18),
                    vsel: rgb(0x25, 0x63, 0xEB, 0.11),
                    accent: accent,
                    hselFg: .white,
                    hselMuted: rgb(0xE6, 0xEE, 0xFF, 0.92),
                    text: rgb(0x0F, 0x17, 0x2A),
                    muted: rgb(0x47, 0x55, 0x69),
                    comment: rgb(0x64, 0x74, 0x8B),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.28
                )
            case "nord":
                let accent = rgb(0x5E, 0x81, 0xAC)
                let (cBg, cBd, cFg) = makeChip(accent, dark: false)
                return PreviewThemeTokens(
                    bgTop: rgb(0xF5, 0xF7, 0xFA),
                    bgBot: rgb(0xE5, 0xE9, 0xF0),
                    borderSolid: rgb(0xC8, 0xD0, 0xDC),
                    rim: Color.white.opacity(0.88),
                    divider: rgb(0x2E, 0x34, 0x40, 0.10),
                    hoverFill: rgb(0x2E, 0x34, 0x40, 0.06),
                    hoverBorder: rgb(0x5E, 0x81, 0xAC, 0.22),
                    vsel: rgb(0x5E, 0x81, 0xAC, 0.13),
                    accent: accent,
                    hselFg: .white,
                    hselMuted: rgb(0xE5, 0xEB, 0xF2, 0.92),
                    text: rgb(0x2E, 0x34, 0x40),
                    muted: rgb(0x4C, 0x56, 0x6A),
                    comment: rgb(0x6B, 0x76, 0x8B),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.28
                )
            case "paper":
                let accent = rgb(0xB4, 0x53, 0x09)
                let (cBg, cBd, cFg) = makeChip(accent, dark: false)
                return PreviewThemeTokens(
                    bgTop: rgb(0xFB, 0xF8, 0xF1),
                    bgBot: rgb(0xF2, 0xEC, 0xE0),
                    borderSolid: rgb(0xDC, 0xD2, 0xC0),
                    rim: rgb(0xFF, 0xFD, 0xF8, 0.92),
                    divider: rgb(0x44, 0x40, 0x3C, 0.11),
                    hoverFill: rgb(0x44, 0x40, 0x3C, 0.06),
                    hoverBorder: rgb(0xB4, 0x53, 0x09, 0.18),
                    vsel: rgb(0xB4, 0x53, 0x09, 0.11),
                    accent: accent,
                    hselFg: .white,
                    hselMuted: rgb(0xFC, 0xEE, 0xE2, 0.92),
                    text: rgb(0x1C, 0x19, 0x17),
                    muted: rgb(0x57, 0x53, 0x4E),
                    comment: rgb(0x78, 0x71, 0x6C),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.28
                )
            case "ink":
                let accent = rgb(0x00, 0x5F, 0xB8)
                let (cBg, cBd, cFg) = makeChip(accent, dark: false)
                return PreviewThemeTokens(
                    bgTop: .white,
                    bgBot: rgb(0xF5, 0xF5, 0xF5),
                    borderSolid: rgb(0xB8, 0xB8, 0xB8),
                    rim: .white,
                    divider: Color.black.opacity(0.14),
                    hoverFill: Color.black.opacity(0.08),
                    hoverBorder: Color.black.opacity(0.22),
                    vsel: rgb(0x00, 0x5F, 0xB8, 0.13),
                    accent: accent,
                    hselFg: .white,
                    hselMuted: rgb(0xE5, 0xF0, 0xFA, 0.94),
                    text: .black,
                    muted: rgb(0x3D, 0x3D, 0x3D),
                    comment: rgb(0x59, 0x59, 0x59),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.28
                )
            default:
                let sys = systemAccentColor()
                let accent = sys.color
                let hselFg = sys.isLight ? rgb(0x0D, 0x11, 0x17) : .white
                let hselMuted = sys.isLight ? rgb(0x1E, 0x26, 0x30, 0.88) : rgb(0xE8, 0xE8, 0xE8, 0.92)
                let (cBg, cBd, cFg) = makeChip(accent, dark: false)
                return PreviewThemeTokens(
                    bgTop: .white,
                    bgBot: rgb(0xF4, 0xF4, 0xF4),
                    borderSolid: rgb(0xD6, 0xD6, 0xD6),
                    rim: Color.white.opacity(0.90),
                    divider: Color.black.opacity(0.09),
                    hoverFill: Color.black.opacity(0.05),
                    hoverBorder: Color.black.opacity(0.08),
                    vsel: accent.opacity(0.12),
                    accent: accent,
                    hselFg: hselFg,
                    hselMuted: hselMuted,
                    text: rgb(0x1A, 0x1A, 0x1A),
                    muted: rgb(0x5F, 0x5F, 0x5F),
                    comment: rgb(0x7A, 0x7A, 0x7A),
                    chipBg: cBg,
                    chipBorder: cBd,
                    chipText: cFg,
                    sheenAlpha: 0.28
                )
            }
        }
    }
}

struct PreviewDensityMetrics {
    let padX: CGFloat
    let padY: CGFloat
    let pillPX: CGFloat
    let pillPY: CGFloat
    let pillGap: CGFloat
    let rowGapV: CGFloat
    let rowHAdd: CGFloat
    let popupRadius: CGFloat
    let pillRadius: CGFloat
    let lblTxtGapH: CGFloat
    let lblTxtGapV: CGFloat
    let cmtGapH: CGFloat
    let chipPX: CGFloat
    let chipGap: CGFloat
    let accentBarW: CGFloat
    let vertBarRatio: CGFloat

    static func resolve(_ density: String) -> PreviewDensityMetrics {
        if density == "compact" {
            return PreviewDensityMetrics(
                padX: 8,
                padY: 6,
                pillPX: 6,
                pillPY: 2,
                pillGap: 3,
                rowGapV: 1,
                rowHAdd: 7,
                popupRadius: 8,
                pillRadius: 4,
                lblTxtGapH: 4,
                lblTxtGapV: 5,
                cmtGapH: 4,
                chipPX: 4,
                chipGap: 3,
                accentBarW: 3,
                vertBarRatio: 0.56
            )
        }
        return PreviewDensityMetrics(
            padX: 12,
            padY: 9,
            pillPX: 9,
            pillPY: 4,
            pillGap: 5,
            rowGapV: 2,
            rowHAdd: 12,
            popupRadius: 10,
            pillRadius: 6,
            lblTxtGapH: 5,
            lblTxtGapV: 7,
            cmtGapH: 5,
            chipPX: 6,
            chipGap: 4,
            accentBarW: 3,
            vertBarRatio: 0.56
        )
    }
}

struct ResolvedAppMeta {
    let displayName: String
    let icon: NSImage?
    let isWindowsExe: Bool
}

// MARK: - ViewModel

final class SettingsViewModel: ObservableObject {
    @Published var selectedSection: SettingsSection = .appearance
    @Published var previewBackdrop: PreviewBackdrop = .wallpaper
    @Published var previewSelectedIndex: Int = 0
    @Published var hoveredThemeId: String? = nil
    @Published var config: JyutConfig
    @Published var customWords: CustomWordsFile
    @Published var statusMessage: String = ""
    @Published var wordStatusMessage: String = ""
    @Published var newAppId: String = ""
    @Published var appSearch: String = ""
    @Published var wordSearch: String = ""
    @Published var newWordCode: String = ""
    @Published var newWordText: String = ""
    @Published var editingOriginal: CustomWordItem? = nil
    @Published var sandboxText: String = ""

    @Published var gdriveConnected: Bool = false
    @Published var gdriveEmail: String? = nil
    @Published var hasBuiltinClientId: Bool = false
    @Published var showAdvancedOAuth: Bool = false
    @Published var gdriveClientId: String = ""
    @Published var gdriveClientSecret: String = ""
    @Published var isBusy: Bool = false
    @Published var lastSyncText: String = "尚未同步"

    @Published var stats: UserDbStats = UserDbStats(phrases: 0, bigrams: 0, custom_words: 0)
    @Published var userDbSearch: String = ""
    @Published var userDbFilter: UserDbFilter = .all
    @Published var userDbEntries: [UserDbRow] = []
    @Published var showClearConfirm: Bool = false

    @Published var checkingUpdate: Bool = false
    @Published var updateInfo: UpdateCheckResult? = nil
    @Published var updateStatus: String = ""

    @Published var toast: SettingsToast? = nil

    private var toastDismissWorkItem: DispatchWorkItem?
    private var appMetaCache: [String: ResolvedAppMeta] = [:]
    private var syncObserver: NSObjectProtocol?
    private var configObserver: NSObjectProtocol?

    private static let windowsLabels: [String: String] = [
        "windowsterminal.exe": "Windows 終端機",
        "wt.exe": "Windows 終端機",
        "cmd.exe": "命令提示字元",
        "powershell.exe": "PowerShell",
        "pwsh.exe": "PowerShell 7",
        "code.exe": "Visual Studio Code",
        "cursor.exe": "Cursor",
        "wezterm-gui.exe": "WezTerm",
        "alacritty.exe": "Alacritty",
        "git-bash.exe": "Git Bash",
        "idea64.exe": "IntelliJ IDEA",
        "nvim.exe": "Neovim",
        "mstsc.exe": "遠端桌面連線",
    ]

    init() {
        let cfg = JyutConfig.load()
        config = cfg
        customWords = CustomWordsFile.load()
        gdriveClientId = cfg.gdrive_client_id ?? ""
        gdriveClientSecret = cfg.gdrive_client_secret ?? ""
        refreshGDriveStatus()
        refreshStats()
        refreshUserDbEntries()
        refreshLastSyncText()
        syncObserver = NotificationCenter.default.addObserver(
            forName: Notification.Name("JyutIMEDidSync"),
            object: nil,
            queue: .main
        ) { [weak self] note in
            self?.refreshLastSyncText()
            self?.reloadFromDisk(showToast: false)
            if let msg = note.object as? String, !msg.isEmpty {
                self?.statusMessage = msg
                self?.showToast(msg, kind: .success)
            }
        }
        configObserver = NotificationCenter.default.addObserver(
            forName: Notification.Name("JyutIMEConfigDidChange"),
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.reloadFromDisk(showToast: false)
        }
    }

    deinit {
        toastDismissWorkItem?.cancel()
        if let obs = syncObserver {
            NotificationCenter.default.removeObserver(obs)
        }
        if let obs = configObserver {
            NotificationCenter.default.removeObserver(obs)
        }
    }

    func showToast(_ message: String, kind: SettingsToastKind = .info) {
        toastDismissWorkItem?.cancel()
        let item = SettingsToast(message: message, kind: kind)
        withAnimation(.spring(response: 0.28, dampingFraction: 0.85)) {
            toast = item
        }
        let work = DispatchWorkItem { [weak self] in
            guard let self = self, self.toast?.id == item.id else { return }
            withAnimation(.easeOut(duration: 0.35)) {
                self.toast = nil
            }
        }
        toastDismissWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.8, execute: work)
    }

    func reloadFromDisk(showToast shouldToast: Bool = false) {
        _ = RustEngine.shared.reloadConfig()
        _ = RustEngine.shared.reloadCustomWords()
        let cfg = JyutConfig.load()
        config = cfg
        customWords = CustomWordsFile.load()
        gdriveClientId = cfg.gdrive_client_id ?? ""
        gdriveClientSecret = cfg.gdrive_client_secret ?? ""
        refreshGDriveStatus()
        refreshStats()
        refreshUserDbEntries()
        refreshLastSyncText()
        if shouldToast {
            showToast("已重新載入設定與詞庫。", kind: .success)
        }
    }

    func refreshGDriveStatus() {
        let st = RustEngine.shared.gdriveStatus()
        gdriveConnected = st.connected
        gdriveEmail = st.email
        hasBuiltinClientId = st.has_builtin_client_id ?? false
    }

    func refreshStats() {
        stats = RustEngine.shared.userdbStats()
    }

    func refreshUserDbEntries() {
        let q = userDbSearch.trimmingCharacters(in: .whitespacesAndNewlines)
        userDbEntries = RustEngine.shared.listUserDbEntries(
            query: q,
            filterBigram: userDbFilter.filterBigramArg
        )
    }

    func removeUserDbEntry(_ row: UserDbRow) {
        if RustEngine.shared.removeUserDbEntry(rawKey: row.raw_key) {
            refreshStats()
            refreshUserDbEntries()
            showToast("已忘記「\(row.text)」（寫入墓碑防復活）。", kind: .info)
        } else {
            showToast("無法刪除「\(row.text)」。", kind: .error)
        }
    }

    func clearLearningHistory() {
        if RustEngine.shared.clearUserDb() {
            refreshStats()
            refreshUserDbEntries()
            statusMessage = "已清除本機學習紀錄。"
            showToast("已清除本機學習紀錄。", kind: .info)
        } else {
            showToast("清除學習紀錄失敗。", kind: .error)
        }
    }

    func checkForUpdates() {
        guard !checkingUpdate else { return }
        checkingUpdate = true
        updateStatus = "正在檢查最新版本…"
        DispatchQueue.global(qos: .userInitiated).async {
            let result = RustEngine.shared.checkUpdates()
            DispatchQueue.main.async {
                self.checkingUpdate = false
                if let err = result.error, !err.isEmpty {
                    self.updateStatus = err
                    self.showToast(err, kind: .error)
                    return
                }
                self.updateInfo = result
                let current = result.current_version ?? "0.5.0"
                let latest = result.latest_version ?? current
                if result.has_update {
                    let msg = "發現新版本 v\(latest)（目前 v\(current)）"
                    self.updateStatus = msg
                    self.showToast(msg, kind: .info)
                } else {
                    let msg = "目前已是最新版本 v\(current)。"
                    self.updateStatus = msg
                    self.showToast(msg, kind: .success)
                }
            }
        }
    }

    func openReleasePage() {
        guard let raw = updateInfo?.release_url,
              let url = URL(string: raw),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http" else {
            return
        }
        NSWorkspace.shared.open(url)
    }

    func refreshLastSyncText() {
        let ts = UserDefaults.standard.double(forKey: "lastSyncAt")
        if ts <= 0 {
            lastSyncText = "尚未同步"
            return
        }
        let fmt = DateFormatter()
        fmt.locale = Locale(identifier: "zh_HK")
        fmt.dateFormat = "yyyy-MM-dd HH:mm:ss"
        lastSyncText = fmt.string(from: Date(timeIntervalSince1970: ts))
    }

    func save(toastMessage: String? = nil) {
        let cid = gdriveClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let sec = gdriveClientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        config.gdrive_client_id = cid.isEmpty ? nil : cid
        config.gdrive_client_secret = sec.isEmpty ? nil : sec
        config.save()
        if let msg = toastMessage {
            showToast(msg, kind: .success)
        }
    }

    func loginGoogleDrive() {
        let cid = gdriveClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        if cid.isEmpty && !hasBuiltinClientId {
            showAdvancedOAuth = true
            let msg = "此版本尚未內建 Google OAuth 用戶端，請展開下方「進階設定」手動填寫。"
            statusMessage = msg
            showToast(msg, kind: .error)
            return
        }
        let sec = gdriveClientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        save()
        isBusy = true
        statusMessage = "正在開啟瀏覽器進行 Google 授權…"
        DispatchQueue.global(qos: .userInitiated).async {
            let res = RustEngine.shared.gdriveLogin(clientId: cid, clientSecret: sec.isEmpty ? nil : sec)
            DispatchQueue.main.async {
                self.isBusy = false
                self.refreshGDriveStatus()
                self.statusMessage = res.message
                if res.ok {
                    self.showToast("已登入 Google Drive，正在同步…", kind: .success)
                    self.syncNow()
                } else {
                    self.showToast(res.message, kind: .error)
                }
            }
        }
    }

    func logoutGoogleDrive() {
        RustEngine.shared.gdriveLogout()
        refreshGDriveStatus()
        statusMessage = "已登出 Google Drive。"
        showToast("已登出 Google Drive。", kind: .info)
    }

    func chooseSyncFolder() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.canCreateDirectories = true
        panel.allowsMultipleSelection = false
        panel.prompt = "選擇同步資料夾"
        if panel.runModal() == .OK, let url = panel.url {
            config.sync_dir = url.path
            let msg = "已設定同步資料夾：\(url.lastPathComponent)"
            save(toastMessage: msg)
            statusMessage = msg
        }
    }

    func syncNow() {
        save()
        isBusy = true
        statusMessage = "正在背景同步資料…"
        DispatchQueue.global(qos: .userInitiated).async {
            let summary = RustEngine.shared.syncAll()
            DispatchQueue.main.async {
                self.isBusy = false
                self.statusMessage = summary.message
                if summary.ok {
                    UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: "lastSyncAt")
                    self.refreshLastSyncText()
                    self.reloadFromDisk(showToast: false)
                    self.showToast(summary.message, kind: .success)
                } else {
                    self.showToast(summary.message, kind: .error)
                }
            }
        }
    }

    func openConfigFolder() {
        NSWorkspace.shared.open(JyutConfig.userDir)
    }

    func copySandboxSample(_ sample: String, hint: String) {
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(sample, forType: .string)
        showToast("已複製「\(sample)」（\(hint)），可直接鍵入或貼上試打。", kind: .info)
    }

    // MARK: Custom Words

    func activeCustomWords() -> [CustomWordItem] {
        let q = wordSearch.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return customWords.entries
            .filter { !$0.deleted }
            .filter {
                q.isEmpty || $0.code.lowercased().contains(q) || $0.text.lowercased().contains(q)
            }
            .sorted { ($0.code, $0.text) < ($1.code, $1.text) }
    }

    func totalCustomWordsCount() -> Int {
        customWords.entries.filter { !$0.deleted }.count
    }

    func beginEditWord(_ item: CustomWordItem) {
        editingOriginal = item
        newWordCode = item.code
        newWordText = item.text
    }

    func cancelEditWord() {
        editingOriginal = nil
        newWordCode = ""
        newWordText = ""
    }

    func saveCustomWord() {
        let code = newWordCode.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let text = newWordText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !code.isEmpty && !text.isEmpty else {
            showToast("請同時輸入編碼與詞語。", kind: .error)
            return
        }
        let now = Int64(Date().timeIntervalSince1970)
        if let orig = editingOriginal,
           orig.code.lowercased() != code || orig.text != text,
           let oldIdx = customWords.entries.firstIndex(where: { $0.code == orig.code && $0.text == orig.text }) {
            customWords.entries[oldIdx].deleted = true
            customWords.entries[oldIdx].updated_at = now
        }
        if let idx = customWords.entries.firstIndex(where: { $0.code.lowercased() == code && $0.text == text }) {
            customWords.entries[idx].deleted = false
            customWords.entries[idx].updated_at = now
        } else {
            customWords.entries.append(CustomWordItem(code: code, text: text, weight: 500_000, updated_at: now, deleted: false))
        }
        let wasEditing = editingOriginal != nil
        editingOriginal = nil
        newWordCode = ""
        newWordText = ""
        customWords.save()
        refreshStats()
        let msg = wasEditing ? "已更新詞條「\(text)」。" : "已新增詞條「\(text)」。"
        wordStatusMessage = msg
        showToast(msg, kind: .success)
    }

    func removeCustomWord(_ item: CustomWordItem) {
        let now = Int64(Date().timeIntervalSince1970)
        if let idx = customWords.entries.firstIndex(where: { $0.code == item.code && $0.text == item.text }) {
            customWords.entries[idx].deleted = true
            customWords.entries[idx].updated_at = now
            customWords.save()
            refreshStats()
            if editingOriginal?.id == item.id {
                cancelEditWord()
            }
            showToast("已刪除詞條「\(item.text)」。", kind: .info)
        }
    }

    func exportCustomWordsTSV() {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "jyutime_custom_words.tsv"
        panel.allowedContentTypes = [.tabSeparatedText, .plainText]
        panel.prompt = "匯出"
        if panel.runModal() == .OK, let url = panel.url {
            let lines = customWords.entries
                .filter { !$0.deleted }
                .sorted { ($0.code, $0.text) < ($1.code, $1.text) }
                .map { "\($0.code)\t\($0.text)\t\($0.weight)" }
            let body = lines.joined(separator: "\n") + "\n"
            do {
                try body.write(to: url, atomically: true, encoding: .utf8)
                let msg = "已匯出 \(lines.count) 筆詞條至 \(url.lastPathComponent)。"
                wordStatusMessage = msg
                showToast(msg, kind: .success)
            } catch {
                let msg = "匯出失敗：\(error.localizedDescription)"
                wordStatusMessage = msg
                showToast(msg, kind: .error)
            }
        }
    }

    func importCustomWordsTSV() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.allowedContentTypes = [.tabSeparatedText, .plainText, .commaSeparatedText]
        panel.prompt = "匯入"
        guard panel.runModal() == .OK, let url = panel.url,
              let content = try? String(contentsOf: url, encoding: .utf8) else { return }
        let now = Int64(Date().timeIntervalSince1970)
        var imported = 0
        for rawLine in content.split(whereSeparator: \.isNewline) {
            let line = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            if line.isEmpty || line.hasPrefix("#") { continue }
            let parts = line.contains("\t")
                ? line.split(separator: "\t").map(String.init)
                : line.split(separator: ",").map(String.init)
            guard parts.count >= 2 else { continue }
            let code = parts[0].trimmingCharacters(in: .whitespaces).lowercased()
            let text = parts[1].trimmingCharacters(in: .whitespaces)
            let weight = (parts.count >= 3 ? Int(parts[2].trimmingCharacters(in: .whitespaces)) : nil) ?? 500_000
            guard !code.isEmpty && !text.isEmpty else { continue }
            if let idx = customWords.entries.firstIndex(where: { $0.code.lowercased() == code && $0.text == text }) {
                customWords.entries[idx].deleted = false
                customWords.entries[idx].weight = weight
                customWords.entries[idx].updated_at = now
            } else {
                customWords.entries.append(CustomWordItem(code: code, text: text, weight: weight, updated_at: now, deleted: false))
            }
            imported += 1
        }
        customWords.save()
        refreshStats()
        let msg = "已成功匯入 \(imported) 筆自訂詞條。"
        wordStatusMessage = msg
        showToast(msg, kind: .success)
    }

    // MARK: Per-App Defaults

    func resolveAppMeta(_ appId: String) -> ResolvedAppMeta {
        if let cached = appMetaCache[appId] {
            return cached
        }
        let lower = appId.lowercased()
        let meta: ResolvedAppMeta
        if lower.hasSuffix(".exe") {
            meta = ResolvedAppMeta(
                displayName: Self.windowsLabels[lower] ?? appId,
                icon: nil,
                isWindowsExe: true
            )
        } else if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: appId) {
            let name = FileManager.default.displayName(atPath: url.path)
                .replacingOccurrences(of: ".app", with: "")
            let icon = NSWorkspace.shared.icon(forFile: url.path)
            meta = ResolvedAppMeta(displayName: name, icon: icon, isWindowsExe: false)
        } else {
            let fallback = appId.split(separator: ".").last.map(String.init) ?? appId
            meta = ResolvedAppMeta(displayName: fallback, icon: nil, isWindowsExe: false)
        }
        appMetaCache[appId] = meta
        return meta
    }

    func filteredAppIds() -> [String] {
        let q = appSearch.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return config.app_options.keys
            .filter { id in
                if q.isEmpty { return true }
                let meta = resolveAppMeta(id)
                return id.lowercased().contains(q) || meta.displayName.lowercased().contains(q)
            }
            .sorted { a, b in
                let ma = resolveAppMeta(a)
                let mb = resolveAppMeta(b)
                if ma.isWindowsExe != mb.isWindowsExe {
                    return !ma.isWindowsExe
                }
                return ma.displayName.localizedCaseInsensitiveCompare(mb.displayName) == .orderedAscending
            }
    }

    func addApp(_ rawId: String) {
        let trimmed = rawId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        config.app_options[trimmed] = AppOptionConfig(ascii_mode: true)
        newAppId = ""
        let meta = resolveAppMeta(trimmed)
        save(toastMessage: "已加入「\(meta.displayName)」預設英文規則。")
    }

    func removeApp(_ id: String) {
        let meta = resolveAppMeta(id)
        config.app_options.removeValue(forKey: id)
        save(toastMessage: "已移除「\(meta.displayName)」規則。")
    }

    func runningApps() -> [(name: String, bundleId: String)] {
        NSWorkspace.shared.runningApplications
            .filter { $0.activationPolicy == .regular }
            .compactMap { app -> (String, String)? in
                guard let bid = app.bundleIdentifier, let name = app.localizedName else { return nil }
                return (name, bid)
            }
            .sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
    }
}

// MARK: - Liquid Glass Helpers (macOS 26+ native with macOS 13–25 .ultraThinMaterial fallback)

private extension View {
    @ViewBuilder
    func jyGlassCard(cornerRadius: CGFloat = 14) -> some View {
        if #available(macOS 26.0, *) {
            self.glassEffect(.regular, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
        } else {
            self.background(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .fill(.ultraThinMaterial)
                    .overlay(
                        RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                            .stroke(Color(nsColor: .separatorColor).opacity(0.65), lineWidth: 0.75)
                    )
            )
        }
    }

    @ViewBuilder
    func jyGlassSurfaceCard(cornerRadius: CGFloat = 12) -> some View {
        if #available(macOS 26.0, *) {
            self.glassEffect(.regular, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
        } else {
            self.background(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .fill(Color(nsColor: .controlBackgroundColor).opacity(0.76))
                    .overlay(
                        RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                            .stroke(Color(nsColor: .separatorColor).opacity(0.65), lineWidth: 0.7)
                    )
            )
        }
    }

    @ViewBuilder
    func jyGlassNavSelected(_ selected: Bool) -> some View {
        if #available(macOS 26.0, *) {
            if selected {
                self.glassEffect(
                    .regular.tint(.accentColor.opacity(0.32)).interactive(),
                    in: RoundedRectangle(cornerRadius: 10, style: .continuous)
                )
            } else {
                self
            }
        } else {
            self.background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(selected ? Color.accentColor.opacity(0.16) : Color.clear)
            )
        }
    }

    @ViewBuilder
    func jyGlassProminentButton() -> some View {
        if #available(macOS 26.0, *) {
            self.buttonStyle(.glassProminent)
        } else {
            self.buttonStyle(.borderedProminent)
        }
    }

    @ViewBuilder
    func jyGlassSecondaryButton() -> some View {
        if #available(macOS 26.0, *) {
            self.buttonStyle(.glass)
        } else {
            self.buttonStyle(.bordered)
        }
    }

    @ViewBuilder
    func jyLiquidGlassBackdrop() -> some View {
        if #available(macOS 26.0, *) {
            self.background(
                ZStack {
                    Color(nsColor: .windowBackgroundColor).opacity(0.32)
                    LinearGradient(
                        colors: [
                            Color.cyan.opacity(0.11),
                            Color.clear,
                            Color.indigo.opacity(0.11),
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                }
                .ignoresSafeArea()
            )
        } else {
            self.background(
                ZStack {
                    Color(nsColor: .windowBackgroundColor)
                    LinearGradient(
                        colors: [
                            Color.accentColor.opacity(0.05),
                            Color.clear,
                            Color.purple.opacity(0.04),
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                }
                .ignoresSafeArea()
            )
        }
    }
}

// MARK: - Reusable Components

private struct StatusPill: View {
    let text: String
    let tint: Color
    var showDot: Bool = false

    var body: some View {
        HStack(spacing: 4) {
            if showDot {
                Circle()
                    .fill(tint)
                    .frame(width: 6, height: 6)
            }
            Text(text)
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundColor(tint)
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 2)
        .background(
            Capsule()
                .fill(tint.opacity(0.14))
                .overlay(
                    Capsule()
                        .stroke(tint.opacity(0.28), lineWidth: 0.7)
                )
        )
    }
}

private struct PageHeader<Accessory: View>: View {
    let title: String
    let subtitle: String
    let accessory: Accessory

    init(title: String, subtitle: String, @ViewBuilder accessory: () -> Accessory) {
        self.title = title
        self.subtitle = subtitle
        self.accessory = accessory()
    }

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.system(size: 21, weight: .bold))
                Text(subtitle)
                    .font(.system(size: 12))
                    .foregroundColor(.secondary)
            }
            Spacer(minLength: 8)
            accessory
        }
    }
}

private struct GroupSectionHeader: View {
    let title: String

    var body: some View {
        Text(title)
            .font(.system(size: 12.5, weight: .semibold))
            .foregroundColor(.secondary)
            .padding(.leading, 2)
    }
}

private struct SettingRow<Control: View>: View {
    let symbol: String
    let title: String
    let description: String
    let control: Control

    init(
        symbol: String,
        title: String,
        description: String,
        @ViewBuilder control: () -> Control
    ) {
        self.symbol = symbol
        self.title = title
        self.description = description
        self.control = control()
    }

    var body: some View {
        HStack(alignment: .center, spacing: 10) {
            ZStack {
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(Color.accentColor.opacity(0.12))
                    .overlay(
                        RoundedRectangle(cornerRadius: 7, style: .continuous)
                            .stroke(Color.accentColor.opacity(0.20), lineWidth: 0.6)
                    )
                Image(systemName: symbol)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundColor(.accentColor)
            }
            .frame(width: 28, height: 28)

            VStack(alignment: .leading, spacing: 1) {
                Text(title)
                    .font(.system(size: 13, weight: .medium))
                if !description.isEmpty {
                    Text(description)
                        .font(.system(size: 11.5))
                        .foregroundColor(.secondary)
                }
            }
            Spacer(minLength: 10)
            control
        }
        .padding(.vertical, 3)
    }
}

private struct SearchFieldBar: View {
    let placeholder: String
    @Binding var text: String

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12))
                .foregroundColor(.secondary)
            TextField(placeholder, text: $text)
                .textFieldStyle(.plain)
                .font(.system(size: 12.5))
            if !text.isEmpty {
                Button {
                    text = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 12))
                        .foregroundColor(.secondary)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Color(nsColor: .controlBackgroundColor).opacity(0.85))
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .stroke(Color(nsColor: .separatorColor).opacity(0.7), lineWidth: 0.7)
                )
        )
    }
}

private struct KeycapChip: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.system(size: 11, weight: .semibold, design: .monospaced))
            .padding(.horizontal, 7)
            .padding(.vertical, 3)
            .background(
                RoundedRectangle(cornerRadius: 5, style: .continuous)
                    .fill(Color(nsColor: .controlColor))
                    .overlay(
                        RoundedRectangle(cornerRadius: 5, style: .continuous)
                            .stroke(Color(nsColor: .separatorColor), lineWidth: 0.8)
                    )
                    .shadow(color: Color.black.opacity(0.10), radius: 0.5, x: 0, y: 1)
            )
    }
}

private struct KpiStatCard: View {
    let symbol: String
    let value: String
    let label: String
    let tint: Color

    var body: some View {
        HStack(spacing: 10) {
            ZStack {
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(tint.opacity(0.14))
                Image(systemName: symbol)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(tint)
            }
            .frame(width: 34, height: 34)

            VStack(alignment: .leading, spacing: 1) {
                Text(value)
                    .font(.system(size: 19, weight: .bold).monospacedDigit())
                Text(label)
                    .font(.system(size: 11))
                    .foregroundColor(.secondary)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity)
        .jyGlassSurfaceCard(cornerRadius: 12)
    }
}

private struct ThemeSwatchCard: View {
    let themeId: String
    let label: String
    let isSelected: Bool
    let isDark: Bool
    let isHovered: Bool
    let onHoverChange: (Bool) -> Void
    let action: () -> Void

    var body: some View {
        let tok = PreviewThemeTokens.resolve(themeId: themeId, isDark: isDark)
        Button(action: action) {
            VStack(spacing: 6) {
                ZStack(alignment: .topTrailing) {
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .fill(
                            LinearGradient(
                                colors: [tok.bgTop, tok.bgBot],
                                startPoint: .top,
                                endPoint: .bottom
                            )
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 6, style: .continuous)
                                .stroke(tok.borderSolid, lineWidth: 1)
                        )
                        .overlay(
                            HStack(spacing: 5) {
                                Text("JY")
                                    .font(.system(size: 10, weight: .semibold))
                                    .foregroundColor(tok.hselFg)
                                    .frame(width: 32, height: 15)
                                    .background(
                                        RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                                            .fill(tok.accent)
                                    )
                                RoundedRectangle(cornerRadius: 3, style: .continuous)
                                    .fill(tok.text.opacity(0.35))
                                    .frame(height: 6)
                            }
                            .padding(.horizontal, 7)
                        )
                        .frame(height: 40)

                    if isSelected {
                        Image(systemName: "checkmark.circle.fill")
                            .font(.system(size: 13))
                            .foregroundColor(.accentColor)
                            .background(Circle().fill(Color(nsColor: .windowBackgroundColor)).padding(1))
                            .offset(x: 4, y: -4)
                    }
                }

                Text(label)
                    .font(.system(size: 11.5, weight: isSelected ? .semibold : .regular))
                    .foregroundColor(isSelected ? .primary : .secondary)
                    .lineLimit(1)
            }
            .padding(8)
            .frame(maxWidth: .infinity)
            .background(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(
                        isSelected
                            ? Color.accentColor.opacity(0.12)
                            : (isHovered ? Color.primary.opacity(0.05) : Color(nsColor: .controlBackgroundColor).opacity(0.45))
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .stroke(
                                isSelected
                                    ? Color.accentColor
                                    : (isHovered ? Color(nsColor: .separatorColor) : Color(nsColor: .separatorColor).opacity(0.6)),
                                lineWidth: isSelected ? 1.6 : 0.8
                            )
                    )
            )
        }
        .buttonStyle(.plain)
        .onHover { hovering in
            onHoverChange(hovering)
        }
    }
}

private struct ToastOverlayView: View {
    let toast: SettingsToast

    var body: some View {
        HStack(spacing: 8) {
            RoundedRectangle(cornerRadius: 2, style: .continuous)
                .fill(toast.kind.tint)
                .frame(width: 3, height: 18)
            Image(systemName: toast.kind.symbol)
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(toast.kind.tint)
            Text(toast.message)
                .font(.system(size: 12.5, weight: .medium))
                .foregroundColor(.primary)
                .lineLimit(2)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .jyGlassCard(cornerRadius: 10)
        .shadow(color: Color.black.opacity(0.18), radius: 10, x: 0, y: 4)
        .allowsHitTesting(false)
    }
}

// MARK: - Main Settings View

struct SettingsView: View {
    @ObservedObject var vm: SettingsViewModel
    @Environment(\.colorScheme) private var colorScheme
    @FocusState private var sandboxFocused: Bool

    private var isDark: Bool {
        colorScheme == .dark
    }

    private var appIcon: NSImage {
        Bundle.main.image(forResource: "JyutIME") ?? NSApp.applicationIconImage
    }

    private var appVersion: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.5.0"
    }

    var body: some View {
        ZStack(alignment: .bottomTrailing) {
            HStack(spacing: 14) {
                sidebar
                detailPane
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .padding(14)

            if let toast = vm.toast {
                ToastOverlayView(toast: toast)
                    .padding(.trailing, 22)
                    .padding(.bottom, 18)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .frame(minWidth: 760, idealWidth: 892, minHeight: 540, idealHeight: 648)
        .jyLiquidGlassBackdrop()
        .alert("確認清除所有學習紀錄？", isPresented: $vm.showClearConfirm) {
            Button("取消", role: .cancel) {}
            Button("清除紀錄", role: .destructive) {
                vm.clearLearningHistory()
            }
        } message: {
            Text("此操作會清除本機的個人詞頻及語境 Bigram 紀錄，但不會刪除自訂詞條或偏好設定。")
        }
    }

    // MARK: Sidebar

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 14) {
            // Brand Header
            HStack(spacing: 10) {
                Image(nsImage: appIcon)
                    .resizable()
                    .interpolation(.high)
                    .frame(width: 40, height: 40)
                    .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 5) {
                        Text("JyutIME")
                            .font(.system(size: 15.5, weight: .bold))
                        StatusPill(text: "v\(appVersion)", tint: .accentColor)
                    }
                    if vm.isBusy {
                        StatusPill(text: "背景處理中", tint: .accentColor, showDot: true)
                    } else if vm.gdriveConnected {
                        StatusPill(text: "雲端已連線", tint: Color(red: 0.20, green: 0.72, blue: 0.34), showDot: true)
                    } else {
                        StatusPill(text: "僅本機儲存", tint: .secondary, showDot: true)
                    }
                }
            }
            .padding(.horizontal, 12)
            .padding(.top, 26)
            .padding(.bottom, 2)

            // 6 Navigation Tabs
            VStack(spacing: 3) {
                ForEach(SettingsSection.allCases) { section in
                    let selected = vm.selectedSection == section
                    Button {
                        vm.selectedSection = section
                        if section == .userDb {
                            vm.refreshStats()
                            vm.refreshUserDbEntries()
                        }
                    } label: {
                        HStack(spacing: 9) {
                            Image(systemName: section.symbol)
                                .font(.system(size: 13.5, weight: selected ? .semibold : .regular))
                                .frame(width: 18)
                                .foregroundColor(selected ? .accentColor : .secondary)
                            Text(section.rawValue)
                                .font(.system(size: 13, weight: selected ? .semibold : .regular))
                                .foregroundColor(.primary)
                            Spacer()
                            if selected {
                                RoundedRectangle(cornerRadius: 2, style: .continuous)
                                    .fill(Color.accentColor)
                                    .frame(width: 3, height: 14)
                            }
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .jyGlassNavSelected(selected)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 8)

            Spacer()

            // Footer
            VStack(alignment: .leading, spacing: 8) {
                Divider()
                    .padding(.horizontal, 4)

                Text("詞庫 \(vm.stats.phrases + vm.stats.bigrams) · 自訂 \(vm.totalCustomWordsCount())")
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundColor(.secondary)
                    .padding(.horizontal, 4)

                HStack(spacing: 6) {
                    Button {
                        vm.reloadFromDisk(showToast: true)
                    } label: {
                        HStack(spacing: 3) {
                            Image(systemName: "arrow.clockwise")
                                .font(.system(size: 10.5, weight: .semibold))
                            Text("重新載入")
                                .font(.system(size: 11))
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .jyGlassSecondaryButton()
                    .controlSize(.small)

                    Button {
                        vm.checkForUpdates()
                    } label: {
                        HStack(spacing: 3) {
                            if vm.checkingUpdate {
                                ProgressView()
                                    .controlSize(.mini)
                            } else {
                                Image(systemName: "arrow.triangle.2.circlepath")
                                    .font(.system(size: 10.5, weight: .semibold))
                            }
                            Text(vm.checkingUpdate ? "檢查中" : "檢查更新")
                                .font(.system(size: 11))
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .jyGlassSecondaryButton()
                    .controlSize(.small)
                    .disabled(vm.checkingUpdate)
                }

                if let info = vm.updateInfo, info.has_update, let latest = info.latest_version {
                    Button {
                        vm.openReleasePage()
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "arrow.down.circle.fill")
                                .font(.system(size: 12))
                            Text("下載 v\(latest)")
                                .font(.system(size: 11.5, weight: .semibold))
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .jyGlassProminentButton()
                    .controlSize(.small)
                }
            }
            .padding(.horizontal, 10)
            .padding(.bottom, 12)
        }
        .frame(width: 212)
        .frame(maxHeight: .infinity)
        .jyGlassCard(cornerRadius: 16)
    }

    @ViewBuilder
    private var detailPane: some View {
        switch vm.selectedSection {
        case .appearance:
            appearanceTab
        case .typing:
            typingTab
        case .sync:
            syncTab
        case .customWords:
            customWordsTab
        case .userDb:
            userDbTab
        case .apps:
            appsTab
        }
    }

    // MARK: - Tab 1: 外觀與主題

    private var appearanceTab: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                PageHeader(
                    title: "外觀與主題",
                    subtitle: "即時預覽並自訂候選視窗的配色、排版與顯示密度。"
                ) {
                    EmptyView()
                }

                // Live Candidate Preview Studio
                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 6) {
                        Image(systemName: "lightbulb.fill")
                            .font(.system(size: 12.5))
                            .foregroundColor(.accentColor)
                        Text("即時候選視窗預覽")
                            .font(.system(size: 12.5, weight: .semibold))
                        let layoutLbl = vm.config.candidate_layout == "vertical" ? "直向" : "橫向"
                        let densityLbl = vm.config.candidate_density == "compact" ? "緊湊" : "舒適"
                        Text("· \(vm.config.font_size) pt · \(layoutLbl) · \(densityLbl)")
                            .font(.system(size: 11.5))
                            .foregroundColor(.secondary)
                        Spacer()
                        Picker("預覽背景", selection: $vm.previewBackdrop) {
                            ForEach(PreviewBackdrop.allCases) { bd in
                                Text(bd.rawValue).tag(bd)
                            }
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .frame(width: 222)
                    }

                    previewStudioStage

                    HStack {
                        Spacer()
                        Text("提示：點擊預覽中的候選詞可切換選取焦點，配色與候選視窗 100% 同步。")
                            .font(.system(size: 11))
                            .foregroundColor(.secondary)
                        Spacer()
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)

                // 5 Theme Swatch Cards
                GroupSectionHeader(title: "候選視窗主題")
                HStack(spacing: 8) {
                    ForEach(JyutConfigNormalization.validThemes, id: \.id) { item in
                        ThemeSwatchCard(
                            themeId: item.id,
                            label: item.label,
                            isSelected: vm.config.candidate_theme == item.id,
                            isDark: isDark,
                            isHovered: vm.hoveredThemeId == item.id,
                            onHoverChange: { hovering in
                                if hovering {
                                    vm.hoveredThemeId = item.id
                                } else if vm.hoveredThemeId == item.id {
                                    vm.hoveredThemeId = nil
                                }
                            }
                        ) {
                            if vm.config.candidate_theme != item.id {
                                vm.config.candidate_theme = item.id
                                vm.save(toastMessage: "已切換主題「\(item.label)」。")
                            }
                        }
                    }
                }

                // Layout & Density Controls
                GroupSectionHeader(title: "排版與字體")
                VStack(spacing: 8) {
                    SettingRow(
                        symbol: vm.config.candidate_layout == "vertical" ? "list.bullet" : "ellipsis.rectangle",
                        title: "候選視窗排列",
                        description: "選擇橫向精簡列或直向清單檢視"
                    ) {
                        Picker("", selection: Binding(
                            get: { vm.config.candidate_layout },
                            set: { vm.config.candidate_layout = $0; vm.save() }
                        )) {
                            Text("橫向").tag("horizontal")
                            Text("直向").tag("vertical")
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .frame(width: 140)
                    }

                    Divider()

                    SettingRow(
                        symbol: "rectangle.split.3x1",
                        title: "顯示密度",
                        description: "調整候選詞內距、行高與圓角比例"
                    ) {
                        Picker("", selection: Binding(
                            get: { vm.config.candidate_density },
                            set: { vm.config.candidate_density = $0; vm.save() }
                        )) {
                            Text("舒適").tag("comfortable")
                            Text("緊湊").tag("compact")
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .frame(width: 140)
                    }

                    Divider()

                    SettingRow(
                        symbol: "textformat.size",
                        title: "候選字體大小",
                        description: "支援 13 pt 至 24 pt，隨 Retina 螢幕自動縮放"
                    ) {
                        HStack(spacing: 8) {
                            StatusPill(text: "\(vm.config.font_size) pt", tint: .accentColor)
                            Slider(
                                value: Binding(
                                    get: { Double(vm.config.font_size) },
                                    set: {
                                        let next = Int($0.rounded())
                                        if next != vm.config.font_size {
                                            vm.config.font_size = next
                                            vm.save()
                                        }
                                    }
                                ),
                                in: 13...24,
                                step: 1
                            )
                            .frame(width: 168)
                        }
                    }

                    Divider()

                    SettingRow(
                        symbol: "square.grid.3x3",
                        title: "每頁候選詞數量",
                        description: "控制單頁顯示的候選詞上限（5–8 個）"
                    ) {
                        Picker("", selection: Binding(
                            get: { vm.config.page_size },
                            set: { vm.config.page_size = $0; vm.save() }
                        )) {
                            ForEach(5...8, id: \.self) { n in
                                Text("\(n)").tag(n)
                            }
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .frame(width: 196)
                    }

                    Divider()

                    SettingRow(
                        symbol: "character.book.closed",
                        title: "顯示粵拼讀音提示",
                        description: "於候選詞旁以柔和色彩顯示對應粵語拼音"
                    ) {
                        Toggle("", isOn: Binding(
                            get: { vm.config.show_jyutping_hint },
                            set: { vm.config.show_jyutping_hint = $0; vm.save() }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)
            }
            .padding(.trailing, 4)
            .padding(.bottom, 12)
        }
    }

    private var previewStudioStage: some View {
        let tok = PreviewThemeTokens.resolve(themeId: vm.config.candidate_theme, isDark: isDark)
        let den = PreviewDensityMetrics.resolve(vm.config.candidate_density)
        return ZStack {
            previewBackdropCanvas(accent: tok.accent)
            liveCandidatePopupMock(tok: tok, den: den)
                .padding(.horizontal, 24)
                .padding(.vertical, 20)
        }
        .frame(maxWidth: .infinity)
        .frame(minHeight: vm.config.candidate_layout == "vertical" ? 186 : 118)
        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .stroke(Color(nsColor: .separatorColor).opacity(0.6), lineWidth: 0.8)
        )
    }

    @ViewBuilder
    private func previewBackdropCanvas(accent: Color) -> some View {
        switch vm.previewBackdrop {
        case .dark:
            ZStack {
                PreviewThemeTokens.rgb(0x16, 0x19, 0x20)
                Circle()
                    .fill(PreviewThemeTokens.rgb(0x2D, 0x37, 0x48, 0.35))
                    .frame(width: 240, height: 240)
                    .offset(x: -140, y: 10)
            }
        case .light:
            ZStack {
                PreviewThemeTokens.rgb(0xEA, 0xEE, 0xF5)
                Circle()
                    .fill(PreviewThemeTokens.rgb(0xCB, 0xD5, 0xE1, 0.48))
                    .frame(width: 260, height: 260)
                    .offset(x: 150, y: 14)
            }
        case .wallpaper:
            ZStack {
                isDark
                    ? PreviewThemeTokens.rgb(0x1A, 0x1F, 0x2E)
                    : PreviewThemeTokens.rgb(0xDD, 0xE8, 0xF8)
                Circle()
                    .fill(accent.opacity(isDark ? 0.52 : 0.44))
                    .frame(width: 210, height: 210)
                    .blur(radius: 26)
                    .offset(x: -180, y: -22)
                Circle()
                    .fill(PreviewThemeTokens.rgb(0x8B, 0x5C, 0xF6, isDark ? 0.48 : 0.38))
                    .frame(width: 240, height: 240)
                    .blur(radius: 28)
                    .offset(x: 20, y: 48)
                Circle()
                    .fill(PreviewThemeTokens.rgb(0x14, 0xB8, 0xA6, isDark ? 0.45 : 0.36))
                    .frame(width: 200, height: 200)
                    .blur(radius: 24)
                    .offset(x: 195, y: -20)
            }
        }
    }

    private func liveCandidatePopupMock(tok: PreviewThemeTokens, den: PreviewDensityMetrics) -> some View {
        let isVert = vm.config.candidate_layout == "vertical"
        let fontSize = CGFloat(vm.config.font_size)
        let lblSize = max(10, fontSize - 3.5)
        let preSize = max(11.5, fontSize - 1.5)
        let showJp = vm.config.show_jyutping_hint
        let items: [(String, String, String)] = vm.config.simplified_chinese
            ? [("1", "唔该", "m goi"), ("2", "唔系", "m hai"), ("3", "唔好", "m hou")]
            : [("1", "唔該", "m goi"), ("2", "唔係", "m hai"), ("3", "唔好", "m hou")]

        return VStack(alignment: .leading, spacing: 5) {
            // Preedit header bar
            HStack(spacing: 6) {
                RoundedRectangle(cornerRadius: 2, style: .continuous)
                    .fill(tok.accent)
                    .frame(width: den.accentBarW, height: (preSize + 4) * den.vertBarRatio + 4)
                Text("m goi")
                    .font(.system(size: preSize, weight: .semibold))
                    .foregroundColor(tok.text)
                Rectangle()
                    .fill(tok.accent)
                    .frame(width: 1.5, height: preSize + 2)
                if isVert {
                    Spacer(minLength: 10)
                } else {
                    Spacer().frame(width: 8)
                }
                if vm.config.simplified_chinese {
                    previewMicroChip("簡", tok: tok, den: den)
                }
                if !vm.config.full_width_punct {
                    previewMicroChip("半", tok: tok, den: den)
                }
            }

            Rectangle()
                .fill(tok.divider)
                .frame(height: 1)

            if isVert {
                VStack(alignment: .leading, spacing: den.rowGapV) {
                    ForEach(Array(items.enumerated()), id: \.offset) { idx, item in
                        let selected = idx == vm.previewSelectedIndex
                        Button {
                            vm.previewSelectedIndex = idx
                        } label: {
                            HStack(spacing: den.lblTxtGapV) {
                                Text(item.0)
                                    .font(.system(size: lblSize, weight: .semibold).monospacedDigit())
                                    .foregroundColor(selected ? tok.accent : tok.muted)
                                    .frame(width: 13, alignment: .leading)
                                Text(item.1)
                                    .font(.system(size: fontSize))
                                    .foregroundColor(tok.text)
                                Spacer(minLength: 16)
                                if showJp {
                                    Text(item.2)
                                        .font(.system(size: lblSize))
                                        .foregroundColor(tok.comment)
                                }
                            }
                            .padding(.leading, den.pillPX + 4)
                            .padding(.trailing, den.pillPX)
                            .frame(height: fontSize + den.rowHAdd)
                            .background(
                                ZStack(alignment: .leading) {
                                    RoundedRectangle(cornerRadius: den.pillRadius, style: .continuous)
                                        .fill(selected ? tok.vsel : Color.clear)
                                    if selected {
                                        RoundedRectangle(cornerRadius: 1.5, style: .continuous)
                                            .fill(tok.accent)
                                            .frame(width: den.accentBarW, height: (fontSize + den.rowHAdd) * den.vertBarRatio)
                                            .padding(.leading, 3)
                                    }
                                }
                            )
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
                .frame(width: 248)

                Rectangle()
                    .fill(tok.divider)
                    .frame(height: 1)
                    .padding(.top, 2)

                HStack {
                    Spacer()
                    Text("‹  1 / 3  ›")
                        .font(.system(size: lblSize).monospacedDigit())
                        .foregroundColor(tok.muted)
                }
            } else {
                HStack(spacing: den.pillGap) {
                    ForEach(Array(items.enumerated()), id: \.offset) { idx, item in
                        let selected = idx == vm.previewSelectedIndex
                        Button {
                            vm.previewSelectedIndex = idx
                        } label: {
                            HStack(spacing: den.lblTxtGapH) {
                                Text(item.0)
                                    .font(.system(size: lblSize, weight: .semibold).monospacedDigit())
                                    .foregroundColor(selected ? tok.hselMuted : tok.muted)
                                Text(item.1)
                                    .font(.system(size: fontSize))
                                    .foregroundColor(selected ? tok.hselFg : tok.text)
                                if showJp {
                                    Text(item.2)
                                        .font(.system(size: lblSize))
                                        .foregroundColor(selected ? tok.hselMuted : tok.comment)
                                        .padding(.leading, max(0, den.cmtGapH - den.lblTxtGapH))
                                }
                            }
                            .padding(.horizontal, den.pillPX)
                            .padding(.vertical, den.pillPY)
                            .background(
                                ZStack(alignment: .top) {
                                    RoundedRectangle(cornerRadius: den.pillRadius, style: .continuous)
                                        .fill(selected ? tok.accent : Color.clear)
                                    if selected {
                                        Rectangle()
                                            .fill(Color.white.opacity(tok.sheenAlpha))
                                            .frame(height: 1)
                                            .padding(.horizontal, 5)
                                            .padding(.top, 0.75)
                                    }
                                }
                            )
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                    Text("‹ 1/3 ›")
                        .font(.system(size: lblSize).monospacedDigit())
                        .foregroundColor(tok.muted)
                        .padding(.leading, 4)
                }
            }
        }
        .padding(.horizontal, den.padX)
        .padding(.vertical, den.padY)
        .background(
            RoundedRectangle(cornerRadius: den.popupRadius, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [tok.bgTop.opacity(0.95), tok.bgBot.opacity(0.95)],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )
                .overlay(
                    RoundedRectangle(cornerRadius: den.popupRadius, style: .continuous)
                        .stroke(tok.borderSolid, lineWidth: 1)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: max(1, den.popupRadius - 1), style: .continuous)
                        .stroke(tok.rim, lineWidth: 0.9)
                        .padding(1)
                )
                .shadow(color: Color.black.opacity(isDark ? 0.45 : 0.16), radius: 14, x: 0, y: 6)
        )
    }

    private func previewMicroChip(_ text: String, tok: PreviewThemeTokens, den: PreviewDensityMetrics) -> some View {
        Text(text)
            .font(.system(size: 10, weight: .bold))
            .foregroundColor(tok.chipText)
            .padding(.horizontal, den.chipPX)
            .padding(.vertical, 1)
            .background(
                RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                    .fill(tok.chipBg)
                    .overlay(
                        RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                            .stroke(tok.chipBorder, lineWidth: 0.8)
                    )
            )
    }

    // MARK: - Tab 2: 輸入與智能

    private var typingTab: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                PageHeader(
                    title: "輸入與智能",
                    subtitle: "設定中英切換手感、標點繁簡規則、粵語口語引擎與即時試打。"
                ) {
                    EmptyView()
                }

                GroupSectionHeader(title: "中英切換與標點")
                VStack(spacing: 8) {
                    SettingRow(
                        symbol: "keyboard",
                        title: "單按 Shift 切換",
                        description: "採用短按偵測切換中文／英文模式，避免組合鍵誤觸"
                    ) {
                        Toggle("", isOn: Binding(
                            get: { vm.config.shift_switch },
                            set: { vm.config.shift_switch = $0; vm.save() }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                    Divider()
                    SettingRow(
                        symbol: "capslock",
                        title: "CapsLock 切換",
                        description: "短按 CapsLock 切換中文／英文，不干擾鎖定大寫字母"
                    ) {
                        Toggle("", isOn: Binding(
                            get: { vm.config.caps_lock_switch },
                            set: { vm.config.caps_lock_switch = $0; vm.save() }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                    Divider()
                    SettingRow(
                        symbol: "info.circle",
                        title: "中文全形標點 (⌃.)",
                        description: "關閉後改用半形標點，亦可用 ⌃. 即時切換"
                    ) {
                        Toggle("", isOn: Binding(
                            get: { vm.config.full_width_punct },
                            set: { vm.config.full_width_punct = $0; vm.save() }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                    Divider()
                    SettingRow(
                        symbol: "textformat",
                        title: "簡體中文輸出 (⌃⇧F)",
                        description: "一鍵切換繁體／簡體中文輸出，快捷鍵 ⌃⇧F"
                    ) {
                        Toggle("", isOn: Binding(
                            get: { vm.config.simplified_chinese },
                            set: { vm.config.simplified_chinese = $0; vm.save() }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)

                GroupSectionHeader(title: "粵語智能引擎")
                VStack(spacing: 8) {
                    SettingRow(
                        symbol: "globe",
                        title: "港式口語與異體字優先",
                        description: "優先呈現香港慣用詞彙與正體字形（如「唔該」、「喺」）"
                    ) {
                        Toggle("", isOn: Binding(
                            get: { vm.config.hk_variants_enabled },
                            set: { vm.config.hk_variants_enabled = $0; vm.save() }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                    Divider()
                    SettingRow(
                        symbol: "lightbulb",
                        title: "語境聯想詞",
                        description: "上字後根據個人 Bigram 習慣推薦下一詞"
                    ) {
                        Toggle("", isOn: Binding(
                            get: { vm.config.prediction_enabled },
                            set: { vm.config.prediction_enabled = $0; vm.save() }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                    Divider()
                    SettingRow(
                        symbol: "face.smiling",
                        title: "Emoji 聯想",
                        description: "輸入相關粵語詞彙時顯示對應 Emoji 候選"
                    ) {
                        Toggle("", isOn: Binding(
                            get: { vm.config.emoji_enabled },
                            set: { vm.config.emoji_enabled = $0; vm.save() }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                    Divider()
                    SettingRow(
                        symbol: "clock",
                        title: "自動空格逾時",
                        description: "混合輸入英文單詞後保留自動空格的有效秒數"
                    ) {
                        HStack(spacing: 8) {
                            StatusPill(text: "\(vm.config.auto_space_ttl_secs) 秒", tint: .accentColor)
                            Stepper(
                                "",
                                value: Binding(
                                    get: { vm.config.auto_space_ttl_secs },
                                    set: { vm.config.auto_space_ttl_secs = $0; vm.save() }
                                ),
                                in: 3...30
                            )
                            .labelsHidden()
                        }
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)

                GroupSectionHeader(title: "快捷鍵與指令速查卡")
                let shortcuts: [(String, String)] = [
                    ("Shift", "切換中文／英文模式"),
                    ("⌃.", "切換全形／半形標點"),
                    ("⌃⇧F", "切換繁體／簡體輸出"),
                    ("⌃⌫", "忘記錯誤的個人自學詞"),
                    ("'", "手動分隔音節（例：si'on）"),
                    ("/rq", "插入今日日期"),
                    ("/sj", "插入現在時間"),
                    ("/xq", "插入今日星期"),
                    ("/fh", "展開常用符號選單"),
                    ("=算式", "即時計算機（例：=100+20）"),
                ]
                LazyVGrid(
                    columns: [
                        GridItem(.flexible(), spacing: 14, alignment: .leading),
                        GridItem(.flexible(), spacing: 14, alignment: .leading),
                    ],
                    alignment: .leading,
                    spacing: 9
                ) {
                    ForEach(shortcuts, id: \.0) { pair in
                        HStack(spacing: 8) {
                            KeycapChip(text: pair.0)
                                .frame(minWidth: 52, alignment: .leading)
                            Text(pair.1)
                                .font(.system(size: 12))
                                .foregroundColor(.secondary)
                        }
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)

                GroupSectionHeader(title: "即時打字測試沙盒")
                VStack(alignment: .leading, spacing: 10) {
                    TextField(
                        "點擊此處切換 JyutIME 即可直接試打（例如 ngoseungheuisikfaan、=100+20）…",
                        text: $vm.sandboxText
                    )
                    .textFieldStyle(.roundedBorder)
                    .focused($sandboxFocused)

                    HStack(spacing: 6) {
                        Text("快速試打：")
                            .font(.system(size: 11.5))
                            .foregroundColor(.secondary)
                        let samples: [(String, String)] = [
                            ("checkhaa", "中英夾雜：check 下"),
                            ("ngoseungheuisikfaan", "長句：我想去食飯"),
                            ("mgs", "簡拼：唔該晒"),
                            ("3.14", "智慧小數點"),
                        ]
                        ForEach(samples, id: \.0) { item in
                            Button {
                                vm.copySandboxSample(item.0, hint: item.1)
                                sandboxFocused = true
                            } label: {
                                Text(item.0)
                                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                                    .foregroundColor(.accentColor)
                                    .padding(.horizontal, 9)
                                    .padding(.vertical, 3.5)
                                    .background(
                                        Capsule()
                                            .fill(Color.accentColor.opacity(0.11))
                                            .overlay(
                                                Capsule()
                                                    .stroke(Color.accentColor.opacity(0.28), lineWidth: 0.7)
                                            )
                                    )
                            }
                            .buttonStyle(.plain)
                            .help("\(item.1)（點擊複製並聚焦輸入框）")
                        }
                        Spacer(minLength: 0)
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)
            }
            .padding(.trailing, 4)
            .padding(.bottom, 12)
        }
    }

    // MARK: - Tab 3: 雲端同步

    private var syncTab: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                PageHeader(
                    title: "雲端同步",
                    subtitle: "透過 Google Drive 專用隱藏空間或本機資料夾，跨裝置安全同步詞庫與偏好。"
                ) {
                    Button {
                        vm.syncNow()
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: "arrow.triangle.2.circlepath")
                                .font(.system(size: 11.5, weight: .semibold))
                            Text("立即同步")
                        }
                    }
                    .jyGlassProminentButton()
                    .disabled(vm.isBusy)
                }

                // Hero Account Card
                VStack(alignment: .leading, spacing: 12) {
                    HStack(spacing: 12) {
                        let tint: Color = vm.gdriveConnected ? Color(red: 0.20, green: 0.72, blue: 0.34) : .accentColor
                        ZStack {
                            RoundedRectangle(cornerRadius: 11, style: .continuous)
                                .fill(tint.opacity(0.14))
                            Image(systemName: vm.gdriveConnected ? "checkmark.icloud.fill" : "icloud")
                                .font(.system(size: 20, weight: .semibold))
                                .foregroundColor(tint)
                        }
                        .frame(width: 46, height: 46)

                        VStack(alignment: .leading, spacing: 3) {
                            HStack(spacing: 7) {
                                Text(vm.gdriveConnected ? (vm.gdriveEmail ?? "Google 帳號") : "Google Drive")
                                    .font(.system(size: 15, weight: .semibold))
                                if vm.gdriveConnected {
                                    StatusPill(text: "已連線", tint: tint, showDot: true)
                                } else {
                                    StatusPill(text: "未登入", tint: .secondary, showDot: true)
                                }
                            }
                            Text("上次同步：\(vm.lastSyncText)")
                                .font(.system(size: 12))
                                .foregroundColor(.secondary)
                        }

                        Spacer()

                        if vm.isBusy {
                            ProgressView()
                                .controlSize(.small)
                                .padding(.trailing, 4)
                        }

                        if vm.gdriveConnected {
                            Button("登出") {
                                vm.logoutGoogleDrive()
                            }
                            .jyGlassSecondaryButton()
                            .disabled(vm.isBusy)
                        } else {
                            Button("登入 Google Drive") {
                                vm.loginGoogleDrive()
                            }
                            .jyGlassProminentButton()
                            .disabled(vm.isBusy)
                        }
                    }

                    if !vm.statusMessage.isEmpty {
                        Divider()
                        HStack(spacing: 6) {
                            Image(systemName: "info.circle")
                                .font(.system(size: 12))
                                .foregroundColor(.accentColor)
                            Text(vm.statusMessage)
                                .font(.system(size: 12))
                                .foregroundColor(.secondary)
                        }
                    }

                    DisclosureGroup("進階設定（自訂 OAuth 用戶端）", isExpanded: $vm.showAdvancedOAuth) {
                        VStack(alignment: .leading, spacing: 8) {
                            Text("Google OAuth Client ID")
                                .font(.system(size: 11.5))
                                .foregroundColor(.secondary)
                            TextField("Google OAuth Client ID", text: $vm.gdriveClientId)
                                .textFieldStyle(.roundedBorder)
                                .onSubmit { vm.save() }

                            Text("Google OAuth Client Secret（選填）")
                                .font(.system(size: 11.5))
                                .foregroundColor(.secondary)
                            SecureField("Google OAuth Client Secret（選填）", text: $vm.gdriveClientSecret)
                                .textFieldStyle(.roundedBorder)
                                .onSubmit { vm.save() }
                        }
                        .padding(.top, 6)
                    }
                    .font(.system(size: 12))
                    .foregroundColor(.secondary)
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)

                GroupSectionHeader(title: "自動同步偏好")
                VStack(spacing: 8) {
                    SettingRow(
                        symbol: "arrow.clockwise",
                        title: "啟用背景自動同步",
                        description: "自動合併詞頻、語境習慣、主題密度偏好與自訂詞條"
                    ) {
                        Toggle("", isOn: Binding(
                            get: { vm.config.auto_sync_enabled },
                            set: { vm.config.auto_sync_enabled = $0; vm.save() }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                    Divider()
                    SettingRow(
                        symbol: "clock",
                        title: "自動同步間隔",
                        description: "無鎖背景快照同步，不影響打字流暢度"
                    ) {
                        Picker("", selection: Binding(
                            get: { vm.config.auto_sync_interval_secs },
                            set: { vm.config.auto_sync_interval_secs = $0; vm.save() }
                        )) {
                            Text("每 1 分鐘").tag(60)
                            Text("每 5 分鐘").tag(300)
                            Text("每 15 分鐘").tag(900)
                            Text("每 30 分鐘").tag(1800)
                        }
                        .labelsHidden()
                        .frame(width: 130)
                    }
                    Divider()
                    SettingRow(
                        symbol: "person.crop.circle",
                        title: "裝置名稱 (device_id)",
                        description: "於多台裝置間區分同步來源"
                    ) {
                        TextField("mac-main", text: Binding(
                            get: { vm.config.device_id },
                            set: { vm.config.device_id = $0 }
                        ))
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 170)
                        .onSubmit { vm.save() }
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)

                GroupSectionHeader(title: "本機備用同步資料夾")
                VStack(spacing: 8) {
                    SettingRow(
                        symbol: "folder",
                        title: "同步目錄",
                        description: vm.config.sync_dir ?? "尚未設定（未登入 Google Drive 時作為備用同步來源）"
                    ) {
                        HStack(spacing: 6) {
                            Button("選擇資料夾…") {
                                vm.chooseSyncFolder()
                            }
                            .jyGlassSecondaryButton()
                            if vm.config.sync_dir != nil {
                                Button("清除") {
                                    vm.config.sync_dir = nil
                                    vm.save(toastMessage: "已清除備用同步資料夾。")
                                    vm.statusMessage = "已清除備用同步資料夾。"
                                }
                                .jyGlassSecondaryButton()
                            }
                            Button {
                                vm.openConfigFolder()
                            } label: {
                                Image(systemName: "arrow.up.right.square")
                            }
                            .buttonStyle(.borderless)
                            .help("開啟本機設定資料夾")
                        }
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)

                Text("採用無鎖背景快照同步，僅存取應用程式專用隱藏空間（appDataFolder），不會阻塞打字或讀取您的其他檔案。")
                    .font(.system(size: 11.5))
                    .foregroundColor(.secondary)
                    .padding(.horizontal, 4)
            }
            .padding(.trailing, 4)
            .padding(.bottom, 12)
        }
    }

    // MARK: - Tab 4: 自訂詞條

    private var customWordsTab: some View {
        let items = vm.activeCustomWords()
        return VStack(alignment: .leading, spacing: 12) {
            PageHeader(
                title: "自訂詞條",
                subtitle: "新增專屬簡拼與詞語，變更即時寫入並隨雲端同步。"
            ) {
                HStack(spacing: 6) {
                    Button("匯出 TSV") {
                        vm.exportCustomWordsTSV()
                    }
                    .jyGlassSecondaryButton()
                    Button("匯入 TSV") {
                        vm.importCustomWordsTSV()
                    }
                    .jyGlassSecondaryButton()
                }
            }

            // Inline Add/Edit Card
            HStack(spacing: 8) {
                Image(systemName: vm.editingOriginal == nil ? "plus.circle.fill" : "pencil.circle.fill")
                    .font(.system(size: 14))
                    .foregroundColor(.accentColor)
                TextField("編碼（如 wfh）", text: $vm.newWordCode)
                    .textFieldStyle(.roundedBorder)
                    .frame(width: 140)
                TextField("詞語（如 在家工作）", text: $vm.newWordText)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        vm.saveCustomWord()
                    }
                if vm.editingOriginal != nil {
                    Button("取消") {
                        vm.cancelEditWord()
                    }
                    .jyGlassSecondaryButton()
                }
                Button(vm.editingOriginal == nil ? "新增" : "更新") {
                    vm.saveCustomWord()
                }
                .jyGlassProminentButton()
            }
            .padding(12)
            .jyGlassSurfaceCard(cornerRadius: 12)

            HStack(spacing: 8) {
                SearchFieldBar(placeholder: "搜尋編碼或詞語…", text: $vm.wordSearch)
                StatusPill(text: "\(vm.totalCustomWordsCount()) 筆", tint: .secondary)
            }

            ScrollView {
                if items.isEmpty {
                    VStack(spacing: 8) {
                        Image(systemName: "text.badge.plus")
                            .font(.system(size: 26))
                            .foregroundColor(.secondary)
                        Text("暫無符合的自訂詞條")
                            .font(.system(size: 13))
                            .foregroundColor(.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 48)
                } else {
                    LazyVStack(spacing: 0) {
                        ForEach(Array(items.enumerated()), id: \.element.id) { idx, item in
                            if idx > 0 {
                                Divider()
                            }
                            HStack(spacing: 10) {
                                Text(item.code)
                                    .font(.system(size: 12, weight: .medium, design: .monospaced))
                                    .foregroundColor(.accentColor)
                                    .padding(.horizontal, 7)
                                    .padding(.vertical, 2)
                                    .background(
                                        RoundedRectangle(cornerRadius: 5, style: .continuous)
                                            .fill(Color.accentColor.opacity(0.10))
                                            .overlay(
                                                RoundedRectangle(cornerRadius: 5, style: .continuous)
                                                    .stroke(Color.accentColor.opacity(0.22), lineWidth: 0.6)
                                            )
                                    )
                                Text("→")
                                    .font(.system(size: 11.5))
                                    .foregroundColor(.secondary)
                                Text(item.text)
                                    .font(.system(size: 13))
                                Spacer()
                                Button {
                                    vm.beginEditWord(item)
                                } label: {
                                    Image(systemName: "pencil")
                                        .font(.system(size: 12))
                                        .foregroundColor(.secondary)
                                }
                                .buttonStyle(.borderless)
                                .help("編輯此詞條")
                                Button {
                                    vm.removeCustomWord(item)
                                } label: {
                                    Image(systemName: "trash")
                                        .font(.system(size: 12))
                                        .foregroundColor(Color(red: 0.88, green: 0.28, blue: 0.26))
                                }
                                .buttonStyle(.borderless)
                                .help("刪除此詞條")
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .contentShape(Rectangle())
                            .onTapGesture {
                                vm.beginEditWord(item)
                            }
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .jyGlassSurfaceCard(cornerRadius: 12)
        }
    }

    // MARK: - Tab 5: 學習詞庫

    private var userDbTab: some View {
        let total = vm.stats.phrases + vm.stats.bigrams
        return VStack(alignment: .leading, spacing: 12) {
            PageHeader(
                title: "學習詞庫",
                subtitle: "檢視、搜尋與忘記錯誤的個人詞頻及語境習慣（刪除會隨雲端同步防復活）。"
            ) {
                Button("清除學習紀錄", role: .destructive) {
                    vm.showClearConfirm = true
                }
                .jyGlassSecondaryButton()
            }

            // 3 KPI Stat Cards
            HStack(spacing: 10) {
                KpiStatCard(
                    symbol: "books.vertical",
                    value: "\(total)",
                    label: "總詞條",
                    tint: .accentColor
                )
                KpiStatCard(
                    symbol: "textformat",
                    value: "\(vm.stats.phrases)",
                    label: "詞組",
                    tint: Color(red: 0.20, green: 0.72, blue: 0.34)
                )
                KpiStatCard(
                    symbol: "lightbulb",
                    value: "\(vm.stats.bigrams)",
                    label: "語境 Bigram",
                    tint: Color(red: 0.90, green: 0.58, blue: 0.12)
                )
            }

            // Search + Filter
            HStack(spacing: 10) {
                SearchFieldBar(placeholder: "搜尋編碼、前詞或文字…", text: $vm.userDbSearch)
                    .onChange(of: vm.userDbSearch) { _ in
                        vm.refreshUserDbEntries()
                    }
                Picker("", selection: $vm.userDbFilter) {
                    ForEach(UserDbFilter.allCases) { f in
                        Text(f.label).tag(f)
                    }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .frame(width: 244)
                .onChange(of: vm.userDbFilter) { _ in
                    vm.refreshUserDbEntries()
                }
            }

            // Entry List
            ScrollView {
                if vm.userDbEntries.isEmpty {
                    VStack(spacing: 8) {
                        Image(systemName: "books.vertical")
                            .font(.system(size: 26))
                            .foregroundColor(.secondary)
                        Text("暫無符合的學習紀錄")
                            .font(.system(size: 13))
                            .foregroundColor(.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 48)
                } else {
                    LazyVStack(spacing: 0) {
                        ForEach(Array(vm.userDbEntries.prefix(200).enumerated()), id: \.element.id) { idx, row in
                            if idx > 0 {
                                Divider()
                            }
                            HStack(spacing: 8) {
                                StatusPill(
                                    text: row.is_bigram ? "語境" : "詞頻",
                                    tint: row.is_bigram ? Color(red: 0.90, green: 0.58, blue: 0.12) : .accentColor
                                )
                                Text(row.code)
                                    .font(.system(size: 11.5, design: .monospaced))
                                    .foregroundColor(.secondary)
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .background(
                                        RoundedRectangle(cornerRadius: 4, style: .continuous)
                                            .fill(Color.primary.opacity(0.06))
                                    )
                                Text("→")
                                    .font(.system(size: 11))
                                    .foregroundColor(.secondary)
                                Text(row.text)
                                    .font(.system(size: 13))
                                    .lineLimit(1)
                                Spacer()
                                StatusPill(text: "\(row.count) 次", tint: .secondary)
                                Button {
                                    vm.removeUserDbEntry(row)
                                } label: {
                                    Image(systemName: "trash")
                                        .font(.system(size: 12))
                                        .foregroundColor(Color(red: 0.88, green: 0.28, blue: 0.26))
                                }
                                .buttonStyle(.borderless)
                                .help("忘記並刪除（寫入墓碑防復活）")
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 7)
                        }
                        if vm.userDbEntries.count > 200 {
                            Text("僅顯示前 200 筆（目前查詢共 \(vm.userDbEntries.count) 筆，上限 500 筆），請使用搜尋縮小範圍。")
                                .font(.system(size: 11.5))
                                .foregroundColor(.secondary)
                                .padding(.vertical, 8)
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .jyGlassSurfaceCard(cornerRadius: 12)
        }
    }

    // MARK: - Tab 6: 預設英文程式

    private var appsTab: some View {
        let appIds = vm.filteredAppIds()
        return VStack(alignment: .leading, spacing: 12) {
            PageHeader(
                title: "預設英文程式",
                subtitle: "指定啟動時自動切換為英文模式的應用程式，進入後仍可按 Shift 切換。"
            ) {
                Menu("加入執行中程式") {
                    ForEach(vm.runningApps(), id: \.bundleId) { app in
                        Button("\(app.name) (\(app.bundleId))") {
                            vm.addApp(app.bundleId)
                        }
                    }
                }
                .menuStyle(.borderlessButton)
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .fill(Color(nsColor: .controlBackgroundColor).opacity(0.85))
                        .overlay(
                            RoundedRectangle(cornerRadius: 7, style: .continuous)
                                .stroke(Color(nsColor: .separatorColor), lineWidth: 0.7)
                        )
                )
            }

            // Inline Add Card
            HStack(spacing: 8) {
                Image(systemName: "plus.circle.fill")
                    .font(.system(size: 14))
                    .foregroundColor(.accentColor)
                TextField("Bundle ID 或 Windows 執行檔名稱（例如 com.apple.Terminal）", text: $vm.newAppId)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        vm.addApp(vm.newAppId)
                    }
                Button("新增") {
                    vm.addApp(vm.newAppId)
                }
                .jyGlassProminentButton()
            }
            .padding(12)
            .jyGlassSurfaceCard(cornerRadius: 12)

            SearchFieldBar(placeholder: "搜尋程式名稱或識別碼…", text: $vm.appSearch)

            ScrollView {
                if appIds.isEmpty {
                    VStack(spacing: 8) {
                        Image(systemName: "square.grid.2x2")
                            .font(.system(size: 26))
                            .foregroundColor(.secondary)
                        Text("暫無符合的應用程式")
                            .font(.system(size: 13))
                            .foregroundColor(.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 44)
                } else {
                    LazyVStack(spacing: 0) {
                        ForEach(Array(appIds.enumerated()), id: \.element) { idx, appId in
                            if idx > 0 {
                                Divider()
                            }
                            let meta = vm.resolveAppMeta(appId)
                            HStack(spacing: 10) {
                                StatusPill(
                                    text: meta.isWindowsExe ? "WIN" : "MAC",
                                    tint: meta.isWindowsExe ? .accentColor : .secondary
                                )
                                if let icon = meta.icon {
                                    Image(nsImage: icon)
                                        .resizable()
                                        .frame(width: 22, height: 22)
                                } else {
                                    Image(systemName: meta.isWindowsExe ? "desktopcomputer" : "app")
                                        .frame(width: 22, height: 22)
                                        .foregroundColor(.secondary)
                                }
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(meta.displayName)
                                        .font(.system(size: 13, weight: .medium))
                                    Text(appId)
                                        .font(.system(size: 11, design: .monospaced))
                                        .foregroundColor(.secondary)
                                        .lineLimit(1)
                                }
                                Spacer()
                                Toggle("", isOn: Binding(
                                    get: { vm.config.app_options[appId]?.ascii_mode ?? true },
                                    set: {
                                        vm.config.app_options[appId] = AppOptionConfig(ascii_mode: $0)
                                        vm.save()
                                    }
                                ))
                                .labelsHidden()
                                .toggleStyle(.switch)
                                Button {
                                    vm.removeApp(appId)
                                } label: {
                                    Image(systemName: "trash")
                                        .font(.system(size: 12))
                                        .foregroundColor(Color(red: 0.88, green: 0.28, blue: 0.26))
                                }
                                .buttonStyle(.borderless)
                                .help("移除規則")
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 7)
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .jyGlassSurfaceCard(cornerRadius: 12)
        }
    }
}

// MARK: - Window Controller

final class SettingsWindowController: NSObject, NSWindowDelegate {
    static let shared = SettingsWindowController()

    private var window: NSWindow?
    private let viewModel = SettingsViewModel()

    func show() {
        viewModel.reloadFromDisk(showToast: false)
        if let win = window {
            NSApp.activate(ignoringOtherApps: true)
            win.makeKeyAndOrderFront(nil)
            return
        }

        let hosting = NSHostingController(rootView: SettingsView(vm: viewModel))
        let win = NSWindow(contentViewController: hosting)
        win.title = "JyutIME 設定"
        win.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        win.titlebarAppearsTransparent = true
        win.titleVisibility = .hidden
        win.isMovableByWindowBackground = true
        win.isReleasedWhenClosed = false
        win.minSize = NSSize(width: 760, height: 540)
        win.setContentSize(NSSize(width: 892, height: 648))
        win.center()
        win.delegate = self
        self.window = win

        NSApp.activate(ignoringOtherApps: true)
        win.makeKeyAndOrderFront(nil)
    }
}
