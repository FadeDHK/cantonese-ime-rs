<div align="center">

<img src="assets/icon.png" width="128" height="128" alt="JyutIME Icon" />

# JyutIME

**以 Rust 打造的極速跨平台香港粵語拼音輸入法（macOS & Windows）**

[![Release](https://img.shields.io/github/v/release/FadeDHK/cantonese-ime-rs?style=flat-square&color=2563EB)](https://github.com/FadeDHK/cantonese-ime-rs/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/FadeDHK/cantonese-ime-rs/build.yml?style=flat-square&label=CI%20Build)](https://github.com/FadeDHK/cantonese-ime-rs/actions)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-macOS%2013%2B%20%7C%20Windows%2010%2F11-111827?style=flat-square)](#快速安裝)
[![License](https://img.shields.io/badge/License-MIT-10B981?style=flat-square)](#授權與私隱)

[快速安裝](#快速安裝) · [核心特色](#核心特色) · [效能實測](#效能實測) · [快捷操作](#常用操作與快捷鍵) · [Google Drive 同步](#google-drive-雲端同步)

</div>

---

## 核心特色

| 模組 | 說明 |
| :--- | :--- |
| **零連鎖港式粵拼容錯** | 內建 55 條無連鎖反應容錯規則（支援 `shui`/`chut`/`chun`/`heung`/`leung`/`sze`/`yee`/`gok`/`lei`/`o` 等港式習慣），徹底消除 `zoo`/`yet`/`shy`/`*oey` 連鎖污染。 |
| **44 萬詞條平面詞庫** | 採用緊湊平面記憶體格式（`JYUTIME2`，22.9 MB），涵蓋標準粵拼、香港日常口語、31 個香港地名縮寫與 2.5 萬常用英文詞彙。 |
| **上下文智能排序** | 1–4 音節負對數機率 Viterbi 造句、前後雙詞上下文加權、O(1) 首字母預先索引、個人 Bigram 置頂聯想詞、近期頻率衰減及一鍵遺忘錯誤自學詞。 |
| **流暢粵英混打** | 支援大小寫英文（`OK`、`API`、`iPhone`、`macOS`）、延遲英文自動空格、10 秒 TTL 智能中英標點，以及網址／版本號／電郵（`google.com`、`v0.2.0`、`user@gmail.com`）連續輸入；短按 `Shift`（`< 350ms` 防誤觸）即時切換中英文。 |
| **雙平台原生體驗** | **macOS**：原生 Swift InputMethodKit 毛玻璃候選視窗（橫／直排切換、13–24 pt 字體、懸停高亮、滾輪翻頁）與側邊欄 SwiftUI 設定視窗（外觀預覽、TSV 自訂詞匯入匯出、程式圖示識別）。<br>**Windows**：純 Rust TSF COM DLL、GDI 雙緩衝無閃屏、系統主題色自適應、Win11 淺／深色圓角浮窗、DPI 自適應及 Shift `JY / EN` 浮動提示。 |
| **Google Drive 雲端同步** | 內建 OAuth 2.0 (PKCE) 一鍵瀏覽器登入，透過專用隱藏空間 `appDataFolder` 執行**無鎖背景快照同步**（零阻塞打字），自動合併個人詞頻、習慣、外觀偏好設定與自訂詞條。 |
| **實用快捷工具** | 內建日期時間快捷輸入（`rq`/`sj`）、安全算術計算機（`=expr`）、符號表（`/symbol`）、粵語 Emoji 配對與香港繁體字形轉換。 |

---

## 效能實測

於 **Apple Silicon (arm64)** 實機上，以相同 13 組粵英混合與計算機測試詞進行熱機與冷啟動對比：

| 指標 | Rime (`librime 1.16.0` + Lua) | **JyutIME (Rust)** | 提升幅度 |
| :--- | :---: | :---: | :--- |
| **冷啟動載入時間** | 194.4 ms | **23.3 ms** | 快 **8.3×** |
| **熱機平均出詞延遲** | 5,617 µs (5.62 ms) | **200 µs (0.20 ms)** | 快 **28×** |
| **記憶體峰值（Max RSS）** | 44.0 MB | **43.6 MB** *(peak 40.2 MB)* | 更低記憶體佔用 |
| **完整安裝體積（含詞庫）** | ~155 MB (`Squirrel` + `build/`) | **24 MB** (`JyutIME.app`) | 體積縮減 **6.5×** |

---

## 系統架構

```mermaid
flowchart LR
    Core["ime-core (Pure Rust)\n粵拼容錯 · Viterbi · 粵英混打 · 智能排序"]
    Dict["data/jyutime.dat\n(JYUTIME2 平面詞庫 22.9 MB)"]
    Cloud["Google Drive appDataFolder\n詞頻 · Bigram · 偏好設定 · 自訂詞條"]

    Dict --> Core
    Core <--> Cloud

    Core --> FFI["ime-ffi (C-ABI)"] --> Mac["macOS JyutIME.app\nSwift InputMethodKit + SwiftUI"]
    Core --> Win["ime-win (Pure Rust)\nWindows 10/11 TSF COM DLL"]
    Core --> CLI["ime-cli\n終端機測試與效能基準"]
    Comp["ime-compiler"] --> Dict
```

---

## 快速安裝

請前往 **[Releases 頁面](https://github.com/FadeDHK/cantonese-ime-rs/releases/latest)** 下載最新發佈版本：

### macOS（Apple Silicon，macOS 13+）
1. 下載並解壓 `JyutIME-macOS.zip`。
2. 將 `JyutIME.app` 移至 `~/Library/Input Methods/`。
3. 登出並重新登入 macOS。
4. 前往 **系統設定 → 鍵盤 → 輸入方式 → `+` → 繁體中文 → JyutIME** 加入即可。
5. 點擊選單列 `JY` 圖示 → **設定…**（`⌘,`）即可開啟圖形化設定視窗。

### Windows 10 / 11（x64）
1. 下載並解壓 `JyutIME-Windows.zip`。
2. 以**系統管理員身分**開啟 PowerShell，進入解壓目錄執行：
   ```powershell
   .\install_windows.ps1
   ```
3. 如需移除，執行 `.\uninstall_windows.ps1`。

---

## 常用操作與快捷鍵

| 操作 / 輸入 | 功能說明 |
| :--- | :--- |
| 短按左／右 `Shift`（`< 350ms`） | 即時切換中文／英文模式（防止長按組合鍵誤觸；如有未上屏拼音將直接輸出原文） |
| `Tab` / `Shift + Tab` | 向後／向前切換候選詞高亮 |
| `Ctrl + BackSpace` / `Ctrl + Delete` | 組字時遺忘高光候選詞的個人學習紀錄 |
| `=` / `-`（`PageDown` / `PageUp`、滾輪／點擊 `‹ 1/N ›`） | 候選詞翻頁（下一頁／上一頁） |
| `1` – `8` / `Space` / 滑鼠點擊 | 選擇對應候選詞 |
| `google.com`、`v0.2.0`、`user@gmail.com` | 於中文模式連續輸入網址、版本號或電郵時自動保留原文，不影響正常粵語標點（如 `mgoi.` → `唔該。`） |
| `rq` / `ddate` / `/date` | 快速輸入今日日期（多格式） |
| `sj` / `ttime` / `/time` | 快速輸入目前時間 |
| `=100*12%`、`=(25+15)*2^3` | 內建安全計算機（支援四則、括號、次方、百分比與四捨五入） |
| `/arrow`、`/math`、`/currency` | 符號快捷輸入 |
| **預設英文程式 (`app_options`)** | Terminal、VS Code、Cursor、Xcode、Spotlight、Raycast、Windows Terminal 等程式啟動時自動切換為英文模式，可於設定視窗自由增減 |

---

## Google Drive 雲端同步

JyutIME 支援透過 **Google Drive `appDataFolder`** 執行無鎖背景快照同步，完全不阻塞打字，於 macOS 與 Windows 間無衝突合併以下資料：
- **個人詞頻與打字習慣**（`userdb.json`：詞頻 + 個人常用 Bigram，以最大值合併）
- **自訂詞條**（`custom_words.json`：以最後更新時間及刪除標記合併）
- **偏好設定**（候選數量、橫直排排列、字體大小、Emoji、聯想詞、香港字形、Shift 切換、TTL 及預設英文程式清單）

### 啟用步驟
1. 開啟 JyutIME **設定 → 雲端同步**。
2. 點擊 **「登入 Google Drive」** 並於瀏覽器完成授權（僅存取應用程式專用隱藏空間，不會讀取您的其他雲端檔案）。
3. 確認已勾選 **「啟用背景自動同步」**，系統將於背景定時自動同步。

> 若自行從原始碼建置並啟用一鍵登入，請於 GitHub Repository 的 **Settings → Secrets and variables → Actions** 新增 `GDRIVE_CLIENT_ID`（及選填 `GDRIVE_CLIENT_SECRET`），或於設定視窗展開「進階設定」手動填寫。未登入 Google Drive 時，亦可使用本機同步資料夾作為備用方案。

---

## 從原始碼建置

```bash
# 1. 執行全部單元測試與端對端測試
cargo test --workspace --release

# 2. CLI 互動測試與延遲檢查
cargo run --release -p ime-cli -- --eval dime --eval mgoi --eval yigaa --eval meeting --eval "=100*12%"

# 3. 建置並安裝 macOS 版本
bash macos/build_macos.sh
bash macos/install_macos.sh

# 4. 重新編譯詞庫（如需更新 Rime 來源詞庫）
cargo run --release -p ime-compiler -- --rime-dir ~/Library/Rime --out data/jyutime.dat
```

Windows 原生建置（於 Windows PowerShell 執行）：
```powershell
.\windows\build_windows.ps1
```

---

## 授權與私隱

- 本專案程式碼以 **MIT License** 釋出。
- 個人憑證（`gdrive_token.json`）、詞頻資料庫（`userdb.json`）、本機設定檔（`config.json`）與自訂詞條（`custom_words.json`）皆已列入 `.gitignore`，僅保存於本機及使用者個人授權的同步空間。
