# 群島 Windows 發行候選版 · 安裝及封包

## 產出（Windows x64）

在專案根目錄執行已測試的 Release 建置，接著：

```powershell
$env:PATH="$pwd\.build\bin;$env:PATH"
$env:CARGO_HOME="$pwd\.build\cargo"
$env:RUSTFLAGS="-Clinker=rust-lld.exe -Clinker-flavor=ld.lld"
& "$pwd\.build\bin\cargo.exe" build --release --locked --offline
& "$pwd\tools\release-package.ps1"
```

封包工具預設讀取 Cargo.toml 的三段數字版本和 target/release/dao.exe。
可指定 `-Version 0.1.1 -Executable .\target\release\dao.exe`。
使用 Windows 10/11 既有的 x64 .NET Framework 4.x C# 編譯器（無額外下載）。
輸出於 .build/release/<版本>：

- Archipelago-Setup-x64.exe：雙擊開啟具原生對話視窗的自包含安裝器（asInvoker），不用解壓額外檔。
- Archipelago-portable-x64.zip：不安裝，解壓到任意資料夾後雙擊 Dao.exe。
- SHA256SUMS.txt：最終原始檔案的 SHA-256。
- payload.sha256：封包內每個路徑的 SHA-256。
- release-artifacts.json：檔案大小、雜湊、簽章狀態、測試結果、發行檔案清單；**不是已簽署的自動更新清單**。

安裝器驗證每個 ZIP entry、檔案雜湊、精確路徑，不接受越界路徑、重複或不在清單的檔案。
封包建置也重新開啟 ZIP 比對所有 entry 的 SHA-256，並執行安裝器 `--self-test`，以唯一暫存資料夾模擬解壓、目錄移交、升級回復、移除註冊失敗後的目錄回復及清理；不實際寫入登錄、個人資料或安裝位置。
發行包只包含明確列出的程式、產品圖示、兩款字型和法律／資料來源說明。絕不包含前期私人 Muse 素材、Dot 頭像、Dot 對話連結、快取及本機設定。

## 安裝、更新、移除

安裝位置：`%LOCALAPPDATA%\Programs\Archipelago`；主程式保留內部名稱 Dao.exe，現有群島使用者資料位置仍為 `%LOCALAPPDATA%\DaoPrototype`。
只有 HKCU 寫入，不寫入 HKLM、Program Files 或其他使用者位置。
第一次安裝的開機啟動預設關閉，使用者可自行選取（目前使用者的 Run 登錄項目 Archipelago）。
安裝器建立開始功能表捷徑及 Windows「已安裝的應用程式」登錄。
再次執行安裝器會更新已安裝版本：同一使用者的安裝、更新、移除互斥；驗證既有安裝識別標記及同名登錄／捷徑歸屬、暫存並驗證新檔、使用者按下更新才通知既有已安裝 Dao.exe 正常關閉、以同一磁碟的目錄重新命名交換，失敗嘗試回復舊版和原始登錄型別／捷徑，保留現有個人設定。
`Archipelago-Setup-x64.exe --update` 為經驗證的更新程式入口，保留目前開機啟動選擇；若舊版正在運行，安裝後重開。
安裝完成後在 Windows 設定 → 應用程式 → 已安裝的應用程式 → 群島 → 移除。
移除器先將已標記的安裝目錄重新命名到專屬暫存位置，移除本版本擁有的開始功能表捷徑、自動啟動與移除登錄，註冊清理失敗則嘗試回復原始目錄及登錄。註冊清理完成後才刪除暫存安裝目錄；若檔案因鎖定等原因不能清除，會明確提示殘留路徑而非宣稱乾淨移除。預設保留個人設定和快取。
若另選「也刪除個人設定與快取」，需再次確認，僅清理 `%LOCALAPPDATA%\DaoPrototype`；不刪除使用者原始圖片等其他檔案。刪除全部設定會影響共用這個資料目錄的可攜式群島。
可攜版與安裝版不要同時開啟。首次安裝前先在舊可攜版關閉自啟動並結束它；安裝器不會刪除另一版本擁有的自啟動項目。

## 尚待發行驗收（不得把候選版宣稱正式產品）

本地隔離的安裝器自測通過。目前機器上的正式登錄和安裝版沒有被改動，仍需乾淨 Windows 10/11 x64、一般使用者帳戶或 VM 實測：
1. 初次雙擊安裝，全程無 UAC 提權；確認八島、開始功能表、雲端資料載入及引導。
2. 開機啟動預設關閉、手動打開／關閉並登出登入驗證。
3. 安裝版本更新、正常停下舊版、設定保留、升級失敗時回復；可攜版不被關閉。
4. 保留個人設定移除與另勾選清除個人設定的兩個流程；查核無殘留登錄、安裝檔、捷徑及暫存移除器。
5. 不同語言及 125%–200% DPI 的安裝器 UI、Microsoft Defender SmartScreen 與簽章驗證。

### 公開發行需要簽章及授權

目前程式及安裝器未簽章，可能出現 Windows SmartScreen 警告。請勿宣稱已通過 Microsoft 商店認證或所有使用者電腦無警告。
正式產品應先使用受信任的程式碼簽章簽署 Dao.exe，再打包並簽署最終 Setup.exe；簽章後重新計算 SHA256SUMS.txt／release-artifacts.json，更新服務應以最終簽署的封包雜湊及受信任的發布者簽章生成更新清單。尚未提供發布來源或發布者金鑰，不應使用猜測的遠端網址或無簽章更新。
確認專案自身的授權以及第三方通知完整性、資料來源允許的使用方式（包括 Open-Meteo 商用條款、環境部 API 配額），再向外公開；農曆轉換已獨立使用 .NET TaiwanLunisolarCalendar，不發行 HKO 原始資料；私人形象素材不在可公開包內。
