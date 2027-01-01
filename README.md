# 群島 Archipelago

群島是一套用 Rust 開發的 Windows 原生桌面掛件。我一開始只想瞄一眼桌面，就知道台灣今天幾號、天氣怎樣。後來慢慢加上其他掛件，讓大家可以照自己的習慣挑幾個留在桌面。

**[產品介紹與下載](https://lleettoo.github.io/archipelago/)**

## 桌面上可以放什麼

- 時鐘與台灣月曆、天氣預報、台灣空氣品質地圖
- CPU／RAM、網路上下載速度、音樂播放控制
- Muse 和 Dot 形象掛件，可匯入自己的頭像並設定捷徑

掛件可以個別顯示、調整大小、移動和鎖定。輕量是群島的設計重點。

## 下載 v0.2.0 候選版

適用 Windows 10／11 x64，完整實機相容性仍在驗收。

- [Windows 安裝版](https://github.com/lleettoo/archipelago/releases/download/v0.2.0/Archipelago-Setup-x64.exe)
- [Windows 便攜版](https://lleettoo.github.io/archipelago/Archipelago-portable-x64.zip)（解壓完整資料夾後執行 `Dao.exe`）
- [在 GitHub 瀏覽原始碼](https://github.com/lleettoo/archipelago/tree/main/src)
- [原始碼封包](https://lleettoo.github.io/archipelago/Archipelago-source.zip)（程式碼採 MIT 授權，第三方素材與資料依各自授權）

候選版尚未完成 Windows 程式碼簽章，SmartScreen 可能提示未知發布者。

## 把自己的 Muse 放上桌面

1. 到 [Muse](https://muse.ai/) 取得透明背景的 `avatar.webp`，或準備自己的 PNG、JPG 或 WebP 圖片。[宣傳頁教學](https://lleettoo.github.io/archipelago/#muse-guide)有可以直接複製的提示詞。
2. 開啟 Windows 版群島。如果桌面上沒有 Muse，從工作列通知區開啟「掛件管理中心」，開啟 Muse。
3. 右鍵點桌面上的 Muse →「匯入自己的形象圖片…」，選取圖片。

目前公開版的右鍵選單可匯入靜態圖片。WebM 動畫檔可以先保存，暫時無法從這個選單直接匯入。

## 試用回饋

哪個掛件好用、哪裡卡卡的，都歡迎到 [GitHub Issues](https://github.com/lleettoo/archipelago/issues) 留言。回報問題時，可以附上 Windows 版本、群島版本和重現步驟。
