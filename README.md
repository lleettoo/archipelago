# 群島 Archipelago

群島是一套用 Rust 開發的 Windows 原生桌面掛件。我一開始只想瞄一眼桌面，就知道台灣今天幾號、天氣怎樣。後來慢慢加上其他掛件，讓大家可以照自己的習慣挑幾個留在桌面。

**[產品介紹與下載](https://lleettoo.github.io/archipelago/)**

## 桌面上可以放什麼

- 時鐘與台灣月曆、天氣預報、台灣空氣品質地圖
- CPU／RAM、網路上下載速度、音樂播放控制
- Muse 和 Dot 形象掛件，可匯入自己的頭像並設定捷徑

掛件可以個別顯示、調整大小、移動和鎖定。輕量是群島的設計重點。

## 下載 v0.2.1 候選版

適用 Windows 10／11 x64，完整實機相容性仍在驗收。

- [Windows 安裝版](https://github.com/lleettoo/archipelago/releases/download/v0.2.1/Archipelago-Setup-x64.exe)
- [Windows 便攜版](https://github.com/lleettoo/archipelago/releases/download/v0.2.1/Archipelago-portable-x64.zip)（解壓完整資料夾後執行 `Dao.exe`）
- [在 GitHub 瀏覽原始碼](https://github.com/lleettoo/archipelago/tree/main/src)
- [原始碼封包](https://github.com/lleettoo/archipelago/releases/download/v0.2.1/Archipelago-source.zip)（程式碼採 MIT 授權，第三方素材與資料依各自授權）

候選版尚未完成 Windows 程式碼簽章，SmartScreen 可能提示未知發布者。

## 把自己的 Muse 放上桌面

1. 到 [Muse](https://muse.ai/) 取得透明背景的 `avatar.webp`，或準備自己的 PNG、JPG 或 WebP 圖片。[宣傳頁教學](https://lleettoo.github.io/archipelago/#muse-guide)有可以直接複製的提示詞。
2. 開啟 Windows 版群島。如果桌面上沒有 Muse，從工作列通知區開啟「掛件管理中心」，開啟 Muse。
在 v0.2.1 發行候選版，把 avatar.webp 和手上有的 idle.webm、working.webm、waking.webm 放在同一個資料夾。右鍵點 Muse →「匯入 Muse 圖片與動畫…」，按住 Ctrl 多選並開啟。沒有的動畫不用選。用右鍵選單切換已匯入的狀態。

匯入 WebM 需要支援 libvpx 的 [FFmpeg](https://ffmpeg.org/download.html)。安裝後把 ffmpeg.exe 所在的資料夾加入 PATH，並重開群島。每個動畫會匯入前 5 秒。只換 PNG、JPG 等靜態形象時，使用「匯入自己的形象圖片…」。

## 試用回饋

哪個掛件好用、哪裡卡卡的，都歡迎到 [GitHub Issues](https://github.com/lleettoo/archipelago/issues) 留言。回報問題時，可以附上 Windows 版本、群島版本和重現步驟。
