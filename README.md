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
| **零連鎖港式粵拼容錯與錯字恢復**<br>內建 55 條無連鎖反應容錯規則（支援 `shui`、`chut`、`heung`、`leung`、`heui`、`keui`、`seui`、`sze`、`yee`、`gok`、`lei`、`o` 等香港習慣，含 `eoi → eui` 長句切分），加上零污染相鄰倒轉／連打容錯（如 `ngoseugn → 我想`、`mgoii → 唔該`）與 `'` 手動分節。 | **44 萬詞條零拷貝 `mmap` 詞庫**<br>採用 `JYUTIME3` 零拷貝 `mmap` 平面格式（22.7 MB），結合首／次字節 O(1) 索引表與增量 Viterbi 快取，涵蓋標準粵拼、香港日常口語、地名縮寫及 2.5 萬常用英文詞彙，零 heap 拷貝。 |
| **99.2% 香港粵語智能排序與聯想**<br>128 題香港粵語基準評測 **Top-1 99.2% / Top-3 100% / MRR 0.995**：涵蓋口語短句、A-not-A 文法（`得唔得`/`係唔係`/`有冇`）、句末語氣詞（`係㗎嘛`/`唔該晒啦`）、2–5 字簡拼（`mgs`/`mhys`/`gmy`）、130+ 港式語境聯想詞、分段選字自動合成新詞及退格誤選自癒學習（30s 內自動降舊升新）。 | **原生粵英夾雜與智能數字標點**<br>內建 ~190 個港式職場／日常中英夾雜詞庫（`checkhaa → check 吓`、`sendbeinei → send 畀你`、`oklaa → OK 啦`、`fixjo → fix 咗`）與 ~170 個正確大小寫縮寫（`OK`、`MTR`、`PayMe`、`WFH`、`FPS`、`WhatsApp`）；支援 `3.14` / `12:30` / `1,000` 智能保持半形、`Shift`／`CapsLock` 瞬切中英文、`Ctrl+.` 全半形標點與 `Ctrl+Shift+F` 繁簡輸出。 |
| **雙平台原生現代化介面**<br>macOS 原生 **Liquid Glass** 橫／直排候選窗（macOS 26/27+ `NSGlassEffectView`、SwiftUI `.glassEffect()`，自動向下相容 macOS 13–25）；Windows 純 Rust TSF、**Windows 11 Fluent 2 (WinUI 3)** Direct2D 圓角候選視窗（**5 套主題 × 2 種密度 × 實色 / Acrylic 半透明玻璃**、漸層底色與高光邊框、`簡`/`半`/`聯想` 狀態徽章、grow-only DIB、TSF 點狀底線、Per-Monitor DPI）、全新 **6 分頁 Windows 11 設定程式**（`Segoe Fluent Icons`、互動式即時預覽 Studio、主題色票卡、學習詞庫 KPI 管理、測試沙盒）、系統匣快捷開關（`jyutime-tray.exe`）、GitHub 更新檢查、繁中 Inno Setup 安裝程式與聯想詞 **Double-Enter** 防誤送機制。 | **無鎖 Google Drive 雲端同步**<br>OAuth 2.0 (PKCE) 一鍵瀏覽器登入，透過專用隱藏空間 `appDataFolder` 執行無鎖快照同步（零阻塞打字），同步詞頻、習慣、外觀／主題／密度偏好及自訂詞條。Windows 系統匣（`jyutime-tray.exe`）支援 `Condvar` 低喚醒背景自動同步與右鍵「立即同步 Google Drive」。 |

---

## 效能實測

於 **Apple Silicon (arm64)**（`JyutIME v0.2.0` 基準）及 **Windows 11 x64**（`JyutIME v0.4.2` / **`v0.5.0`** 實測）上，對 `JYUTIME3` 零拷貝 `mmap` 詞庫與 Rime 進行 13 組粵英混合、網址、版本號及計算機測試詞實測對比：

<div align="center">

| **118.6 µs** | **99.2%** | **12.0 MB** | **0.9 ms** |
| :---: | :---: | :---: | :---: |
| Win11 `v0.5.0` 平均延遲（快 Rime **47.4×**） | 128 題粵語 Top-1（Top-3 **100%**） | `jyutime-tray` 系統匣佔用（4.6 MB Private） | `mmap` 冷啟動＋O(1) 索引 |

</div>

| 指標 | Rime (`librime 1.16.0` + Lua) | 舊版 `JYUTIME2` | **macOS `JYUTIME3` (`v0.2.0`)** | Win11 `v0.4.2` | **Windows 11 `JYUTIME3` (`v0.5.0`)** |
| :--- | :---: | :---: | :---: | :---: | :---: |
| 冷啟動載入時間 | 194.4 ms | 23.4 ms | **0.2 ms** *(warm 0.1 ms)* | 0.2 ms | **0.9 ms** *(含首字節索引)* |
| 熱機平均延遲（13 組） | 5,617 µs (5.62 ms) | 207 µs (0.21 ms) | **201 µs (0.20 ms)** | 411 µs (0.41 ms) | **118.6 µs (0.12 ms)** *(快 47.4× / 比 v0.4.2 快 3.5×)* |
| 活躍／系統匣佔用 | 44.0 MB | 80.8 MB | **42.5 MB** *(減少 47%)* | 19.8 MB WS | **`jyutime-tray` 12.0 MB WS** *(4.6 MB Private, 168 Handles, 0.02s CPU)* |
| 核心引擎 / TSF DLL 體積 | ~155 MB (`Squirrel`) | 29 MB | CLI 峰值 **2.84 MB** | 1.05 MB | `jyutime_tsf.dll` **1.34 MB** *(1,406,464 B，含港式詞庫與 Fluent 2 UI)* |
| 完整安裝體積（含 22.7 MB 詞庫） | ~155 MB (`Squirrel`) | 29 MB | **29 MB** *(`zip` 僅 12 MB)* | ~34.5 MB (`11.7 MB` 安裝檔) | **`JyutIME-Setup-0.5.0.exe` 11.8 MB** *(12,326,081 B)* |

> 說明：`JYUTIME3` 詞庫本身已全數轉為唯讀 `mmap`（`Malloc Large` = `0 B`），核心引擎僅佔 **2.84 MB**；實際使用時 macOS Activity Monitor 顯示之 **42.5 MB** 主要包含 AppKit、SwiftUI 設定視窗、Liquid Glass 合成及字型快取（`Malloc Small` ~30 MB）。

### Windows 11 `v0.5.0` 核心、UI 與系統匣深度優化

| 優化項目 | `v0.4.2` 之前 | **`v0.5.0` 優化後** |
| :--- | :--- | :--- |
| 13 組測試詞平均熱機延遲 | 411 µs | **118.6 µs** *(快 **3.5×**)* |
| `ngoseungheuisikfaan`（19 字母長句） | 2,771 µs | **517 µs** *(快 **5.4×**，全套 15 題 p50/p95 均 < 1 ms)* |
| `rq` / `k`（日期／單字母 O(1)） | 612 µs / 225 µs | **11 µs** *(**55.6×**)* / **9 µs** *(**25.0×**)* |
| 128 題香港廣東話智能度評測 | Top-1 `62.5%` / MRR `0.655` | **Top-1 `99.2%` / Top-3 `100.0%` / MRR `0.995`** |
| 候選窗 `DibSurface` 配置 | 每次寬度變化重建 `CreateDIBSection` | **Grow-only 預留容量** + 快取數字／箭咀／徽章 `IDWriteTextLayout` |
| 系統匣 `jyutime-tray.exe` 待機 | 每秒 poll（3,600 次/小時）、19.8 MB WS | **`Condvar`（少 30×–60× 喚醒）、12.0 MB WS / 4.6 MB Private / 168 Handles** |
| 設定頁列表與釋出編譯 | 每 frame 過濾排序、`lto = "thin"` | **零每 frame 重算快取**、`lto = "fat"` + `strip = "symbols"`（`settings` -4.7%、`tray` -6.1%） |

<details>
<summary><b>查看逐項出詞延遲明細（macOS `v0.2.0` vs Win11 `v0.4.2` vs Win11 `v0.5.0`，熱機實測 p50）</b></summary>

| 輸入 | macOS `v0.2.0` | Win11 `v0.4.2` | **Win11 `v0.5.0`** | 輸出結果 |
| :--- | :---: | :---: | :---: | :--- |
| `=100*12%`（計算機） | 8 µs | 21 µs | **14 µs** | `12` |
| `v0.5.0`（版本號） | 9 µs | 76 µs | **10 µs** | `v0.5.0` |
| `rq`（日期） | 49 µs | 612 µs | **11 µs** | 多格式即時日期 |
| `k`（O(1) 單字母索引） | 65 µs | 225 µs | **9 µs** | `佢` / `嘅` / `企` |
| `hh`（兩字母縮寫） | 82 µs | 238 µs | **18 µs** | `學校` / `哈哈` / `紅磡` |
| `sj`（時間） | 104 µs | 303 µs | **20 µs** | 即時時間 |
| `mgoi`（粵拼） | 180 µs | 334 µs | **46 µs** | `唔該` |
| `dime`（香港口語優先） | 237 µs | 315 µs | **42 µs** | `啲咩` |
| `google.com`（網址） | 261 µs | 441 µs | **119 µs** | `google.com` |
| `yigaa`（粵拼） | 340 µs | 673 µs | **266 µs** | `而家` |
| `mhouyisingo`（長句） | 341 µs | 460 µs | **277 µs** | `唔好意思我` |
| `meeting`（英文） | 406 µs | 669 µs | **249 µs** | `meeting` |
| `yigaahougui`（11 字母 Viterbi 長句） | 527 µs | 974 µs | **461 µs** | `而家好攰` |
| `gamnei`（港式口語複合詞） | — | 424 µs | **138 µs** | `咁你` |
| `houa`（句尾語氣詞） | — | 239 µs | **70 µs** | `好呀` |
| `ngoseungheuisikfaan`（`eui` 長句） | — | 2,771 µs | **517 µs** | `我想去食飯` |
| `checkhaa`（港式粵英夾雜） | — | — | **149 µs** | `check 吓` |
| `oklaa`（英文＋語氣詞） | — | — | **139 µs** | `OK 啦` |
| `mgs`（常用簡拼） | — | — | **27 µs** | `唔該晒` |
| `ngoseugn`（相鄰倒轉容錯） | — | — | **180 µs** | `我想` |

</details>

---

## 快速安裝

前往 **[Releases 頁面](https://github.com/FadeDHK/cantonese-ime-rs/releases/latest)** 下載最新版本（目前為 **`v0.5.0`**）：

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
1. **推薦（一鍵安裝）**：下載並執行 `JyutIME-Setup-0.5.0.exe`，安裝程式會自動註冊 TSF 輸入法、設定系統匣開機啟動並重新載入輸入法服務（免登出即可使用）。
2. **便攜版 / 手動安裝**：亦可下載 `JyutIME-Windows-0.5.0.zip`，解壓後以**系統管理員身分**在 PowerShell 執行 `.\install_windows.ps1`（更新熱部署用 `.\deploy_windows.ps1`，移除用 `.\uninstall_windows.ps1`）。
3. 點擊工作列系統匣 **`JY`** 圖示即可開啟 Windows 11 原生設定視窗。

</td>
</tr>
</table>

---

## 常用操作與快捷鍵

| 操作 / 輸入 | 功能說明 |
| :--- | :--- |
| 短按左／右 `Shift` 或 `CapsLock`（`< 350ms`） | 即時切換中文／英文模式（`CapsLock` 需於設定開啟，切換時自動還原燈號） |
| `Ctrl + .` / `Ctrl + Shift + F` | 即時切換 **全形／半形標點**、**繁體／簡體中文輸出**（顯示浮動徽章提示） |
| `'`（手動音節分節） | 手動切分曖昧粵拼（如 `gam'a`、`ng'oi`） |
| `Tab` / `Shift + Tab` | 向後／向前切換候選詞高亮 |
| `Ctrl + BackSpace` / `Ctrl + Delete` | 組字時遺忘高光候選詞的個人學習紀錄 |
| `=` / `-`、`PageDown` / `PageUp`、滾輪／點擊 `‹ 1/N ›` | 候選詞翻頁（下一頁／上一頁） |
| `1` – `8` / `Space` / 滑鼠點擊 | 選擇對應候選詞 |
| `Enter` / `Shift + Enter` | 組字時按 `Enter` 直接上屏英文原文；中文選字後顯示聯想詞列時，**第一次 `Enter` 先關閉聯想詞 UI，第二次 `Enter` 才送出訊息**（防止聊天室誤送，`Shift + Enter` 直接換行） |
| **分段單獨揀字與自動合成新詞** | 多層音節邊界前綴候選顯示於第一頁，連續分段選字後自動學習合成詞至 `UserDb` |
| `3.14`、`12:30`、`1,000`、`google.com`、`v0.5.0` | 中文模式自動保持數字標點半形與網址／版本號／電郵原文 |
| `rq` / `/rq`、`sj` / `/sj`、`xq` / `/xq`、`/fh` | 快速輸入日期、時間、星期及港式常用符號（`✓ ✗ → ← • ★ ℃ HK$ — …`） |
| `=100*12%`、`=-5+10`、`=2(3+4)` | 內建強化計算機（支援負號、隱式乘法、千分位次候選） |
| **預設英文程式 (`app_options`)** | Terminal、VS Code、Cursor、Git Bash、IntelliJ、Neovim、RDP 等啟動時自動切換英文 |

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
ISCC.exe /DMyAppVersion=0.5.0 .\windows\jyutime_setup.iss
```

</details>

---

## 授權與私隱

- 本專案程式碼以 **MIT License** 釋出。
- 個人憑證（`gdrive_token.json`）、詞頻資料庫（`userdb.json`）、本機設定檔（`config.json`）與自訂詞條（`custom_words.json`）皆已列入 `.gitignore`，僅保存於本機及使用者個人授權的同步空間。
