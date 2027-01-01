# 群島安全更新（發行前需設定出版者）
 
## 使用者端行為
 
- 目前原型預設沒有正式更新網址或出版者公鑰；檢查會顯示未設定，不發出網路請求。
- 正式版需要在建置時固定唯一本產品的更新網址及 RSA 公鑰。之後可依管理中心設定自動檢查及背景下載已簽署的更新，也可手動確認後下載。只有在使用者明確同意安裝後才啟動經過驗證的安裝檔；不靜默替換使用者的程式。
- 清單的原始 UTF-8 payload 以 RSA PKCS#1 v1.5 / SHA-256 簽署，固定 schema 1、產品 Archipelago、stable 通道、x64 架構，限制為正式版 x.y.z。執行中 RC 版本可升級至同版本正式版；拒絕降級。
- 每次下載都重新驗證清單簽章，使用簽名所指定的完整 HTTPS URL；僅接受 TLS 1.2/1.3、HTTP 200。不跟隨轉址、不放寬 TLS 憑證驗證、不把身分驗證資訊或 Cookie 傳給更新主機。
- 限制清單為 64 KiB、payload 8 KiB、安裝檔 128 MiB；背景串流到本機個別的暫存檔，不因更新常駐大塊緩衝。確認檔案長度及 SHA-256，才原子重新命名；啟動前再驗證一次，同時持有禁止寫入和刪除的唯讀檔案控制代碼直至建立安裝器程序。失敗立即停止且不得執行。欲安裝時執行經驗證的 Archipelago-Setup-x64.exe --update，由安裝器完成替換及保留資料。
- 此安全清單簽章與 Windows Authenticode / SmartScreen 是不同概念。對公開發行仍建議取得可信賴的 Authenticode 程式碼簽章，並對安裝檔簽章後再產生更新清單。
 
## 上線前由出版者完成
 
1. 選定自己控制的 HTTPS 靜態檔案發布來源及穩定 URL（必須是直接 200，不可依賴 GitHub Releases 等網址的 302 跳轉；可使用自己的直接 CDN/Object Storage HTTPS 網址）。不要使用未驗證的第三方更新服務。
2. 準備 RSA 2048–4096 位元 release-signing key，並以可用的 RSA 簽章憑證存放於 Windows CurrentUser/My；建議選擇不可匯出的私鑰，保管於受控簽章主機或安全裝置。不要把私鑰加入 Git、安裝包、CI 日誌或訊息。這裡沒有生成正式私鑰，也沒有假裝存在正式伺服器。
3. 從既有 RSA 憑證匯出公開信任根（只匯出 RSA 公鑰，不需或匯出私鑰），供正式建置使用：
 
    .\tools\sign-update.ps1 -ExportPublicKey -CertificateThumbprint '<CurrentUser/My 簽章憑證 thumbprint>' -OutputDirectory .\release\key
 
清單簽署腳本不會上傳任何檔案。之後簽署時的 URL 與 version 必須是最終發行版本（正式通道只接受 x.y.z）。
4. 正式建置時將同一個信任根公鑰及正式來源固定進二進位檔。例如：
 
    $env:ARCHIPELAGO_UPDATE_FEED='https://release.example.org/archipelago/stable/manifest.json' # 換成自己的正式來源
    $env:ARCHIPELAGO_UPDATE_RSA_PUBLIC_HEX=(Get-Content -Raw .\release\key\publisher-public.hex).Trim()
    $env:PATH="$pwd\.build\bin;$env:PATH"
    $env:CARGO_HOME="$pwd\.build\cargo"
    $env:RUSTFLAGS='-Clinker=rust-lld.exe -Clinker-flavor=ld.lld'
    & "$pwd\.build\bin\cargo.exe" build --release --locked --offline
 
5. 用發行打包腳本產生最終 Archipelago-Setup-x64.exe。如已準備合法發布用程式碼簽章，先簽署最後的安裝檔。將該最終檔案的 SHA-256 及長度綁定至清單（不能在簽署清單後修改安裝檔）：
 
    .\tools\sign-update.ps1 -InstallerPath .\release\Archipelago-Setup-x64.exe -Version '1.2.3' -ArtifactUrl 'https://release.example.org/archipelago/stable/Archipelago-Setup-x64.exe' -CertificateThumbprint '<CurrentUser/My 簽章憑證 thumbprint>' -OutputDirectory .\release\signed-feed
 
上述網址、版本與路徑皆為示例，不是實際發行來源。腳本拒絕覆寫既有清單；每次正式更新使用新輸出目錄。必須用固定的同一份私鑰簽署。在伺服器先發布對應的不可變安裝檔，再原子更新 manifest.json。**不要把 publisher-public.hex 或其他遠端來源當作動態信任根。** 換鑰需先發布由既有公鑰信任、內含新公鑰的過渡版本，並保護舊私鑰。
 
## 可重現驗證
 
    .\tools\sign-update.ps1 -SelfTest
    cargo test --release --locked --offline updater::
 
測試使用即時生成的暫時 RSA 測試金鑰，不寫入私鑰、不連線、不啟動任何安裝程式。涵蓋正確的簽名、錯誤金鑰、清單被改寫、舊版本、正式版/RC 比對、非 HTTPS 與有歧義 URL、超限大小、檔案 SHA-256 被修改。尚未設定正式來源，就不能聲稱已驗證線上更新或跨版本安裝。上線前仍需實際測試兩個已簽署的發行版：舊版→新版、失敗/斷網/伺服器回傳轉址、拒絕錯誤簽名，以及安裝器保留使用者的開機啟動設定和資料。公開報告需要記錄發行版本和結果，不應替未測過的流程背書。
