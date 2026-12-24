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

    static func load() -> JyutConfig {
        let url = configURL
        guard let data = try? Data(contentsOf: url),
              let cfg = try? JSONDecoder().decode(JyutConfig.self, from: data) else {
            return JyutConfig()
        }
        return cfg
    }

    func save() {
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

final class SettingsViewModel: ObservableObject {
    @Published var config: JyutConfig
    @Published var statusMessage: String = ""
    @Published var newAppId: String = ""

    init() {
        config = JyutConfig.load()
    }

    func reloadFromDisk() {
        config = JyutConfig.load()
        statusMessage = ""
    }

    func save() {
        config.save()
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
        let merged = RustEngine.shared.syncUserDb()
        if merged < 0 {
            statusMessage = "同步失敗：請先設定有效嘅 sync_dir 資料夾。"
        } else {
            statusMessage = "同步完成！已合併 \(merged) 份裝置詞庫。"
        }
    }

    func openConfigFolder() {
        NSWorkspace.shared.open(JyutConfig.userDir)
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
                    Label("一般", systemImage: "gearshape")
                }

            syncTab
                .tabItem {
                    Label("Win/Mac 同步", systemImage: "arrow.triangle.2.circlepath")
                }

            appsTab
                .tabItem {
                    Label("預設英文 App", systemImage: "app.dashed")
                }
        }
        .padding(16)
        .frame(width: 520, height: 420)
    }

    private var generalTab: some View {
        Form {
            Section {
                Toggle("單按 Shift 切換中／英文", isOn: Binding(
                    get: { vm.config.shift_switch },
                    set: { vm.config.shift_switch = $0; vm.save() }
                ))
                Toggle("粵語 Emoji 建議", isOn: Binding(
                    get: { vm.config.emoji_enabled },
                    set: { vm.config.emoji_enabled = $0; vm.save() }
                ))
                Toggle("粵英聯想詞", isOn: Binding(
                    get: { vm.config.prediction_enabled },
                    set: { vm.config.prediction_enabled = $0; vm.save() }
                ))
                Toggle("香港繁體字形", isOn: Binding(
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
                    Text("英文自動空格／智能標點 TTL：\(vm.config.auto_space_ttl_secs) 秒")
                }
            } header: {
                Text("候選窗與中英混打")
            }

            Section {
                HStack {
                    Button("喺 Finder 打開設定資料夾") {
                        vm.openConfigFolder()
                    }
                    Spacer()
                    Text("改動即時生效，無需重啟")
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
                TextField("裝置名稱 (device_id)", text: Binding(
                    get: { vm.config.device_id },
                    set: { vm.config.device_id = $0; vm.save() }
                ))
                .textFieldStyle(.roundedBorder)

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
                            vm.statusMessage = "已清除同步資料夾。"
                        }
                    }
                }
            } header: {
                Text("雲端同步資料夾（例如 iCloud Drive / OneDrive）")
            }

            Section {
                HStack {
                    Button("立即同步個人詞庫") {
                        vm.syncNow()
                    }
                    .buttonStyle(.borderedProminent)
                    Spacer()
                    Button("打開本機資料夾") {
                        vm.openConfigFolder()
                    }
                }
                if !vm.statusMessage.isEmpty {
                    Text(vm.statusMessage)
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
            } header: {
                Text("無衝突合併（Mac + Windows 共用）")
            }
        }
        .formStyle(.grouped)
    }

    private var appsTab: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("以下程式啟動時預設英文模式（入去之後仍可單按 Shift 隨時切換）：")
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
                TextField("Bundle ID 或 Windows exe (例如 com.apple.Terminal)", text: $vm.newAppId)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        vm.addApp(vm.newAppId)
                    }
                Button("加入") {
                    vm.addApp(vm.newAppId)
                }
                Menu("加入已開 App") {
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
