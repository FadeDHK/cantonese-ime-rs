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
    let total_pages: Int
    let has_prev_page: Bool
    let has_next_page: Bool
    let ascii_mode: Bool
    let is_prediction: Bool
    let emoji_enabled: Bool
    let prediction_enabled: Bool
    let hk_variants_enabled: Bool
    let candidate_layout: String
    let font_size: Int

    enum CodingKeys: String, CodingKey {
        case preedit, cursor_pos, page_candidates, highlighted_index, page_no, total_pages
        case has_prev_page, has_next_page, ascii_mode, is_prediction
        case emoji_enabled, prediction_enabled, hk_variants_enabled
        case candidate_layout, font_size
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        preedit = try c.decodeIfPresent(String.self, forKey: .preedit) ?? ""
        cursor_pos = try c.decodeIfPresent(Int.self, forKey: .cursor_pos) ?? 0
        page_candidates = try c.decodeIfPresent([CandidateItem].self, forKey: .page_candidates) ?? []
        highlighted_index = try c.decodeIfPresent(Int.self, forKey: .highlighted_index) ?? 0
        page_no = try c.decodeIfPresent(Int.self, forKey: .page_no) ?? 0
        total_pages = try c.decodeIfPresent(Int.self, forKey: .total_pages) ?? 0
        has_prev_page = try c.decodeIfPresent(Bool.self, forKey: .has_prev_page) ?? false
        has_next_page = try c.decodeIfPresent(Bool.self, forKey: .has_next_page) ?? false
        ascii_mode = try c.decodeIfPresent(Bool.self, forKey: .ascii_mode) ?? false
        is_prediction = try c.decodeIfPresent(Bool.self, forKey: .is_prediction) ?? false
        emoji_enabled = try c.decodeIfPresent(Bool.self, forKey: .emoji_enabled) ?? true
        prediction_enabled = try c.decodeIfPresent(Bool.self, forKey: .prediction_enabled) ?? true
        hk_variants_enabled = try c.decodeIfPresent(Bool.self, forKey: .hk_variants_enabled) ?? true
        candidate_layout = try c.decodeIfPresent(String.self, forKey: .candidate_layout) ?? "horizontal"
        font_size = try c.decodeIfPresent(Int.self, forKey: .font_size) ?? 16
    }
}

struct UserDbStats: Codable {
    let phrases: Int
    let bigrams: Int
    let custom_words: Int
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

    func userdbStats() -> UserDbStats {
        guard let p = ptr else { return UserDbStats(phrases: 0, bigrams: 0, custom_words: 0) }
        return consumeJSON(jyutime_userdb_stats(p), as: UserDbStats.self)
            ?? UserDbStats(phrases: 0, bigrams: 0, custom_words: 0)
    }

    func clearUserDb() -> Bool {
        guard let p = ptr else { return false }
        if let raw = jyutime_clear_userdb(p) {
            jyutime_free_string(raw)
            return true
        }
        return false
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
        let len = strlen(raw)
        let data = Data(bytesNoCopy: raw, count: len, deallocator: .none)
        return try? decoder.decode(T.self, from: data)
    }
}
