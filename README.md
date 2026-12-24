# JyutIME (`cantonese-ime-rs`)

以 **Rust** 從零開發之跨平台（**macOS + Windows**）香港粵語拼音輸入法，共用同一核心引擎：

- `crates/ime-core`：純 Rust 核心引擎（零連鎖港式粵拼容錯、44 萬條詞庫、1–4 音節負對數機率 Viterbi 造句、粵英混打與延遲空格、智能中英標點、10 秒 TTL、粵英聯想詞、Emoji 配對、日期時間與安全計算機、香港繁體字形轉換、個人詞頻與 Bigram 自學習、自訂詞條，以及 Google Drive 雲端同步）。
- `crates/ime-compiler`：離線詞庫編譯器，將 Rime 粵拼／英文／Emoji／聯想詞／符號表編譯為緊湊平面記憶體二進制檔 `data/jyutime.dat`（約 22.9 MB）。
- `crates/ime-ffi`：C-ABI 靜態／動態程式庫（供 macOS Swift 介面及外部宿主呼叫）。
- `crates/ime-cli`：終端機互動式測試與延遲基準工具。
- `crates/ime-win`：純 Rust **Windows 10/11 TSF COM DLL**（支援行內編碼、Win11 圓角淺／深色候選視窗、前景程式自動英文模式、單按 Shift 切換中英文）。
- `macos/`：原生 **Swift InputMethodKit `.app`**（原生毛玻璃候選視窗、置頂拼音列、滑鼠點選候選詞、Shift 切換提示氣泡、SwiftUI 圖形化設定視窗與系統選單列選項）。

## 常用指令

### 1. 編譯詞庫
```bash
cargo run --release -p ime-compiler -- --rime-dir ~/Library/Rime --out data/jyutime.dat
```

### 2. 執行全部單元與端對端測試
```bash
cargo test --workspace --release
```

### 3. CLI 測試與延遲檢查
```bash
cargo run --release -p ime-cli -- --eval dime --eval mgoi --eval yigaa --eval meeting --eval zoo --eval "=100*12%" --eval rq --eval hh
```

### 4. macOS 建置與安裝
```bash
bash macos/build_macos.sh
bash macos/install_macos.sh
```
完成後重新登入，於 **系統設定 → 鍵盤 → 輸入方式 → `+` → 繁體中文 → JyutIME 粵拼** 加入即可。

開啟設定視窗：點擊選單列 JyutIME 圖示 → **「設定…」**（`⌘,`），或執行：
```bash
open "/Users/<使用者名稱>/Library/Input Methods/JyutIME.app" --args --settings
```

### 5. Windows 建置與安裝（於 Windows 執行）
```powershell
.\windows\build_windows.ps1
# 以系統管理員身分執行：
.\windows\install_windows.ps1
```
於 macOS 亦可使用 `cargo check --target x86_64-pc-windows-msvc -p ime-win` 驗證 Windows TSF 程式碼編譯。

## Google Drive 雲端同步（自動同步／偏好設定／自訂詞條）

JyutIME 支援跨平台同步以下內容：
- **個人詞頻與打字習慣**（`userdb.json`，包含個人常用 Bigram 與近期頻率加權）
- **自訂詞條**（`custom_words.json`，採用最後寫入優先與刪除標記合併）
- **偏好設定**（每頁候選數量、Emoji、聯想詞、香港字形、Shift 切換、TTL 及預設英文程式清單）

### 方式一：Google Drive 帳號登入（推薦）
1. 於 Google Cloud Console 建立一個 **OAuth 2.0 桌面應用程式（Desktop App）** 用戶端，並啟用 **Google Drive API**。
2. 開啟 JyutIME **設定 → 雲端同步**，填入 `Google OAuth Client ID`（及選填的 `Client Secret`）。
3. 點擊 **「登入 Google Drive」** 並於瀏覽器完成授權（僅存取應用程式專用隱藏空間 `appDataFolder`，不會讀取其他檔案）。
4. 啟用 **「啟用背景自動同步」** 即可於 macOS 與 Windows 間自動合併同步。

### 方式二：備用本機同步資料夾
若未登入 Google Drive，亦可於 **設定 → 雲端同步 → 選擇資料夾…** 指定同一個雲端硬碟本機資料夾（例如 Google Drive 電腦版、iCloud Drive 或 OneDrive）。

## 授權與注意
- 個人憑證（`gdrive_token.json`）、詞頻資料庫（`userdb.json`）、設定檔（`config.json`）及自訂詞條（`custom_words.json`）已列入 `.gitignore`，不會上傳至 Git 儲存庫。
