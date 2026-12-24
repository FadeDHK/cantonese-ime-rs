import AppKit
import SwiftUI
import UniformTypeIdentifiers

struct AppOptionConfig: Codable, Equatable {
    var ascii_mode: Bool
}

struct JyutConfig: Codable, Equatable {
    var page_size: Int = 8
    var emoji_enabled: Bool = true
    var prediction_enabled: Bool = true
    var hk_variants_enabled: Bool = true
    var shift_switch: Bool = true
    var auto_space_ttl_secs: Int = 10
    var candidate_layout: String = "horizontal"
    var font_size: Int = 16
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
        page_size = try c.decodeIfPresent(Int.self, forKey: .page_size) ?? 8
        emoji_enabled = try c.decodeIfPresent(Bool.self, forKey: .emoji_enabled) ?? true
        prediction_enabled = try c.decodeIfPresent(Bool.self, forKey: .prediction_enabled) ?? true
        hk_variants_enabled = try c.decodeIfPresent(Bool.self, forKey: .hk_variants_enabled) ?? true
        shift_switch = try c.decodeIfPresent(Bool.self, forKey: .shift_switch) ?? true
        auto_space_ttl_secs = try c.decodeIfPresent(Int.self, forKey: .auto_space_ttl_secs) ?? 10
        let rawLayout = try c.decodeIfPresent(String.self, forKey: .candidate_layout) ?? "horizontal"
        candidate_layout = (rawLayout == "vertical") ? "vertical" : "horizontal"
        font_size = max(13, min(24, try c.decodeIfPresent(Int.self, forKey: .font_size) ?? 16))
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

enum SettingsSection: String, CaseIterable, Identifiable {
    case general = "一般與外觀"
    case sync = "雲端同步"
    case customWords = "自訂詞條"
    case apps = "預設英文程式"

    var id: String { rawValue }

    var symbol: String {
        switch self {
        case .general: return "slider.horizontal.3"
        case .sync: return "icloud"
        case .customWords: return "text.badge.plus"
        case .apps: return "app.dashed"
        }
    }
}

struct ResolvedAppMeta {
    let displayName: String
    let icon: NSImage?
    let isWindowsExe: Bool
}

final class SettingsViewModel: ObservableObject {
    @Published var selectedSection: SettingsSection = .general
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
    @Published var gdriveConnected: Bool = false
    @Published var gdriveEmail: String? = nil
    @Published var hasBuiltinClientId: Bool = false
    @Published var showAdvancedOAuth: Bool = false
    @Published var gdriveClientId: String = ""
    @Published var gdriveClientSecret: String = ""
    @Published var isBusy: Bool = false
    @Published var lastSyncText: String = "尚未同步"
    @Published var stats: UserDbStats = UserDbStats(phrases: 0, bigrams: 0, custom_words: 0)
    @Published var showClearConfirm: Bool = false

    private var appMetaCache: [String: ResolvedAppMeta] = [:]
    private var syncObserver: NSObjectProtocol?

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
    ]

    init() {
        let cfg = JyutConfig.load()
        config = cfg
        customWords = CustomWordsFile.load()
        gdriveClientId = cfg.gdrive_client_id ?? ""
        gdriveClientSecret = cfg.gdrive_client_secret ?? ""
        refreshGDriveStatus()
        refreshStats()
        refreshLastSyncText()
        syncObserver = NotificationCenter.default.addObserver(
            forName: Notification.Name("JyutIMEDidSync"),
            object: nil,
            queue: .main
        ) { [weak self] note in
            self?.refreshLastSyncText()
            self?.reloadFromDisk()
            if let msg = note.object as? String, !msg.isEmpty {
                self?.statusMessage = msg
            }
        }
    }

    deinit {
        if let obs = syncObserver {
            NotificationCenter.default.removeObserver(obs)
        }
    }

    func reloadFromDisk() {
        let cfg = JyutConfig.load()
        config = cfg
        customWords = CustomWordsFile.load()
        gdriveClientId = cfg.gdrive_client_id ?? ""
        gdriveClientSecret = cfg.gdrive_client_secret ?? ""
        refreshGDriveStatus()
        refreshStats()
        refreshLastSyncText()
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

    func save() {
        let cid = gdriveClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let sec = gdriveClientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        config.gdrive_client_id = cid.isEmpty ? nil : cid
        config.gdrive_client_secret = sec.isEmpty ? nil : sec
        config.save()
    }

    func clearLearningHistory() {
        if RustEngine.shared.clearUserDb() {
            refreshStats()
        }
    }

    func loginGoogleDrive() {
        let cid = gdriveClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        if cid.isEmpty && !hasBuiltinClientId {
            showAdvancedOAuth = true
            statusMessage = "此版本尚未內建 Google OAuth 用戶端，請於 GitHub Actions Secrets 設定 GDRIVE_CLIENT_ID 後重新建置，或展開下方「進階設定」手動填寫。"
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
                    self.syncNow()
                }
            }
        }
    }

    func logoutGoogleDrive() {
        RustEngine.shared.gdriveLogout()
        refreshGDriveStatus()
        statusMessage = "已登出 Google Drive。"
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
            save()
            statusMessage = "已設定同步資料夾：\(url.lastPathComponent)"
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
                    self.reloadFromDisk()
                }
            }
        }
    }

    func openConfigFolder() {
        NSWorkspace.shared.open(JyutConfig.userDir)
    }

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
        guard !code.isEmpty && !text.isEmpty else { return }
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
        editingOriginal = nil
        newWordCode = ""
        newWordText = ""
        customWords.save()
        refreshStats()
        wordStatusMessage = "已儲存詞條「\(text)」。"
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
                wordStatusMessage = "已匯出 \(lines.count) 筆詞條至 \(url.lastPathComponent)。"
            } catch {
                wordStatusMessage = "匯出失敗：\(error.localizedDescription)"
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
            let parts = line.contains("\t") ? line.split(separator: "\t").map(String.init) : line.split(separator: ",").map(String.init)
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
        wordStatusMessage = "已成功匯入 \(imported) 筆自訂詞條。"
    }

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
        save()
    }

    func removeApp(_ id: String) {
        config.app_options.removeValue(forKey: id)
        save()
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

// MARK: - Liquid Glass View Helpers (macOS 26/27+ native with macOS 13–25 fallback)

private extension View {
    @ViewBuilder
    func jyGlassCard(cornerRadius: CGFloat = 14) -> some View {
        if #available(macOS 26.0, *) {
            self.glassEffect(.regular, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
        } else {
            self.background(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .fill(Color(nsColor: .controlBackgroundColor))
                    .overlay(
                        RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                            .stroke(Color(nsColor: .separatorColor), lineWidth: 0.7)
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
                    Color(nsColor: .windowBackgroundColor).opacity(0.35)
                    LinearGradient(
                        colors: [
                            Color.cyan.opacity(0.10),
                            Color.clear,
                            Color.indigo.opacity(0.10),
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                }
                .ignoresSafeArea()
            )
        } else {
            self
        }
    }
}

struct SettingsView: View {
    @ObservedObject var vm: SettingsViewModel

    private var appIcon: NSImage {
        Bundle.main.image(forResource: "JyutIME") ?? NSApp.applicationIconImage
    }

    private var appVersion: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.2.0"
    }

    var body: some View {
        HStack(spacing: 12) {
            sidebar
            detailPane
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding(12)
        .frame(width: 740, height: 556)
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

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 10) {
                Image(nsImage: appIcon)
                    .resizable()
                    .interpolation(.high)
                    .frame(width: 38, height: 38)
                VStack(alignment: .leading, spacing: 1) {
                    Text("JyutIME")
                        .font(.system(size: 15, weight: .semibold))
                    Text("版本 \(appVersion)")
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
            }
            .padding(.horizontal, 10)
            .padding(.top, 26)
            .padding(.bottom, 4)

            VStack(spacing: 4) {
                ForEach(SettingsSection.allCases) { section in
                    Button {
                        vm.selectedSection = section
                    } label: {
                        HStack(spacing: 8) {
                            Image(systemName: section.symbol)
                                .frame(width: 18)
                            Text(section.rawValue)
                                .font(.system(size: 13, weight: vm.selectedSection == section ? .semibold : .regular))
                            Spacer()
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .jyGlassNavSelected(vm.selectedSection == section)
                        .foregroundColor(vm.selectedSection == section ? .accentColor : .primary)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 8)

            Spacer()

            VStack(alignment: .leading, spacing: 4) {
                Text("已學詞頻：\(vm.stats.phrases) 筆")
                Text("語境習慣：\(vm.stats.bigrams) 筆")
                Text("自訂詞條：\(vm.totalCustomWordsCount()) 筆")
            }
            .font(.caption2)
            .foregroundColor(.secondary)
            .padding(.horizontal, 14)
            .padding(.bottom, 14)
        }
        .frame(width: 186)
        .frame(maxHeight: .infinity)
        .jyGlassCard(cornerRadius: 16)
    }

    @ViewBuilder
    private var detailPane: some View {
        switch vm.selectedSection {
        case .general:
            generalTab
        case .sync:
            syncTab
        case .customWords:
            customWordsTab
        case .apps:
            appsTab
        }
    }

    private var candidatePreview: some View {
        let isVert = vm.config.candidate_layout == "vertical"
        let fontSize = CGFloat(vm.config.font_size)
        let smallSize = max(10, fontSize - 4)
        let items = [("1", "唔該"), ("2", "唔係"), ("3", "唔好")]
        return VStack(alignment: .leading, spacing: 4) {
            Text("m goi")
                .font(.system(size: max(11, fontSize - 3), weight: .medium))
                .foregroundColor(.primary)
            Divider()
            if isVert {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(Array(items.enumerated()), id: \.offset) { idx, pair in
                        previewPill(label: pair.0, text: pair.1, selected: idx == 0, fontSize: fontSize, smallSize: smallSize)
                    }
                }
            } else {
                HStack(spacing: 6) {
                    ForEach(Array(items.enumerated()), id: \.offset) { idx, pair in
                        previewPill(label: pair.0, text: pair.1, selected: idx == 0, fontSize: fontSize, smallSize: smallSize)
                    }
                    Text("‹ 1/3 ›")
                        .font(.system(size: 10).monospacedDigit())
                        .foregroundColor(.secondary)
                }
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .jyGlassCard(cornerRadius: 14)
    }

    private func previewPill(label: String, text: String, selected: Bool, fontSize: CGFloat, smallSize: CGFloat) -> some View {
        HStack(spacing: 4) {
            Text(label)
                .font(.system(size: smallSize))
                .foregroundColor(selected ? .white.opacity(0.85) : .secondary)
            Text(text)
                .font(.system(size: fontSize))
                .foregroundColor(selected ? .white : .primary)
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 2)
        .background(
            RoundedRectangle(cornerRadius: 6)
                .fill(selected ? Color.accentColor : Color.clear)
        )
    }

    private var generalTab: some View {
        Form {
            Section {
                Picker("候選視窗排列", selection: Binding(
                    get: { vm.config.candidate_layout },
                    set: { vm.config.candidate_layout = $0; vm.save() }
                )) {
                    Text("橫排").tag("horizontal")
                    Text("直排").tag("vertical")
                }
                .pickerStyle(.segmented)

                HStack {
                    Text("候選字體大小")
                    Slider(
                        value: Binding(
                            get: { Double(vm.config.font_size) },
                            set: { vm.config.font_size = Int($0.rounded()); vm.save() }
                        ),
                        in: 13...24,
                        step: 1
                    )
                    Text("\(vm.config.font_size) pt")
                        .monospacedDigit()
                        .foregroundColor(.secondary)
                        .frame(width: 44, alignment: .trailing)
                }

                HStack {
                    Spacer()
                    candidatePreview
                    Spacer()
                }
                .padding(.vertical, 4)
            } header: {
                Text("候選視窗外觀")
            }

            Section {
                Toggle("單按 Shift 切換中文／英文模式（短按防誤觸）", isOn: Binding(
                    get: { vm.config.shift_switch },
                    set: { vm.config.shift_switch = $0; vm.save() }
                ))
                Toggle("啟用 Emoji 建議", isOn: Binding(
                    get: { vm.config.emoji_enabled },
                    set: { vm.config.emoji_enabled = $0; vm.save() }
                ))
                Toggle("啟用個人化聯想詞", isOn: Binding(
                    get: { vm.config.prediction_enabled },
                    set: { vm.config.prediction_enabled = $0; vm.save() }
                ))
                Toggle("使用香港繁體字形", isOn: Binding(
                    get: { vm.config.hk_variants_enabled },
                    set: { vm.config.hk_variants_enabled = $0; vm.save() }
                ))
                Picker("每頁候選詞數量", selection: Binding(
                    get: { vm.config.page_size },
                    set: { vm.config.page_size = $0; vm.save() }
                )) {
                    ForEach(5...8, id: \.self) { n in
                        Text("\(n) 個").tag(n)
                    }
                }
                .pickerStyle(.segmented)
                Stepper(value: Binding(
                    get: { vm.config.auto_space_ttl_secs },
                    set: { vm.config.auto_space_ttl_secs = $0; vm.save() }
                ), in: 3...30) {
                    Text("英文自動空格／智能標點有效時間：\(vm.config.auto_space_ttl_secs) 秒")
                }
            } header: {
                Text("輸入體驗")
            }

            Section {
                HStack {
                    Text("組字時按 Ctrl + Delete 可忘記錯誤自學詞，Shift + Tab 可往回選詞。")
                        .font(.caption)
                        .foregroundColor(.secondary)
                    Spacer()
                }
                HStack {
                    Button("開啟設定資料夾") {
                        vm.openConfigFolder()
                    }
                    .jyGlassSecondaryButton()
                    Spacer()
                    Button("清除學習紀錄", role: .destructive) {
                        vm.showClearConfirm = true
                    }
                    .jyGlassSecondaryButton()
                }
            } header: {
                Text("資料與維護")
            }
        }
        .formStyle(.grouped)
    }

    private var syncTab: some View {
        Form {
            Section {
                HStack {
                    Image(systemName: vm.gdriveConnected ? "checkmark.circle.fill" : "circle.dashed")
                        .foregroundColor(vm.gdriveConnected ? .green : .secondary)
                    if vm.gdriveConnected {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("已連線：\(vm.gdriveEmail ?? "Google 帳號")")
                            Text("上次同步：\(vm.lastSyncText)")
                                .font(.caption)
                                .foregroundColor(.secondary)
                        }
                    } else {
                        Text("尚未登入 Google Drive")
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

                DisclosureGroup("進階設定（自訂 OAuth 用戶端）", isExpanded: $vm.showAdvancedOAuth) {
                    TextField("Google OAuth Client ID", text: $vm.gdriveClientId)
                        .textFieldStyle(.roundedBorder)
                        .onSubmit { vm.save() }
                    SecureField("Google OAuth Client Secret（選填）", text: $vm.gdriveClientSecret)
                        .textFieldStyle(.roundedBorder)
                        .onSubmit { vm.save() }
                }
                Text("採用無鎖背景快照同步，僅存取應用程式專用隱藏空間（appDataFolder），不會阻塞打字或讀取您的其他檔案。")
                    .font(.caption)
                    .foregroundColor(.secondary)
            } header: {
                Text("Google Drive 雲端同步")
            }

            Section {
                Toggle("啟用背景自動同步", isOn: Binding(
                    get: { vm.config.auto_sync_enabled },
                    set: { vm.config.auto_sync_enabled = $0; vm.save() }
                ))
                Picker("自動同步間隔", selection: Binding(
                    get: { vm.config.auto_sync_interval_secs },
                    set: { vm.config.auto_sync_interval_secs = $0; vm.save() }
                )) {
                    Text("每 1 分鐘").tag(60)
                    Text("每 5 分鐘").tag(300)
                    Text("每 15 分鐘").tag(900)
                    Text("每 30 分鐘").tag(1800)
                }
                TextField("裝置名稱 (device_id)", text: Binding(
                    get: { vm.config.device_id },
                    set: { vm.config.device_id = $0; vm.save() }
                ))
                .textFieldStyle(.roundedBorder)
            } header: {
                Text("自動同步選項（同步詞頻、習慣、外觀偏好及自訂詞條）")
            }

            Section {
                HStack {
                    Text(vm.config.sync_dir ?? "尚未設定")
                        .foregroundColor(vm.config.sync_dir == nil ? .secondary : .primary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Spacer()
                    Button("選擇資料夾…") {
                        vm.chooseSyncFolder()
                    }
                    if vm.config.sync_dir != nil {
                        Button("清除") {
                            vm.config.sync_dir = nil
                            vm.save()
                            vm.statusMessage = "已清除備用同步資料夾。"
                        }
                    }
                }
            } header: {
                Text("備用：本機同步資料夾（未登入 Google Drive 時使用）")
            }

            Section {
                HStack {
                    Button("立即同步") {
                        vm.syncNow()
                    }
                    .jyGlassProminentButton()
                    .disabled(vm.isBusy)
                    Spacer()
                    Button("開啟本機資料夾") {
                        vm.openConfigFolder()
                    }
                    .jyGlassSecondaryButton()
                }
                if !vm.statusMessage.isEmpty {
                    Text(vm.statusMessage)
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
            }
        }
        .formStyle(.grouped)
    }

    private var customWordsTab: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("自訂詞條")
                        .font(.headline)
                    Text("新增或點擊現有詞條即可編輯，變更即時生效並隨雲端同步。")
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
                Spacer()
                Button("匯入 TSV") {
                    vm.importCustomWordsTSV()
                }
                .jyGlassSecondaryButton()
                Button("匯出 TSV") {
                    vm.exportCustomWordsTSV()
                }
                .jyGlassSecondaryButton()
            }

            HStack {
                Image(systemName: "magnifyingglass")
                    .foregroundColor(.secondary)
                TextField("搜尋編碼或詞語…", text: $vm.wordSearch)
                    .textFieldStyle(.plain)
                if !vm.wordSearch.isEmpty {
                    Button {
                        vm.wordSearch = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .foregroundColor(.secondary)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(RoundedRectangle(cornerRadius: 7).fill(Color(nsColor: .controlBackgroundColor)))

            List {
                ForEach(vm.activeCustomWords()) { item in
                    HStack {
                        Text(item.code)
                            .font(.system(.body, design: .monospaced))
                            .frame(width: 120, alignment: .leading)
                        Text(item.text)
                        Spacer()
                        Button {
                            vm.beginEditWord(item)
                        } label: {
                            Image(systemName: "pencil")
                                .foregroundColor(.secondary)
                        }
                        .buttonStyle(.borderless)
                        Button {
                            vm.removeCustomWord(item)
                        } label: {
                            Image(systemName: "trash")
                                .foregroundColor(.secondary)
                        }
                        .buttonStyle(.borderless)
                    }
                    .contentShape(Rectangle())
                    .onTapGesture {
                        vm.beginEditWord(item)
                    }
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 8))

            HStack {
                TextField("編碼（例如 wfh）", text: $vm.newWordCode)
                    .textFieldStyle(.roundedBorder)
                    .frame(width: 150)
                TextField("詞語（例如 在家工作）", text: $vm.newWordText)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        vm.saveCustomWord()
                    }
                if vm.editingOriginal != nil {
                    Button("取消") {
                        vm.cancelEditWord()
                    }
                }
                Button(vm.editingOriginal == nil ? "新增" : "更新") {
                    vm.saveCustomWord()
                }
                .jyGlassProminentButton()
            }

            if !vm.wordStatusMessage.isEmpty {
                Text(vm.wordStatusMessage)
                    .font(.caption)
                    .foregroundColor(.secondary)
            }
        }
        .padding(18)
    }

    private var appsTab: some View {
        VStack(alignment: .leading, spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text("預設英文程式")
                    .font(.headline)
                Text("以下程式啟動時預設為英文模式，進入程式後仍可單按 Shift 隨時切換。")
                    .font(.caption)
                    .foregroundColor(.secondary)
            }

            HStack {
                Image(systemName: "magnifyingglass")
                    .foregroundColor(.secondary)
                TextField("搜尋程式名稱或識別碼…", text: $vm.appSearch)
                    .textFieldStyle(.plain)
                if !vm.appSearch.isEmpty {
                    Button {
                        vm.appSearch = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .foregroundColor(.secondary)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(RoundedRectangle(cornerRadius: 7).fill(Color(nsColor: .controlBackgroundColor)))

            List {
                ForEach(vm.filteredAppIds(), id: \.self) { appId in
                    let meta = vm.resolveAppMeta(appId)
                    HStack(spacing: 10) {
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
                                .foregroundColor(.secondary)
                        }
                        .buttonStyle(.borderless)
                    }
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 8))

            HStack {
                TextField("Bundle ID 或 Windows 執行檔名稱（例如 com.apple.Terminal）", text: $vm.newAppId)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        vm.addApp(vm.newAppId)
                    }
                Button("新增") {
                    vm.addApp(vm.newAppId)
                }
                Menu("加入執行中程式") {
                    ForEach(vm.runningApps(), id: \.bundleId) { app in
                        Button("\(app.name) (\(app.bundleId))") {
                            vm.addApp(app.bundleId)
                        }
                    }
                }
            }
        }
        .padding(18)
    }
}

final class SettingsWindowController: NSObject, NSWindowDelegate {
    static let shared = SettingsWindowController()

    private var window: NSWindow?
    private let viewModel = SettingsViewModel()

    func show() {
        viewModel.reloadFromDisk()
        if let win = window {
            NSApp.activate(ignoringOtherApps: true)
            win.makeKeyAndOrderFront(nil)
            return
        }

        let hosting = NSHostingController(rootView: SettingsView(vm: viewModel))
        let win = NSWindow(contentViewController: hosting)
        win.title = "JyutIME 設定"
        win.styleMask = [.titled, .closable, .miniaturizable, .fullSizeContentView]
        win.titlebarAppearsTransparent = true
        win.titleVisibility = .hidden
        win.isMovableByWindowBackground = true
        win.isReleasedWhenClosed = false
        win.center()
        win.delegate = self
        self.window = win

        NSApp.activate(ignoringOtherApps: true)
        win.makeKeyAndOrderFront(nil)
    }
}
