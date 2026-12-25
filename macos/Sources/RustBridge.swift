import Foundation

// MARK: - New v0.5.0 C-ABI exports (linked directly against libjyutime_ffi.a)

@_silgen_name("jyutime_userdb_list")
private func _jyutime_userdb_list(
    _ engine: OpaquePointer,
    _ query: UnsafePointer<CChar>?,
    _ filterBigram: Int32
) -> UnsafeMutablePointer<CChar>?

@_silgen_name("jyutime_userdb_remove")
private func _jyutime_userdb_remove(
    _ engine: OpaquePointer,
    _ rawKey: UnsafePointer<CChar>?
) -> UnsafeMutablePointer<CChar>?

@_silgen_name("jyutime_check_updates")
private func _jyutime_check_updates() -> UnsafeMutablePointer<CChar>?

@_silgen_name("jyutime_select_candidate")
private func _jyutime_select_candidate(
    _ engine: OpaquePointer,
    _ index: UInt
) -> UnsafeMutablePointer<CChar>?

@_silgen_name("jyutime_page_candidates")
private func _jyutime_page_candidates(
    _ engine: OpaquePointer,
    _ next: Int32
) -> UnsafeMutablePointer<CChar>?

@_silgen_name("jyutime_caps_tap")
private func _jyutime_caps_tap(
    _ engine: OpaquePointer
) -> UnsafeMutablePointer<CChar>?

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
    let full_width_punct: Bool
    let simplified_chinese: Bool
    let show_jyutping_hint: Bool
    let win_backdrop_acrylic: Bool
    let candidate_layout: String
    let candidate_theme: String
    let candidate_density: String
    let font_size: Int

    enum CodingKeys: String, CodingKey {
        case preedit, cursor_pos, page_candidates, highlighted_index, page_no, total_pages
        case has_prev_page, has_next_page, ascii_mode, is_prediction
        case emoji_enabled, prediction_enabled, hk_variants_enabled
        case full_width_punct, simplified_chinese, show_jyutping_hint, win_backdrop_acrylic
        case candidate_layout, candidate_theme, candidate_density, font_size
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
        full_width_punct = try c.decodeIfPresent(Bool.self, forKey: .full_width_punct) ?? true
        simplified_chinese = try c.decodeIfPresent(Bool.self, forKey: .simplified_chinese) ?? false
        show_jyutping_hint = try c.decodeIfPresent(Bool.self, forKey: .show_jyutping_hint) ?? false
        win_backdrop_acrylic = try c.decodeIfPresent(Bool.self, forKey: .win_backdrop_acrylic) ?? false
        candidate_layout = try c.decodeIfPresent(String.self, forKey: .candidate_layout) ?? "horizontal"
        candidate_theme = try c.decodeIfPresent(String.self, forKey: .candidate_theme) ?? "system"
        candidate_density = try c.decodeIfPresent(String.self, forKey: .candidate_density) ?? "comfortable"
        font_size = try c.decodeIfPresent(Int.self, forKey: .font_size) ?? 16
    }
}

struct UserDbRow: Codable, Identifiable, Equatable {
    let raw_key: String
    let code: String
    let text: String
    let count: UInt32
    let last_used: Int64
    let is_bigram: Bool

    var id: String { raw_key }
}

struct UserDbRemoveResult: Codable {
    let ok: Bool
    let removed: Bool
}

struct UpdateCheckResult: Codable, Equatable {
    let current_version: String?
    let latest_version: String?
    let has_update: Bool
    let release_url: String?
    let error: String?

    enum CodingKeys: String, CodingKey {
        case current_version, latest_version, has_update, release_url, error
    }

    init(
        current_version: String? = nil,
        latest_version: String? = nil,
        has_update: Bool = false,
        release_url: String? = nil,
        error: String? = nil
    ) {
        self.current_version = current_version
        self.latest_version = latest_version
        self.has_update = has_update
        self.release_url = release_url
        self.error = error
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        current_version = try c.decodeIfPresent(String.self, forKey: .current_version)
        latest_version = try c.decodeIfPresent(String.self, forKey: .latest_version)
        has_update = try c.decodeIfPresent(Bool.self, forKey: .has_update) ?? false
        release_url = try c.decodeIfPresent(String.self, forKey: .release_url)
        error = try c.decodeIfPresent(String.self, forKey: .error)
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

    func capsTap() -> ActionResponse? {
        guard let p = ptr else { return nil }
        return consume(_jyutime_caps_tap(p))
    }

    func selectCandidate(index: Int) -> ActionResponse? {
        guard let p = ptr, index >= 0 else { return nil }
        return consume(_jyutime_select_candidate(p, UInt(index)))
    }

    func pageCandidates(next: Bool) -> ActionResponse? {
        guard let p = ptr else { return nil }
        return consume(_jyutime_page_candidates(p, next ? 1 : 0))
    }

    /// List learned UserDB rows (capped at 500).
    /// `filterBigram`: `nil` = all, `false` = phrases only, `true` = bigrams only.
    func listUserDbEntries(query: String = "", filterBigram: Bool? = nil) -> [UserDbRow] {
        guard let p = ptr else { return [] }
        let flag: Int32
        switch filterBigram {
        case .some(false): flag = 0
        case .some(true): flag = 1
        case .none: flag = -1
        }
        let raw: UnsafeMutablePointer<CChar>? = query.withCString {
            _jyutime_userdb_list(p, $0, flag)
        }
        return consumeJSON(raw, as: [UserDbRow].self) ?? []
    }

    func removeUserDbEntry(rawKey: String) -> Bool {
        guard let p = ptr, !rawKey.isEmpty else { return false }
        let raw: UnsafeMutablePointer<CChar>? = rawKey.withCString {
            _jyutime_userdb_remove(p, $0)
        }
        return consumeJSON(raw, as: UserDbRemoveResult.self)?.removed ?? false
    }

    /// Check GitHub Releases for a newer version (blocking HTTP — call on a background queue).
    func checkUpdates() -> UpdateCheckResult {
        return consumeJSON(_jyutime_check_updates(), as: UpdateCheckResult.self)
            ?? UpdateCheckResult(error: "檢查更新回應解析失敗。")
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
