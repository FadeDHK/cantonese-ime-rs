<div align="center">

<img src="assets/icon.png" width="112" height="112" alt="JyutIME Icon" />

# JyutIME

**以 Rust 打造的極速跨平台香港粵語拼音輸入法（macOS & Windows）**

<p>
  <a href="https://github.com/FadeDHK/cantonese-ime-rs/releases/latest"><img src="https://img.shields.io/github/v/release/FadeDHK/cantonese-ime-rs?style=flat-square&color=2563EB&label=Release" alt="Release" /></a>
  <a href="https://github.com/FadeDHK/cantonese-ime-rs/actions/workflows/build.yml"><img src="https://github.com/FadeDHK/cantonese-ime-rs/actions/workflows/build.yml/badge.svg?branch=main" alt="CI Build" /></a>
  <img src="https://img.shields.io/badge/Rust-2021-F97316?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Platform-macOS%2013%2B%20%7C%20Windows%2010%2F11-0F172A?style=flat-square" alt="Platform" />
  <img src="https://img.shields.io/badge/License-MIT-10B981?style=flat-square" alt="License" />
</p>

<p>
  <a href="#介面預覽">介面預覽</a> ·
  <a href="#核心特色">核心特色</a> ·
  <a href="#效能實測">效能實測</a> ·
  <a href="#快速安裝">快速安裝</a> ·
  <a href="#常用操作與快捷鍵">快捷操作</a> ·
  <a href="#google-drive-雲端同步">雲端同步</a>
</p>

<br />

<img src="assets/preview-typing.png" width="100%" alt="JyutIME Typing Interface Preview" />

<sub>macOS 原生 <b>Liquid Glass</b> 候選視窗（支援橫／直排切換）、Shift 短按 <code>JY / EN</code> 模式提示與網址連續輸入</sub>

</div>

<br />

## 介面預覽

<div align="center">
  <img src="assets/preview-settings.png" width="100%" alt="JyutIME macOS Settings GUI" />
  <p><sub><b>一般與外觀設定</b> — 原生 SwiftUI Liquid Glass 側邊欄介面（自動相容 macOS 13–25），即時預覽候選視窗排列方向、字體大小與個人學習統計</sub></p>
</div>

<br />

<div align="center">
  <img src="assets/preview-sync.png" width="100%" alt="JyutIME Cloud Sync and Custom Words Preview" />
  <p><sub><b>雲端同步與自訂詞條</b> — Google Drive <code>appDataFolder</code> 無鎖背景同步、TSV 匯入匯出及預設英文程式圖示識別</sub></p>
</div>

---

## 核心特色

| | |
| :--- | :--- |
| **零連鎖港式粵拼容錯**<br>內建 55 條無連鎖反應容錯規則（支援 `shui`、`chut`、`heung`、`leung`、`heui`、`keui`、`seui`、`sze`、`yee`、`gok`、`lei`、`o` 等香港習慣，含 `eoi → eui` 長句切分），杜絕 `zoo`/`yet`/`shy` 連鎖污染。 | **44 萬詞條零拷貝 `mmap` 詞庫**<br>採用 `JYUTIME3` 零拷貝 `mmap` 平面格式（22.7 MB），涵蓋標準粵拼、香港日常口語、31 個地名縮寫及 2.5 萬常用英文詞彙，零 heap 拷貝。 |
| **上下文智能排序與聯想**<br>香港常用單字優先排序（交叉比對 HKCanCor / Cifu 並修正常用口語如 `咁`、`你`、`有`、`嘅`、`佢`）、統一雙字／多字複合詞排序與錯誤切分防護、多層音節邊界分段單獨揀字（`分段選字`）、個人 Bigram 置頂聯想與近期頻率衰減，並支援一鍵遺忘錯誤自學詞。 | **流暢粵英混打與網址連續輸入**<br>支援大小寫英文（`OK`、`API`、`iPhone`）、延遲英文自動空格、10 秒 TTL 智能標點與網址／版本號保留；短按 `Shift`（`< 350ms`）瞬切中英文。 |
| **雙平台原生現代化介面**<br>macOS 原生 **Liquid Glass** 橫／直排候選窗（macOS 26/27+ `NSGlassEffectView`、SwiftUI `.glassEffect()`，自動向下相容 macOS 13–25）；Windows 純 Rust TSF、**Windows 11 Fluent 2（Direct2D + DirectWrite + DWM）** 圓角候選視窗（`CachedFrame` 單次排版快取、`D2D1_PRESENT_OPTIONS_IMMEDIATELY` 零 VSync 阻塞、直連候選點擊免假按鍵注入）、原生 **Windows 11 設定程式**（`jyutime-settings.exe`）、系統匣常駐圖示（`jyutime-tray.exe`）、工作列 `中`/`英` 狀態指示、免重開機 DLL 熱替換安裝與 Weasel 風格即時重新部署（`deploy_windows.ps1`）及聯想詞 **Double-Enter** 防誤送機制。 | **無鎖 Google Drive 雲端同步**<br>OAuth 2.0 (PKCE) 一鍵瀏覽器登入，透過專用隱藏空間 `appDataFolder` 執行無鎖快照同步（零阻塞打字），同步詞頻、習慣、外觀偏好及自訂詞條。Windows 系統匣（`jyutime-tray.exe`）支援背景定時自動同步與右鍵「立即雲端同步」。 |

---

## 效能實測

於 **Apple Silicon (arm64)**（`JyutIME v0.2.0` 基準）及 **Windows 11 x64**（`JyutIME v0.4.2` 實測）上，對 `JYUTIME3` 零拷貝 `mmap` 詞庫與 Rime 進行 13 組粵英混合、網址、版本號及計算機測試詞實測對比：

<div align="center">

| **42.5 MB** | **0.2 ms** | **28× / 13.7×** | **5.3×** |
| :---: | :---: | :---: | :---: |
| macOS 活躍記憶體（-47%） | 雙平台 `mmap` 冷啟動 | macOS / Win11 熱機加速 | 安裝體積縮減 |

</div>

| 指標 | Rime (`librime 1.16.0` + Lua) | 舊版 `JYUTIME2` | **macOS `JYUTIME3` (`v0.2.0`)** | **Windows 11 `JYUTIME3` (`v0.4.2`)** |
| :--- | :---: | :---: | :---: | :---: |
| 冷啟動載入時間 | 194.4 ms | 23.4 ms | **0.2 ms** *(warm 0.1 ms)* | **0.2 ms** |
| 熱機平均整詞／整句延遲（13 組） | 5,617 µs (5.62 ms) | 207 µs (0.21 ms) | **201 µs (0.20 ms)** | **411 µs (0.41 ms)** *(快 13.7×)* |
| 活躍使用記憶體 / 系統匣佔用 | 44.0 MB | 80.8 MB | **42.5 MB** *(減少 47%)* | **`jyutime-tray` 19.8 MB WS** *(6.6 MB Private, 222 Handles)* |
| 剛啟動閒置記憶體 | — | — | **10.0 MB** *(zero-copy `mmap`)* | — |
| 核心引擎 / TSF DLL 體積 | ~155 MB (`Squirrel`) | 29 MB | CLI 峰值 **2.84 MB** *(減少 93%)* | `jyutime_tsf.dll` **1.05 MB** |
| 完整安裝體積（含 22.7 MB 詞庫） | ~155 MB (`Squirrel`) | 29 MB | **29 MB** *(`zip` 僅 12 MB)* | **~34.5 MB** *(安裝檔 `11.7 MB`)* |

> 說明：`JYUTIME3` 詞庫本身已全數轉為唯讀 `mmap`（`Malloc Large` = `0 B`），核心引擎僅佔 **2.84 MB**；實際使用時 macOS Activity Monitor 顯示之 **42.5 MB** 主要包含 AppKit、SwiftUI 設定視窗、Liquid Glass 合成及字型快取（`Malloc Small` ~30 MB）。

### Windows 11 `v0.4.2` UI / TSF 渲染與熱路徑優化

| 優化項目 | `v0.4.1` 之前 | **`v0.4.2` 優化後** |
| :--- | :--- | :--- |
| 每鍵 `IDWriteTextLayout` 建立次數 | **3×**（量測 + 重繪量測 + 繪製） | **1×**（`CachedFrame` 單次快取重用） |
| 候選窗更新重繪次數 | **2×**（直接繪製 + 冗餘 `WM_PAINT`） | **1×**（`ValidateRect` 消除雙重繪製） |
| 同尺寸更新 DXGI `Resize` | 每次重繪強制 `Resize` | 先比對 `GetPixelSize()`，**0 次冗餘重建** |
| 主打字線程 VSync 阻塞 | `PRESENT_OPTIONS_NONE`（60Hz 最壞 **16.7 ms**） | `PRESENT_OPTIONS_IMMEDIATELY`（**0 阻塞**） |
| 系統匣 `jyutime-tray.exe` 自載 TSF DLL | `True`（24.0 MB WS / 271 Handles） | **`False`**（19.8 MB WS / 222 Handles） |
| 打字組字期間磁碟 `stat` | 每 300ms 4 次 NTFS 查詢 | **組字中跳過**（閒置 1.5s，進程級 `BUNDLE_CACHE`） |

<details>
<summary><b>查看逐項出詞延遲明細（macOS `v0.2.0` vs Windows 11 `v0.4.2`，熱機實測）</b></summary>

| 輸入 | macOS `v0.2.0` | Windows 11 `v0.4.2` | 輸出結果 |
| :--- | :---: | :---: | :--- |
| `=100*12%`（計算機） | **8 µs** | **21 µs** | `12` |
| `v0.2.0` / `v0.4.2`（版本號） | **9 µs** | **76 µs** | `v0.2.0` / `v0.4.2` |
| `rq`（日期） | **49 µs** | **612 µs** | 多格式即時日期 |
| `k`（O(1) 單字母索引） | **65 µs** | **225 µs** | `佢` / `嘅` / `企` |
| `hh`（兩字母縮寫） | **82 µs** | **238 µs** | `學校` / `哈哈` / `紅磡` |
| `sj`（時間） | **104 µs** | **303 µs** | 即時時間 |
| `mgoi`（粵拼） | **180 µs** | **334 µs** | `唔該` |
| `dime`（香港口語優先） | **237 µs** | **315 µs** | `啲咩` |
| `google.com`（網址） | **261 µs** | **441 µs** | `google.com` |
| `yigaa`（粵拼） | **340 µs** | **673 µs** | `而家` |
| `mhouyisingo`（長句） | **341 µs** | **460 µs** | `唔好意思我` |
| `meeting`（英文） | **406 µs** | **669 µs** | `meeting` |
| `yigaahougui`（11 字母 Viterbi 長句） | **527 µs** | **974 µs** | `而家好攰` |
| `gamnei`（港式口語複合詞） | — | **424 µs** | `咁你` |
| `houa`（句尾語氣詞） | — | **239 µs** | `好呀` |
| `ngoseungheuisikfaan`（`eui` 長句） | — | **2,771 µs** | `我想去食飯` |

</details>

---

## 快速安裝

前往 **[Releases 頁面](https://github.com/FadeDHK/cantonese-ime-rs/releases/latest)** 下載最新版本（目前為 **`v0.4.2`**）：

<table>
<tr>
<td width="50%" valign="top">

### macOS（Apple Silicon，macOS 13+）
1. 下載並解壓 `JyutIME-macOS.zip`。
2. 將 `JyutIME.app` 移至 `~/Library/Input Methods/`。
3. 登出並重新登入 macOS。
4. 前往 **系統設定 → 鍵盤 → 輸入方式 → `+` → 繁體中文 → JyutIME** 加入。
5. 點擊選單列 **`JY`** 圖示 → **設定…**（`⌘,`）即可自訂偏好與外觀。

</td>
<td width="50%" valign="top">

### Windows 10 / 11（x64）
1. **推薦（一鍵安裝）**：下載並執行 `JyutIME-Setup-0.4.2.exe`，安裝程式會自動註冊 TSF 輸入法、設定系統匣開機啟動並重新載入輸入法服務（免登出即可使用）。
2. **便攜版 / 手動安裝**：亦可下載 `JyutIME-Windows-0.4.2.zip`，解壓後以**系統管理員身分**在 PowerShell 執行 `.\install_windows.ps1`（更新熱部署用 `.\deploy_windows.ps1`，移除用 `.\uninstall_windows.ps1`）。
3. 點擊工作列系統匣 **`JY`** 圖示即可開啟 Windows 11 原生設定視窗。

</td>
</tr>
</table>

---

## 常用操作與快捷鍵

| 操作 / 輸入 | 功能說明 |
| :--- | :--- |
| 短按左／右 `Shift`（`< 350ms`） | 即時切換中文／英文模式（防止長按組合鍵誤觸；未上屏拼音將直接輸出原文） |
| `Tab` / `Shift + Tab` | 向後／向前切換候選詞高亮 |
| `Ctrl + BackSpace` / `Ctrl + Delete` | 組字時遺忘高光候選詞的個人學習紀錄 |
| `=` / `-`、`PageDown` / `PageUp`、滾輪／點擊 `‹ 1/N ›` | 候選詞翻頁（下一頁／上一頁） |
| `1` – `8` / `Space` / 滑鼠點擊 | 選擇對應候選詞 |
| `Enter` / `Shift + Enter` | 組字時按 `Enter` 直接上屏英文原文；中文選字後顯示聯想詞列時，**第一次 `Enter` 先關閉聯想詞 UI，第二次 `Enter` 才送出訊息**（防止聊天室誤送，`Shift + Enter` 直接換行） |
| **分段單獨揀字**（如 `gamnei` → 先揀 `咁`，剩餘 `nei` 自動續打） | 多層音節邊界前綴候選直接顯示於第一頁，可逐字／逐詞微調長句 |
| `google.com`、`v0.2.0`、`user@gmail.com` | 中文模式自動保留網址、版本號或電郵原文（正常粵語如 `mgoi.` 仍輸出 `唔該。`） |
| `rq` / `ddate` / `sj` / `ttime` | 快速輸入今日日期與目前時間 |
| `=100*12%`、`=(25+15)*2^3` | 內建安全計算機（四則、括號、次方、百分比與四捨五入） |
| `/arrow`、`/math`、`/currency` | 符號快捷輸入 |
| **預設英文程式 (`app_options`)** | Terminal、VS Code、Cursor、Xcode、Spotlight、Raycast 等啟動時自動切換英文 |

---

## Google Drive 雲端同步

JyutIME 透過 **Google Drive `appDataFolder`** 執行無鎖背景快照同步，完全不阻塞打字，於 macOS 與 Windows 間無衝突合併：

- **個人詞頻與打字習慣**（`userdb.json`：詞頻與個人 Bigram，最大值合併）
- **自訂詞條**（`custom_words.json`：最後更新時間與刪除標記合併，支援 TSV 匯入匯出）
- **偏好設定**（候選數量、橫直排排列、字體大小、Emoji、聯想詞、香港字形、Shift 切換、TTL 及預設英文程式清單）

### 啟用步驟
1. 開啟 JyutIME **設定 → 雲端同步**。
2. 點擊 **「登入 Google Drive」** 並於瀏覽器完成授權（僅存取隱藏專用空間，不讀取您的其他檔案）。
3. 確認啟用 **「背景自動同步」**，系統即會定時自動合併更新。

---

## 系統架構

```mermaid
flowchart LR
    Core["ime-core (Pure Rust)\n粵拼容錯 · Viterbi · 粵英混打 · 智能排序"]
    Dict["data/jyutime.dat\n(JYUTIME3 mmap 詞庫 22.7 MB)"]
    Cloud["Google Drive appDataFolder\n無鎖快照同步 · 偏好與自訂詞"]

    Dict --> Core
    Core <--> Cloud

    Core --> FFI["ime-ffi (C-ABI)"] --> Mac["macOS JyutIME.app\nSwift InputMethodKit + SwiftUI"]
    Core --> Win["ime-win (Pure Rust)\nWindows 10/11 TSF COM DLL"]
    Core --> WinSettings["ime-win-settings\nWindows 11 Fluent 2 設定"]
    WinTray["ime-win-tray\nWindows 系統匣"] --> WinSettings
    Core --> CLI["ime-cli\n終端機測試與效能基準"]
    Comp["ime-compiler"] --> Dict
```

<details>
<summary><b>開發者：從原始碼建置</b></summary>

```bash
# 1. 執行全部單元測試與端對端測試
cargo test --workspace --release

# 2. CLI 互動測試與延遲檢查
cargo run --release -p ime-cli -- --eval dime --eval mgoi --eval yigaa --eval meeting --eval "=100*12%"

# 3. 建置並安裝 macOS 版本
bash macos/build_macos.sh
bash macos/install_macos.sh

# 4. 重新編譯詞庫（如需更新來源詞庫）
cargo run --release -p ime-compiler -- --rime-dir ~/Library/Rime --out data/jyutime.dat
```

Windows 原生建置與打包安裝檔（PowerShell）：
```powershell
.\windows\build_windows.ps1
# 使用 Inno Setup 6 打包一鍵安裝程式（需先安裝 Inno Setup 6）
ISCC.exe /DMyAppVersion=0.4.2 .\windows\jyutime_setup.iss
```

</details>

---

## 授權與私隱

- 本專案程式碼以 **MIT License** 釋出。
- 個人憑證（`gdrive_token.json`）、詞頻資料庫（`userdb.json`）、本機設定檔（`config.json`）與自訂詞條（`custom_words.json`）皆已列入 `.gitignore`，僅保存於本機及使用者個人授權的同步空間。
