import AppKit
import SwiftUI
import UniformTypeIdentifiers

// MARK: - Atomic Private File I/O & Corruption Backup

private enum JyutAtomicFile {
    static let privateMode = NSNumber(value: Int16(0o600))

    static func writePrivate(_ data: Data, to url: URL) throws {
        let fm = FileManager.default
        let dir = url.deletingLastPathComponent()
        try fm.createDirectory(at: dir, withIntermediateDirectories: true)

        let tmp = dir.appendingPathComponent(
            ".\(url.lastPathComponent).tmp-\(ProcessInfo.processInfo.processIdentifier)-\(UUID().uuidString)"
        )
        var shouldCleanupTmp = true
        defer {
            if shouldCleanupTmp && fm.fileExists(atPath: tmp.path) {
                try? fm.removeItem(at: tmp)
            }
        }

        let created = fm.createFile(
            atPath: tmp.path,
            contents: data,
            attributes: [.posixPermissions: privateMode]
        )
        if !created {
            throw NSError(
                domain: NSCocoaErrorDomain,
                code: NSFileWriteUnknownError,
                userInfo: [NSLocalizedDescriptionKey: "無法建立暫存檔案：\(tmp.lastPathComponent)"]
            )
        }
        try? fm.setAttributes([.posixPermissions: privateMode], ofItemAtPath: tmp.path)

        if fm.fileExists(atPath: url.path) {
            _ = try fm.replaceItemAt(url, withItemAt: tmp)
        } else {
            try fm.moveItem(at: tmp, to: url)
        }
        shouldCleanupTmp = false
        try? fm.setAttributes([.posixPermissions: privateMode], ofItemAtPath: url.path)
    }

    static func backupCorruptFile(at url: URL) -> String? {
        let fm = FileManager.default
        guard fm.fileExists(atPath: url.path) else { return nil }
        let ts = Int64(Date().timeIntervalSince1970)
        var backupName = "\(url.lastPathComponent).corrupt-\(ts)"
        var backupURL = url.deletingLastPathComponent().appendingPathComponent(backupName)
        if fm.fileExists(atPath: backupURL.path) {
            let suffix = String(UUID().uuidString.prefix(6)).lowercased()
            backupName = "\(url.lastPathComponent).corrupt-\(ts)-\(suffix)"
            backupURL = url.deletingLastPathComponent().appendingPathComponent(backupName)
        }
        do {
            try fm.moveItem(at: url, to: backupURL)
            try? fm.setAttributes([.posixPermissions: privateMode], ofItemAtPath: backupURL.path)
            return backupName
        } catch {
            return nil
        }
    }
}

struct FileLoadOutcome<T> {
    let value: T
    let errorMessage: String?
}

// MARK: - Config & Normalization

struct AppOptionConfig: Codable, Equatable {
    var ascii_mode: Bool
}

enum JyutConfigNormalization {
    static let validSyncIntervals: [Int] = [60, 300, 900, 1800]

    static func theme(_ raw: String) -> String {
        JyutThemePreset.from(name: raw).rawValue
    }

    static func density(_ raw: String) -> String {
        JyutDensityPreset.from(name: raw).rawValue
    }

    static func layout(_ raw: String) -> String {
        raw == "vertical" ? "vertical" : "horizontal"
    }

    static func syncInterval(_ raw: Int) -> Int {
        if validSyncIntervals.contains(raw) {
            return raw
        }
        if raw <= 0 {
            return 300
        }
        if raw <= 60 {
            return 60
        }
        if raw <= 300 {
            return 300
        }
        if raw <= 900 {
            return 900
        }
        return 1800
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
        let rawDeviceId = try c.decodeIfPresent(String.self, forKey: .device_id) ?? "mac-main"
        let trimmedDeviceId = rawDeviceId.trimmingCharacters(in: .whitespacesAndNewlines)
        device_id = trimmedDeviceId.isEmpty ? "mac-main" : trimmedDeviceId
        auto_sync_enabled = try c.decodeIfPresent(Bool.self, forKey: .auto_sync_enabled) ?? true
        let rawInterval = try c.decodeIfPresent(Int.self, forKey: .auto_sync_interval_secs) ?? 300
        auto_sync_interval_secs = JyutConfigNormalization.syncInterval(rawInterval)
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

    static func loadWithStatus() -> FileLoadOutcome<JyutConfig> {
        let url = configURL
        guard FileManager.default.fileExists(atPath: url.path) else {
            return FileLoadOutcome(value: JyutConfig(), errorMessage: nil)
        }
        let data: Data
        do {
            data = try Data(contentsOf: url)
        } catch {
            return FileLoadOutcome(
                value: JyutConfig(),
                errorMessage: "無法讀取設定檔 config.json：\(error.localizedDescription)"
            )
        }
        do {
            let cfg = try JSONDecoder().decode(JyutConfig.self, from: data)
            return FileLoadOutcome(value: cfg, errorMessage: nil)
        } catch {
            let backup = JyutAtomicFile.backupCorruptFile(at: url)
            let msg: String
            if let backup = backup {
                msg = "設定檔 config.json 格式損毀，已備份為 \(backup) 並暫以預設值載入。"
            } else {
                msg = "設定檔 config.json 格式損毀，暫以預設值載入（自動備份失敗）。"
            }
            return FileLoadOutcome(value: JyutConfig(), errorMessage: msg)
        }
    }

    static func load() -> JyutConfig {
        loadWithStatus().value
    }

    @discardableResult
    mutating func save() -> Bool {
        updated_at = Int64(Date().timeIntervalSince1970)
        font_size = max(13, min(24, font_size))
        page_size = max(5, min(8, page_size))
        auto_space_ttl_secs = max(3, min(30, auto_space_ttl_secs))
        auto_sync_interval_secs = JyutConfigNormalization.syncInterval(auto_sync_interval_secs)
        candidate_layout = JyutConfigNormalization.layout(candidate_layout)
        candidate_theme = JyutConfigNormalization.theme(candidate_theme)
        candidate_density = JyutConfigNormalization.density(candidate_density)
        let trimmedDevice = device_id.trimmingCharacters(in: .whitespacesAndNewlines)
        device_id = trimmedDevice.isEmpty ? "mac-main" : trimmedDevice

        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        do {
            let data = try encoder.encode(self)
            try JyutAtomicFile.writePrivate(data, to: Self.configURL)
            _ = RustEngine.shared.reloadConfig()
            return true
        } catch {
            return false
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

    static func loadWithStatus() -> FileLoadOutcome<CustomWordsFile> {
        let url = JyutConfig.customWordsURL
        guard FileManager.default.fileExists(atPath: url.path) else {
            return FileLoadOutcome(value: CustomWordsFile(), errorMessage: nil)
        }
        let data: Data
        do {
            data = try Data(contentsOf: url)
        } catch {
            return FileLoadOutcome(
                value: CustomWordsFile(),
                errorMessage: "無法讀取自訂詞庫 custom_words.json：\(error.localizedDescription)"
            )
        }
        do {
            let cw = try JSONDecoder().decode(CustomWordsFile.self, from: data)
            return FileLoadOutcome(value: cw, errorMessage: nil)
        } catch {
            let backup = JyutAtomicFile.backupCorruptFile(at: url)
            let msg: String
            if let backup = backup {
                msg = "自訂詞庫 custom_words.json 格式損毀，已備份為 \(backup) 並暫以空白清單載入。"
            } else {
                msg = "自訂詞庫 custom_words.json 格式損毀，暫以空白清單載入（自動備份失敗）。"
            }
            return FileLoadOutcome(value: CustomWordsFile(), errorMessage: msg)
        }
    }

    static func load() -> CustomWordsFile {
        loadWithStatus().value
    }

    @discardableResult
    func save() -> Bool {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        do {
            let data = try encoder.encode(self)
            try JyutAtomicFile.writePrivate(data, to: JyutConfig.customWordsURL)
            _ = RustEngine.shared.reloadCustomWords()
            return true
        } catch {
            return false
        }
    }
}

// MARK: - Navigation, Backdrop, Toast & Lightweight State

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

enum PreviewAppearance: String, CaseIterable, Identifiable {
    case system = "跟隨系統"
    case light = "淺色"
    case dark = "深色"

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
    case warning
    case error

    var symbol: String {
        switch self {
        case .info: return "info.circle.fill"
        case .success: return "checkmark.circle.fill"
        case .warning: return "exclamationmark.circle.fill"
        case .error: return "exclamationmark.triangle.fill"
        }
    }

    var tint: Color {
        switch self {
        case .info: return .accentColor
        case .success: return Color(red: 0.20, green: 0.72, blue: 0.34)
        case .warning: return Color(red: 0.90, green: 0.58, blue: 0.12)
        case .error: return Color(red: 0.90, green: 0.28, blue: 0.26)
        }
    }
}

struct SettingsToast: Equatable {
    let id = UUID()
    let message: String
    let kind: SettingsToastKind
}

struct ResolvedAppMeta {
    let displayName: String
    let icon: NSImage?
    let isWindowsExe: Bool
}

/// Isolated hover state so hovering a theme swatch never recomputes the full SettingsView.
final class ThemeHoverState: ObservableObject {
    @Published var hoveredThemeId: String? = nil
}

// MARK: - ViewModel

final class SettingsViewModel: ObservableObject {
    @Published var selectedSection: SettingsSection = .appearance
    @Published var previewBackdrop: PreviewBackdrop = .wallpaper
    @Published var previewAppearance: PreviewAppearance = .system
    @Published var previewSelectedIndex: Int = 0
    @Published var config: JyutConfig
    @Published var customWords: CustomWordsFile
    @Published var statusMessage: String = ""
    @Published var loadErrorBanner: String? = nil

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
    @Published var deviceIdDraft: String = "mac-main"
    @Published var isBusy: Bool = false
    @Published var lastSyncText: String = "尚未同步"

    @Published var stats: UserDbStats = UserDbStats(phrases: 0, bigrams: 0, custom_words: 0)
    @Published var userDbSearch: String = ""
    @Published var userDbFilter: UserDbFilter = .all
    @Published var userDbEntries: [UserDbRow] = []
    @Published var isLoadingUserDb: Bool = false
    @Published var showClearConfirm: Bool = false

    @Published var checkingUpdate: Bool = false
    @Published var updateInfo: UpdateCheckResult? = nil
    @Published var remoteVersionBadge: String? = nil
    @Published var remoteReleaseURL: String? = nil

    @Published var toast: SettingsToast? = nil

    // Cached filtered lists so SwiftUI body avoids re-filtering/re-sorting or querying NSWorkspace.
    @Published private(set) var cachedCustomWords: [CustomWordItem] = []
    @Published private(set) var cachedTotalCustomWordsCount: Int = 0
    @Published private(set) var cachedFilteredAppIds: [String] = []
    @Published private(set) var cachedRunningApps: [(name: String, bundleId: String)] = []

    let themeHoverState = ThemeHoverState()

    private var toastDismissWorkItem: DispatchWorkItem?
    private var userDbSearchWorkItem: DispatchWorkItem?
    private var userDbQueryGeneration: Int = 0
    private var appMetaCache: [String: ResolvedAppMeta] = [:]
    private var syncObserver: NSObjectProtocol?
    private var configObserver: NSObjectProtocol?
    private var didLoadUserDb: Bool = false

    static let localAppVersion: String = {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0.0"
    }()

    private static let syncDateFormatter: DateFormatter = {
        let fmt = DateFormatter()
        fmt.locale = Locale(identifier: "zh_HK")
        fmt.dateFormat = "yyyy-MM-dd HH:mm:ss"
        return fmt
    }()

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
        let cfgOutcome = JyutConfig.loadWithStatus()
        let cwOutcome = CustomWordsFile.loadWithStatus()
        let cfg = cfgOutcome.value
        config = cfg
        customWords = cwOutcome.value
        gdriveClientId = cfg.gdrive_client_id ?? ""
        gdriveClientSecret = cfg.gdrive_client_secret ?? ""
        deviceIdDraft = cfg.device_id
        loadErrorBanner = Self.combineErrors(cfgOutcome.errorMessage, cwOutcome.errorMessage)

        rebuildCustomWordsCache()
        rebuildFilteredAppsCache()
        refreshRunningApps()
        refreshGDriveStatus()
        refreshStats()
        refreshLastSyncText()
        refreshRemoteUpdateBadgeFromDefaults()

        // Defer refreshUserDbEntries() until the user actually selects the .userDb tab.
        syncObserver = NotificationCenter.default.addObserver(
            forName: JyutConstants.didSyncNotification,
            object: nil,
            queue: .main
        ) { [weak self] note in
            self?.refreshLastSyncText()
            self?.reloadFromDisk(showToast: false, notifyEngine: false)
            if let msg = note.object as? String, !msg.isEmpty {
                self?.statusMessage = msg
                self?.showToast(msg, kind: .success)
            }
        }
        configObserver = NotificationCenter.default.addObserver(
            forName: JyutConstants.configDidChangeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.reloadFromDisk(showToast: false, notifyEngine: false)
        }
    }

    deinit {
        toastDismissWorkItem?.cancel()
        userDbSearchWorkItem?.cancel()
        if let obs = syncObserver {
            NotificationCenter.default.removeObserver(obs)
        }
        if let obs = configObserver {
            NotificationCenter.default.removeObserver(obs)
        }
    }

    func releaseCaches() {
        toastDismissWorkItem?.cancel()
        toastDismissWorkItem = nil
        userDbSearchWorkItem?.cancel()
        userDbSearchWorkItem = nil
        userDbQueryGeneration += 1
        userDbEntries.removeAll(keepingCapacity: false)
        appMetaCache.removeAll(keepingCapacity: false)
        cachedRunningApps.removeAll(keepingCapacity: false)
        cachedFilteredAppIds.removeAll(keepingCapacity: false)
        cachedCustomWords.removeAll(keepingCapacity: false)
        didLoadUserDb = false
        isLoadingUserDb = false
        toast = nil
    }

    private static func combineErrors(_ a: String?, _ b: String?) -> String? {
        let msgs = [a, b].compactMap { $0?.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        return msgs.isEmpty ? nil : msgs.joined(separator: "\n")
    }

    static func isVersion(_ remote: String, newerThan local: String) -> Bool {
        func parse(_ raw: String) -> [Int] {
            var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            if s.hasPrefix("v") || s.hasPrefix("V") {
                s.removeFirst()
            }
            let core = s.split(separator: "-", maxSplits: 1).first.map(String.init) ?? s
            return core.split(separator: ".").map { Int($0) ?? 0 }
        }
        let r = parse(remote)
        let l = parse(local)
        let n = max(r.count, l.count)
        for i in 0..<n {
            let rv = i < r.count ? r[i] : 0
            let lv = i < l.count ? l[i] : 0
            if rv != lv { return rv > lv }
        }
        return false
    }

    func refreshRemoteUpdateBadgeFromDefaults() {
        let defaults = UserDefaults.standard
        if let remote = defaults.string(forKey: JyutConstants.latestRemoteVersionKey),
           !remote.isEmpty,
           Self.isVersion(remote, newerThan: Self.localAppVersion) {
            remoteVersionBadge = remote
            remoteReleaseURL = defaults.string(forKey: JyutConstants.latestReleaseUrlKey)
        } else {
            remoteVersionBadge = nil
            remoteReleaseURL = nil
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

    func reloadFromDisk(showToast shouldToast: Bool = false, notifyEngine: Bool = true) {
        if notifyEngine {
            _ = RustEngine.shared.reloadConfig()
            _ = RustEngine.shared.reloadCustomWords()
        }

        // Preserve half-edited text fields during background reload notifications.
        let dirtyClientId = gdriveClientId != (config.gdrive_client_id ?? "")
        let dirtyClientSecret = gdriveClientSecret != (config.gdrive_client_secret ?? "")
        let dirtyDeviceId = deviceIdDraft != config.device_id

        let cfgOutcome = JyutConfig.loadWithStatus()
        let cwOutcome = CustomWordsFile.loadWithStatus()
        let cfg = cfgOutcome.value
        config = cfg
        customWords = cwOutcome.value
        if !dirtyClientId {
            gdriveClientId = cfg.gdrive_client_id ?? ""
        }
        if !dirtyClientSecret {
            gdriveClientSecret = cfg.gdrive_client_secret ?? ""
        }
        if !dirtyDeviceId {
            deviceIdDraft = cfg.device_id
        }

        if let err = Self.combineErrors(cfgOutcome.errorMessage, cwOutcome.errorMessage) {
            loadErrorBanner = err
            showToast(err, kind: .error)
        }

        rebuildCustomWordsCache()
        rebuildFilteredAppsCache()
        refreshRunningApps()
        refreshGDriveStatus()
        refreshStats()
        if selectedSection == .userDb && didLoadUserDb {
            refreshUserDbEntries(immediate: true)
        }
        refreshLastSyncText()
        refreshRemoteUpdateBadgeFromDefaults()
        if shouldToast && loadErrorBanner == nil {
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

    func ensureUserDbLoaded() {
        refreshStats()
        if !didLoadUserDb {
            didLoadUserDb = true
            refreshUserDbEntries(immediate: true)
        }
    }

    func refreshUserDbEntries(immediate: Bool = false) {
        userDbSearchWorkItem?.cancel()
        didLoadUserDb = true
        let q = userDbSearch.trimmingCharacters(in: .whitespacesAndNewlines)
        let filter = userDbFilter.filterBigramArg
        userDbQueryGeneration += 1
        let gen = userDbQueryGeneration
        isLoadingUserDb = true

        let work = DispatchWorkItem { [weak self] in
            DispatchQueue.global(qos: .userInitiated).async {
                let rows = RustEngine.shared.listUserDbEntries(query: q, filterBigram: filter)
                DispatchQueue.main.async {
                    guard let self = self, self.userDbQueryGeneration == gen else { return }
                    self.userDbEntries = rows
                    self.isLoadingUserDb = false
                }
            }
        }
        userDbSearchWorkItem = work
        if immediate {
            DispatchQueue.main.async(execute: work)
        } else {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.15, execute: work)
        }
    }

    func removeUserDbEntry(_ row: UserDbRow) {
        if RustEngine.shared.removeUserDbEntry(rawKey: row.raw_key) {
            refreshStats()
            refreshUserDbEntries(immediate: true)
            showToast("已忘記「\(row.text)」（寫入墓碑防復活）。", kind: .info)
        } else {
            showToast("無法刪除「\(row.text)」。", kind: .error)
        }
    }

    func clearLearningHistory() {
        if RustEngine.shared.clearUserDb() {
            refreshStats()
            refreshUserDbEntries(immediate: true)
            statusMessage = "已清除本機學習紀錄。"
            showToast("已清除本機學習紀錄。", kind: .info)
        } else {
            showToast("清除學習紀錄失敗。", kind: .error)
        }
    }

    func checkForUpdates() {
        guard !checkingUpdate else { return }
        checkingUpdate = true
        DispatchQueue.global(qos: .userInitiated).async {
            let result = RustEngine.shared.checkUpdates()
            DispatchQueue.main.async {
                self.checkingUpdate = false
                if let err = result.error, !err.isEmpty {
                    self.showToast(err, kind: .error)
                    return
                }
                self.updateInfo = result
                let current = result.current_version ?? Self.localAppVersion
                let latest = result.latest_version ?? current
                let defaults = UserDefaults.standard
                defaults.set(Date().timeIntervalSince1970, forKey: JyutConstants.lastUpdateCheckAtKey)
                if result.has_update {
                    defaults.set(latest, forKey: JyutConstants.latestRemoteVersionKey)
                    if let url = result.release_url, !url.isEmpty {
                        defaults.set(url, forKey: JyutConstants.latestReleaseUrlKey)
                    }
                    self.refreshRemoteUpdateBadgeFromDefaults()
                    self.showToast("發現新版本 v\(latest)（目前 v\(current)）。", kind: .info)
                } else {
                    defaults.removeObject(forKey: JyutConstants.latestRemoteVersionKey)
                    defaults.removeObject(forKey: JyutConstants.latestReleaseUrlKey)
                    self.refreshRemoteUpdateBadgeFromDefaults()
                    self.showToast("目前已是最新版本 v\(current)。", kind: .success)
                }
            }
        }
    }

    func openReleasePage() {
        let raw = updateInfo?.release_url ?? remoteReleaseURL
        guard let raw = raw,
              let url = URL(string: raw),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http" else {
            return
        }
        NSWorkspace.shared.open(url)
    }

    func refreshLastSyncText() {
        let ts = UserDefaults.standard.double(forKey: JyutConstants.lastSyncAtKey)
        if ts <= 0 {
            lastSyncText = "尚未同步"
            return
        }
        lastSyncText = Self.syncDateFormatter.string(from: Date(timeIntervalSince1970: ts))
    }

    @discardableResult
    func save(toastMessage: String? = nil) -> Bool {
        let cid = gdriveClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let sec = gdriveClientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        let dev = deviceIdDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        config.gdrive_client_id = cid.isEmpty ? nil : cid
        config.gdrive_client_secret = sec.isEmpty ? nil : sec
        config.device_id = dev.isEmpty ? "mac-main" : dev
        deviceIdDraft = config.device_id

        guard config.save() else {
            showToast("儲存設定失敗，請檢查檔案權限或磁碟空間。", kind: .error)
            return false
        }
        if let msg = toastMessage {
            showToast(msg, kind: .success)
        }
        return true
    }

    func commitPendingSyncDraftsIfDirty() {
        let cid = gdriveClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let sec = gdriveClientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        let dev = deviceIdDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        let nextCid = cid.isEmpty ? nil : cid
        let nextSec = sec.isEmpty ? nil : sec
        let nextDev = dev.isEmpty ? "mac-main" : dev
        if nextCid != config.gdrive_client_id || nextSec != config.gdrive_client_secret || nextDev != config.device_id {
            save()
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
        guard save() else { return }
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
            if save(toastMessage: msg) {
                statusMessage = msg
            }
        }
    }

    func syncNow() {
        guard save() else { return }
        isBusy = true
        statusMessage = "正在背景同步資料…"
        DispatchQueue.global(qos: .userInitiated).async {
            let summary = RustEngine.shared.syncAll()
            DispatchQueue.main.async {
                self.isBusy = false
                self.statusMessage = summary.message
                if summary.ok {
                    UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: JyutConstants.lastSyncAtKey)
                    self.refreshLastSyncText()
                    self.reloadFromDisk(showToast: false, notifyEngine: false)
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

    func rebuildCustomWordsCache() {
        let q = wordSearch.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let active = customWords.entries.filter { !$0.deleted }
        cachedTotalCustomWordsCount = active.count
        cachedCustomWords = active
            .filter {
                q.isEmpty || $0.code.lowercased().contains(q) || $0.text.lowercased().contains(q)
            }
            .sorted { ($0.code.lowercased(), $0.text) < ($1.code.lowercased(), $1.text) }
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
        guard !code.contains(where: \.isWhitespace) else {
            showToast("編碼不可包含空白字元。", kind: .error)
            return
        }
        let now = Int64(Date().timeIntervalSince1970)
        if let orig = editingOriginal,
           orig.code.lowercased() != code || orig.text != text {
            for idx in customWords.entries.indices
            where customWords.entries[idx].code.lowercased() == orig.code.lowercased()
                && customWords.entries[idx].text == orig.text {
                customWords.entries[idx].deleted = true
                customWords.entries[idx].updated_at = now
            }
        }
        if let idx = customWords.entries.firstIndex(where: { $0.code.lowercased() == code && $0.text == text }) {
            customWords.entries[idx].code = code
            customWords.entries[idx].deleted = false
            customWords.entries[idx].updated_at = now
        } else {
            customWords.entries.append(CustomWordItem(code: code, text: text, weight: 500_000, updated_at: now, deleted: false))
        }
        let wasEditing = editingOriginal != nil
        guard customWords.save() else {
            showToast("儲存自訂詞條失敗，請檢查檔案權限或磁碟空間。", kind: .error)
            return
        }
        editingOriginal = nil
        newWordCode = ""
        newWordText = ""
        rebuildCustomWordsCache()
        refreshStats()
        showToast(wasEditing ? "已更新詞條「\(text)」。" : "已新增詞條「\(text)」。", kind: .success)
    }

    func removeCustomWord(_ item: CustomWordItem) {
        let now = Int64(Date().timeIntervalSince1970)
        let targetCode = item.code.lowercased()
        var found = false
        for idx in customWords.entries.indices
        where customWords.entries[idx].code.lowercased() == targetCode
            && customWords.entries[idx].text == item.text {
            customWords.entries[idx].deleted = true
            customWords.entries[idx].updated_at = now
            found = true
        }
        guard found else { return }
        guard customWords.save() else {
            showToast("刪除自訂詞條失敗，請檢查檔案權限或磁碟空間。", kind: .error)
            return
        }
        rebuildCustomWordsCache()
        refreshStats()
        if let orig = editingOriginal,
           orig.code.lowercased() == targetCode && orig.text == item.text {
            cancelEditWord()
        }
        showToast("已刪除詞條「\(item.text)」。", kind: .info)
    }

    func exportCustomWordsTSV() {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "jyutime_custom_words.tsv"
        panel.allowedContentTypes = [.tabSeparatedText, .plainText]
        panel.prompt = "匯出"
        if panel.runModal() == .OK, let url = panel.url {
            let lines = customWords.entries
                .filter { !$0.deleted }
                .sorted { ($0.code.lowercased(), $0.text) < ($1.code.lowercased(), $1.text) }
                .map { "\($0.code)\t\($0.text)\t\($0.weight)" }
            let body = lines.joined(separator: "\n") + "\n"
            do {
                try body.write(to: url, atomically: true, encoding: .utf8)
                showToast("已匯出 \(lines.count) 筆詞條至 \(url.lastPathComponent)。", kind: .success)
            } catch {
                showToast("匯出失敗：\(error.localizedDescription)", kind: .error)
            }
        }
    }

    private static func parseCSVRow(_ line: String) -> [String] {
        var fields: [String] = []
        var current = ""
        var inQuotes = false
        var idx = line.startIndex
        while idx < line.endIndex {
            let ch = line[idx]
            if inQuotes {
                if ch == "\"" {
                    let next = line.index(after: idx)
                    if next < line.endIndex && line[next] == "\"" {
                        current.append("\"")
                        idx = line.index(after: next)
                        continue
                    } else {
                        inQuotes = false
                    }
                } else {
                    current.append(ch)
                }
            } else if ch == "\"" && current.isEmpty {
                inQuotes = true
            } else if ch == "," {
                fields.append(current)
                current = ""
            } else {
                current.append(ch)
            }
            idx = line.index(after: idx)
        }
        fields.append(current)
        return fields
    }

    func importCustomWordsTSV() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.allowedContentTypes = [.tabSeparatedText, .plainText, .commaSeparatedText]
        panel.prompt = "匯入"
        guard panel.runModal() == .OK, let url = panel.url else { return }

        let content: String
        do {
            content = try String(contentsOf: url, encoding: .utf8)
        } catch {
            showToast("無法讀取檔案（請確認為 UTF-8 編碼）：\(error.localizedDescription)", kind: .error)
            return
        }

        let now = Int64(Date().timeIntervalSince1970)
        var imported = 0
        var skipped = 0
        for rawLine in content.components(separatedBy: .newlines) {
            let trimmedLine = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmedLine.isEmpty || trimmedLine.hasPrefix("#") { continue }
            let parts: [String]
            if rawLine.contains("\t") {
                parts = rawLine.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            } else {
                parts = Self.parseCSVRow(rawLine)
            }
            guard parts.count >= 2 else {
                skipped += 1
                continue
            }
            let code = parts[0].trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            let text = parts[1].trimmingCharacters(in: .whitespacesAndNewlines)
            guard !code.isEmpty && !text.isEmpty && !code.contains(where: \.isWhitespace) else {
                skipped += 1
                continue
            }
            let weight: Int
            if parts.count >= 3 {
                let rawW = parts[2].trimmingCharacters(in: .whitespacesAndNewlines)
                if rawW.isEmpty {
                    weight = 500_000
                } else if let parsed = Int(rawW), parsed > 0 {
                    weight = parsed
                } else {
                    skipped += 1
                    continue
                }
            } else {
                weight = 500_000
            }

            if let idx = customWords.entries.firstIndex(where: { $0.code.lowercased() == code && $0.text == text }) {
                customWords.entries[idx].code = code
                customWords.entries[idx].deleted = false
                customWords.entries[idx].weight = weight
                customWords.entries[idx].updated_at = now
            } else {
                customWords.entries.append(CustomWordItem(code: code, text: text, weight: weight, updated_at: now, deleted: false))
            }
            imported += 1
        }

        if imported == 0 {
            let msg = skipped > 0
                ? "匯入未新增任何有效詞條（略過 \(skipped) 行格式錯誤資料）。"
                : "匯入未新增任何有效詞條。"
            showToast(msg, kind: .warning)
            return
        }

        guard customWords.save() else {
            showToast("儲存匯入詞條失敗，請檢查檔案權限或磁碟空間。", kind: .error)
            return
        }
        rebuildCustomWordsCache()
        refreshStats()
        if skipped > 0 {
            showToast("已成功匯入 \(imported) 筆自訂詞條（略過 \(skipped) 行格式錯誤資料）。", kind: .warning)
        } else {
            showToast("已成功匯入 \(imported) 筆自訂詞條。", kind: .success)
        }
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

    func rebuildFilteredAppsCache() {
        let q = appSearch.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        cachedFilteredAppIds = config.app_options.keys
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

    func refreshRunningApps() {
        var seen = Set<String>()
        var result: [(name: String, bundleId: String)] = []
        for app in NSWorkspace.shared.runningApplications where app.activationPolicy == .regular {
            guard let bid = app.bundleIdentifier, let name = app.localizedName else { continue }
            if seen.insert(bid).inserted {
                result.append((name, bid))
            }
        }
        result.sort { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
        cachedRunningApps = result
    }

    func addApp(_ rawId: String) {
        let trimmed = rawId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        config.app_options[trimmed] = AppOptionConfig(ascii_mode: true)
        newAppId = ""
        let meta = resolveAppMeta(trimmed)
        rebuildFilteredAppsCache()
        save(toastMessage: "已加入「\(meta.displayName)」預設英文規則。")
    }

    func removeApp(_ id: String) {
        let meta = resolveAppMeta(id)
        config.app_options.removeValue(forKey: id)
        rebuildFilteredAppsCache()
        save(toastMessage: "已移除「\(meta.displayName)」規則。")
    }
}

// MARK: - Window Drag Strip

private struct WindowDragArea: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView {
        DragHostingNSView()
    }

    func updateNSView(_ nsView: NSView, context: Context) {}

    private final class DragHostingNSView: NSView {
        override var mouseDownCanMoveWindow: Bool { true }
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

private struct ErrorBannerView: View {
    let message: String
    let onDismiss: () -> Void

    var body: some View {
        HStack(alignment: .center, spacing: 8) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(Color(red: 0.90, green: 0.28, blue: 0.26))
            Text(message)
                .font(.system(size: 12))
                .foregroundColor(.primary)
                .lineLimit(3)
            Spacer(minLength: 8)
            Button(action: onDismiss) {
                Image(systemName: "xmark.circle.fill")
                    .font(.system(size: 13))
                    .foregroundColor(.secondary)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("關閉錯誤提示")
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(Color(red: 0.90, green: 0.28, blue: 0.26).opacity(0.12))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke(Color(red: 0.90, green: 0.28, blue: 0.26).opacity(0.32), lineWidth: 0.8)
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
                .accessibilityLabel("清除搜尋")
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

private struct ThemeSwatchStrip: View {
    @ObservedObject var hoverState: ThemeHoverState
    let selectedThemeId: String
    let isDark: Bool
    let onSelect: (JyutThemePreset) -> Void

    var body: some View {
        HStack(spacing: 8) {
            ForEach(JyutThemePreset.allCases) { preset in
                ThemeSwatchCard(
                    preset: preset,
                    isSelected: selectedThemeId == preset.rawValue,
                    isDark: isDark,
                    isHovered: hoverState.hoveredThemeId == preset.rawValue,
                    onHoverChange: { hovering in
                        if hovering {
                            hoverState.hoveredThemeId = preset.rawValue
                        } else if hoverState.hoveredThemeId == preset.rawValue {
                            hoverState.hoveredThemeId = nil
                        }
                    },
                    action: {
                        onSelect(preset)
                    }
                )
            }
        }
    }
}

private struct DiagonalSplitShape: Shape {
    func path(in rect: CGRect) -> Path {
        var p = Path()
        p.move(to: CGPoint(x: rect.minX + rect.width * 0.58, y: rect.minY))
        p.addLine(to: CGPoint(x: rect.maxX, y: rect.minY))
        p.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY))
        p.addLine(to: CGPoint(x: rect.minX + rect.width * 0.42, y: rect.maxY))
        p.closeSubpath()
        return p
    }
}

private struct DiagonalSeamShape: Shape {
    func path(in rect: CGRect) -> Path {
        var p = Path()
        p.move(to: CGPoint(x: rect.minX + rect.width * 0.58, y: rect.minY))
        p.addLine(to: CGPoint(x: rect.minX + rect.width * 0.42, y: rect.maxY))
        return p
    }
}

private struct ThemeSwatchCard: View {
    let preset: JyutThemePreset
    let isSelected: Bool
    let isDark: Bool
    let isHovered: Bool
    let onHoverChange: (Bool) -> Void
    let action: () -> Void

    var body: some View {
        let lightPalette = JyutThemeTokens.resolve(preset: preset, isDark: false)
        let darkPalette = JyutThemeTokens.resolve(preset: preset, isDark: true)
        let activePalette = isDark ? darkPalette : lightPalette
        Button(action: action) {
            VStack(spacing: 6) {
                ZStack(alignment: .topTrailing) {
                    ZStack {
                        LinearGradient(
                            colors: [lightPalette.bgTopColor, lightPalette.bgBotColor],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                        LinearGradient(
                            colors: [darkPalette.bgTopColor, darkPalette.bgBotColor],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                        .clipShape(DiagonalSplitShape())
                        DiagonalSeamShape()
                            .stroke(Color.primary.opacity(0.14), lineWidth: 0.6)
                    }
                    .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .stroke(activePalette.borderSolidColor, lineWidth: 1)
                    )
                    .overlay(
                        HStack(spacing: 8) {
                            Text("JY")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundColor(lightPalette.hselFgColor)
                                .frame(width: 30, height: 15)
                                .background(
                                    RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                                        .fill(lightPalette.accentColor)
                                )
                            RoundedRectangle(cornerRadius: 3, style: .continuous)
                                .fill(darkPalette.textColor.opacity(0.52))
                                .frame(height: 6)
                        }
                        .padding(.horizontal, 8)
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

                Text(preset.displayName)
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
    @FocusState private var wordTextFocused: Bool

    private var previewIsDark: Bool {
        switch vm.previewAppearance {
        case .system: return colorScheme == .dark
        case .light: return false
        case .dark: return true
        }
    }

    private var appIcon: NSImage {
        Bundle.main.image(forResource: "JyutIME") ?? NSApp.applicationIconImage
    }

    private var hasNewVersionAvailable: Bool {
        if let info = vm.updateInfo, info.has_update, let latest = info.latest_version, !latest.isEmpty {
            return true
        }
        return vm.remoteVersionBadge != nil
    }

    private var availableUpdateVersion: String? {
        if let info = vm.updateInfo, info.has_update, let latest = info.latest_version, !latest.isEmpty {
            return latest
        }
        return vm.remoteVersionBadge
    }

    private var showLowContrastWarning: Bool {
        if vm.previewAppearance == .dark && vm.previewBackdrop == .light && vm.config.candidate_theme == "system" {
            return true
        }
        if vm.previewAppearance == .light && vm.previewBackdrop == .dark && vm.config.candidate_theme == "system" {
            return true
        }
        return false
    }

    var body: some View {
        ZStack(alignment: .top) {
            // Dedicated drag strip along the invisible titlebar area (replaces isMovableByWindowBackground).
            WindowDragArea()
                .frame(height: 36)
                .frame(maxWidth: .infinity)

            ZStack(alignment: .bottomTrailing) {
                HStack(alignment: .top, spacing: 14) {
                    sidebar
                        .padding(.top, 38)
                    VStack(alignment: .leading, spacing: 10) {
                        if let err = vm.loadErrorBanner {
                            ErrorBannerView(message: err) {
                                vm.loadErrorBanner = nil
                            }
                        }
                        detailPane
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                    .padding(.top, 18)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
                .padding(.horizontal, 14)
                .padding(.bottom, 14)

                if let toast = vm.toast {
                    ToastOverlayView(toast: toast)
                        .padding(.trailing, 22)
                        .padding(.bottom, 18)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
        }
        .frame(minWidth: 760, idealWidth: 892, minHeight: 540, idealHeight: 648)
        .jyLiquidGlassBackdrop()
        .onChange(of: vm.selectedSection) { section in
            if section != .sync {
                vm.commitPendingSyncDraftsIfDirty()
            }
            if section == .userDb {
                vm.ensureUserDbLoaded()
            } else if section == .apps {
                vm.refreshRunningApps()
            }
        }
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
                        StatusPill(text: "v\(SettingsViewModel.localAppVersion)", tint: .accentColor)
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
            .padding(.top, 14)
            .padding(.bottom, 2)

            // 6 Navigation Tabs
            VStack(spacing: 3) {
                ForEach(SettingsSection.allCases) { section in
                    let selected = vm.selectedSection == section
                    Button {
                        vm.selectedSection = section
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

                HStack(spacing: 6) {
                    Text("詞庫 \(vm.stats.phrases + vm.stats.bigrams) · 自訂 \(vm.cachedTotalCustomWordsCount)")
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundColor(.secondary)
                    Spacer(minLength: 4)
                    if hasNewVersionAvailable {
                        StatusPill(text: "有新版本", tint: Color(red: 0.90, green: 0.58, blue: 0.12), showDot: true)
                    }
                }
                .padding(.horizontal, 4)

                HStack(spacing: 6) {
                    Button {
                        vm.reloadFromDisk(showToast: true, notifyEngine: true)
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
                                Image(systemName: "arrow.down.circle")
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

                if let latest = availableUpdateVersion {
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
                    .disabled((vm.updateInfo?.release_url ?? vm.remoteReleaseURL) == nil)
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
                    HStack(spacing: 8) {
                        Image(systemName: "lightbulb.fill")
                            .font(.system(size: 12.5))
                            .foregroundColor(.accentColor)
                        Text("即時候選視窗預覽")
                            .font(.system(size: 12.5, weight: .semibold))
                        let layoutLbl = vm.config.candidate_layout == "vertical" ? "直向" : "橫向"
                        let densityLbl = JyutDensityPreset.from(name: vm.config.candidate_density).displayName
                        Text("· \(vm.config.font_size) pt · \(layoutLbl) · \(densityLbl)")
                            .font(.system(size: 11.5))
                            .foregroundColor(.secondary)
                        Spacer(minLength: 4)
                        Picker("預覽外觀", selection: $vm.previewAppearance) {
                            ForEach(PreviewAppearance.allCases) { mode in
                                Text(mode.rawValue).tag(mode)
                            }
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .frame(width: 170)
                    }

                    previewStudioStage

                    HStack(spacing: 8) {
                        Picker("預覽背景", selection: $vm.previewBackdrop) {
                            ForEach(PreviewBackdrop.allCases) { bd in
                                Text(bd.rawValue).tag(bd)
                            }
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .frame(width: 222)

                        Spacer(minLength: 8)

                        if showLowContrastWarning {
                            Text("提示：目前背景與系統主題對比偏低，建議切換專屬主題或背景。")
                                .font(.system(size: 11))
                                .foregroundColor(Color(red: 0.90, green: 0.58, blue: 0.12))
                        } else {
                            Text("提示：點擊預覽候選詞可切換焦點，與實際候選視窗同步套用相同配色。")
                                .font(.system(size: 11))
                                .foregroundColor(.secondary)
                        }
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)

                // 5 Theme Swatch Cards (isolated hover state)
                GroupSectionHeader(title: "候選視窗主題")
                ThemeSwatchStrip(
                    hoverState: vm.themeHoverState,
                    selectedThemeId: vm.config.candidate_theme,
                    isDark: previewIsDark
                ) { preset in
                    if vm.config.candidate_theme != preset.rawValue {
                        vm.config.candidate_theme = preset.rawValue
                        vm.save(toastMessage: "已切換主題「\(preset.displayName)」。")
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
                            ForEach(JyutDensityPreset.allCases) { preset in
                                Text(preset.displayName).tag(preset.rawValue)
                            }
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
            .padding(.trailing, 10)
            .padding(.bottom, 12)
        }
    }

    private var previewStudioStage: some View {
        let resolved = JyutThemeTokens.resolveCandidatePalette(
            themeId: vm.config.candidate_theme,
            densityId: vm.config.candidate_density,
            isDark: previewIsDark
        )
        return ZStack {
            previewBackdropCanvas(accent: resolved.palette.accentColor)
            liveCandidatePopupMock(palette: resolved.palette, metrics: resolved.metrics)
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
                Color(nsColor: JyutThemeTokens.hexColor(0x161920))
                Circle()
                    .fill(Color(nsColor: JyutThemeTokens.hexColor(0x2D3748, alpha: 0.35)))
                    .frame(width: 240, height: 240)
                    .offset(x: -140, y: 10)
            }
        case .light:
            ZStack {
                Color(nsColor: JyutThemeTokens.hexColor(0xEAEEF5))
                Circle()
                    .fill(Color(nsColor: JyutThemeTokens.hexColor(0xCBD5E1, alpha: 0.48)))
                    .frame(width: 260, height: 260)
                    .offset(x: 150, y: 14)
            }
        case .wallpaper:
            ZStack {
                Color(nsColor: JyutThemeTokens.hexColor(previewIsDark ? 0x1A1F2E : 0xDDE8F8))
                Circle()
                    .fill(accent.opacity(previewIsDark ? 0.52 : 0.44))
                    .frame(width: 210, height: 210)
                    .blur(radius: 26)
                    .offset(x: -180, y: -22)
                Circle()
                    .fill(Color(nsColor: JyutThemeTokens.hexColor(0x8B5CF6, alpha: previewIsDark ? 0.48 : 0.38)))
                    .frame(width: 240, height: 240)
                    .blur(radius: 28)
                    .offset(x: 20, y: 48)
                Circle()
                    .fill(Color(nsColor: JyutThemeTokens.hexColor(0x14B8A6, alpha: previewIsDark ? 0.45 : 0.36)))
                    .frame(width: 200, height: 200)
                    .blur(radius: 24)
                    .offset(x: 195, y: -20)
            }
        }
    }

    private func liveCandidatePopupMock(
        palette: JyutThemePalette,
        metrics: JyutDensityMetrics
    ) -> some View {
        let isVert = vm.config.candidate_layout == "vertical"
        let fontSize = CGFloat(vm.config.font_size)
        let lblSize = max(10, fontSize - 3.5)
        let preSize = max(11.5, fontSize - 1.5)
        let showJp = vm.config.show_jyutping_hint
        let useGlassRadius: Bool = {
            if #available(macOS 26.0, *) { return true }
            return false
        }()
        let popupRadius = useGlassRadius ? metrics.popupRadiusGlass : metrics.popupRadiusLegacy
        let items: [(String, String, String)] = vm.config.simplified_chinese
            ? [("1", "唔该", "m goi"), ("2", "唔系", "m hai"), ("3", "唔好", "m hou")]
            : [("1", "唔該", "m goi"), ("2", "唔係", "m hai"), ("3", "唔好", "m hou")]

        return VStack(alignment: .leading, spacing: 5) {
            // Preedit header bar with mode chips (including 聯想 chip matching CandidateWindow)
            HStack(spacing: 4) {
                Text("m goi")
                    .font(.system(size: preSize, weight: .semibold))
                    .foregroundColor(palette.textColor)
                Rectangle()
                    .fill(palette.accentColor)
                    .frame(width: 1.5, height: preSize + 2)
                if isVert {
                    Spacer(minLength: 10)
                } else {
                    Spacer().frame(width: 8)
                }
                HStack(spacing: metrics.chipGap) {
                    if vm.config.prediction_enabled {
                        previewMicroChip("聯想", palette: palette, metrics: metrics)
                    }
                    if vm.config.simplified_chinese {
                        previewMicroChip("簡", palette: palette, metrics: metrics)
                    }
                    if !vm.config.full_width_punct {
                        previewMicroChip("半", palette: palette, metrics: metrics)
                    }
                }
            }

            Rectangle()
                .fill(palette.dividerColor)
                .frame(height: 1)

            if isVert {
                VStack(alignment: .leading, spacing: metrics.rowGapV) {
                    ForEach(Array(items.enumerated()), id: \.offset) { idx, item in
                        let selected = idx == vm.previewSelectedIndex
                        Button {
                            vm.previewSelectedIndex = idx
                        } label: {
                            HStack(spacing: 0) {
                                Text(item.0)
                                    .font(.system(size: lblSize, weight: .semibold).monospacedDigit())
                                    .foregroundColor(selected ? palette.accentColor : palette.mutedColor)
                                    .frame(width: 13, alignment: .leading)
                                Spacer().frame(width: metrics.lblTxtGapV)
                                Text(item.1)
                                    .font(.system(size: fontSize))
                                    .foregroundColor(palette.textColor)
                                if showJp {
                                    Spacer(minLength: metrics.cmtGapVMin)
                                    Text(item.2)
                                        .font(.system(size: lblSize))
                                        .foregroundColor(palette.commentColor)
                                } else {
                                    Spacer(minLength: metrics.cmtGapVMin)
                                }
                            }
                            .padding(.leading, metrics.pillPX + 4)
                            .padding(.trailing, metrics.pillPX)
                            .frame(height: fontSize + metrics.rowHExtra)
                            .background(
                                ZStack(alignment: .leading) {
                                    RoundedRectangle(cornerRadius: metrics.pillRadius, style: .continuous)
                                        .fill(selected ? palette.vselColor : Color.clear)
                                    if selected {
                                        RoundedRectangle(cornerRadius: metrics.accentBarR, style: .continuous)
                                            .fill(palette.accentColor)
                                            .frame(
                                                width: metrics.accentBarW,
                                                height: (fontSize + metrics.rowHExtra) * metrics.vertBarRatio
                                            )
                                            .padding(.leading, 3)
                                    }
                                }
                            )
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
                .frame(minWidth: fontSize * (showJp ? 11.5 : 8.5))

                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(height: 1)
                    .padding(.top, 2)

                HStack {
                    Spacer(minLength: 12)
                    Text("‹  1 / 3  ›")
                        .font(.system(size: lblSize).monospacedDigit())
                        .foregroundColor(palette.mutedColor)
                }
            } else {
                HStack(spacing: metrics.pillGap) {
                    ForEach(Array(items.enumerated()), id: \.offset) { idx, item in
                        let selected = idx == vm.previewSelectedIndex
                        Button {
                            vm.previewSelectedIndex = idx
                        } label: {
                            HStack(spacing: 0) {
                                Text(item.0)
                                    .font(.system(size: lblSize, weight: .semibold).monospacedDigit())
                                    .foregroundColor(selected ? palette.hselMutedColor : palette.mutedColor)
                                Spacer().frame(width: metrics.lblTxtGapH)
                                Text(item.1)
                                    .font(.system(size: fontSize))
                                    .foregroundColor(selected ? palette.hselFgColor : palette.textColor)
                                if showJp {
                                    Spacer().frame(width: metrics.cmtGapH)
                                    Text(item.2)
                                        .font(.system(size: lblSize))
                                        .foregroundColor(selected ? palette.hselMutedColor : palette.commentColor)
                                }
                            }
                            .padding(.horizontal, metrics.pillPX)
                            .padding(.vertical, metrics.pillPY)
                            .background(
                                ZStack(alignment: .top) {
                                    RoundedRectangle(cornerRadius: metrics.pillRadius, style: .continuous)
                                        .fill(selected ? palette.accentColor : Color.clear)
                                    if selected {
                                        Rectangle()
                                            .fill(palette.sheenColor)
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
                        .foregroundColor(palette.mutedColor)
                        .padding(.leading, 4)
                }
            }
        }
        .fixedSize(horizontal: true, vertical: true)
        .padding(.horizontal, metrics.padX)
        .padding(.vertical, metrics.padY)
        .background(
            ZStack {
                RoundedRectangle(cornerRadius: popupRadius, style: .continuous)
                    .fill(.ultraThinMaterial)
                if palette.glassTintAlpha > 0 {
                    RoundedRectangle(cornerRadius: popupRadius, style: .continuous)
                        .fill(palette.bgTopColor.opacity(palette.glassTintAlpha))
                }
                RoundedRectangle(cornerRadius: popupRadius, style: .continuous)
                    .fill(
                        LinearGradient(
                            colors: [
                                palette.bgTopColor.opacity(palette.glassOverlayTopAlpha),
                                palette.bgBotColor.opacity(palette.glassOverlayBotAlpha),
                            ],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    )
            }
            .overlay(
                RoundedRectangle(cornerRadius: popupRadius, style: .continuous)
                    .stroke(palette.borderColor, lineWidth: 1)
            )
            .overlay(
                RoundedRectangle(cornerRadius: max(1, popupRadius - 1), style: .continuous)
                    .stroke(palette.rimColor, lineWidth: 0.9)
                    .padding(1)
            )
            .shadow(color: Color.black.opacity(previewIsDark ? 0.45 : 0.16), radius: 14, x: 0, y: 6)
        )
        .environment(\.colorScheme, previewIsDark ? .dark : .light)
    }

    private func previewMicroChip(
        _ text: String,
        palette: JyutThemePalette,
        metrics: JyutDensityMetrics
    ) -> some View {
        Text(text)
            .font(.system(size: 10, weight: .bold))
            .foregroundColor(palette.chipTextColor)
            .padding(.horizontal, metrics.chipPX)
            .frame(height: metrics.chipH)
            .background(
                RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                    .fill(palette.chipBgColor)
                    .overlay(
                        RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                            .stroke(palette.chipBorderColor, lineWidth: 0.8)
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
                        description: "切換中文／英文（於支援的鍵盤上會重設大寫鎖定；若系統設定已啟用 CapsLock 切換 ABC，請先關閉以避免衝突）"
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
                    ZStack(alignment: .topLeading) {
                        TextEditor(text: $vm.sandboxText)
                            .font(.system(size: 13.5))
                            .scrollContentBackground(.hidden)
                            .focused($sandboxFocused)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 6)
                        if vm.sandboxText.isEmpty {
                            Text("點擊此處切換 JyutIME 即可直接試打（支援 Shift+Enter 換行，例：ngoseungheuisikfaan、=100+20）…")
                                .font(.system(size: 12.5))
                                .foregroundColor(.secondary.opacity(0.75))
                                .padding(.horizontal, 11)
                                .padding(.vertical, 9)
                                .allowsHitTesting(false)
                        }
                    }
                    .frame(minHeight: 74, maxHeight: 112)
                    .background(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .fill(Color(nsColor: .textBackgroundColor).opacity(0.85))
                            .overlay(
                                RoundedRectangle(cornerRadius: 8, style: .continuous)
                                    .stroke(
                                        sandboxFocused ? Color.accentColor.opacity(0.8) : Color(nsColor: .separatorColor).opacity(0.7),
                                        lineWidth: sandboxFocused ? 1.2 : 0.7
                                    )
                            )
                    )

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
                        if !vm.sandboxText.isEmpty {
                            Button("清空") {
                                vm.sandboxText = ""
                            }
                            .jyGlassSecondaryButton()
                            .controlSize(.small)
                        }
                    }
                }
                .padding(14)
                .jyGlassSurfaceCard(cornerRadius: 12)
            }
            .padding(.trailing, 10)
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
                                .onSubmit { vm.save(toastMessage: "已儲存 OAuth Client ID。") }

                            Text("Google OAuth Client Secret（選填）")
                                .font(.system(size: 11.5))
                                .foregroundColor(.secondary)
                            SecureField("Google OAuth Client Secret（選填）", text: $vm.gdriveClientSecret)
                                .textFieldStyle(.roundedBorder)
                                .onSubmit { vm.save(toastMessage: "已儲存 OAuth Client Secret。") }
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
                            get: { JyutConfigNormalization.syncInterval(vm.config.auto_sync_interval_secs) },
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
                        TextField("mac-main", text: $vm.deviceIdDraft)
                            .textFieldStyle(.roundedBorder)
                            .frame(width: 170)
                            .onSubmit { vm.save(toastMessage: "已更新裝置名稱。") }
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
                                    if vm.save(toastMessage: "已清除備用同步資料夾。") {
                                        vm.statusMessage = "已清除備用同步資料夾。"
                                    }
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
                            .accessibilityLabel("開啟本機設定資料夾")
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
            .padding(.trailing, 10)
            .padding(.bottom, 12)
        }
    }

    // MARK: - Tab 4: 自訂詞條

    private var customWordsTab: some View {
        let items = vm.cachedCustomWords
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
                    Button("匯入 TSV / CSV") {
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
                    .onSubmit {
                        if vm.newWordText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                            wordTextFocused = true
                        } else {
                            vm.saveCustomWord()
                        }
                    }
                TextField("詞語（如 在家工作）", text: $vm.newWordText)
                    .textFieldStyle(.roundedBorder)
                    .focused($wordTextFocused)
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
                    .onChange(of: vm.wordSearch) { _ in
                        vm.rebuildCustomWordsCache()
                    }
                StatusPill(text: "\(vm.cachedTotalCustomWordsCount) 筆", tint: .secondary)
            }

            ScrollView {
                if items.isEmpty {
                    VStack(spacing: 10) {
                        Image(systemName: "text.badge.plus")
                            .font(.system(size: 26))
                            .foregroundColor(.secondary)
                        Text("暫無符合的自訂詞條")
                            .font(.system(size: 13))
                            .foregroundColor(.secondary)
                        if !vm.wordSearch.isEmpty {
                            Button("清除搜尋") {
                                vm.wordSearch = ""
                                vm.rebuildCustomWordsCache()
                            }
                            .jyGlassSecondaryButton()
                            .controlSize(.small)
                        }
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
                                .accessibilityLabel("編輯詞條 \(item.text)")
                                Button {
                                    vm.removeCustomWord(item)
                                } label: {
                                    Image(systemName: "trash")
                                        .font(.system(size: 12))
                                        .foregroundColor(Color(red: 0.88, green: 0.28, blue: 0.26))
                                }
                                .buttonStyle(.borderless)
                                .help("刪除此詞條")
                                .accessibilityLabel("刪除詞條 \(item.text)")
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
                        vm.refreshUserDbEntries(immediate: false)
                    }
                if vm.isLoadingUserDb {
                    ProgressView()
                        .controlSize(.small)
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
                    vm.refreshUserDbEntries(immediate: true)
                }
            }

            // Entry List
            ScrollView {
                if vm.userDbEntries.isEmpty {
                    VStack(spacing: 10) {
                        Image(systemName: "books.vertical")
                            .font(.system(size: 26))
                            .foregroundColor(.secondary)
                        Text(vm.isLoadingUserDb ? "正在載入學習紀錄…" : "暫無符合的學習紀錄")
                            .font(.system(size: 13))
                            .foregroundColor(.secondary)
                        if !vm.isLoadingUserDb && !vm.userDbSearch.isEmpty {
                            Button("清除搜尋") {
                                vm.userDbSearch = ""
                                vm.refreshUserDbEntries(immediate: true)
                            }
                            .jyGlassSecondaryButton()
                            .controlSize(.small)
                        }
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
                                .accessibilityLabel("忘記詞條 \(row.text)")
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
        let appIds = vm.cachedFilteredAppIds
        return VStack(alignment: .leading, spacing: 12) {
            PageHeader(
                title: "預設英文程式",
                subtitle: "指定啟動時自動切換為英文模式的應用程式，進入後仍可按 Shift 切換。"
            ) {
                Menu("加入執行中程式") {
                    ForEach(vm.cachedRunningApps, id: \.bundleId) { app in
                        let isAdded = vm.config.app_options[app.bundleId] != nil
                        Button {
                            if !isAdded {
                                vm.addApp(app.bundleId)
                            }
                        } label: {
                            if isAdded {
                                Label("\(app.name) (\(app.bundleId))", systemImage: "checkmark")
                            } else {
                                Text("\(app.name) (\(app.bundleId))")
                            }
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
                .onChange(of: vm.appSearch) { _ in
                    vm.rebuildFilteredAppsCache()
                }

            ScrollView {
                if appIds.isEmpty {
                    VStack(spacing: 10) {
                        Image(systemName: "square.grid.2x2")
                            .font(.system(size: 26))
                            .foregroundColor(.secondary)
                        Text("暫無符合的應用程式")
                            .font(.system(size: 13))
                            .foregroundColor(.secondary)
                        if !vm.appSearch.isEmpty {
                            Button("清除搜尋") {
                                vm.appSearch = ""
                                vm.rebuildFilteredAppsCache()
                            }
                            .jyGlassSecondaryButton()
                            .controlSize(.small)
                        }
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
                                .accessibilityLabel("移除程式規則 \(meta.displayName)")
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
    private var viewModel: SettingsViewModel?

    func show() {
        if let win = window {
            viewModel?.reloadFromDisk(showToast: false, notifyEngine: true)
            NSApp.activate(ignoringOtherApps: true)
            win.makeKeyAndOrderFront(nil)
            return
        }

        let vm = SettingsViewModel()
        self.viewModel = vm
        let hosting = NSHostingController(rootView: SettingsView(vm: vm))
        let win = NSWindow(contentViewController: hosting)
        win.title = "JyutIME 設定"
        win.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        win.titlebarAppearsTransparent = true
        win.titleVisibility = .hidden
        win.isMovableByWindowBackground = false
        // Keep false under ARC: AppKit would otherwise double-release when windowWillClose sets `window = nil`.
        win.isReleasedWhenClosed = false
        win.minSize = NSSize(width: 760, height: 540)
        win.setContentSize(NSSize(width: 892, height: 648))
        win.center()
        win.delegate = self
        self.window = win

        NSApp.activate(ignoringOtherApps: true)
        win.makeKeyAndOrderFront(nil)
    }

    func windowWillClose(_ notification: Notification) {
        guard let closing = notification.object as? NSWindow, closing === window else { return }
        viewModel?.commitPendingSyncDraftsIfDirty()
        viewModel?.releaseCaches()
        closing.delegate = nil
        closing.contentViewController = nil
        window = nil
        viewModel = nil
    }
}
