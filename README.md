# JyutIME (`cantonese-ime-rs`)

由零用 **Rust** 編寫嘅跨平台（**macOS + Windows**）香港粵語拼音輸入法，核心引擎完全共用：

- `crates/ime-core`：純 Rust 核心引擎（零連鎖港式粵拼容錯、44 萬條詞庫查詢、Viterbi 造句、粵英混打與延遲空格、智能中英標點、10 秒 TTL、粵英聯想詞、Emoji 配對、日期時間計算機、香港異體字轉換、`userdb` 個人學習與雙機合併）。
- `crates/ime-compiler`：離線詞庫編譯器，把 Rime 粵拼／英文／Emoji／聯想詞／符號表編成高速二進制 `data/jyutime.dat`（約 26 MB）。
- `crates/ime-ffi`：C-ABI 靜態／動態庫（供 macOS Swift 殼及任何外部宿主呼叫）。
- `crates/ime-cli`：終端機互動式測試與延遲基準工具。
- `crates/ime-win`：純 Rust **Windows 10/11 TSF COM DLL**（支援行內編碼、Win11 圓角淺/深色候選窗、前景程式自動英文、Shift 切中英）。
- `macos/`：原生 **Swift InputMethodKit `.app`**（`NSVisualEffectView` 原生毛玻璃、自動淺/深色、滑鼠點選候選字、Shift 切中英、`app_options`、系統選單列開關）。

## 常用指令

### 1. 編譯詞庫
```bash
cargo run --release -p ime-compiler -- --rime-dir ~/Library/Rime --out data/jyutime.dat
```

### 2. 跑全部單元與端對端測試
```bash
cargo test --workspace --release
```

### 3. CLI 試打／基準測試
```bash
cargo run --release -p ime-cli -- --eval mgoi --eval yigaa --eval meeting --eval zoo --eval "=100*12%" --eval rq --eval hh
```

### 4. macOS 打包與安裝（唔會影響原本鼠鬚管）
```bash
bash macos/build_macos.sh
bash macos/install_macos.sh
```
之後登出再登入，喺 **系統設定 → 鍵盤 → 輸入來源 → `+` → 繁體中文 → JyutIME 粵拼** 加入即可。

### 5. Windows 編譯與安裝（喺 Windows 機執行）
```powershell
.\windows\build_windows.ps1
# 以系統管理員身分：
.\windows\install_windows.ps1
```
喺 macOS 亦可用 `cargo check --target x86_64-pc-windows-msvc -p ime-win` 驗證 Windows TSF 程式編譯通過。

## Win + Mac 個人詞庫同步
喺兩部機嘅 `config.json` 設定同一個雲端同步資料夾（例如 iCloud Drive / OneDrive），並用唔同嘅 `device_id`：
- macOS：`~/Library/Application Support/JyutIME/config.json`
- Windows：`%APPDATA%\JyutIME\config.json`

```json
{
  "sync_dir": "/Users/你嘅用戶名/Library/Mobile Documents/com~apple~CloudDocs/JyutIMESync",
  "device_id": "mac-main"
}
```
按選單列 **「同步個人詞庫 (Win/Mac)」** 即可無衝突合併雙機詞頻（以 `max(count)` 合併，唔會互相覆蓋）。
