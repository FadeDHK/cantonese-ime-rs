import AppKit
import SwiftUI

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
    var sync_dir: String? = nil
    var device_id: String = "mac-main"
    var auto_sync_enabled: Bool = true
    var auto_sync_interval_secs: Int = 300
    var gdrive_client_id: String? = nil
    var gdrive_client_secret: String? = nil
    var updated_at: Int64 = 0
    var app_options: [String: AppOptionConfig] = JyutConfig.defaultAppOptions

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

final class SettingsViewModel: ObservableObject {
    @Published var config: JyutConfig
    @Published var customWords: CustomWordsFile
    @Published var statusMessage: String = ""
    @Published var newAppId: String = ""
    @Published var newWordCode: String = ""
    @Published var newWordText: String = ""
    @Published var gdriveConnected: Bool = false
    @Published var gdriveEmail: String? = nil
    @Published var hasBuiltinClientId: Bool = false
    @Published var showAdvancedOAuth: Bool = false
    @Published var gdriveClientId: String = ""
    @Published var gdriveClientSecret: String = ""
    @Published var isBusy: Bool = false

    init() {
        let cfg = JyutConfig.load()
        config = cfg
        customWords = CustomWordsFile.load()
        gdriveClientId = cfg.gdrive_client_id ?? ""
        gdriveClientSecret = cfg.gdrive_client_secret ?? ""
        refreshGDriveStatus()
    }

    func reloadFromDisk() {
        let cfg = JyutConfig.load()
        config = cfg
        customWords = CustomWordsFile.load()
        gdriveClientId = cfg.gdrive_client_id ?? ""
        gdriveClientSecret = cfg.gdrive_client_secret ?? ""
        refreshGDriveStatus()
    }

    func refreshGDriveStatus() {
        let st = RustEngine.shared.gdriveStatus()
        gdriveConnected = st.connected
        gdriveEmail = st.email
        hasBuiltinClientId = st.has_builtin_client_id ?? false
    }

    func save() {
        config.gdrive_client_id = gdriveClientId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : gdriveClientId.trimmingCharacters(in: .whitespacesAndNewlines)
        config.gdrive_client_secret = gdriveClientSecret.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : gdriveClientSecret.trimmingCharacters(in: .whitespacesAndNewlines)
        config.save()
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
        statusMessage = "正在同步資料…"
        DispatchQueue.global(qos: .userInitiated).async {
            let summary = RustEngine.shared.syncAll()
            DispatchQueue.main.async {
                self.isBusy = false
                self.statusMessage = summary.message
                if summary.ok {
                    self.reloadFromDisk()
                }
            }
        }
    }

    func openConfigFolder() {
        NSWorkspace.shared.open(JyutConfig.userDir)
    }

    func activeCustomWords() -> [CustomWordItem] {
        customWords.entries.filter { !$0.deleted }
            .sorted { ($0.code, $0.text) < ($1.code, $1.text) }
    }

    func addCustomWord() {
        let code = newWordCode.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let text = newWordText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !code.isEmpty && !text.isEmpty else { return }
        let now = Int64(Date().timeIntervalSince1970)
        if let idx = customWords.entries.firstIndex(where: { $0.code.lowercased() == code && $0.text == text }) {
            customWords.entries[idx].deleted = false
            customWords.entries[idx].updated_at = now
        } else {
            customWords.entries.append(CustomWordItem(code: code, text: text, weight: 500_000, updated_at: now, deleted: false))
        }
        newWordCode = ""
        newWordText = ""
        customWords.save()
    }

    func removeCustomWord(_ item: CustomWordItem) {
        let now = Int64(Date().timeIntervalSince1970)
        if let idx = customWords.entries.firstIndex(where: { $0.code == item.code && $0.text == item.text }) {
            customWords.entries[idx].deleted = true
            customWords.entries[idx].updated_at = now
            customWords.save()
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

struct SettingsView: View {
    @ObservedObject var vm: SettingsViewModel

    var body: some View {
        TabView {
            generalTab
                .tabItem {
                    Label("一般設定", systemImage: "gearshape")
                }

            syncTab
                .tabItem {
                    Label("雲端同步", systemImage: "icloud")
                }

            customWordsTab
                .tabItem {
                    Label("自訂詞條", systemImage: "text.badge.plus")
                }

            appsTab
                .tabItem {
                    Label("預設英文程式", systemImage: "app.dashed")
                }
        }
        .padding(16)
        .frame(width: 560, height: 470)
    }

    private var generalTab: some View {
        Form {
            Section {
                Toggle("單按 Shift 切換中文／英文模式", isOn: Binding(
                    get: { vm.config.shift_switch },
                    set: { vm.config.shift_switch = $0; vm.save() }
                ))
                Toggle("啟用粵語 Emoji 建議", isOn: Binding(
                    get: { vm.config.emoji_enabled },
                    set: { vm.config.emoji_enabled = $0; vm.save() }
                ))
                Toggle("啟用粵英聯想詞", isOn: Binding(
                    get: { vm.config.prediction_enabled },
                    set: { vm.config.prediction_enabled = $0; vm.save() }
                ))
                Toggle("使用香港繁體字形", isOn: Binding(
                    get: { vm.config.hk_variants_enabled },
                    set: { vm.config.hk_variants_enabled = $0; vm.save() }
                ))
            } header: {
                Text("輸入體驗")
            }

            Section {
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
                Text("候選視窗與中英混打")
            }

            Section {
                HStack {
                    Button("開啟設定資料夾") {
                        vm.openConfigFolder()
                    }
                    Spacer()
                    Text("變更即時生效，無需重新啟動")
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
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
                        Text("已連線：\(vm.gdriveEmail ?? "Google 帳號")")
                    } else {
                        Text("尚未登入 Google Drive")
                            .foregroundColor(.secondary)
                    }
                    Spacer()
                    if vm.gdriveConnected {
                        Button("登出") {
                            vm.logoutGoogleDrive()
                        }
                        .disabled(vm.isBusy)
                    } else {
                        Button("登入 Google Drive") {
                            vm.loginGoogleDrive()
                        }
                        .buttonStyle(.borderedProminent)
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
                Text("僅存取應用程式專用隱藏空間（appDataFolder），不會讀取您的其他 Google Drive 檔案。")
                    .font(.caption)
                    .foregroundColor(.secondary)
            } header: {
                Text("Google Drive 雲端同步（詞頻、習慣、偏好設定及自訂詞條）")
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
                Text("自動同步選項")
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
                    .buttonStyle(.borderedProminent)
                    .disabled(vm.isBusy)
                    Spacer()
                    Button("開啟本機資料夾") {
                        vm.openConfigFolder()
                    }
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
            Text("新增個人常用詞彙或簡碼，儲存後即時生效，並隨雲端同步至 Windows 與 macOS。")
                .font(.caption)
                .foregroundColor(.secondary)

            List {
                ForEach(vm.activeCustomWords()) { item in
                    HStack {
                        Text(item.code)
                            .font(.system(.body, design: .monospaced))
                            .frame(width: 120, alignment: .leading)
                        Text(item.text)
                        Spacer()
                        Button {
                            vm.removeCustomWord(item)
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
                TextField("編碼（例如 wfh）", text: $vm.newWordCode)
                    .textFieldStyle(.roundedBorder)
                    .frame(width: 160)
                TextField("詞語（例如 在家工作）", text: $vm.newWordText)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        vm.addCustomWord()
                    }
                Button("新增") {
                    vm.addCustomWord()
                }
                .buttonStyle(.borderedProminent)
            }
        }
        .padding(.top, 4)
    }

    private var appsTab: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("以下程式啟動時預設為英文模式（進入程式後仍可單按 Shift 隨時切換）：")
                .font(.caption)
                .foregroundColor(.secondary)

            List {
                ForEach(vm.config.app_options.keys.sorted(), id: \.self) { appId in
                    HStack {
                        Text(appId)
                            .font(.system(.body, design: .monospaced))
                            .lineLimit(1)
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
        .padding(.top, 4)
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
        win.title = "JyutIME 粵拼 — 設定"
        win.styleMask = [.titled, .closable, .miniaturizable]
        win.isReleasedWhenClosed = false
        win.center()
        win.delegate = self
        self.window = win

        NSApp.activate(ignoringOtherApps: true)
        win.makeKeyAndOrderFront(nil)
    }
}
