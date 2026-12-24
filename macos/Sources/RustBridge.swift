import Foundation

struct CandidateItem: Codable {
    let label: String
    let text: String
    let comment: String
    let is_emoji: Bool
}

struct CompositionState: Codable {
    let preedit: String
    let cursor_pos: Int
    let page_candidates: [CandidateItem]
    let highlighted_index: Int
    let page_no: Int
    let has_prev_page: Bool
    let has_next_page: Bool
    let ascii_mode: Bool
    let is_prediction: Bool
    let emoji_enabled: Bool
    let prediction_enabled: Bool
    let hk_variants_enabled: Bool
}

struct ActionResponse: Codable {
    let handled: Bool
    let commit_text: String?
    let state: CompositionState
}

struct SyncSummary: Codable {
    let ok: Bool
    let backend: String
    let message: String
    let merged_userdb: Int
    let custom_words_count: Int
    let prefs_updated: Bool
}

struct GDriveStatus: Codable {
    let connected: Bool
    let email: String?
    let has_builtin_client_id: Bool?
}

struct GDriveLoginResult: Codable {
    let ok: Bool
    let email: String?
    let message: String
}

final class RustEngine {
    static let shared = RustEngine()
    private var ptr: OpaquePointer?
    private let decoder = JSONDecoder()

    private init() {
        guard let resPath = Bundle.main.resourcePath else { return }
        let datPath = (resPath as NSString).appendingPathComponent("jyutime.dat")
        let appSupport = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)
            .first!
            .appendingPathComponent("JyutIME")
        try? FileManager.default.createDirectory(at: appSupport, withIntermediateDirectories: true)
        ptr = jyutime_create(datPath, appSupport.path)
    }

    deinit {
        if let p = ptr {
            jyutime_destroy(p)
        }
    }

    func setClientApp(_ bundleId: String) {
        guard let p = ptr else { return }
        jyutime_set_client_app(p, bundleId)
    }

    func processKey(keycode: Int32, ch: String?, modifiers: Int32) -> ActionResponse? {
        guard let p = ptr else { return nil }
        let raw: UnsafeMutablePointer<CChar>? = ch.map {
            jyutime_process_key(p, keycode, $0, modifiers)
        } ?? jyutime_process_key(p, keycode, nil, modifiers)
        return consume(raw)
    }

    func isIdleAscii() -> Bool {
        guard let p = ptr else { return false }
        return jyutime_is_ascii_fast(p) != 0
    }

    func getState() -> ActionResponse? {
        guard let p = ptr else { return nil }
        return consume(jyutime_get_state(p))
    }

    func commitRaw() -> ActionResponse? {
        guard let p = ptr else { return nil }
        return consume(jyutime_commit_raw(p))
    }

    func flush() {
        guard let p = ptr else { return }
        jyutime_flush(p)
    }

    func reloadConfig() -> ActionResponse? {
        guard let p = ptr else { return nil }
        return consume(jyutime_reload_config(p))
    }

    func reloadCustomWords() -> ActionResponse? {
        guard let p = ptr else { return nil }
        return consume(jyutime_reload_custom_words(p))
    }

    func syncAll() -> SyncSummary {
        guard let p = ptr else {
            return SyncSummary(
                ok: false,
                backend: "",
                message: "輸入法引擎尚未初始化。",
                merged_userdb: 0,
                custom_words_count: 0,
                prefs_updated: false
            )
        }
        return consumeJSON(jyutime_sync_all(p), as: SyncSummary.self) ?? SyncSummary(
            ok: false,
            backend: "",
            message: "同步回應解析失敗。",
            merged_userdb: 0,
            custom_words_count: 0,
            prefs_updated: false
        )
    }

    func gdriveStatus() -> GDriveStatus {
        guard let p = ptr else { return GDriveStatus(connected: false, email: nil, has_builtin_client_id: false) }
        return consumeJSON(jyutime_gdrive_status(p), as: GDriveStatus.self)
            ?? GDriveStatus(connected: false, email: nil, has_builtin_client_id: false)
    }

    func gdriveLogin(clientId: String, clientSecret: String?) -> GDriveLoginResult {
        guard let p = ptr else {
            return GDriveLoginResult(ok: false, email: nil, message: "輸入法引擎尚未初始化。")
        }
        let raw: UnsafeMutablePointer<CChar>? = clientSecret.map {
            jyutime_gdrive_login(p, clientId, $0)
        } ?? jyutime_gdrive_login(p, clientId, nil)
        return consumeJSON(raw, as: GDriveLoginResult.self)
            ?? GDriveLoginResult(ok: false, email: nil, message: "登入回應解析失敗。")
    }

    func gdriveLogout() {
        guard let p = ptr else { return }
        if let raw = jyutime_gdrive_logout(p) {
            jyutime_free_string(raw)
        }
    }

    func shiftTap() -> ActionResponse? {
        guard let p = ptr else { return nil }
        return consume(jyutime_shift_tap(p))
    }

    func reset() -> ActionResponse? {
        guard let p = ptr else { return nil }
        return consume(jyutime_reset(p))
    }

    func toggleOption(_ name: String) -> ActionResponse? {
        guard let p = ptr else { return nil }
        return consume(jyutime_toggle_option(p, name))
    }

    func syncUserDb() -> Int32 {
        guard let p = ptr else { return -1 }
        return jyutime_sync_userdb(p)
    }

    private func consume(_ raw: UnsafeMutablePointer<CChar>?) -> ActionResponse? {
        return consumeJSON(raw, as: ActionResponse.self)
    }

    private func consumeJSON<T: Decodable>(_ raw: UnsafeMutablePointer<CChar>?, as type: T.Type) -> T? {
        guard let raw = raw else { return nil }
        defer { jyutime_free_string(raw) }
        let str = String(cString: raw)
        guard let data = str.data(using: .utf8) else { return nil }
        return try? decoder.decode(T.self, from: data)
    }
}
