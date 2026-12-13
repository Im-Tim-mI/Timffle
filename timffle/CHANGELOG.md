# CHANGELOG

版本號 `0.8.0.N`：前三段是基底 Ruffle 的版本（0.8.0），最後一段 `N` 是流水號（沿用前身專案的編號）。擴充功能與小幫手分開記版本：小幫手目前是 **1.4.1（protocol 2）**，只有在下面明確寫「小幫手有更新」時才需要重跑安裝程式。日期為 UTC。0.8.0.26295 以前是前身專案的紀錄。

## 未發布（底層優化迴圈 opt-2026-12）

小幫手仍是 **1.4.1**。

- **網頁播放器：移除的播放器不再被 `document` 留住**：`Stage.mouseLock` 用的 `pointerlockchange` 監聽器原本在播放器建立時直接掛在 `document` 上，從頁面移除播放器後仍留著整個播放器物件；現在跟其他 `document`／`window` 監聽器一樣走同一個 `AbortController`，元素離開頁面就移除、回到頁面再掛回。量測（jsdom + 強制 GC，建 20 個播放器再移除）：修正前 20 個仍在記憶體中，修正後 1 個（以 `WeakRef` 計）。新單元測試 `inner-player-lifecycle`「include pointerlockchange and drop it on disconnect」。
- **網頁播放器：`Mouse.hide()` 之後動畫游標不再又跑出來**：`Mouse.registerCursor()` 註冊的多格游標是用 `setInterval` 輪流寫畫布的 `cursor` 樣式；原本 `Mouse.hide()` 把它設成 `none` 之後，下一格就又被計時器改回圖片游標，而且分頁藏到背景時計時器照跑。現在只有游標顯示中且分頁在前景才跑這個計時器：`Mouse.hide()`／分頁進背景時停掉，`Mouse.show()`／回到前景時重新開始；`Mouse.cursor` 的名稱狀態不變（`web/src/ui.rs`、`web/src/lib.rs`）。游標隱藏或分頁在背景期間的計時器回呼：每秒 `frameRate` 次 → 0。新的真 Flash 比對黃金 `c2cursor_hide`（隱藏／顯示／重註冊／解除註冊時 `Mouse.cursor` 的值，真 Flash 跑兩次一致）。
- **比對工具 `timffle/difftest`：已知差異清單與略過**：新增 `known.txt`，列出 Timffle 刻意或因環境而與 Flash 32 黃金不同的測試（`Worker.isSupported` 設計為 false、flash.globalization 的 22 個語系、主機字型相關的字型列舉與 CJK 斷行、`readGraphicsData` 的捨入、桌面版經 HTTP 載入時 Loader 事件晚三格）。`compare.py` 把這些回報為 KNOWN（附理由，不算失敗；若開始通過會提示移除），沒有 SWF 的測試回報 SKIP，`run_all.sh` 對沒有 SWF 的測試直接略過，不再空等 110 秒；結尾多一行 PASS／FAIL／KNOWN／SKIP 統計，只有 FAIL 才讓結束碼為 1。黃金檔本身不動。
- **比對工具 `timffle/difftest`：基準補齊**：`r1`–`r9`（LocalConnection、串流、AMF、取消載入）與 `t0`–`t3`（socket、URLStream、LocalConnection）黃金在桌面測試執行檔上跑過一輪（14 個通過）。`known.txt` 多記兩個真實差異，待修：`d19render3d` 的「`cacheAsBitmap` 的 3D 容器裡放 3D 子物件」畫出的位圖位置與大小不對（命中測試與 `getBounds` 正確；vulkan 與 gl 兩個軟體後端結果相同，是核心的投影問題）；`t2localconn` 計時器裡 `send()` 到沒有接收端的名稱時，`error` 狀態事件比 Flash 晚一格、排在其他 `status` 事件之後。整輪基準：34 通過、12 已知差異、2 略過、0 失敗。
- **本機代理（`timffle/relay`）：目的地位址規則與小幫手對齊**：代理原本漏擋 `192.88.99.0/24`（已停用的 6to4 中繼）與 `3fff::/20`（文件用位址），且只擋 `2001::/32` 而小幫手擋整個 IETF 分配區 `2001::/23`；三處補齊，與 `helper/policy.go` 完全相同。新增 Go 測試 `policy_relay_test.go` 直接讀 `relay.mjs` 的三行清單與小幫手的常數比對，日後任何一邊改動而另一邊沒改就會失敗；`relay.test.mjs` 多驗這些邊界位址（擋下的與緊鄰的放行位址）。純連線規則，無 Flash 可觀察行為。
- **網頁播放器：`framerendered` 事件只在有人聽時才發，而且在核心解鎖之後才發**：原本核心每畫一格就在核心鎖裡呼叫頁面、建立並派送一個 `CustomEvent`，不管頁面有沒有監聽器（每個播放器每秒 `frameRate` 次）；而且監聽器若在事件裡呼叫 `renderFrame()`／`injectInput()` 會撞到還沒放開的核心鎖，每格記一次「Unable to lock Ruffle core」錯誤、呼叫無效。現在播放器元素在第一次 `addEventListener("framerendered", …)` 時才叫核心開啟回報（`set_frame_events`，重新載入後沿用），核心在 `tick`／`render_frame` 鎖裡只記下尺寸，放開鎖、更新完實例狀態後才派送事件，所以監聽器可以直接呼叫播放器的方法（`web/src/lib.rs`、`inner.tsx`、`ruffle-player-element.tsx`、`v1.ts` 說明）。量測（無頭 Chrome 載入擴充功能、12 fps 的探針 SWF，各 3 秒）：沒有監聽器時建立的事件 36 → 0；監聽器內呼叫 `renderFrame()` 與 `injectInput()`：鎖錯誤 72 → 0、`injectInput` 成功 0/36 → 37/37，事件數不變（36→37）。新單元測試 `inner-player-lifecycle`「framerendered events」。純頁面介面行為，影片本身無變化。
- **核心：`cacheAsBitmap` 的 3D 容器裡放 3D 子物件，畫在正確的位置**：快取位圖是物件自己平面的平面圖，裡面的 3D 子物件本該連同整條鏈一次投影，畫成圖再投影等於投影兩次，所以位圖畫出來的位置與大小都不對（`d19render3d`：畫在 (185,110)-(225,184)，Flash 畫在 (189,105)-(286,199)；命中測試與 `getBounds` 本來就對）。現在有 3D 子物件（自己是 3D 不算）而且沒有濾鏡的 `cacheAsBitmap` 物件直接畫，跟 Flash 一樣；有濾鏡的仍走位圖快取（`core/src/display_object.rs`：`render_base`、新的 `has_3d_below`）。真 Flash 比對：`d19render3d` 黃金通過（從 `known.txt` 移除）；同一場景的 Wine Flash 與 Timffle 截圖，紅色方塊範圍 Flash (189,105)-(285,198)、Timffle (189,105)-(284,197)。
- **核心：`LocalConnection.send()` 的結果照送出順序到達**：計時器等「兩格之間」送出的訊息，若當時沒有接收端，會多等一格看有沒有人連上（0.8.0 後期為 AVM2 `Loader` 載入並在第一格 `connect()` 的 AVM1 內容而加）；原本這封等待的訊息被排到隊伍最後，之後送出的訊息全部超車，所以它的 `error` 狀態事件排在其他所有 `status` 事件之後。現在送出隊伍嚴格先到先送，跟 Flash 一次一封一樣：有一封要等，後面的跟著等，`error` 就排在它前後兩封的 `status` 之間（`core/src/local_connection.rs`：`deliver` 回傳要等的訊息、`update_connections` 把剩下的留到下一格）。真 Flash 比對：`t2localconn` 黃金通過（從 `known.txt` 移除）；回歸測試 `localconnection*` 9 個、`mixed_avm/avm2_loads_avm1*` 7 個仍通過。

## 0.8.0.26373 — 2026-12-01（網頁播放器：隨時畫一格的通用介面；併入 26370–26372）

小幫手仍是 **1.4.1**。

- **`renderFrame()`**：播放器元素的新方法，叫核心現在就把最新的一格畫到畫布上，背景分頁也畫（背景分頁的播放器照常跑影片但不畫圖，見 0.8.0.26341 的背景模式）。頁面上要抓畫面或編碼的功能（錄影、投放）在背景時可以自己要一格、畫完立刻取畫布；有畫就發 `framerendered`。回傳有沒有畫（自上次以後沒有新畫面就是 `false`，核心的 `needs_render` 與背景模式累積的待畫旗標都算）。不改影片的時間軸或邏輯。
- **實作**：`web/src/lib.rs`（`render_frame`：`core.render()` 加 `on_frame_rendered`，並清掉背景模式的 `render_pending`）、`web/packages/core` 的 `inner.tsx`／`ruffle-player-element.tsx`／`impl_v1.ts`／`v1.ts`。

## 0.8.0.26372 — 2026-11-30（網頁播放器的三個通用介面：畫面繪製事件、注入輸入、聲音輸出節點）

小幫手仍是 **1.4.1**。

- **給頁面上其他功能用的播放器介面**（虛擬手把、錄影、外接控制器這類在播放器外面做的東西都用得到），全部在 `web/` 的播放器元素上，不改核心邏輯：
  - `framerendered` 事件：核心每把新的一格畫到畫布上就在播放器元素發一次，`detail` 是畫布的裝置像素尺寸。只在真的有新畫面時發（背景分頁不發）。
  - `injectInput(message)`：把頁面送來的輸入當成鍵盤滑鼠事件餵給影片。`message.ev` 是事件陣列：`key`（`KeyboardEvent.code`，`key` 選填，沒給就由 `code` 推出字元，所以 `charCode` 正確）、`text`（整段文字，輸入法用）、`at`（畫布比例座標，游標移到那裡）、`button`（左／中／右鍵，在最後一次 `at` 的位置）、`wheel`（行數）。不認得的事件忽略；回傳是否有事件被套用。按鍵走和真實鍵盤相同的路徑（含文字控制碼與文字輸入）。
  - `audioNode`：Web Audio 的輸出節點，播放器所有聲音都經過它再到喇叭；頁面可以把它再接到錄音或編碼器，不需要麥克風權限。沒有 Web Audio 時是 `null`。
- **建置：額外頁面**。`web/packages/extension/build.ts` 接受 `EXTENSION_EXTRA_DIR`（放著 `extra.json` 的資料夾）：裡面的進入點一起打包、靜態檔放到 `dist/`、manifest 片段合併；打包腳本的資產白名單多接受 `dist/*.html`、`dist/*.css`。沒設定時建出來的擴充功能就沒有那些頁面（`timffle/docs/BUILD.md`）。
- **小幫手與彈出視窗的通用掛鉤**：小幫手的 `hello` 回覆可帶 `caps`，帶能力的建置把以能力為名的指令交給 `extra.go`（本 repo 只有空實作 `extra_stub.go`，一般建置照舊回 `invalid`；protocol 仍是 2，不必重裝）；彈出視窗讀 `dist/extra-pages.json`（有才顯示）為額外頁面各加一顆按鈕，在獨立視窗開啟；打包白名單接受 `dist/*.json`。
- **建置：附加工作階段中樞**（`web/packages/extension/src/extra-sessions.ts`）：擴充功能自己的頁面可以為一個分頁開一段工作階段，背景服務把「擴充功能頁面 ⇄ 小幫手」與「分頁網頁 ⇄ 小幫手」的訊息原樣轉送（網頁訊息裡的二進位資料轉成 base64 給小幫手；小幫手標 `to: "page"` 的訊息送到網頁），並依要求把 `dist/` 裡的一支腳本注入網頁。中樞本身不解讀訊息，只有擴充功能自己的頂層頁面能開啟。
- **實作**：`web/src/lib.rs`（`on_frame_rendered` 回呼、`inject_input`、`audio_output_node`）、`web/src/audio.rs`（所有緩衝經過一個 `GainNode` 再到 destination）、`web/packages/core` 的 `inner.tsx`／`ruffle-player-element.tsx`／`impl_v1.ts`／`v1.ts`。
- **驗證**：無頭 Chrome 載入擴充功能與探針 SWF：`framerendered` 每格一次（12 fps 的影片 2 秒 24 次，尺寸 400×300）；`at(0.25, 0.5)` 在 SWF 裡是 (100, 150)；左鍵按放、方向鍵（keyCode 37）、沒給 `key` 的 `KeyA`（charCode 97）、滾輪（Flash `delta` −3）、`text` 輸入到文字欄位（含中文）、Backspace 都正確；`audioNode` 是 `GainNode` 且 context 在 running。擴充功能單元測試與型別檢查在建置中通過。

## 0.8.0.26371 — 2026-11-29（`scale9Grid` 讀值與設值照真 Flash；`unloadAndStop` 的 `Video`／`TextLine` 與重複 Stage 監聽器實測）

小幫手仍是 **1.4.1**。

- **tim：繼續處理 26364 之後審閱剩下的項目**。三項都先用真 Flash Player 32（Wine 下的除錯版）量規則，再照量到的改。
- **`scale9Grid` 讀值**：Flash 把 x、y、寬、高各自往 0 截斷成整數像素（`10.5 → 10`、`-20.5 → -20`、寬 `25.6 → 25`）。Timffle 原本設值時就先把座標四捨五入成整數像素，所以 `(10.3, 10.5, 20.7, 30.49)` 讀回 `w=21, h=31`，Flash 是 `w=20, h=30`；從時間軸來的格子則回傳原值（`13.25`、`-0.75`）。現在設值保留 twips 精度，讀值照 Flash 截斷。
- **`scale9Grid` 設值的檢查**：Flash 要求格子**嚴格**落在內容範圍裡、寬高大於 0；內容範圍是物件自己的填色範圍，加上每個直接子物件自己的填色範圍（用子物件自己的座標，位置、縮放、旋轉都不算，孫物件不算，線條粗細不算）。Timffle 原本允許碰到邊、允許 0 寬，範圍也照一般的 `getBounds` 算。被拒時 Flash 丟 #2004 但仍**存下**那個矩形（讀值回報它），物件從此不切 9 宮格；Timffle 現在一樣（新旗標 `SCALING_GRID_REJECTED`，繪製改用 `applied_scaling_grid`）。細節見 `timffle/docs/FLASH-NOTES.md` 第 12 節。
- **`unloadAndStop` 的物件類型**：被卸載 SWF 的程式建立的 `Video`，Flash 會拆掉它的逐格監聽器（Timffle 原本以為會保留），`TextLine` 則保留（Timffle 本來就保留，現在明列）。父、子 SWF 把同一個函式掛到 Stage 時，以第一次註冊的 SWF 為準，Timffle 原本就是這樣，現在有測試。
- **測試**：`avm2/scale9grid_members` 改寫成 119 行的實測（原本的期望值不是 Flash 產生的：拿原測試在真 Flash 跑，第 11 行起就不同，第 12 行丟出未捕捉的錯誤）；新增 `avm2/timffle_unload_and_stop_kinds`（父 SWF 用 `Loader.load` 把子 SWF 載進同一個 ApplicationDomain）。兩個測試的期望值都是真 Flash 的輸出。
- **驗證**：完整回歸測試 4,697 個中 4,695 個通過；另 2 個（`edittext_caret_empty`、`edittext_caret_multiline`，游標閃爍的圖片測試）只在整套高負載時失敗，單獨重跑 3 次都通過，與本次改動無關。
- **仍是推論**：`MorphShape` 與靜態文字只會以時間軸符號出現，`unloadAndStop` 是否保留它們的監聽器沒量，比照 `Shape`。

## 0.8.0.26370 — 2026-11-29（字寬表：Windows 回退字型的三條規則，實測 survey11）

小幫手仍是 **1.4.1**。這一版沒有單獨發佈，程式碼隨 0.8.0.26373 一起出去。

- **沒有 font link 的拉丁字型（Arial、Arial Black、Verdana、Times New Roman、Courier New、Georgia）**：Flash 把 DFKai-SB（標楷體）也沒有的漢字畫成該字型自己的缺字方框（glyph 0），寬度照該字型每個字級實測（survey11a4／a5，正體與斜體 6–255 px，0 例外）。DFKai-SB 本身缺的漢字每個字級共用一個實測寬度，非 Big5 的統一漢字在奇數字級維持 1 em（和細明體同一條規則）。
- **沒有泰文的字型遇到泰文**：取 Leelawadee UI 的字寬；零寬度的回退組合符號在粗體仍是零。
- **細明體（MingLiU）非 Big5 的統一漢字**：奇數字級維持 1 em，不再四捨五入到偶數。
- **實作**：`core/src/font/windows_metrics.rs`，新資料檔 `windows_notdef_widths.bin`（6 KB）、`windows_kaiu_ideographs.bin`（3.5 KB）、`windows_big5_ideographs.bin`（2.6 KB）。回歸：survey12／12b／9a／9b／8 逐字比對無差異。

## 0.8.0.26369 — 2026-11-28（字寬表：2,789 個少見符號實測、255 px 以上奇偶規則、微軟正黑體粗體規則；表縮小到 2.9 MB）

小幫手仍是 **1.4.1**。

- **第九份 Windows Flash 普查併表**：RANGES 裡前八份都沒量過的 2,789 個碼位（字母式符號、數字形式、技術符號、圈號、方塊元素、雜項符號、IPA、拉丁擴充 B……）× 47 個字型 × 四種樣式 × 51 個字級（89 萬行、2,674 萬字）以實測值寫入字寬表，其他字級由實測擬合。產表時 15 份普查逐字核對全部 0 筆不符。
- **字寬表第 6 版**：差異改成「每字一欄」的殘差編碼，同樣的寬度 zlib 從 15.5 MB 縮到 **2.9 MB**，讀表結果不變。
- **255 px 以上的奇偶規則**（第十二份普查）：NSimSun、SimHei、KaiTi、FangSong、MingLiU、DFKai-SB、MS Gothic、MS Mincho、GulimChe、DotumChe、BatangChe 的漢字與假名在奇數字級加 1 px（257 px → 258），與 255 px 以下相同；19 個 259～1999 px 字級 4,940 筆驗證全對。
- **微軟正黑體粗體**（第十三份普查）：粗體與粗斜體裡不在 Big5、在 GBK 的漢字每個字級都比 1 em 寬 1 px，現在照做（`core/src/font/windows_jhenghei_bold_plus.bin`，3.5 KB）；8,853 字 × 10 字級驗證，統一漢字與擴充 A 0 筆不符。
- **漢字均一寬度驗證**（第十一份普查，進行中）：SimSun、NSimSun、SimHei、微軟雅黑（含 UI）、楷體、仿宋、微軟正黑體各隨機 300 個漢字與 300 個諺文 × 四種樣式 × 6～255 px，字型自己有的統一漢字、擴充 A 與諺文全部吻合。
- **驗證**（Linux 上的 Timffle 對 Windows Flash 32）：第九份普查逐字 2,674 萬字裡 21,624 字不同（0.08%），全部是單獨量的組合符號（`Mn` 類）在合成粗體裡多 1 px，待下一版修；第十二份普查（240～2000 px）的整串寬度不同由 2,681 列降到 2,539 列，其餘是 255 px 以上字型沒有的符號（Flash 用 1 em）與沒有粗體檔的韓文／日文字型粗體，待修；行高全部相同；第八份普查（664 萬字）與上一版相同。核心單元測試 160 個全部通過。
- 沒有新增權限，小幫手不必重裝。

## 0.8.0.26368 — 2026-11-28（審閱 26365–26367：鏡像物件照真 Flash 完全不切 9 宮格；`scaleY` 讀值的正負號）

小幫手仍是 **1.4.1**。

- **tim：檢查 0.8.0.26364 之後的程式有無可優化與待改進處**。審閱了 26365（`unloadAndStop` 監聽器歸屬）、26366（`wmode="transparent"`、自動播放）、26367（9 宮格鏡像）的全部改動；邏輯沒有錯，主要缺口是 26366、26367 沒有回歸測試。補測試時用真 Flash 量到 26367 的規則不對，一併修正。
- **9 宮格與鏡像（修正 26367）**：真 Flash Player 32 對矩陣 `a` 或 `d` 為負的物件（不論是設 `scaleX = -3`，還是 `transform.matrix` 設成回報為 `rotation = 180` 的矩陣）**完全不做 9 宮格切片**，整個物件照一般方式翻轉並縮放，邊框跟著放大，和旋轉、斜切的處理一樣。26367 改成「依絕對值切」只對「只翻轉、沒縮放」的角件碰巧正確，翻轉又拉長的邊會切出 Flash 沒有的固定寬度邊框。現在 `scaling_grid_regions` 遇到負的 `a` 或 `d` 就不切（`core/src/display_object.rs`）。小花仙外框的三個翻轉角件不受影響（本來就不切），兩條翻轉拉長的直邊改成和 Flash 一樣整條縮放。
- **`scaleX`／`scaleY`／`rotation` 讀值（AVM2）**：`new Matrix(-3, 0, 0, 2)` Flash 回報 `scaleX = 3`、`scaleY = -2`、`rotation = 180`，`new Matrix(3, 0, 0, -2)` 回報 `scaleY = -2`、`rotation = 0`；Timffle 原本把 `scaleY` 一律算成正值、把差距藏在內部的斜切值裡（回報 `2`）。現在 AVM2 內容的矩陣分解遇到斜切超過四分之一圈就翻到 `scaleY` 的正負號上，讀值與 Flash 相同，矩陣本身不變。AVM1 的 `_yscale` 維持正值：拿 gnash 的 `matrix_test` 在真 Flash 32 跑過，同樣的矩陣 AVM1 回報 `_yscale = 100`、`_rotation = 180`，兩個 VM 本來就不同。
- **旋轉 90°／180° 後矩陣的零**：把讀值寫回（`s.rotation = s.rotation`）時 Flash 的矩陣 `b`、`c` 是精確的 0，Timffle 原本寫入 `sin(π)` 的 `1.2e-16` 雜訊。現在重算矩陣時把 `1e-12` 以下的三角函數雜訊歸零（角度 0 的結果原樣保留）。這一改讓長期標為「已知失敗」的 gnash `matrix_test`（AVM1 `_xscale`／`_yscale`／`_rotation` 的 100 多個斷言）整個通過，已改為正式測試。
- **裝置字型文字旋轉 90° 時的版面**：裝置字型文字的 x／y 比例原本用全域矩陣的 `d / a` 算，旋轉 90° 時 `a` 是 0（以前靠雜訊 `6e-17` 剛好算出合理值），改成用兩軸長度的比值（未旋轉時與 `d / a` 相同，含正負號），`edittext_device_transform_negative` 等測試維持原結果。
- **新增回歸測試** `avm2/timffle_scale9grid_mirror`：6 種 `scaleX`／`scaleY` 設定的翻轉、3 種 `transform.matrix` 設定的翻轉，各搭配縮放與不縮放，加一組正向縮放的對照；期望值是真 Flash Player 32 的輸出。
- **註解補充**：`remove_listeners_of_movie` 不拆監聽器的葉節點名單標明哪些是實測（`Shape`、`Bitmap`）、哪些是推論（`MorphShape`、靜態文字、`Video`）；`SwapChainTarget` 說明 WebGL2 後端雖只回報 `Opaque`，透明仍靠畫布預設的 alpha 通過。擴充功能「自動播放」的說明文字已確認不需改。
- **審閱後維持不動的**：`caller_movie` 只在 playerglobal 自己的 AS3 方法裡沿用呼叫端；`EventHandler` 的比對不含 `registered_by`；同一函式由父、子 SWF 重複掛到 Stage 時以第一次的註冊者為準（Flash 行為未量，邊角案例）；`init_from_method` 多的一次指標比較與 `unloadAndStop` 時複製廣播監聽清單都可忽略。
- **驗證**：完整回歸測試套件（含 `--features imgtests`）4,696 個全部通過，其中新測試 `timffle_scale9grid_mirror` 134 行期望值全為真 Flash 32 的輸出；gnash 的 `matrix_test` 從已知失敗變成通過，gnash `MovieClip-v8` 的 5 份記錄輸出多通過 3 個斷言（旋轉 90° 後 `transform.matrix` 的 `a`、`d` 為 0）並已更新。`_xscale = Infinity` 這類極端值（AVM1 SWF4 `set_property_values`）維持原本的結果。整套測試需用較大的執行緒堆疊跑（`RUST_MIN_STACK=67108864`），否則某個深遞迴測試會把預設堆疊撐爆，與本次改動無關。

## 0.8.0.26367 — 2026-11-28（9 宮格縮放：鏡像的片段不再缺角）

小幫手仍是 **1.4.1**。

- **tim：小花仙（`https://hua.61.com/flash.html`）遊戲外框的邊角顯示不完整，原版 Flash 正常**。外框由 8 個都設了 `scale9Grid` 的片段組成：右上、左下、右下三個角是左上角水平／垂直翻轉過去的複本（矩陣的 `a` 或 `d` 為 −1；Flash 把這種翻轉回報成 `scaleX = 1`、`rotation = 180`），左右兩條直邊也是翻轉後再拉長。Timffle 的 9 宮格（0.8.0.26348 起）直接拿帶正負號的 `a`、`d` 當縮放倍率：翻轉的角被當成「縮放 −1 倍」去切 9 宮格，各區的位置全部算錯，三個角整個不見、直邊有斷口。
- **修正**（`core/src/display_object.rs` `scaling_grid_regions`）：9 宮格依縮放倍率的**絕對值**切，翻轉留在物件自己的矩陣裡；絕對值都是 1（只有翻轉、沒有縮放）時不切，照常繪製。
- **驗證**：用真的 Flash Player 32（Wine）與 Timffle 跑同一支探針（建立 Client.swf 的外框元件，套用遊戲自己的擺放公式）：8 個片段的位置、寬高、邊界兩邊完全相同，差別只在繪製；修正後 Timffle 的外框與 Flash 一樣完整。小花仙官網實際頁面（無頭 Chrome、WebGPU）載入畫面的外框四角與四邊完整。擴充功能單元測試通過。
- **順帶量到（未改）**：`DisplayObject.scale9Grid` 的讀值 Flash 會取整數像素（例如 `(x=13, y=13, w=26, h=26)`，高度負值回報 0），Timffle 回傳 twips 精度的原值（`13.25`、`-0.75`）；只影響讀值，不影響繪製。

## 0.8.0.26366 — 2026-11-28（`wmode="transparent"` 在 WebGPU 下透明；Flash 內容預設自動播放）

小幫手仍是 **1.4.1**。

- **tim：摩爾莊園官網說明頁（`https://molemain.61.com.tw/help/mole.html`）上方選單與左側 NPC 的 Flash，原版會自動播放、看得到背後的背景圖，Timffle 卻是黑底加播放鍵**。兩個問題：
- **透明背景**：頁面用 `wmode="transparent"`。Timffle 預設用 WebGPU 渲染（0.8.0.26343 起），而透明設定只傳給 WebGL 與 canvas 渲染器，WebGPU 畫布一律設成不透明，舞台清成全透明的地方就顯示成黑色。現在 `WgpuRenderBackend::for_canvas` 多帶 `transparent`，`SwapChainTarget::new_with_transparency` 在透明時把畫布設成預乘透明（`premultiplied`）。注意：wgpu 的瀏覽器 WebGPU 後端只回報支援 `Opaque`，但實際設定接受 `PreMultiplied`，所以在瀏覽器 WebGPU 上直接要求它；其他後端照回報的能力挑。`wmode` 不是 `transparent` 的頁面完全不變。
- **自動播放**：擴充功能的「自動播放 Flash 內容」預設是關，關的時候播放器遇到瀏覽器還不准出聲（頁面打開後使用者還沒點過）就改顯示播放鍵；原版 Flash 一律直接播放。現在預設開：影片直接播放，聲音照瀏覽器規定在第一次點擊後才出來。自己在選項或彈出視窗關掉過的使用者維持關閉。
- **驗證**：無頭 Chrome（GT 720、WebGPU）照 Chrome 真實的自動播放政策（不加 `--autoplay-policy`）開啟說明頁：改版前兩個 Flash 都是黑底加播放鍵；改版後畫布為 `premultiplied`、背景圖可見、選單動畫自動播放，與 WebGL 渲染器的畫面相同。擴充功能單元測試全部通過。

## 0.8.0.26365 — 2026-11-28（`Loader.unloadAndStop()` 改成真 Flash 的「誰建的」規則：修好彈彈堂「恭喜你開啟了新功能」卡住）

小幫手仍是 **1.4.1**。

- **症狀**：彈彈堂新角色走完新手教學、按「跳過新手」升到 20 級後，「恭喜你開啟了新功能」彈窗的圖示停在 0.3 倍、沒有標題、永遠點不掉；真 Flash（Mac 的 FlashBrowser2，Pepper Flash 32）同一流程正常。
- **原因**：彈彈堂把程式模組用 `loadBytes` 裝進同一個 ApplicationDomain，裝完就對每個載入器呼叫 `unloadAndStop(true)`（新手教學結束時也一樣）。26313 起 Timffle 的 (c) 步驟是「監聽函式的程式碼來自被卸載的 SWF 就拆掉」，在這裡把 TweenLite 的 ticker（靜態 `Shape` 上的 `updateAll`）、`ProcessManager.__onFrame`、`Map.__enterFrame`、aswing／road7th 的鍵盤 Stage 監聽器全部拆掉，之後所有 TweenLite 補間都不動——彈窗正是靠補間放大圖示、淡入標題。加記錄的核心在 Linux 重現時逐條記到。
- **真 Flash 32 量到的規則**（Wine 下的除錯版播放器，Haxe 探針三輪＋素材符號一輪，子 SWF 以 `loadBytes` 載進父層網域）：`enterFrame`／`exitFrame`／`frameConstructed` 監聽器只從**被卸載 SWF 的程式碼建構的顯示物件**拆掉（誰執行 `new` 算誰的，與類別定義在哪個 SWF、監聽函式是誰的都無關；`Sprite`／`MovieClip`／`TextField`／`SimpleButton`／`Loader` 與 AS 子類別都算，`Shape` 與 `Bitmap` 不拆；父層建構的物件就算掛的是子 SWF 的函式也留著；素材 SWF 的符號實例不管誰載入、誰建構都不拆）；Stage 監聽器看**是誰呼叫 `addEventListener`**（子 SWF 程式掛上的父層函式也拆，父層掛上的子 SWF 函式留著）；計時器看**誰建立 `Timer`／誰呼叫 `setTimeout`**（父層建的 `Timer` 配子 SWF 處理函式照跑）；非廣播事件（`addedToStage`…）不動；卸載後的新註冊照常。
- **實作**：`remove_listeners_of_movie` 改依物件：腳本建構的顯示物件記得建構它的 SWF（`DisplayObject::movie()`；`Loader` 的 movie 只是占位，新增 `constructed_by`；`new SimpleButton()` 的空按鈕改記呼叫端 SWF 而不是主 SWF），符號實例屬於素材 SWF；`EventHandler` 新增 `registered_by`（呼叫 `addEventListener` 的 SWF）給 Stage 用。playerglobal 自己的 AS3 方法（`Stage.addEventListener` 覆寫）現在沿用原始呼叫端的 SWF 當 `caller_movie`（原本會算成 playerglobal）。
- **測試**：新 `avm2/timffle_unload_and_stop_owner`（Haxe 原始碼附在測試目錄；期望輸出是真 Flash 的 trace），舊 `timffle_unload_and_stop` 仍通過。
- **驗證**：(1) 加記錄的 26364 核心在 Linux 無頭 Chrome 用新角色重現：進大廳那一刻（新手教學載入器 `unloadAndStop`）記到 TweenLite `updateAll`、ProcessManager、Map、鍵盤管理器的監聽器被拆，彈窗卡住；(2) 新規則的核心跑彈彈堂：登入、大廳、20 級登入時的「恭喜你開啟了新功能」動畫完整；完整走一次「新角色→教學→跳過新手」需要沒用過的伺服器，測試帳號都已有角色，沒再跑；(3) Ruffle 回歸套件 4,361 支全過，核心單元測試 158 個全過（並行跑時 `wrap_line_breakpoint_irregular_sized_words` 偶發失敗，單執行緒全過，與本次無關）。

## 0.8.0.26364 — 2026-11-27（字寬表：符號、假名、注音與合成粗斜體實測）

小幫手仍是 **1.4.1**。

- **第八份普查（`fontsurvey/Survey8.hx`，198,883 行，664 萬字）**：20 組新樣本字串（箭頭、數學運算子、幾何圖形、框線、少見標點與 Latin-1 符號、CJK 標點、全部平假名／片假名、半形片假名、注音、拉丁擴充 A、貨幣符號）× 每個字型 × 一般／粗體／斜體（有粗體檔的加粗斜體）× 38 個字級；加上沒有粗體檔的字型的粗斜體在 6～255 px 每個字級的全部既有字串與行高。
- **量到的規則**：26363 的「粗斜體 = 粗體 +（合成斜體 − 直立體）」在 143 萬列裡只有 97.4% 吻合，不是精確規則；不同的 3.7 萬列與其他規則算錯的字全部存成逐字例外（合成粗斜體字面的實測值優先於公式）。半形片假名等半形字不是字體的全形均一寬度（SimSun 的「ｱ」是半個 em，來自字型連結）。
- **字寬表（格式第 5 版）**：zlib 8.22 MB，197 個字體；七份普查（survey2～8）產表時逐字驗證 **0 筆不同**，行高 0 筆不同。
- **驗證**：Timffle 26364 在 Linux 跑 survey8 逐字比對 Windows Flash：664 萬字裡 18,750 字不同（全部是沒有粗體檔字型粗斜體裡的泰文組合符號，26363 就有，待修）；26363 是 148 萬字不同。行高 6,250 筆全部相同。survey7／6／3 與 26363 相同（只剩 Arial Narrow 近似與 Courier 歷史相依補字）。核心單元測試 158 個通過。
- **新發現**：字型沒有的符號連成一串時，Flash 的整串寬度常與逐字之和不同（整段決定補字字型），Timffle 仍逐字相加；文件第 5 節。剩下約 2,800 個從未普查的符號由第九份普查實測中。

## 0.8.0.26363 — 2026-11-27（字寬表：斜體與粗斜體的非拉丁字串 6～255 px 全部實測）

小幫手仍是 **1.4.1**。

- **第七份普查（`fontsurvey/Survey7.hx`，147,003 行，Flash 約 45 分鐘）**：每個字型在斜體（有粗體檔的字型加量粗斜體）6～255 px 每個字級的 `&nbsp;`／標點／日文／韓文／全形／泰文字串，與每種樣式每個字級的 `getLineMetrics`。這是字寬表裡最後一塊靠 FreeType 推算、沒有實測的範圍（26361 文件第 5 節的「斜體與 49 px 以上的符號是推算值」與「Courier 粗斜體段落裡的假名、`€£¥`」兩條）。
- **量到的規則**：補字的 MS PGothic 假名在任何字型的斜體／粗斜體裡也被 GDI 合成斜體，「イ」「カ」在 7、8、9、13、17、19、21、22 px 這 8 個字級寬度改變（7～9 px 窄 1 px，13～22 px 寬 1～2 px），「キ」在 9、13 px 寬 1 px；MS PMincho 自己的「あうくケ」在 7～22 px 的 9 個字級不同。Gulim／Dotum／Batang／Gungsuh 的合成斜體在 11～25 px 這 15 個字級改變 ASCII 字母、標點與全形字（含全形空白）的寬度，諺文與漢字不變；GulimChe／DotumChe／BatangChe 只有全形空白在 13、15、17、21、25 px 窄 1 px；MingLiU 的合成斜體在 6～198 px 的 85 個字級改變 `•©®™`。SimSun、SimHei、KaiTi、FangSong、Microsoft YaHei、Tahoma、Microsoft Sans Serif、Lucida Sans Unicode、MS Gothic／UI Gothic／Mincho、Yu Gothic、Yu Mincho、Malgun Gothic 的合成斜體在這些字串上與直立體完全相同；有斜體檔的字型（Times New Roman、Arial、Georgia、Segoe UI、Calibri、Trebuchet MS、Comic Sans MS、Verdana、Meiryo、Courier New）的標點與 `&nbsp;` 旁的字母用斜體檔的 hinted 字寬（Times New Roman 的 `—×…“”` 在每個字級都和直立體不同）。斜體的行高與同粗細的直立體相同（21,000 筆）。沒有實測粗斜體的字型的**粗斜體** = 粗體字寬 +（合成斜體字寬 − 直立體字寬）（MS PGothic 的粗體是 +1，所以 Courier 粗斜體段落裡 MS PGothic 假名 = 合成斜體 + 1，250 列全部吻合；`windows_metrics.rs` `Table::advance` 與 `gen_metrics.py lookup` 鏡像同步；文件第 2 節第 20 條）。文件第 2 節第 17～20 條。
- **字寬表（格式仍是第 5 版）**：斜體字面（真斜體檔與 Windows 合成的斜體）現在也記每個字級的漢字寬度、假名／全形寬度與諺文寬度（`gen_metrics.py apply_cjk` 的斜體列只寫進確切的斜體字面；沒有任何差異的樣式沿用底字面的值）；普查量到的每個字逐字以實測值寫入，最後一步 `patch_exceptions` 仍把規則算錯的字補成逐字例外。六份普查（survey2～7，1,739 萬筆）產表時逐字驗證 **0 筆不同**，行高 66,060 筆 0 筆不同。表 zlib 5.99 MB，161 個字體。
- **驗證**：Timffle 26363 在 Linux 跑 survey7（147,003 行）、survey6（268,643 行）與 survey3（18,310 行）逐字比對 Windows Flash：survey7 除 Arial Narrow（刻意近似）外 125 個字型樣式 124,500 行字寬與 20,756 筆行高全部相同；survey6 只剩 Arial Narrow 與 Courier 粗體／粗斜體段落各 486 行（全是 Flash 程序內歷史相依的希臘／西里爾補字字型，文件第 5 節；26361 的 Courier 粗斜體還有 59 行假名與 `€£¥` 不同，現在相同）；survey3 與 26361 相同（Arial Narrow 與 Courier 的歷史相依補字 86 行）；核心單元測試 158 個通過。改版前（26362）survey7 有 7,816 行（69 個字型樣式）不同。

## 0.8.0.26362 — 2026-11-27（跨網域資料照 Flash 的 crossdomain.xml 規則；彈彈堂可以玩了）

小幫手仍是 **1.4.1**。

- **tim：修正 Timffle 遊玩彈彈堂時無法正常載入的問題**（`http://ddt.61.com.tw/main_index.php`）。用 33347753 帳號實際登入追查：遊戲的 `Loading.swf`（在 `sddt.61.com.tw`）向 `questddt.61.com.tw` 要伺服器清單，瀏覽器以 CORS 擋下（對方沒有 `Access-Control-Allow-Origin`），遊戲停在 7ROAD 畫面並報「Load selectList fail!」。原版 Flash 不看 CORS，看的是對方主機的 `crossdomain.xml`（這兩台都寫 `allow-access-from domain="*"`）。
- **做法（擴充功能 `crossdomain.ts`、`ruffle.ts`、`content.ts`、`background.ts`；`web/src/navigator.rs`）**：播放器要向別的來源抓資料前，先透過頁面腳本問擴充功能；背景程式抓一次那台主機的 `/crossdomain.xml`（每個主機只抓一次，失敗一分鐘後可重問），照 Flash 的規則判斷（`allow-access-from` 的 `*`、`*.example.com`（含 example.com 本身）、完整主機名；HTTPS 的 policy 預設 `secure`，只給 HTTPS 的頁面；`site-control permitted-cross-domain-policies="none"` 全部拒絕；policy 被轉址到別的主機不算）。允許時，為「這個頁面主機 → 那台主機」加一條 `declarativeNetRequest` session 規則，補上 `Access-Control-Allow-Origin: <頁面來源>` 與 `Access-Control-Allow-Credentials: true`（只對 xmlhttprequest／other 類請求、只對這一對主機、瀏覽器關閉即消失），然後請求照常送出。沒有 policy 或 policy 不允許的主機完全不動——跟 Flash 一樣不會多給任何頁面權限。同來源請求、沒裝擴充功能的頁面（獨立播放器）都直接跳過。
- **驗證**：擴充功能單元測試 338 個通過（新增 `tests/crossdomain.test.mjs` 5 項：policy 解析、網域樣式、secure、site-control、來源判斷）；核心 wasm 型別檢查通過；用 33347753 帳號在 Linux 無頭 Chrome（GT 720、`wgpu-webgl`）實際登入彈彈堂星之城：伺服器清單載入、建角色、進入新手戰鬥畫面。
- **順帶量到**：彈彈堂用 Stage3D（`requestContext3D`），只有 wgpu 渲染器（WebGPU 或 `wgpu-webgl`）支援；遊戲頁是 http，瀏覽器不給 WebGPU，所以自動落到 `wgpu-webgl`。若使用者在選項頁把渲染器固定成 `webgl`，彈彈堂會停在載入 63%（每幀一筆 `createContext3D` 失敗）。
- **沒做**：跨網域請求仍照 Ruffle 的規則不帶 cookie（Flash 會帶）；需要 preflight 的請求（自訂標頭、非簡單 POST）沒有處理 OPTIONS 回應；`Security.loadPolicyFile()` 指定的非預設 policy 位置、socket policy 檔仍不看。

## 0.8.0.26361 — 2026-11-27（Courier 點陣字型的整段補字規則；字寬表第 5 版：非拉丁字串 6～255 px 全部實測）

小幫手仍是 **1.4.1**。

- **tim 問 26360 剩下的「Courier 非拉丁補字 16 行」是什麼**。追查結果：Windows 的 Courier 是點陣字型，GDI 不能把其他字型的字形混進去，所以 Flash 遇到點陣 Courier 的段落裡有任何 ASCII 以外的字時，**整段（連 ASCII）改用補字字型**，字級 `max(字級, 13)`；Timffle 之前是逐字補，所以「안녕하세요 한국어 …」整串差了 20 px、泰文整串差 28～47 px。
- **實測**（`fontsurvey/probe-courier/`，Flash 32、Windows 11，五支探針共約 3 萬行）：段的範圍是同字型、同字級、同粗體、同斜體、同一行（顏色不同不分段，`setTextFormat` 改字級／粗體或 `<font face>` 才分段，`\n` 分段）；補字字型由第一個 ASCII 以外的字決定：諺文 → Gulim、泰文 → Leelawadee UI、注音 → SimSun、漢字／假名／CJK 符號／全形半形／箭頭／數學／幾何 → MS PGothic、其他（Latin-1、希臘、西里爾、希伯來、阿拉伯、標點、貨幣、™）→ Arial；行高不變（仍是 Courier 的點陣行高）。**Flash 的選擇有歷史相依性**：同一程序裡後來的段落優先沿用已載入過的補字字型（量過假名後希臘字母變成 MS PGothic），且每個字級各記一次——這無法用表重現；Timffle 採「剛啟動的播放器」的選擇，每一類各用一個新的 Flash 程序實測確認（`probe-courier/fresh/`、`probe-courier/check/`）。
- **實作**：`windows_metrics::run_fallback`（段的補字字型與字級）、`device_advance_in`；`FontLike::evaluate` 對裝置字型整段決定一次（`EvalParameters::device_run`），版面（`html/layout.rs`）跨「只有顏色不同」的 span 合併成段再決定，並把結果存進 `LayoutBox`，游標、點選、換行都用同一個決定。
- **驗證**：14 個字元類別各一個新 Flash 程序的檢查（`check-*.swf`：21 個字級 × 4 種樣式 × 6 種字串，含行高），Timffle 26361 在 Linux 上逐字比對（結果見文件第 4 節）；核心單元測試 158 個通過。
- **未模仿／已知**：Flash 的歷史相依選擇；「€ 與泰文同段」兩種順序都是 Leelawadee UI（第一個字規則會給 Arial）；字形仍由瀏覽器的 Courier New 畫。
- **第六份普查（`fontsurvey/Survey6.hx`，268,643 行）**：每個字型在 6～255 px 其餘字級一般與粗體的 `&nbsp;`／標點／日文／韓文／全形／泰文字串、每種樣式其餘的大寫希臘／西里爾字母、Courier 粗體與粗斜體。量到四條新規則（文件第 2 節第 13～16 條）：等寬中日韓字型（MingLiU、DFKai-SB、MS Gothic、MS Mincho、NSimSun、SimHei、KaiTi、FangSong、GulimChe／DotumChe／BatangChe）的漢字與全形字在**奇數字級是半形的兩倍**（7 px 是 8），不是 1 em；FontLink 字型（Tahoma、Microsoft Sans Serif、Lucida Sans Unicode）的假名／全形／漢字**隨 GDI 算的字級縮放**（11 px 補成 12 px 的字）；Gulim／Dotum／Batang／Gungsuh／Yu Mincho **合成粗體的漢字**只有 50 px 以下才加 1 px，101 px 起反而變窄；Arial Black 的粗體本身的字不加寬但補字的字加；泰文的粗體用 Leelawadee UI 的粗體字面。
- **字寬表第 5 版**：每個字體多記 6～255 px 每個字級的「漢字寬度」與「假名／全形寬度」（一般與合成粗體各一，普查裡同類字全同寬時才記），作為該字型所有未普查漢字／假名／全形字的寬度；普查量到的每個字（含補字的假名、泰文、希臘、西里爾）都以實測值逐字寫入，產表最後一步把規則仍算錯的任何實測字補成逐字例外，所以五份普查（survey2～6，1,490 萬筆）在產表時逐字驗證 **0 筆不同**；規則只決定沒普查到的字。另修正：Arial Black 粗體裡補字的泰文現在用 Leelawadee UI 粗體字面（之前用一般字面）；合成粗體不再把零寬度的泰文組合符號加成 1 px（粗體泰文字串比 Flash 寬的原因）。

## 0.8.0.26360 — 2026-11-26（字寬表補到底：Courier 點陣字型、FontLink 字型的韓文、Arial Narrow、6～255 px、斜體與大字級的希臘西里爾）

小幫手仍是 **1.4.1**。

- **tim：剩下的差異也要處理完整**。第五份普查（`fontsurvey/Survey5.hx`，Flash 32、Windows 11）量了：每個字型 6～255 px 一般與粗體的**單一諺文寬度**（`K=` 行）；131～255 px 一般／粗體的 ASCII／Latin-1；49～255 px 一般／粗體的希臘／西里爾；斜體（有粗體檔的加粗斜體）49～255 px 的 ASCII／Latin-1 與 6～255 px 的希臘／西里爾；131～255 px（斜體 49～255 px）每種樣式的 `getLineMetrics`。共 183,765 行。
- **Courier**：Windows 的 Courier 是點陣字型，沒有字型檔可算，改用純實測字面（`measured_only`）：6～255 px 的 ASCII／Latin-1／希臘／西里爾字寬與行高全部來自實測，沒量到的字退回瀏覽器量的寬度；`Courier` 不再被當成 Courier New。
- **FontLink 字型裡的韓文**：Tahoma、Microsoft Sans Serif、Lucida Sans Unicode、MS Gothic／PGothic／Mincho／PMincho、NSimSun 的諺文由 Windows 字型連結（登錄檔 `FontLink\SystemLink`：PMingLiU → SimSun → MS PMincho → Batang …）補字並縮放，寬度隨字級不規則但同一字級內每個諺文相同。每個字體現在存 6～255 px 每個字級的諺文寬度（一般與粗體各一），查不到才退回 1 em。
- **Arial Narrow**：隨 Office 安裝，Windows 本身沒有，tim 的電腦也沒有，無法實測。改用線性字寬相同的 Liberation Sans Narrow（四種樣式）近似，hinting 不是 Arial Narrow 的；裝了 Office 的 Windows 上 Flash 會用本尊。文件標為近似。
- **6～255 px**：表的範圍擴到 255 px（`TextFormat.size` 到 255 仍正常），寬度與行高欄位改為 16 位元（格式第 4 版）；255 px 以上用線性取整。
- **斜體與 49 px 以上的希臘／西里爾**：全部改為實測值。
- **驗證**：產表時以 630 萬筆（survey5）＋147 萬筆（survey4）＋69.7 萬筆（survey3）＋3.1 萬筆（survey2）實測逐字驗證，字寬只剩 Courier 的 1 個假名、行高 0 筆、諺文 0 筆不同；核心單元測試 157 個通過。Timffle 26360 在 **Windows** 與 **Linux** 上各跑全部四份探針（survey3／4／5 共 23.4 萬行與 `text` 語意探針）逐字比對 Windows Flash：除 Arial Narrow（刻意的近似，tim 的電腦上 Flash 畫 Times New Roman）外全部相同，`text` 語意 16 步相同。表與平台無關（26357／26358 已三平台證明逐位元組相同），本版未另跑 Mac。

## 0.8.0.26359 — 2026-11-26（字寬表：斜體、6～130 px 全部實測、合成粗體／斜體；`text` 設相同字串的 Flash 規則）

小幫手仍是 **1.4.1**。

- **tim 的四項**：斜體要實測；`text` 設成相同字串時改成依照 Flash 原版；MingLiU 粗體重音字母如果比 Flash 寬要改；48 px 以上要實測。
- **第四份普查**（`fontsurvey/Survey4.hx`，Flash 32、Windows 11、裝有日韓字型）：57 個字型 × 斜體 6～48 px × ASCII／Latin-1（有粗體檔的字型加量粗斜體）、49～130 px 每個字級的一般與粗體 ASCII／Latin-1、每個字級每種樣式的 `getLineMetrics`，共 32,501 行。`TextFormat.size` 到 130 都正常，沒有上限。
- **量到的事**：(1) 49 px 以上 hinting 仍然影響字寬——Arial 49～130 px 的 ASCII 有 12% 的字與線性取整不同、Times New Roman 17%、Verdana 3%；中文字型沒有差。行高規則（VDMX／`usWin` 取整）到 130 px 都成立（11,710 筆全對）。(2) 有斜體檔的字型（Arial、Times New Roman、Verdana、Georgia、Trebuchet MS、Comic Sans MS、Segoe UI、Calibri、Meiryo）用斜體字面的字寬；**沒有斜體檔的字型，Windows 的合成斜體在部分字級也會改變字寬**（Gulim、Dotum、Batang、Gungsuh 43 個字級裡 15 個不同，MingLiU 也有），不是單純歪斜。(3) MingLiU 的合成粗體不是「一般加 1 px」：重音字母多半比加 1 窄（例如 12 px 的 Ç 是 8，不是 10）；Yu Mincho、Gulim、Batang 的粗體幾乎每個字都和一般加 1 不同。
- **表**（格式第 3 版，zlib 523 KB，100 個字體）：範圍擴到 **6～130 px**，ASCII／Latin-1 在這整段都用 Flash 實測值；新增斜體與粗斜體字面（Arial、Times New Roman、Courier New、Verdana、Georgia、Segoe UI、Calibri、Trebuchet MS、Comic Sans MS、Meiryo、Meiryo UI）；對 Windows 自己合成的樣式建立「合成字面」（MingLiU／Yu Mincho／Gulim／Batang 粗體，MingLiU／Gulim／Dotum／Batang／Gungsuh 斜體，MingLiU／Gulim／Batang 粗斜體）：預設值是底字面的 hinted 字寬（粗體加 1 px），實測不同的字逐一記下。產生時以 145 萬筆（survey4）＋ 68.7 萬筆（survey3）實測逐字驗證：survey4 與粗體普查 0 筆不同，survey3 只剩 FontLink 字型的韓文。MingLiU 粗體重音字母因此全對（之前 Timffle 比 Flash 寬 1～2 px）。
- **`text` 設成相同字串**（`core/src/display_object/edit_text.rs`）：用真 Flash 量（`fontsurvey/probe-sametext/`，16 步）：相同字串本身不重排、保留原有逐段格式（上游的判斷正確），**但只要中間指派過 `defaultTextFormat`（即使值相同），下一次設相同字串就會像新文字一樣整段套用預設格式**。Timffle 現在照這條規則：`set_new_text_format` 標記 `DEFAULT_FORMAT_REASSIGNED`，`set_text`／`set_html_text` 清掉它，有標記時相同字串也重排。`htmlText` 設相同字串仍不重排（Flash 同）。
- **驗證**：核心單元測試 157 個通過；Linux 上用 26359 跑 survey4（32,501 行）與 survey3（18,310 行）逐字比對 Windows Flash（結果見文件第 4 節）；探針 `probe-sametext` 在 Timffle 上 16 步與 Flash 相同。表與平台無關（26357／26358 已在 Windows、Linux、macOS 三平台證明輸出逐位元組相同），本版只在 Linux 實測。
- **沒做／已知**：Courier 點陣字型；FontLink 字型裡的韓文；Arial Narrow；130 px 以上用線性取整；斜體與大字級只量了 ASCII／Latin-1，希臘西里爾在這些樣式／字級用 FreeType 推算。

## 0.8.0.26358 — 2026-11-26（字寬表補齊：全部字級實測、行高、日韓字型、韓文）

小幫手仍是 **1.4.1**。

- **tim：「開始做」26357 留下的四項**（韓文補字、MingLiU／PMingLiU 沒量過的字級、基準電腦沒有的 Meiryo／Gulim 等、行高）。做法仍是「量 Windows Flash、寫進表、三平台對照」，文件 `timffle/docs/DEVICE-FONT-WIDTHS.md` 同步更新。
- **第三份普查**（`fontsurvey/Survey3.hx`，Flash 32、Windows 11）：57 個字型名稱 × **6～48 px 每個字級** × ASCII／Latin-1／希臘／西里爾（粗體另量 ASCII／Latin-1），每個字型 12～24 px 的 `&nbsp;`／標點／日／韓／全形／泰文，加上每個字型每個字級一般與粗體的 `getLineMetrics`，共 18,310 行。量之前在 tim 的 Windows 上裝了 **日文與韓文補充字型**（`Add-WindowsCapability Language.Fonts.Jpan`／`Kore`，以 SYSTEM 排程安裝，因為 SSH 工作階段權限不足），所以 Meiryo、MS Mincho、Yu Mincho、Gulim、Batang、Dotum、Gungsuh 都有了本尊可量；Arial Narrow 隨 Office 才有，仍視為找不到。
- **量到的新規則**：(1) **行高**＝GDI 整數值：字型的 `VDMX` 表裡為 Windows ANSI 字集算的 1:1 群組（Arial 12 px 12/3、24 px 21/6），沒有就是 `usWinAscent`／`usWinDescent` 四捨五入（Tahoma 的 VDMX 是為全部字形算的，GDI 不用；SimSun 14 px 12/2）；粗體用粗體字面，合成粗體不改行高——4,472 筆全部符合。(2) **韓文**：裝了韓文字型後任何字型的諺文都是 1 em（26357 量到的 11 px 是沒有韓文字型時的替代字形）；有 FontLink 的 Tahoma、Microsoft Sans Serif、Lucida Sans Unicode、MS Gothic 系列、NSimSun 例外（連到別的字型，寬度不規則，未模仿）。(3) 裝了日文字型後，**繁中字型（微軟正黑體、PMingLiU、MingLiU、MingLiU_HKSCS、標楷體）的假名改由 MS PGothic 補**，雖然它們自己有假名。(4) Leelawadee UI 的希臘西里爾是 1 em（其他缺字的字型是 Arial）。(5) Yu Mincho 的粗體是合成的（不是 Demibold 字面）。
- **表**（`core/src/font/windows_metrics.bin.z`，格式第 2 版，zlib 270 KB、83 個字體）：6～48 px 的 ASCII／Latin-1／希臘／西里爾字寬全部改用 Flash 實測值寫入（不再只靠 FreeType 推算，MingLiU／PMingLiU 的每個字級因此都對了）；新增 Meiryo（一般／粗體）、Meiryo UI、MS Mincho、MS PMincho、Yu Mincho、Gulim、GulimChe、Dotum、DotumChe、Batang、BatangChe、Gungsuh、GungsuhChe、MS UI Gothic、Microsoft YaHei UI、Microsoft JhengHei UI、MingLiU_HKSCS、Yu Gothic UI、Leelawadee UI；每個字體多存 `usWinAscent`／`usWinDescent` 和每個字級的 ascent／descent。產生時以 68.7 萬筆實測逐字驗證，只剩單獨量的泰文組合符號、上述韓文例外與 MingLiU 粗體重音字母不同。
- **程式**：`FontMetrics` 多了 `windows_face`，裝置字型的 `ascent()`／`descent()` 依字級回傳 GDI 的整數（`getLineMetrics`、行距、基線都用它）；字形改為相對基線擺放（`Glyph::rendered_at_baseline` 對點陣字形也是 true，canvas 與桌面版 FreeType 兩個繪製器都改），所以表的 ascent 直接決定字形位置，不會和繪製器自己量的 ascent 打架。諺文與漢字一樣走 1 em 規則（韓文字型的諺文不再存進表，表因此少了 500 KB）。
- **驗證**：Linux、Windows、tim 的 MacBook 三個平台跑同一個全尺寸探針，輸出逐位元組相同；對照 Windows Flash：一般字寬 11,514 行只有 Courier（點陣字型）和上述韓文例外不同；行高 4,472 筆全部相同（粗體行高的探針一開始量到一般字面的值，查明是 Ruffle 在 `text` 設成相同字串時不重排、也不重新套用 `defaultTextFormat`——Flash 會——探針改成先換掉文字；這個上游行為沒有改）；粗體字寬只有 MingLiU 的重音字母不同。核心單元測試 157 個通過。
- **沒做／已知**：Courier 點陣字型；MingLiU 粗體重音字母；FontLink 字型裡的韓文；Arial Narrow；沒裝日韓字型的 Windows 上 Flash 的替代行為不模仿。（以上四項於 26360 處理。）

## 0.8.0.26357 — 2026-11-26（裝置字型的字寬在每個平台都和 Windows 版 Flash 一樣：內建 Windows 字寬表）

小幫手仍是 **1.4.1**。

- **tim 的要求**：檢查 Timffle 在 Windows 與 Linux 上所有字型、多國文字的字寬是否都和 Windows 原版 Flash 相同，並建立一份清單或規則，讓 Timffle 在 Windows、Linux、macOS、Android、ChromeOS 上的字寬「在任何情況下」都與 Windows 原版 Flash 一樣。做法與結論寫在 **`timffle/docs/DEVICE-FONT-WIDTHS.md`**（規則、字型清單、各平台結果、已知差異）；量測工具在 `timffle-work/fontsurvey/`。
- **普查**：自製探針 SWF 對 53 個字型名稱 × 5 個字級（12～24 px）× 12 組字串（ASCII、Latin-1、`&nbsp;`、希臘、西里爾、繁中、簡中、日文、韓文、泰文、全形、標點）量整串與逐字 `textWidth`（3,180 筆），第二份探針量粗體與行高。基準是 **Flash Player 32.0.0.465、Windows 11 繁中**（debug projector 的 flashlog）；對照 Timffle 26356 在 Windows（真字型）與 Linux（Liberation／Noto）的結果。**改版前**：Windows 上 53 個字型只有 10 個全部相同、Linux 只有 2 個（Courier New、`_typewriter`）。原因有三層：(1) Windows Flash 用 GDI 的 **hinted 整數字寬**（字型檔的 `hdmx` 表，沒有紀錄的字級由 hinting 程式算），瀏覽器 canvas 給的是線性字寬——Arial 14 px 的 `I` Flash 是 3、Timffle 4，一行 95 個字差 14 px（2%），連裝了真字型的 Windows 也一樣差；(2) Windows Flash **只認英文字型名稱**，宋体、新細明體、微軟正黑體、標楷體等中文名稱一律當成找不到、用 Times New Roman，Windows 上的 Chrome 卻認得中文名稱、畫成本尊；(3) Linux／Mac 沒有 Windows 字型，fontconfig 的別名（SimSun→Noto Serif CJK，英文變比例寬、希臘西里爾變半形）或 26355 的 Times 替代都和 Windows 字寬不同（Verdana 一行差 232 px）。
- **量到的 Windows Flash 規則**（全部寫進文件）：字寬＝GDI hinted 整數字寬，裝置字型沒有 kerning；只認英文名稱，`Helvetica`＝Arial、`Times`＝Times New Roman、`NSimSun`＝SimSun、`_sans`／`_serif`／`_typewriter`＝Arial／Times New Roman／Courier New，找不到的用 Times New Roman（行高也是）；漢字一律 1 em；字型沒有的假名與全形字由 **MS PGothic** 補（比例寬，不是 1 em），有 FontLink 的 Tahoma／Microsoft Sans Serif／Lucida Sans Unicode 則連到 MingLiU（1 em）；泰文由 **Leelawadee UI** 補；沒有希臘西里爾的字型由 Arial 補；SimHei／KaiTi／FangSong 沒有的 Latin-1 重音字母和符號畫成 1 em；**沒有粗體檔的字型（SimSun、SimHei、MingLiU、PMingLiU、MS Gothic、Impact……）合成粗體時每個字加寬 1 px**（漢字也加；Arial Black 例外）；SimSun 的 ASCII 半形、`&nbsp;`、希臘、西里爾、多數標點 1 em（`•©®™£¥` 半形）——所以許願池 20 個 `&nbsp;` 在 Windows Flash 是 280 px、超過欄寬換行，這才是 Windows 看不到「摩」的原因。FreeType 的 v35 直譯器（單色模式）能精確重現 GDI 的 hinted 字寬；複合字形在沒有 `hdmx` 紀錄的字級用線性取整。
- **修正**：新增 `core/src/font/windows_metrics.rs` 與內建字寬表 `windows_metrics.bin.z`（zlib 172 KB，62 個字體：Arial／Times New Roman／Courier New／Verdana／Georgia／Segoe UI／Calibri／Trebuchet MS／Comic Sans MS 的四種樣式，Tahoma、微軟雅黑、微軟正黑體、Yu Gothic、Malgun Gothic、Leelawadee UI 的一般與粗體，Arial Black、Impact、Lucida Console、Lucida Sans Unicode、Microsoft Sans Serif、SimSun、SimHei、KaiTi、FangSong、MingLiU、PMingLiU、DFKai-SB、MS Gothic、MS PGothic；每個字的線性寬度加上 6～48 px 每個字級與線性取整不同的 hinted 寬度；**只有字寬數字，沒有字形**；由 `fontsurvey/gen_metrics.py` 從字型檔的 `hdmx`、FreeType v35 與實測值產生，產生時用全部 6.8 萬筆實測逐字驗證，只剩單獨量的泰文組合符號不同）。`core/src/font/font_like.rs`：裝置字型的每個字先依上述規則查表（名稱解析、補字、合成粗體），查到就用它、不做 kerning；表裡沒有的字才退回瀏覽器量的寬度取整。只有網頁版開啟（`web/src/builder.rs`），桌面版與測試不受影響。`web/src/ui/canvas_font_renderer.rs`：字形改依同一套名稱解析挑字型——瀏覽器有本尊就用本尊，是 Windows 字型但瀏覽器沒有就用同類字型畫（sans／serif／等寬／CJK 後備），Windows 沒有的名稱（含中文名稱）一律用 Times New Roman 畫；行高表也依解析後的名稱查（SimSun 的中文名稱移出 SimSun 的行高項，改為 Times New Roman）。
- **驗證**（同一個探針 SWF，3,180 筆逐字比對 Windows Flash）：**Linux** 26357：53 個字型 × 12 組字串全部相同，除了韓文（Windows Flash 補韓文的字型沒能辨認出來，所有字型都差）和 `Courier`（Windows 的 Courier 是點陣字型，Timffle 當成 Courier New）；粗體（第二份探針）19 個字型全部相同，只有 MingLiU 的重音字母差（tricky 字型）。**Windows**（真字型）與 **tim 的 MacBook**（macOS 26，Helvetica／Times／宋體-簡等字型）26357：同樣結果——52 個字型全部相同，韓文除外（Windows 上 Arial Black、Segoe UI、Malgun Gothic 的韓文也相同），粗體 19 個字型只有 MingLiU 的重音字母不同。改版前 Linux 的 Arial 60 筆有 40 筆不同、Verdana 一行差 232 px；現在 0。三個平台的結果逐筆相同，證明字寬已與平台、與電腦上的字型無關；Android／ChromeOS 用同一份 wasm，只差畫字形的字型。核心單元測試 7 個（名稱解析、hinted 字寬、SimSun 半全形、合成粗體、補字規則、48 px 以上、`device_advance`）。
- **已知差異**（文件第 5 節）：韓文補字；MingLiU／PMingLiU 未量過字級的重音字母與西里爾字母（tricky 字型，FreeType 算不出）；Courier 點陣字型；基準電腦沒有的 Arial Narrow、Meiryo、MS Mincho、Gulim、Batang、Dotum 視為找不到（裝了 Office／日韓語言包的 Windows 會不同），使用者自裝但不在表裡的字型也視為找不到；行高仍是線性值（Windows Flash 是 GDI 整數值，`win-flash2.txt` 已量好 34 個字型的行高，留待下一步）。

## 0.8.0.26356 — 2026-11-26（`_sans` 在 Mac 改用 Helvetica，寬度與 Flash 完全相同）

小幫手仍是 **1.4.1**。

- 26355 的 `_sans` 在 Mac 上總寬 83，FlashBrowser2 裡的 Flash 是 82。tim 問要縮 1 px 還是維持 83 但不能擠到下一個字。查清楚後兩者都不需要：canvas 量到的逐字寬度是 7.79,7.79,7.00,3.89,7.79,7.79,7.79,3.89,9.34,9.34,10.11，總和 **82.50**，和 Flash 的 Helvetica 相差不到 0.1 px；差別只在 `textWidth` 回報時 Timffle 把 .5 進位成 83、Flash 捨成 82，字的位置本身沒有差，不會擠到下一個字。本版順便把 `_sans` 的清單改成 **Helvetica 在前、Arial 在後**，對應 Flash 在 Mac 用 Helvetica、Windows 用 Arial 的實際行為；Mac Chrome 上 Helvetica 與 Arial 的寬度完全相同（實測皆 83），Windows 沒有 Helvetica、Chrome 自動對到 Arial，所以畫面沒有變化，只是對應關係寫對。驗證：tim 的 MacBook 上本版 `_sans` 8,8,7,4,8,8,8,4,9,9,10、總寬 83；`_serif` 76；不存在的字型 76。

## 0.8.0.26355 — 2026-11-26（找不到的裝置字型改用 Flash 真正的替代字型：Times）

小幫手仍是 **1.4.1**。

- **26353 的替代字型選錯了**（tim：調查 Mac 的 FlashBrowser2 是怎麼處理的）。FlashBrowser2 是 Electron 11（Chrome 87，x86_64 經 Rosetta）加上隨附的 Mac 版 Pepper Flash **32.0.0.303**，沒有字型設定、沒有 mms.cfg，所以它的行為就是 Mac 版 Flash Player 本身。直接在它裡面跑探針（`timffle-work/drag-pick-probe/fontid/`：每種字型名稱畫同一段字，比對點陣圖雜湊和逐字 `getCharBoundaries`）：**SimSun、宋体、SimHei、Microsoft YaHei、PMingLiU、亂取的名字，全部和 `Times` 畫出來一模一樣，也等於 `_serif`**（「abc 123 ABC」14 px 逐字 6,7,6,4,7,7,7,4,11,9,10，總寬 76）；`_sans` 才是 Helvetica（8,8,7,4,…，總寬 82）。也就是說 Flash 找不到裝置字型時用的是 `_serif` 預設（Mac 是 Times，Windows 是 Times New Roman），不是 26353 假設的 Arial／Helvetica。14 px 的空格兩者都是 4 px，所以許願池看不出差別，但英文字母寬度差很多（a 是 6 對 8），大字級的空格也會差。**修正**：`with_flash_substitute` 接上的改為 `"Times New Roman", Times, serif`。驗證：本機 Timffle 26355 的探針，不存在的字型逐字 6,7,6,4,7,7,7,4,10,9,9、總寬 76，和 Mac Flash 相同（A、C 差 1 px 是 Liberation Serif 與 Mac Times 的差異）；**tim 的 MacBook 上**同一探針：26354 不存在的字型是 8,8,7,4,8,8,8,4,9,9,10、總寬 83（Arial），26355 是 6,7,6,4,7,7,7,4,10,9,9、總寬 76，與 FlashBrowser2 裡的 Flash（76）一致。
- **`_sans`、`_serif`、`_typewriter` 也照 Flash 的對應**：Timffle 原本把它們交給瀏覽器的通用家族 `sans-serif`／`serif`／`monospace`，但瀏覽器的通用家族跟著網頁語言走，中文頁面在 Mac Chrome 上 `sans-serif` 是蘋方、`serif` 是宋體-簡，英文字和空格都比 Flash 寬（同一探針：Timffle `_sans` 8,8,8,5,6,8,8,5、總寬 85、空格 5 px；Flash `_sans` = Helvetica 8,8,7,4、總寬 82、空格 4 px；Timffle `_serif` = 宋體-簡 7,7,6,4、77；Flash = Times 76）。現在 canvas 字型字串先列 Flash 的對應字型（Arial、Helvetica／Times New Roman、Times／Courier New、Courier），通用家族留在最後當後備；中文仍由瀏覽器的 CJK 後備字型畫。Windows 的 Chrome 本來就把通用家族對到 Arial／Times New Roman／Courier New，不受影響。驗證（tim 的 MacBook，本版）：`_sans` 8,8,7,4,8,8,8,4,9,9,10、總寬 83（Flash 的 Helvetica 是 82，差在 Arial 與 Helvetica 的 A/C）；`_serif` 6,7,6,4,7,7,7,4,10,9,9、總寬 76（Flash 76）。tim 的標準：寬度一樣即可，不要求逐像素相同。

## 0.8.0.26354 — 2026-11-26（不換行空格 `&nbsp;` 的自動換行規則）

小幫手仍是 **1.4.1**。

- **Windows 上許願池對話框多一行、「個摩」錯位**（26353 驗 Windows 時發現，tim 要求 Mac 與 Windows 都驗）：Windows 裝有真正的 SimSun，它的 U+00A0（`&nbsp;`）是全形 1 em（14 px），對話框那 20 個 `&nbsp;` 共 280 px，超過 275 px 的欄寬。真 Flash 32（Wine，裝上同一個 simsun.ttc）把「我要投 + 20 個 `&nbsp;`」留在同一行（掛在欄外），只把「個摩」換到下一行；Timffle 在普通空格後就換行，再把 20 個 `&nbsp;` 硬切成 19 + 1，多出一整行、「個摩」右移 14 px、下一段也被擠低一行。**用真 Flash 量的規則**（`timffle-work/drag-pick-probe/nbspwrap/`，16 種情況 × SimSun/Arial）：`&nbsp;` 之前**永遠不能換行**（中文字或普通空格後面也不行）；之後只有接中文時能換行（沿用 CJK 規則），接英文則黏在一起；行尾的空白串只要含有普通空格，整串（含 `&nbsp;`）都不計寬；只有 `&nbsp;`、緊接在字後面的一串照算寬度，但在行首時不計寬，所以從行首硬切太長的字時會切在 `&nbsp;` 串之後而不是中間。**修正**（`core/src/html/line_wrapping.rs`，只動 SWF 8 以上）：`find_allowed_breaks` 不在 `&nbsp;` 前換行；新的 `trim_hanging` 依上述規則決定量寬時要去掉哪些結尾空白（行首或含普通空格時連 `&nbsp;` 一起去掉），硬切的每個片段也用它量。驗證：Windows 上（SSH 遙控，無頭 Chrome，真 SimSun）16 種 SimSun 情況 26353 只有 9 種和真 Flash 相同，本版 16/16；許願池探針 7 行、行寬 329／28／98 px 與真 Flash 完全相同；Linux（無 SimSun）結果不變（一行 154 px，與無 SimSun 的 Flash 相同）；新增 2 個單元測試，完整 `tests` 4,360 通過、0 失敗。附帶發現（未修）：`getLineMetrics().x` 在 Flash 是 12、Timffle 是 2（欄位 x=10 時），不影響畫面。

## 0.8.0.26353 — 2026-11-26（找不到的裝置字型：英文與空格改用 Flash 的替代字型）

小幫手仍是 **1.4.1**。

- **許願池對話框多出一個「摩」字**（tim 回報：愛心廣場許願池「我要投 [輸入框] 摩」，Flash 沒有那個「摩」；兩邊都是 Mac）：`resource/map/Map_10002.swf` 的那個文字欄是 SimSun 14 px 的 HTML 文字，第二行是「我要投」+ 1 個空格 + **20 個 `&nbsp;`** + 「個摩」，「個摩」兩字在 Flash 裡也在第一行，只是藏在輸入框和箭頭底下。**原因**：Mac 沒有 SimSun，Flash 找不到裝置字型時用它自己的預設字型畫英文和空格（Mac 是 Helvetica、Windows 是 Arial，空格 0.278 em，14 px 下是 4 px），中文另外用系統中文字型；Timffle 把字型名稱原樣交給 Chrome 的 canvas，Chrome 找不到就用它自己的預設字型，空格 0.34～0.35 em，取整後 5 px，21 個空格多 21 px，「摩」就被推到箭頭右邊。這是通用問題：任何指定了使用者沒裝的字型、又靠空格或英文排版的內容都會偏。**修正**（`web/src/ui/canvas_font_renderer.rs` `with_flash_substitute`）：字型不是 CSS 通用家族、瀏覽器也沒有（沿用既有的 `is_installed` 探測）時，canvas 字型字串後面接上 `Arial, Helvetica, sans-serif`，英文與空格由 Flash 同款的替代字型量與畫，中文照舊由瀏覽器的 CJK 後備字型畫（每個 CJK 字型的漢字都是 1 em，不受影響）；已安裝或被系統別名代替的字型不變。驗證：自製與遊戲相同欄位的探針 SWF 逐字印 `getCharBoundaries`（`timffle-work/drag-pick-probe/wishtext/`）：真 Flash 32（Wine）空格 4 px、第二行 154 px；Linux Timffle 修前修後都是 4 px／154 px（SimSun 被 fontconfig 別名成 Noto Serif CJK，走「已安裝」路徑，本來就對）；**tim 的 MacBook**（節點上無頭 Chrome）26352 空格 5 px、第二行 175 px，26353 空格 4 px、154 px；canvas 直接量：Mac 上不存在的字型空格 0.337 em，加替代字型後 0.278 em。沒驗到 Windows：Windows 節點的 exec 回 `custom-env-not-supported`（節點版本 2026.9.8-1 太舊）；Windows 多半裝有 SimSun，走的是「已安裝」路徑，本修正不會改變它。

## 0.8.0.26352 — 2026-11-25（網站自帶 Ruffle 的頁面一律由 Timffle 播放）

小幫手仍是 **1.4.1**。

- **網站自己帶了一份 Ruffle 時，Timffle 沒有接手**（tim 回報：遊戲天堂 i-gamer.net 的頁面交不給 Timffle）。那類頁面在 `<head>` 載入自己的 `ruffle/ruffle.js`（i-gamer 是 2022-11-28 的 nightly，自報版本 `0.1.0`，還沒有 `socketProxy`），遊戲本身只是普通的 object/embed。**原因有兩個，都是上游 Ruffle 兩份不同版本在同一頁互不相認的老問題**：（1）每一版 Ruffle 都把自己的 `PublicAPI` 放進 `window.RufflePlayer`，遇到已經有東西時只在「是自己這個類別的實例」才沿用，擴充功能與頁面的類別永遠不是同一個，於是誰後執行誰就蓋掉對方：在 i-gamer 是頁面的舊 Ruffle 蓋掉擴充功能（頁面上只剩 `local=0.1.0` 一個來源，遊戲用四年前的核心跑）；在本機重現頁（頁面腳本先跑）則是兩邊都不播、embed 原樣留著。（2）頁面的 Ruffle 先裝了假的「Shockwave Flash」外掛（檔名 `ruffle.js`），我們的 polyfill 看到有 Flash 外掛就以為瀏覽器真的支援 Flash、不替換 embed。**修正（tim 決定：一律由 Timffle 播放，不提供切換）**：擴充功能安裝後把 `window.RufflePlayer` 改成存取器（`web/packages/extension/src/page-ruffle.ts`）：頁面之後指派自己的 API 進來時，吸收它帶的設定（頁面值優先；`publicPath` 不收，擴充功能自己載 wasm；`socketProxy` 照原本的規則合併，頁面精確對應在前、擴充功能的在後；`openInNewTab` 永遠是我們的），把它的 `invoked` 設成 true 讓它的 `init()` 不再執行（任何版本都有這個欄位），槽位仍回傳我們的 API；頁面腳本先跑的情況（我們的 API 建在它上面、複製到它的來源與 `invoked`，它甚至可能已呼叫我們的 `superseded()`）則只保留 `extension` 來源、重新武裝我們的 init，並把 `superseded` 換成空函式。核心的 `isFlashEnabledBrowser` 多認一種：檔名 `ruffle.js` 的「Shockwave Flash」外掛是某個 Ruffle 裝的，不是 Flash。驗證：6 個新單元測試（`page-ruffle.test.mjs`：頁面 API 蓋進來、純設定物件、socketProxy 合併、頁面先跑的重新武裝、指派自己或 null 不變、靜音）＋擴充功能全部 339 個單元測試通過；無頭 Chrome + 擴充功能：本機重現頁（真的 i-gamer 2022 ruffle.js + wasm + 頁面設定 `autoplay/quality/publicPath`）26351 兩邊都不播，本版由 Timffle 播（來源只剩 `extension`，`quality: high` 被保留、`publicPath` 沒收）；沒有自帶 Ruffle 的對照頁行為不變；真的 i-gamer 668 頁 26351 是頁面的舊 Ruffle 在播，本版是 Timffle 在播（有 fps 方塊、SWF 50 fps）。限制：頁面的 Ruffle 若在我們載入前就已經把 embed 換成它的播放器，那些元素不會再換回來（擴充功能在 `document_start` 注入，實測兩個順序都沒遇到）；頁面自帶的 Ruffle 比 Timffle 新時也一樣由 Timffle 播。

## 0.8.0.26351 — 2026-11-24（真滑鼠拖曳：判斷位置每幀一次、補回瀏覽器合併掉的滑鼠取樣）

小幫手仍是 **1.4.1**。

- **26350 的拖曳修正在測試框架和 CDP 模擬滑鼠下都對，但在真瀏覽器用真滑鼠仍然不行**（tim 回報：神秘花蕊的蝸牛還是不醒）。查出兩個原因，都只在真瀏覽器裡出現：
  1. **判斷位置更新太頻繁**。Flash 規則是「lockCenter 拖曳用物件上一次渲染時的位置判斷游標下的物件」，26350 把這個位置的快照放在每次 `Player::update`，而瀏覽器每個 60 Hz 動畫 tick 都會呼叫一次 update，所以 24 fps 的影片裡木棒只落後游標 17 ms（應為一幀 42 ms），橫掃時游標還是壓在木棒上，蝸牛收不到。**修正**：快照只在 `run_frame` 結束時做一次，同一個影片影格內的所有滑鼠事件都對同一個舊位置判斷（測試框架一個 tick 就是一幀，所以之前測不出來）。
  2. **瀏覽器把滑鼠取樣合併了**。Chrome 每個動畫幀只送一個 `pointermove`，兩幀之間的取樣收在 `getCoalescedEvents()` 裡；Flash Player 是收到系統的每一個取樣就發一次 `mouseMove`，而判斷游標下物件是每個事件做一次，所以兩幀之間的取樣決定游標能不能「跑出」木棒。**修正**：網頁播放器把合併的取樣依序全部重播（位置用送達事件的 `offsetX/Y` 加上各取樣 `clientX/Y` 的差，因為取樣自己的 offset 在部分瀏覽器不可靠）；Pointer Lock 仍走 `movementX/Y`。注意 `getCoalescedEvents` 只在安全來源（https、localhost）存在，一般 http 遊戲網站的事件沒有這個方法，第一版直接呼叫會在 core 鎖裡丟例外、播放器從此停住（0 fps、`Unable to lock Ruffle core`），已改成先檢查方法存在、沒有就只處理送達的那一個事件。
  驗證：Xvfb 上的可見 Chrome + XTest 真 X 指標（瀏覽器對它做的合併和真滑鼠相同），22 px 木棒掃過 35 px 目標、24 fps、500～750 px/s 三種速度各 3 次：26350 9 次中 3 次碰到目標（0～3 個事件），本版 9 次全部碰到（2～6 個事件）；http 來源（無 `getCoalescedEvents`）9 次全部碰到（1～3 個事件）。完整 `tests` 4,360 通過、0 失敗。**遊戲內驗證**（本地私服 http 來源、Xvfb 上的可見 Chrome、XTest 真 X 指標、WebGPU、24 fps）：按住木棒以 600 px/s 直線掃過蝸牛，三個任務階段各需 2、1、1 趟就前進（蝸牛爬走）；26350 用同樣的真指標掃法蝸牛不醒（tim 實機回報 + 上述掃描數據）。

## 0.8.0.26350 — 2026-11-24（拖曳時的滑鼠判斷順序、九宮格細線）

小幫手仍是 **1.4.1**。

- **拖曳中的物件擋住下面的物件，收不到滑鼠移動**（tim 回報：摩爾莊園「神秘花蕊」用滑鼠按著木棒在蝸牛上繞圈追著牠，原版 Flash 會觸發後續任務，Timffle 不會）：遊戲讓木棒 `startDrag(true)` 並設 `mouseEnabled = false`，蝸牛的動畫只有在蝸牛自己收到 `MOUSE_MOVE` 時才往下播；木棒所在的上層圖層仍是 `mouseEnabled = true`，所以游標壓在木棒上時事件歸給上層圖層。**原因（Ruffle 上游的問題）**：每次滑鼠移動，Ruffle 先把拖曳中的物件移到新的游標位置才判斷游標下是哪個物件，游標永遠在木棒上，蝸牛一次都收不到。真 Flash 32 是用拖曳物件**移動前的位置**判斷，再移動物件，再執行事件處理（處理函式看到的是新位置），所以移動夠快、游標離開木棒原本的位置時，事件會落到蝸牛上。第一版修正（同日稍早）把 AS3 內容一律改成「先判斷、再移動拖曳物件、再發事件」，AS1/2 維持原順序；新測試 `avm2/drag_pick_before_move` 的預期輸出是真 Flash 32（Wine + 模擬滑鼠）逐行錄下的。
  **第二輪（tim：再次確認 AS1/AS2/AS3 的處理方法、自行寫程式撈真 Flash，並檢查修法）**：用 Wine 下的 Flash Player 32 除錯版投影機 + XTest 模擬滑鼠（照 Ruffle 測試的 `input.json` 重播、trace 直接讀 `flashlog.txt`、2 fps 讓事件與影格分得開）量了 17 種組合；AS3 用 Haxe、AS2 用 Rascal、AS1 用 swf crate 自己產生 SWF5（按鈕＋`onClipEvent`，Rascal 做不出）。**真 Flash 的規則**：只有 `startDrag(lockCenter = true)` 會用拖曳物件**上一次渲染時的位置**判斷游標下的物件（`hitTestPoint` 也看那個位置）；AS3 要按著左鍵才如此，放開後仍在拖曳時用新位置（被拿著的物件一直蓋住下面的東西，下面的物件不會閃 rollOver）；AS1/2 不分按鍵狀態，但拖曳的影片片段本身要是按鈕模式（裡面放按鈕的普通片段用新位置；此項 Flash 本身有時序競爭，量 4 次有 3 次如此）；保留抓取偏移的 `startDrag(false)` 一律用新位置；腳本讀到的永遠是新位置；拖曳中每一幀都會重新判斷游標下的物件（滑鼠沒動也會）。**修正改成**：依上述規則決定先判斷再移動、或先移動再判斷；lockCenter 判斷用的是**上一幀結束時**的位置（同一幀內多次移動都對同一個舊位置判斷，與 Flash 相同），不是上一次事件的位置；拖曳中每個 tick 重新判斷。順便修了量到的三個上游問題：AS3 按著物件拖出去時 `mouseOut`／`rollOut` 送兩次、拖回來時順序顛倒、放開時多送一次 `mouseOver`／`rollOver`（AVM2 的 `DragOut`／`DragOver` 與 `RollOut`／`RollOver` 對應同一組事件）；AS1/2 的 `onMouseMove`／`onClipEvent(mouseMove)` 讀到的 `_xmouse` 是上一個事件的位置（滑鼠位置現在在廣播之前更新）；`_droptarget` 落在按鈕上時回按鈕的自動名稱（`/below/instance1`），Flash 回最近的影片片段（`/below`）。驗證：7 個新測試的預期輸出都是真 Flash 32 錄兩次相同（`avm2/drag_released_pick_moved`、`avm2/drag_offset_pick_moved`、`avm2/mouse_out_once_while_pressed`、`avm1/drag_lockcenter_pick_previous`、`avm1/drag_lockcenter_released_pick_previous`、`avm1/drag_offset_pick_moved`、`avm1/drag_button_child_released`；按住的 AS1 按鈕版本因 Flash 自己兩次錄不一樣而不收），加上原本的 `avm2/drag_pick_before_move`；`avm1/hitarea_remove_owner_drag`（`startDrag(false)`）不受影響；`from_gnash/misc-ming.all/DragDropTest`（known_failure）的 Ruffle 紀錄 `output.ruffle.txt` 更新：那個測試一口氣送 10 次點擊、中間沒有任何影格，lockCenter 拖曳的判斷位置因此一直停在起點，點擊落到圓圈上而不是拖曳物件上，多出 3 個失敗項（它的 Flash 期望是手動點擊錄的，中間有影格）；完整 `tests` 4,360 通過、0 失敗。探針工具在 `timffle-work/drag-pick-probe`（不在版本庫）。沒做：lockCenter 按住時 Flash 的 `hitTestPoint` 也看舊位置（Timffle 看新位置）；Flash 每幀的重新判斷比我們晚一幀（它看的是前一幀的渲染）。**遊戲內驗證（本地私服，無頭 Chrome + 擴充功能 + 小幫手，CDP 模擬滑鼠）**：神秘花蕊（地圖 113）按住木棒拖到蝸牛上來回掃動，修正版（26350 建置）第一趟蝸牛就探出殼、開始爬行，追著牠掃到底後放開，木棒直接淡出（程式碼裡只有整段動畫跑完才會這樣，否則彈回原位）；同一套流程用 26349 做五輪對照，蝸牛從頭到尾沒醒、木棒每次彈回。注意蝸牛醒了之後會往左爬，要追著牠掃（遊戲設計如此，不是播放器問題）。

- **九宮格（scale9Grid）視窗出現細橫線**（tim 回報：Timffle Browser 0.1.63-play.1、POCO F8 Ultra，摩爾莊園「寶貝小豬的毛毛樹」視窗底圖有一條橫線）：線在九宮格上排與中排的交界（`MaoMaoTree.swf` 底圖格線 y=83），高 2 像素、透出約 1/4 的背景。**原因**：26348 的九宮格把每一格各用一個矩形 stencil 遮罩畫一次，相鄰兩格的遮罩邊各由自己的矩陣算出（位移還取整到 twip），在非整數縮放下會差一點點，夾在中間的多重取樣點不屬於任何一格，背景就透出來。與 Browser 無關，擴充功能在同樣縮放下也會出現（桌面 wgpu 在 2.625×、0.8×、甚至 3× 都重現）。**修正**：畫面沒有旋轉時，每一格的遮罩邊對齊到目標的整數像素；共用的邊以它在格線中的編號（第幾條直線／橫線）認定，兩格一定拿到同一個值，遮罩剛好拼滿、不重疊也不留縫；旋轉時照舊。第一版是用「座標相差 0.01 像素以內就當同一條邊」來認定，自我檢查時發現兩格算出的邊實際可差到 0.2 像素以上（位移截到 twip 再乘上縮放），對不起來時各自取整，68 個縮放比例中有 11 個反而變成整整一像素的綫，比原本更糟，已改掉。驗證：新測試 `scale9grid_seams`（BitmapData.draw 掃 68 個縮放比例，含手機的 2.142857×、2.625× 與 0.5～4.2× 的掃描，面板內部必須全白；加上舞台以 2.1436× 顯示的整張畫面比對；修正前畫面比對 1,102 個像素不同、第一版在掃描中 11 個比例失敗）；完整 `tests`（imgtests，Vulkan 軟體 GPU）全數通過；`cargo check` wasm 目標通過。手機實機尚未驗證。

## 0.8.0.26349 — 2026-11-07（Adreno 手機在 WebGL 上破圖）

小幫手仍是 **1.4.1**。

- **Adreno 手機在 WebGL 上破圖**（tim 回報：陸版 `http://mole.61.com/` 的「登录」鈕懸停／按住出現雜訊、本地私服首頁整片橫條）：http 網頁沒有 WebGPU，改用 wgpu-webgl；在 Adreno 840（POCO F8 Ultra、Android WebView 158）上只要開多重取樣（畫質中／高）就畫錯——高是雜訊與橫條、中是錯位的直條；畫質低與 Ruffle 自己的 `webgl` 繪製器正常。**原因**：wgpu 的 GL 後端在每個 render pass 結束時用 `glBlitFramebuffer` 把多重取樣 renderbuffer 解析到貼圖，之後立刻把同一個 draw／copy framebuffer 改接到別的 renderbuffer 與貼圖；Adreno 驅動延後執行的 blit 因此讀寫到錯的附件。在手機上用頁面載入前注入的 WebGL 攔截測過：blit 時裁切都是整張（不是裁切問題）、沒有 invalidate；blit 之前或之後加 `gl.flush()` 都會正常。**修正**：`vendor/wgpu-hal`（crates.io 30.0.1，`[patch.crates-io]` 套用）加 `Workarounds::FLUSH_AFTER_MULTISAMPLE_RESOLVE`，顯示卡名稱含 Adreno 時在解析的 blit 後 `flush`；保留多重取樣（同一天先做的「Adreno 不做多重取樣」暫時做法已拿掉）。只依顯示卡判斷，與網站無關。延後解析（26327）在 WebGL 上改回每次都解析的實驗版仍然破圖，不是它造成的。實機驗證（畫質高）：私服首頁、陸版登录鈕一般／懸停正常；按住那張截圖因 USB 斷線沒拍到。另外量到：私服首頁 28 秒內 `renderbufferStorageMultisample` 約 1,700 次（多重取樣緩衝在 GL 上一直重建），是效能問題，沒有處理。

## 0.8.0.26348 — 2026-11-06（main：併入 PRO_bata）

**PRO_bata 併入 main**（tim：將 PRO_bata 併進 main）。下面是 PRO_bata 上原本「未發布」的全部內容，加上 main 的 26345～26347。Loader 的建構時機以 PRO_bata 的版本為準（`enterFrame` 之後建構，取代 26344 的預載步驟做法）；測試 `loader_try_click_root`、`xml_appendchild_swf_v21` 與 `from_shumway/as3-loader/events/loader-events` 採 PRO_bata 的結果。小幫手仍是 **1.4.1**。

- **「Timffle 對 Ruffle 的修補」圖表**（併入 `chart-100` 分支）：合併後在 main 上重跑 Ruffle 的 `stub-report`：4,560 項全部實作、0 缺少、0 空殼（100%）；3D 與網路兩組都是 100%；補齊 799 個 API；黃金答案 47 份。清單多了「外掛先報 Flash 32，網站不收就自動改報 34」。
- **合併時的取捨**：`core/src/player.rs` 自動合併時把 26344 的 `preload_inner` 帶回來，已改回 PRO_bata 的版本，只留 26347 的 `with_version_string`；`Capabilities.version` 的覆寫接到 PRO_bata 新的 `version_string()`。合併後的引擎（`core`、`render`、`web/src`）與 PRO_bata `6b84cc91e` 只差 26347 的版本字串。
- **驗證**：`cargo check -p ruffle_core`、擴充功能單元測試 327 通過；Chrome 155 無頭：陸版 `http://mole.61.com/` 自動改報 34 並載入 `Client.swf`；擴充功能內建播放器 `t0hello` 得到 `WIN 32,0,0,465`。完整的 Ruffle 測試套件沒有在合併後重跑（PRO_bata 上一次是 GT 720 上 4,684 通過、0 失敗）。

### PRO_bata：API 補齊

把 Ruffle `stub-report` 量到的 Flash Player API 缺口補齊到 0 缺少、0 空殼（起點 2026-11-04：4,560 項、354 缺少、421 空殼 = 82.59 %）。每一批附回歸測試；瀏覽器沒有的功能做成「沒有該功能的機器上 Flash 的行為」。細節見 [`docs/CHANGES-FROM-RUFFLE.md`](docs/CHANGES-FROM-RUFFLE.md)「API 補齊」。

- **`flash.text.engine` 照字型的 OpenType 排字（DefineFont4）**：TextLine 用內嵌 CFF 字型時以 `rustybuzz`（新相依，MIT，純 Rust）套用連字、字距、數字與小型大寫功能，規則照真 Flash 32 量（`ligatureLevel` common 開標準連字、uncommon／exotic 再開 dlig；連字每個字元仍一個 atom、寬度平分；字距從中間分給兩個 atom；`kerning` off 不加），新測試 `avm2/fte_opentype_shaping` 與 Flash 逐行相同；`visual/definefont4` 的 "fi" 變成連字字形，但字形邊緣的描繪仍與 Flash 差 1 px，維持 known_failure；TextField、裝置字型、DefineFont3 不變；wasm gzip 後多約 207 KB。
- **`flash.text.engine` 字形對齊像素格（DefineFont4）**：照真 Flash 32 量（低畫質，`BitmapData.draw` 讀墨跡）：TextLine 的裝置原點取整數像素（x.5 往下捨，父物件的原點與行在父物件裡的位移分開取整），每個字形相對行原點的筆位置在 `renderingMode` normal 取整數像素、cff（預設）取 1/4 像素；新測試 `avm2/fte_glyph_pixel_grid` 與 Flash 逐行相同（difftest 黃金 `expected/fte_glyph_pixel_grid.txt`）。`visual/definefont4`（TLF 用的是 normal）與 Flash 不同的像素 746 → 421（色版 2,238 → 1,263），剩下的是 Flash 低畫質光柵器本身在曲線邊緣的差異，仍是 known_failure；CFF 模式的 hinting 與直筆覆蓋規則沒有做。TextField 不變。
- **滑鼠滾輪與觸控板分開處理（網頁版與桌面版）**：Chrome／Edge 的滑鼠滾輪一格原本只有 `delta` 1（Flash 是 3，TextField 一格捲 1 行），現在每格 `delta` ±3、TextField 捲 3 行，與 Flash 相同（實測 Linux Chrome 155）。觸控板的小像素量原本取整成 0，變成很多 `delta` 0 的事件，現在累積到 40 像素才送一次 `delta` ±1，捲的距離和網頁本身差不多。分辨方式見 `docs/CHANGES-FROM-RUFFLE.md`「滑鼠滾輪與觸控板分開換算」。macOS 觸控板的手感待 Mac mini 實測。
- **桌面版滑鼠滾輪一格一個事件、`delta` 3**（原本一格兩個 `mouseWheel`、`delta` 1；Wine 下的真 Flash 32 是一個、±3，TextField 一格捲 3 行）：winit 0.30 的 X11 後端把按鈕 4～7 的按下與放開各算一次捲動——移植上游 winit 的修正（`03dad26c43`，只在 0.31 預覽版），`vendor/winit` 是 crates.io 0.30.13 加這個修正，以 `[patch.crates-io]` 套用；`desktop/src/app.rs` 把 winit 的格數 × 3（Windows 預設每格 3 行）。`timffle/tools/desktop-check/xinput.py` 多了 `wheel`／`key`。私有 Xvfb 實測：修正後桌面版與真 Flash 的事件逐行相同，只拿掉 winit 修正時每格又是兩個。網頁版只檢查程式：Chrome 的像素捲動一格是 `delta` 1（Firefox 的行捲動是 3），列在已知差異表。
- **`Context3D.driverInfo` 只回 API 名稱**（tim 決定）：原本是 `Vulkan (Direct Mode) Vendor=… Version=… Renderer=<顯示卡型號>`，任何 SWF 都讀得到顯示卡型號與驅動版本，可被網站拿來當瀏覽器指紋；改成照 Flash 的寫法只回圖形 API（Flash 是 `DirectX11`／`DirectX9`／`OpenGL`）：wgpu 後端 `WebGPU`、`WebGL`、`Vulkan`、`Metal`、`DirectX12`、`OpenGL`，CPU 轉接器 `Software Hw_disabled=unavailable`（Adobe 文件的軟體字串）；`dispose()` 後仍是 `Disposed`，回歸測試仍固定成 `Dummy Ruffle driver`。
- **`isSupported` 照桌面版 Flash Player 32**（tim 決定）：`Camera.isSupported`、`Microphone.isSupported`、`AudioDeviceManager.isSupported`、`PrintJob.isSupported`、`Capabilities.hasPrinting`（含 AVM1 與 `serverString` 的 `PR`）改成 true——真 Flash 在沒有攝影機、音訊裝置、印表機的機器上都是 true（`isSupported` 描述平台，不是裝置）；裝置清單仍空、`getCamera()`／`getMicrophone()` 仍 null，`AudioDeviceManager.selectedDeviceIndex` 沒有裝置時是 0（原本 -1）。`Worker.isSupported`／`WorkerDomain.isSupported` **刻意維持 false**（沒有真正的背景執行緒）。`PrintJob`：`start()` 不顯示任何東西、回 false（＝使用者按了取消，Flash 32 在 Wine 下按掉「沒有印表機」訊息框與按 Esc 取消列印視窗都量到 false）；量到並實作「同時只能有一個使用中的 PrintJob」：前一個沒 `send()`、`start()` 也沒失敗時 `new PrintJob()` 丟 `IllegalOperationError #2141`（先前報告以為是讀 `paperHeight` 丟錯；逐一量過，五個屬性都不丟錯、都是 0），失敗的 `start()` 與 `send()` 釋放（弱參照，被回收也釋放），之後 `orientation` 是 null；AVM1 的 `PrintJob.start()` 也回 false。新測試 `avm2/printjob_flash32`（`output.txt` 由真 Flash 32 錄兩次相同：一次是沒有印表機的訊息框、一次是取消列印視窗），`camera_microphone_members`、`capabilities_members`、`nofeature_ui_members` 的期望值（Timffle 自己寫的、非 Flash 錄）跟著改；Flash 錄的 `ui_misc_flash32` 因此完全相同，取消 `known_failure`、刪 `output.ruffle.txt`。
- **`audio/aac` 改在音調的固定位置量測**（原本是 `play()` 後固定 800 ms 的 `setTimeout`；計時器在影格之前跑（26335）後，`computeSpectrum` 的時間窗早一個 tick，單聲道 48 kHz 那段落在 AAC 音調振幅起伏大的位置，波形檢查 0.0259 超過 0.025 門檻）：`Test.as` 改成每個影格看 `NetStream.time`，到 0.7 秒（1 秒長的音調）的那一格才 `computeSpectrum`，兩個播放器的擷取點都以媒體時間對齊，與計時器和影格的先後無關；門檻不變。`test.swf` 改由測試框架用 asc 編（`test.toml` 加 `[[compilers]]`，SWF 32）；`output.txt` 用這支 Test.as 在 Wine 下的 Flash Player 32 重錄兩次、相同（6 段都 PASS，與原本的期望值一字不差）。Timffle 在 0.7 秒處 6 段的最大殘差 0.0113～0.0195（原本最差 0.0259）。
- **桌面版第一次編譯與執行驗證**（這台機器沒有 ALSA／libudev 的開發套件、也沒有 sudo：把 `libasound2-dev`、`libudev-dev` 用 `apt-get download` 解到私有目錄，`PKG_CONFIG_PATH` 指過去，連結系統已有的同版執行期程式庫）：`cargo check`／`cargo build -p ruffle_desktop` 通過。在私有 Xvfb 跑測試 SWF、用 XFixes 讀 X 伺服器的游標影像驗證 `Mouse.registerCursor`：16×16 圖、熱點 (2,3) 逐像素相同；**修正**：滑鼠離開視窗再回來時自訂游標被換回系統箭頭（egui-winit 在指標離開時清掉自己的游標快取、回來時重設圖示，而我們只在圖示改變時重新套用；`desktop/src/gui/controller.rs` 多記「上一幀指標是否在視窗內」，進入時也重新套用）。`Stage.mouseLock`：全螢幕外 `#3707`、全螢幕後 `true` 且另一個 X 客戶端的 `XGrabPointer` 回 `AlreadyGrabbed`（指標真的被鎖住）；但 `MouseEvent.movementX/Y` 一直是 0（上游未實作，見下一項）。
- **`JPEGXREncoderOptions.colorSpace` 4:2:0／4:2:2 真的做色度降取樣**：`jpegxr_encode.rs` 加上 jxrlib 的 4:2:0／4:2:2 路徑（downsampleUV 的 (1 4 6 4 1)/16 濾波與對稱邊界、4／8 個色度區塊的兩級轉換與 1D Haar、DC／AD／AC 預測、LP 的 U／V 交錯編碼、CBP 預測與打包、模型權重），不再以 4:4:4 寫出。量到的 Flash 行為：4:2:0／4:2:2 即使 quantization 0 也降取樣（碼流的 scaled 位元為 1，alpha 平面也跟著用 scaled 運算），所以不是無損；無重疊、硬 tile 邊界、整張統一量化與 4:4:4 相同。72 個 Flash 檔（8×8、17×13、1×1、5×3、40×36，梯度與雜訊，不透明與透明，quantization 0／20／50）與 12 個 300×200 檔逐位元組相同（只差 Flash 補的 0）。參考值取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D66JpegXrSub.hx`）。驗證：單元測試 `flash_output_subsampled`、`subsampled_quality`（jxrlib 解回的 PSNR 門檻），SWF 測試 `bitmapdata_encode_jpegxr` 加 4:2:0／4:2:2 的標頭、大小與 7 個 `Loader.loadBytes` 載回（output.txt 為同一支 SWF 在真 Flash 的輸出，61 行全同，不透明檔解出的像素 checksum 也相同）；`loader_jpegxr*`、`display_misc_members` 通過；`cargo check -p ruffle_web --target wasm32-unknown-unknown --features jpegxr`。
- **`MouseEvent.movementX`／`movementY` 真的有值**（以前永遠是 0，滑鼠鎖定等於沒用）：照真 Flash Player 32 量到的規則——沒鎖定時每種滑鼠事件都是 0、自己 `new` 的事件與 `clone()` 都是 0（不複製）、setter 轉成 Number；`Stage.mouseLock` 開著時每次移動送一個目標是 Stage 的 `mouseMove`，`movementX/Y` 是螢幕像素的原始位移（不隨舞台縮放），`localX/Y` 讀 0、`stageX/Y` 是目標的原點，`stage.mouseX/Y` 是這次位移換算成舞台座標，按下／放開／點擊／滾輪的位移與 `mouseX/Y` 都是 0；鎖定的那一刻游標下的物件立刻收到 `mouseOut`／`rollOut`，解除後要等下一次真的滑鼠位置才重新判定。核心新增 `PlayerEvent::MouseMoveRelative`；桌面版用 winit 的 `DeviceEvent::MouseMotion`，X11（只能 Confined）改成「量游標離視窗中心多遠再拉回中心」（X 伺服器對抓住指標的程式每個原始移動事件送兩次）；網頁版在 Pointer Lock 時用 `PointerEvent.movementX/Y × devicePixelRatio`。測試 `avm2/mouseevent_movement`（測試框架新增 `MouseMoveRelative` 輸入與 `mouse_lock` 選項），參考值 `difftest/src/D66Movement.hx` → `difftest/expected-interactive/d66movement.txt`（`drive_movement.py` 在私有 Xvfb 用 XTest 送真的點擊與相對移動；同一個驅動程式也能跑桌面版）。
- **第 1 組（網路）**：`LocalConnection.allowDomain`／`allowInsecureDomain` 真的生效（接收端允許清單、HTTPS 規則、被拒時寄件端收到 `status` level `error`、非字串參數 `ArgumentError #2052`，連線名稱改以建立該物件的 SWF 網域限定）；`Security.allowDomain`／`allowInsecureDomain` 記錄在呼叫端 SWF；`LoaderInfo.sameDomain`／`childAllowsParent`／`parentAllowsChild` 依安全網域與 allowDomain 清單回答，`isURLInaccessible` 未載入時 true（真 Flash 輸出證實）、轉址到別的網域且未授權時 true 並把 `url` 截成來源，`parentSandboxBridge`／`childSandboxBridge` 真的存放（只有各自的一方能設，否則 `SecurityError #2047`），`getLoaderInfoByDefinition` 照發行版 Flash：本機信任沙箱回 null、其餘 `SecurityError`；`Loader.load`／`loadBytes` 重複使用不再標成空殼；`URLLoader.addEventListener` 覆寫、`URLStream.diskCacheEnabled`（永遠 false）。驗證：新測試 `localconnection_allowdomain`、`loaderinfo_security_properties`、`urlloader_urlstream_members`，既有的 localconnection／loaderinfo／loader_reuse 測試通過，`from_shumway/…/loaded-content-properties` 的兩行輸出改成與真 Flash 相同；`cargo check`、`cargo clippy -p ruffle_core`（只剩上游既有的 4 個警告）。
- **第 2 組（系統）：`flash.system.Capabilities` 全部 37 個成員**：26 個空殼 getter、`hasMultiChannelAudio()`、缺少的 `_internal` 與 `cpuAddressSize` 都成為真的實作，AVM1 的 `System.capabilities` 與 AVM2 改讀同一份主機描述（`core/src/system_properties.rs`）。旗標照這個播放器真的有什麼設：Flash Player 固定具備的（音訊、MP3、串流／內嵌影片、內建音訊／影片編碼器、TLS）true；沒有的功能（無障礙、IME、列印、FMS 螢幕分享、偵錯版、Acrobat、觸控、多聲道）照「沒有該功能的機器上 Flash 的行為」回 false。`serverString` 重做成 Flash Player 32 的 31 個欄位與順序（原本少 8 個欄位、`ACC` 相反、`M`／`OS` 編碼兩次）。參考值取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D41Capabilities.hx`：`_internal` 37、`hasMultiChannelAudio` 全 false、`maxLevelIDC` 5.1）。驗證：新測試 `capabilities_members`，既有 `capabilities_resolution`（AVM1／AVM2）、AVM1 `globals_swf5–8`、`native_objects_swf6–8`、`global_proto_decls` 通過；`cargo check`、`cargo clippy -p ruffle_core`（只剩工具鏈既有的 3 個錯誤：`matrix3d_object.rs`、`avm2.rs`，與本批無關）。`Loader.load()` 的「加入子物件時機」空殼需要真 Flash 的時序黃金答案，列為待決。
- **第 2 組（顯示）：`flash.display.Stage` 的 14 個空殼**：`fullScreenSourceRect` 真的生效（全螢幕時只把那一塊舞台等比例放大、置中、黑邊，存的是 Flash 的整數化＋大小夾限副本：最小 302×74、最大 2880×2880、NaN 成 -2147483648）；`mouseLock` 真的鎖定滑鼠（瀏覽器 Pointer Lock API、桌面版 winit 游標抓取；非全螢幕時設值丟 `Error #3707`，離開全螢幕自動解除，使用者按 Esc 也會同步）；`allowsFullScreen`／`allowsFullScreenInteractive` 照播放器的 `allowFullScreen` 設定（Timffle 的全螢幕一律保留鍵盤，所以兩者相同）；`fullScreenWidth`／`fullScreenHeight` 與 `Capabilities.screenResolutionX/Y` 同一個來源；`isFocusInaccessible()` 與 `focus` 依沙箱回答（焦點在呼叫端不能存取的 SWF 時 `focus` 為 null、`isFocusInaccessible()` 為 true）；`colorCorrection` 驗證值（非法字串 `ArgumentError #2008`、null `TypeError #2007`）；`stageVideos` 固定 8 個 `StageVideo`（每次同一個 Vector 與物件）；`wmodeGPU` 只有頁面要求 `wmode=gpu` 且由 GPU 繪圖時才 true。沒有該功能的機器上 Flash 的行為：`colorCorrectionSupport` "unsupported"（不做色彩管理）、`softKeyboardRect` 永遠 (0,0,0,0) 同一個物件（沒有軟鍵盤）、`displayContextInfo` null、`constructor` 讀 null／寫入忽略。參考值全部取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D42Stage.hx`、`D43StageFull.hx`，含實際進全螢幕量 `mouseLock`）。驗證：新測試 `stage_members`（49 行與真 Flash 逐行相同，只有「測試主機拒絕鎖定滑鼠」一行是本機的行為），`focus_stage` 等既有焦點測試通過；`cargo check` core 與 wasm 目標、`cargo clippy -p ruffle_core`（只剩工具鏈既有的 3 個錯誤）；桌面版因這台機器沒有 ALSA 開發檔無法 `cargo check`，winit 的 `set_cursor_grab` 用法照 0.30 文件。
- **第 2 組（系統／網路）：`flash.system.System` 12 項與 `flash.net.SharedObject` 12 項**：`System.totalMemoryNumber`／`totalMemory`／`freeMemory`／`privateMemory` 是真的量測（`core/src/memory.rs`：桌面版、網頁版與測試的全域配置器包一層計數器算出目前配置的位元組；`privateMemory` 取行程大小——網頁版是 wasm 線性記憶體、Linux 是 RSS；三個值都是 4 KiB 的整數倍、`free + total <= private`，與 Flash 相同）；`disposeXML()` 照真 Flash 的做法把節點**以下**的樹拆開（每個子孫失去父節點、自己的子節點清空，節點本身保留子節點清單與屬性；被拆開的節點 `parent()` 回 null，根節點仍是 undefined）；`pauseForGCIfCollectionImminent()` 用 gc-arena 的配置負債估「下次回收有多近」，達到門檻就在這次更新後跑一整個回收週期（NaN 當預設 0.75，任何參數都接受）；`exit()` 瀏覽器丟 `#2018`、非 local-trusted 丟 `#2017`，standalone（桌面版）真的結束播放器（`UiBackend::exit`）；`ime` 是每個播放器一個的 `IME` 物件（由 Rust 建立）；`useCodePage` 與 AVM1 共用同一個旗標（真的影響文字載入的解碼）；`vmVersion` "2.1 sec cyclone"。Flash 在沒有該功能時的行為：`pause()`／`resume()` 是除錯器掛鉤，發行版播放器照常跑（量到：pause 後 enterFrame 照常前進），`processCPUUsage` 是 AIR 專屬、Flash Player 回 0。`SharedObject`：`objectEncoding` 只接受 0／3（其他 `ArgumentError #2008`）並真的切換 `flush()`／`size` 用的 AMF 版本（{a:1, s:"hello"} 的 size AMF3 42、AMF0 52 與真 Flash 相同）；`defaultObjectEncoding` 照 Flash 存任何值、只影響之後建立的物件；`client` 預設是自己、非物件丟 `TypeError #2004`；`fps` 唯寫；`setDirty(null)` `TypeError #2007`；`getRemote()` 需要 rtmp／rtmpt／rtmps／rtmpe／rtmpte／rtmfp 路徑（否則 `Error #2134`，name null `#2007`），同名同路徑同 persistence 給同一個物件，資料只在記憶體、`size` 可用、`flush()` 丟 `#2130`；`connect()` 在本機物件、null 或未連線的 NetConnection 丟 `Error #2139`，已連線的先送 `NetStatusEvent` "SharedObject.UriMismatch"（level error）再丟 `#2139`——Ruffle 沒有 RTMP 伺服器連線，這正是 Flash 對「連不上伺服器的遠端物件」的反應；`send()`、`setDirty()`、`close()` 在沒有連線時沒有東西可傳（Flash 也不報錯，本機物件 `close()` 後 `data` 與 `flush()` 照常）。Flash 在沒有該功能時的行為：`deleteAll()`／`getDiskUsage()` 是 AIR 專屬，Flash Player 對任何 URL 丟 `Error #2014`（null `#2007`）；`preventBackup` 是 AIR/iOS 設定，設定前讀回 null。參考值全部取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D44System.hx`、`D45SharedObject.hx`、`D46SystemExit.hx`）。驗證：新測試 `system_members`、`shared_object_members`（後者 98 行與真 Flash 逐行相同；前者除了 `IME.isSupported`——本機沒有 IME——與記憶體數值只比性質外相同），既有 `shared_object_*`、`system_*`、全部 106 個 `xml*` 測試通過；`cargo check` core 與 wasm 目標、`cargo clippy -p ruffle_core`（只剩工具鏈既有的 3 個錯誤）；桌面版仍因沒有 ALSA 開發檔無法 `cargo check`（`UiBackend::exit` 與配置器那幾行照現有程式碼寫）。
- **第 2 組（E4X）：`XML` 5 缺 + 1 空殼、`XMLList` 5 缺、`flash.xml.XMLDocument.toString` 空殼**：`XML`／`XMLList` 現在像 Flash 的 playerglobal 一樣自己宣告 `AS3::hasOwnProperty`／`propertyIsEnumerable`（ECMA-357 13.4.4.14／13.4.4.30、13.5.4.11／13.5.4.19：XML 的子節點、屬性、`"0"`、`"*"`、`"@*"` 是自己的屬性、prototype 方法不是、只有 `"0"` 可列舉；XMLList 是小於 length 的索引或任一元素子節點的屬性、只有索引可列舉），`XML.prototype`／`XMLList.prototype` 多了自己的 `hasOwnProperty`、`propertyIsEnumerable`（`this` 不是 XML 時 `TypeError #1034`）與 `valueOf`（和 `Object.prototype.valueOf` 是同一個函式）。未公開的 `XML.setNotification(f)` 真的實作：回呼 `(有回呼的節點, 指令, 被改的節點, value, detail)` 沿祖先往上送，指令與 Flash 32 量到的 11 種相同——`nodeAdded`（appendChild／prependChild／insertChild*／新子節點）、`nodeChanged`（以 XML 取代子節點、`replace()`、`setChildren()`：先把其餘同名子節點由後往前 `nodeRemoved`）、`nodeRemoved`（`delete`）、`textSet`（指派字串：目標是新的文字節點，detail 是舊的）、`attributeAdded`／`attributeChanged`（detail 舊值）／`attributeRemoved`、`nameSet`（value 照傳入的字串或 QName，detail 是舊名字；有命名空間的 QName 時 Flash 給新名字）、`namespaceSet`／`namespaceAdded`／`namespaceRemoved`（每個元素一次，子先父後）；回呼丟出的錯誤往外傳、`setNotification` 回 null、非函式 `#1034`。`XMLDocument.toString()`：先 `xmlDecl` 再 `docTypeDecl`（非 null 就 `String()`）再子節點，沒有子節點印 `<>`；`parseXML` 現在會把 `<?xml ...?>` 與 `<!DOCTYPE ...>` 取出存進 `xmlDecl`／`docTypeDecl`（前後的文字各自成為文字節點，和 Flash 的子節點數相同）。參考值取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D47XmlProps.hx`、`D48XmlNotify.hx`、`D49XmlSetName.hx`）。驗證：新測試 `xml_members`（128 行；每一行的期望值都來自真 Flash 的探針），上游 avmplus 一致性測試 `e4x/XML/e13_4_4_30`、`e4x/XML/setNotification`、`e4x/XMLList/e13_5_4_18` 從「已知失敗」變成通過（已取消標記），既有 `xml_notification_bubbling` 等全部 107 個 `xml*`、174 個 `e4x` 測試通過；`cargo check`、`cargo clippy -p ruffle_core`（只剩工具鏈既有的 3 個錯誤）。已知未動：`Object.prototype.hasOwnProperty.call(xml, …)` 在 Ruffle 會拿到綁在 prototype 物件上的 AS3 方法（上游 vtable 查找的既有行為，與 XML 無關）。
- **第 2 組（桌面／無障礙）：`flash.desktop.Clipboard` 7 個空殼、`flash.accessibility.Accessibility` 2 個空殼、缺少的 `flash.debugger.enterDebugger`**：`Clipboard.generalClipboard` 真的實作（格式清單存在 AVM2 狀態、`air:text` 同步到主機剪貼簿；`setData` 接受 text／html／rtf／自訂格式，AIR 專屬的 url／bitmap／file list／file promise list 回 false；`setDataHandler` 讀取時才呼叫；`formats` 每次新 Array、別的程式複製的文字會列成 `air:text`；`clear`／`clearData` 連主機剪貼簿一起清）；`new Clipboard()` 丟 `IllegalOperationError #2178`；**`getData` 只在 `Event.PASTE` 處理函式內允許**，其他時候 `SecurityError #2179`（null 格式先是 `TypeError #1009`），貼上事件內 text 以主機剪貼簿為準、標準格式回副本、自訂格式照 transferMode（原物件／AMF3 副本／不可序列化時 `cloneOnly` 回 null、不認得的 mode `ArgumentError #2008`）。Ruffle 原本不派送 `Event.PASTE`：現在 Ctrl+V／右鍵貼上／網頁版 JS paste 都先對焦點物件派送 `paste`（bubbles）再插入文字。網頁版多了 Flash 外掛的規則：剪貼簿寫入（`Clipboard.*`、`System.setClipboard`）只能在使用者事件（滑鼠、鍵盤）處理期間，否則 `SecurityError #2191`／`#2176`（上游原本寫死不檢查）；standalone／桌面版沒有這條（真 Flash standalone 量到）。`Accessibility.updateProperties()`／`sendEvent()` 在沒有螢幕閱讀器橋接（`Capabilities.hasAccessibility` false）時丟 `IllegalOperationError #2014`——沒有該功能的機器上 Flash 的行為；`enterDebugger()` 是發行版的立即返回。參考值取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D50ClipAcc.hx`，用 `timffle/difftest/drive_flash.py` 送真的點擊；Wine 下送不出貼上事件，貼上內的行為照 AS3 文件）。驗證：新測試 `clipboard_accessibility_members`（150 行，貼上事件之外每行與真 Flash 相同），既有 `edittext_paste_*`（5 個）、`system_members`、`abstract_classes` 通過；`cargo check` core、`cargo clippy -p ruffle_core`（只剩工具鏈既有的 3 個錯誤）。
- **第 2 組（顯示雜項）：`AVLoader.load`、`AVM1Movie.call`／`addCallback`、`BitmapData.generateFilterRect`／`encode`、`DisplayObjectContainer.getObjectsUnderPoint`／`areInaccessibleObjectsUnderPoint`（8 項，其中 encode 的 JPEG XR 分支未完成）**：`generateFilterRect` 照 Flash 的整數化、夾限與各濾鏡的擴張（模糊是 `floor(S[quality]×max(blur,1)+0.75)`，陰影／斜角再加上 `floor(d·cos θ, d·sin θ)` 的平移，ShaderFilter 整張、區域在外面時是 Flash 的 `(134217727,134217727,0,0)` 標記）；`encode` 真的輸出 PNG（透明 RGBA／不透明 RGB、fastCompression）與 JPEG（quality 0～100，>100 `RangeError #2006`），寫進給定 ByteArray 的目前位置，錯誤碼（`#2004`／`#2006`／`#2007`／`#2015`）與 Flash 相同——JPEG XR 仍是空殼（Ruffle 的 jxrlib 只有解碼）；`getObjectsUnderPoint` 改成 Flash 的列舉規則（容器自己也算、SimpleButton 列正在顯示的狀態物件而非按鈕、`hitTestState` 不影響、看不見／被遮住的子樹不算、scrollRect 不裁切），上游兩個已知失敗的 shumway 測試（`getobjectsunderpoint`、`hittesting`）因此變成通過；`areInaccessibleObjectsUnderPoint` 依沙箱回答。沒有該功能的機器上 Flash 的行為：`AVLoader.load()` 丟 `Error #2037`（Flash Player 沒有 AVStream 管線）、`AVM1Movie.call`／`addCallback` 丟 `IllegalOperationError #2014`（AIR 專屬橋接）。參考值全部取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D51DisplayMisc.hx`、`D52DisplayEdge.hx`、`D53BlurRect.hx`、`D54BlurRect2.hx`）。驗證：新測試 `display_misc_members`（125 行，除 PNG／JPEG 長度外與真 Flash 相同），既有 `displayobjectcontainer_getobjectsunderpoint`、35 個 `bitmapdata*`、`avm1movie*`、`loader_loadbytes*`、26 個 `all_classes`、`filters*` 通過；`cargo check` core 與 wasm 目標、`cargo clippy -p ruffle_core`（只剩工具鏈既有的錯誤與警告）。`DisplayObject.scale9Grid` 要做真正的九宮格繪製，留到下一批。
- **第 2 組（顯示小成員）：`InteractiveObject` 4 個空殼、`MovieClip.trackAsMenu`、`Shader.precisionHint`、`ShaderJob.start`（連同 constructor／`cancel`／`progress` 空殼）、`Sprite.startTouchDrag`／`stopTouchDrag`、缺少的 `TransformGestureEvent.GESTURE_DIRECTIONAL_TAP`（10 項）**：`MovieClip.trackAsMenu` 真的生效——在 A 上按下、移到 trackAsMenu 的 B 上放開時，A 先收到 `releaseOutside`、B 再收到 `click`（AVM2 的 `SimpleButton.trackAsMenu` 同一條路），旗標在派送 `click` 時才讀（`mouseUp` 處理函式裡改旗標會影響這次 click，與真 Flash 相同）；順帶修掉上游的一個判斷：兩個以程式建立的物件（character id 都是 0）被當成「同一個時間軸物件」，在 A 按下、B 放開也算 click。`ShaderJob` 真的實作：`start(true)` 立刻跑、`start(false)` 排進佇列，在這一輪腳本結束後（下一幀之前）寫入 `target` 並派送 `ShaderEvent.COMPLETE`（事件帶著 bitmapData／byteArray／vector 其中一個）；`start()` 時就複製 shader 的參數與輸入（之後改參數不影響排隊中的工作）；`progress` 開始前 NaN、排隊中 0、完成 1；`cancel()` 丟掉排隊中的工作（不派送 complete）並把 progress 設回 0；同一個工作第二次 `start()` 一律 `ArgumentError #2172`（完成後、取消後也是）；shader／target 為 null `TypeError #2007`、target 不是 BitmapData／ByteArray／Vector.<Number>（含字串）或 ByteArray／Vector 目標的寬高為 0 `ArgumentError #2004`、影像輸入沒給 `ArgumentError #2164`、固定長度的 Vector `RangeError #1126`；ByteArray 目標照它自己的端序寫入浮點數（原本寫成小端序的原始位元組，預設 big-endian 的 ByteArray `readFloat()` 讀出垃圾），結果長度正好是寬×高×4 個浮點數（原本 wgpu 讀回的緩衝區多出幾列也一起寫進去：2×3 的工作寫了 128 位元組而不是 96）。`Shader.precisionHint` 只接受 `full`／`fast`，其他（含 null、空字串、大寫）`ArgumentError #2004`。沒有該功能的機器上 Flash 的行為：`requestSoftKeyboard()` 在 `needsSoftKeyboard` 為 true 時把焦點移到該物件、永遠回 false（沒有虛擬鍵盤）；`needsSoftKeyboard`／`softKeyboardInputAreaOfInterest`／`accessibilityImplementation` 照存（同一個物件讀回；沒有螢幕閱讀器橋接所以不會被查詢）；`startTouchDrag`／`stopTouchDrag` 在沒有觸控螢幕時任何 touchPointID 都接受、什麼都不拖；`GESTURE_DIRECTIONAL_TAP` 是 AIR 的常數（真 Flash Player 32 讀到 undefined），照 Adobe 的 API 清單補上 `"gestureDirectionalTap"`，版本標記與 playerglobal 32.0 相同（719），Flash Player 內容看不到。參考值取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D58Misc.hx`，用新的 `timffle/difftest/drive_drag.py` 送三次真的拖曳；`D59ShaderQueue.hx`）。驗證：新測試 `display_small_members`（74 行，拖曳與 ShaderJob 的每一行都與真 Flash 相同），既有 31 個 `pixelbender*`、48 個 `mouse*`、11 個 `drag*`、16 個 `simplebutton*`、7 個 `shader*`、`interactiveobject_enabled` 通過；`cargo check` core 與 wasm 目標、`cargo clippy -p ruffle_core`（只剩工具鏈既有的 3 個錯誤）。
- **第 2 組（繪圖）：`flash.display.Graphics` 的 `drawPath`、`drawTriangles`、`drawGraphicsData` 三個空殼（beginShaderFill／lineShaderStyle／readGraphicsData 留到下一批）**：照真 Flash 量到的填色規則重做——同一個 `beginFill` 裡的子路徑分成幾個**群組**各自套 winding：一般指令（moveTo／lineTo／drawRect…）共用一個 even-odd 群組，每次 `drawPath`／`GraphicsPath` 自成一個帶自己 winding 的群組（連續兩次同 winding 的 `drawPath` 合併）、每次 `drawTriangles` 自成一個群組；`drawPath` 的線條永遠不自動閉合（lineTo 的會）。`drawTriangles` 重疊的三角形畫成聯集（不管順時針逆時針；以一致方向＋non-zero 畫）；`uvtData` 長度必須是頂點數的 2 或 3 倍，否則 `ArgumentError #2004`（沒有點陣圖填色也檢查）；點陣圖填色時 UV 把點陣圖貼到每個三角形（填色矩陣忽略、repeat／smooth 照舊），第三個 `t` 值是透視校正（u、v 以 t 加權——量到右邊 t=0.25 時 u=0.5 的分界在 x=33 而非 21），以遞迴細分成仿射小三角形逼近；漸層填色加 uvtData 時什麼都不畫（真 Flash 如此）。`drawGraphicsData` 的 `GraphicsPath` 改走 AS3 的 `drawPathObject()` → `drawPath()`（和 Flash 的 playerglobal 一樣，錯誤堆疊與填色群組規則因此相同）。參考值取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D55Graphics.hx`、`D56Graphics2.hx`、`D57Winding.hx`，像素用 `BitmapData.draw` + `getPixel32` 取樣）。驗證：上游兩個「已知失敗」的 `graphics_draw_path`、`graphics_draw_triangles` 圖像測試現在通過（後者只剩對角線的反鋸齒像素與 Flash 不同，容忍值設在最大差 97 之上、不允許離群點），新測試 `graphics_path_triangles_rules`（52 行，取樣點全部來自真 Flash），全部 12 個 `graphics_*` 測試通過；`cargo check`、`cargo clippy -p ruffle_core`。
- **第 2 組（媒體）：`flash.media.Sound` 8 個空殼、`SoundMixer` 2 缺、`flash.media` 套件函式 2 缺、`Video` 1 缺 + 4 空殼、`VideoStreamSettings` 4 空殼、`H264VideoStreamSettings` 4 缺、`Transform.concatenatedColorTransform`、`ExternalInterface.marshallExceptions`，順帶 `flash.system.AuthorizedFeatures` 3 項（30 項）**：`Sound.extract()` 真的解碼（44.1 kHz 立體聲 32 位元浮點、照 ByteArray 的端序與 `position`、循序游標、其他取樣率換算、解碼器留在物件上逐塊讀不用重解），`loadPCMFromByteArray()` 真的載入（float／short、單／立體聲、任何取樣率，Flash 的 16 位元量化與 `floor(n×44100÷rate)` 長度，錯誤碼 `#2007`／`#2005`／`#2084` 全部量到），`url`／`bytesLoaded`／`bytesTotal`／`isBuffering`／`isURLInaccessible` 是真的值（`url` 在第一個 `progress` 才設、`isBuffering` 從 `load()` 起永遠 true、轉址到別的來源只剩來源），`close()` 真的關串流（下載中的丟掉、可再 `load()`；沒開串流時 `IOError #2029`），`load()` 的事件順序改成 Flash 的（`open`、`progress 0/total`、`progress total/total`、`id3`、`complete`；非 MP3 資料 complete 但 `length` 0；失敗 `open` 再 `ioError`），`SoundLoaderContext` 不再是空殼。`SoundMixer.audioPlaybackMode`／`useSpeakerphoneForVoice` 照桌面版 Flash 存值。`flash.media.scanHardware()`（沒有裝置可列舉）、`avSendToURL()`（null 參數 `#2007`，之後到不了：`AuthorizedFeatures` 不能建構 `#2012`、沒有授權伺服器所以什麼都不授權）。`ExternalInterface.marshallExceptions` 真的雙向轉送例外（網頁版：AS 回呼的錯誤在 JS 丟出、JS 的例外在 `call()` 丟出）。`Transform.concatenatedColorTransform` = 舞台到物件的乘積（不在舞台上時只有自己的）。`Video.videoWidth`／`videoHeight` 是串流畫面的大小（metadata 一到就有、拆掉串流後保留），`clear()` 清畫面不動串流，`attachNetStream(null)` 真的拆掉，`attachCamera()` 照沒有攝影機的 Flash 接受 null。`VideoStreamSettings`／`H264VideoStreamSettings` 照真 Flash 的夾限與驗證（`#2008`／`#1009`）。參考值全部取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D60Media.hx`、`D61Extract.hx`）。驗證：新測試 `media_members`（每一行來自探針，MP3 取樣值只比個數／位置／端序），既有 `sound_*`、`soundchannel_*`、`soundmixer_*`、`netstream_*`、`video_*`、`externalinterface*`、`geom_transform`、`displayobject_transform` 通過；`cargo check` core 與 wasm 目標、`cargo clippy -p ruffle_core`。已知差異（記在 CHANGES-FROM-RUFFLE 的表）：真 Flash 對 PCM 聲音 `extract()` 的開頭十幾框回 0 與它自己的重取樣濾波，404 時先送 `progress`，`NetStream` 的狀態順序（上游既有）。
- **第 2 組（網路）：`flash.net.sendToURL`、`FileReference.cancel`／`download`／`upload`、`FileReferenceList.browse`、`NetConnection.connect` 的非 HTTP 命令、`NetMonitor`（新類別，1 缺）、`ObjectEncoding.dynamicPropertyWriter`、`SecureSocket`（新類別，5 缺）、`Socket.bytesPending`、`URLRequest.useRedirectedURL`（15 項）**：`sendToURL()` 真的送出、回應丟掉（null `#2007`、網路 SWF 用 `file:` `SecurityError #2148`）；`FileReference.download()` 先開存檔對話框再下載並把檔案寫到使用者選的位置（`select`、`open`、`progress`、`complete`；HTTP 錯誤 `httpStatus`＋`ioError #2032`；對話框已開 `#2041`），`upload()` 以 Flash 的 multipart/form-data 版面 POST 選好的檔案（`Filename`、`URLVariables` 各欄、檔案欄、`Upload`；`open`、`progress`、`complete`、`uploadCompleteData`；錯誤順序 `#2007`／`#2007`／`#2085`／`#2037`／`#2007` 全部量到），`cancel()` 讓進行中的傳輸不再回報；`FileReferenceList.browse()` 真的開多選對話框（之前借單檔的用，`fileList` 只會有一個）；`NetConnection.connect("rtmp://…")` 等這個播放器沒有用戶端的命令照 Flash 連不到伺服器的行為（`uri` 保留、非同步 `NetConnection.Connect.Failed`、`protocol`／`call()` `#2126`、空字串 `#2004`）；`NetMonitor.listStreams()` 與 `netStreamCreate` 事件真的追蹤所有 NetStream；`ObjectEncoding.dynamicPropertyWriter` 真的被 AMF 序列化（`writeObject`、`SharedObject.flush`、`LocalConnection.send`、`NetConnection.call`…）呼叫，位元組與真 Flash 相同，回呼丟錯會讓寫入失敗；`SecureSocket` 照沒有 TLS 的平台上的 Flash（`isSupported` false、建構子與 `connect()` `IllegalOperationError #2014`）——這個播放器的 Socket 後面沒有 TLS 堆疊；`Socket.bytesPending` 是還沒 flush 的位元組數；`URLRequest.useRedirectedURL()` 照 Flash 32 只驗證參數、`url` 不變（播放器不記錄轉址後的網址）。參考值取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D62Net.hx`）；對話框開著時 `fileList` 為空陣列取自上游由 Flash 導出的測試。驗證：新測試 `net_members`（127 行），既有 `socket_*`、`filereference*`、`netconnection*`、`*amf*`、`bytearray*`、`localconnection*`、`sharedobject*`／`shared_object*`、`urlloader*`、`netstream*`、`clipboard*` 通過（`avm1/amf0_serde_suite`、`avm1/amf_array_serialization` 是上游既有的 known_failure，乾淨的 HEAD 同樣失敗）；`cargo check -p ruffle_core`、`cargo clippy -p ruffle_core`（只剩上游既有的 3 個錯誤與警告）。
- **第 5 組（媒體：沒有該功能的機器）：`flash.media.Camera` 27 項、`Microphone` 23 項、`MicrophoneEnhancedOptions.autoGain`、`AudioDeviceManager` 4 項、`StageVideo` 10 項、`AVSource.dispose`、`AVStream` 29 項、`AVSegmentedSource` 39 項、`AVURLLoader` 5 項、`AVURLStream` 2 項、`AuthorizedFeatures` 3 項**：全部照「Flash Player 在沒有攝影機、麥克風、音訊輸出裝置選擇、硬體 StageVideo、Primetime 授權的機器上」的行為實作，不再是空殼。攝影機／麥克風：`isSupported` false、`names` 空陣列、`getCamera()`／`getMicrophone()`／`getEnhancedMicrophone()` null（真 Flash 32 在 Wine 下 `getCamera()` 也是 null），`new Camera()`／`new Microphone()` 像其他只能由播放器建立的類別丟 `ArgumentError #2012`，實例成員放的是參考手冊記載的 `getCamera()`／`getMicrophone()` 之後的預設值與範圍檢查（160×120、15 fps、bandwidth 16384、keyFrameInterval 15、motionLevel 50／2000 ms、muted、activityLevel -1；Nellymoser 8 kHz、gain 50、silenceLevel 10／2000 ms、encodeQuality 6、framesPerPacket 2、noiseSuppressionLevel -30、muted、activityLevel -1），複製影格的方法只做手冊記載的 null／大小檢查（#2007／#2015），從不送假影像。`AudioDeviceManager`：`isSupported` false、`audioDeviceManager` 單例、`deviceNames` 空、`selectedDeviceIndex` -1，設值在非使用者動作中依手冊丟 `IllegalOperationError #2176`。`StageVideo`：改成繼承 EventDispatcher，`viewPort`／`zoom`／`pan`／`depth` 真的存放並照手冊檢查範圍（超出丟 `RangeError`「The Rectangle/Point value is not valid.」並保留舊值），`videoWidth`／`videoHeight` 0、`colorSpaces` 空，`attachNetStream`／`attachAVStream` 下一幀送 `StageVideoEvent.RENDER_STATE` 狀態 `unavailable`（不搶走 Video 物件的串流），`Stage` 對新加入的 `stageVideoAvailability` 監聽者在下一幀送 `unavailable`／reason `unavailable`。AV 類別（Primetime HLS/DASH，需要 Adobe 授權伺服器的 `AuthorizedFeatures` 權杖，這個播放器拿不到）：`AVSegmentedSource.load()` 等所有播放操作回 `AVResult.PLAYBACK_NOT_ENABLED`（57），查詢回 null／0，設定值可存取；`AVStream` 播放操作同樣回 57、`playState` UNINITIALIZED、decoder/render 型別 `undefined`；`AVURLLoader`／`AVURLStream.load()` 像真 Flash 32 量到的未授權 `AVLoader.load()` 一樣丟 `Error #2037`，其餘與 URLLoader／URLStream 相同；`AuthorizedFeatures.enableAVURLLoader`／`enableAVURLStream`／`enableMediaPlayerHLSPlayback` 回 false。驗證：新增 `avm2/camera_microphone_members`、`avm2/stagevideo_members`、`avm2/avstream_members` 三組回歸測試，`stage_members`、`media_members`、`abstract_classes` 仍通過。
- **flash.globalization 六個類別全部真實作**（LocaleID、StringTools、NumberFormatter、CurrencyFormatter、DateTimeFormatter、Collator，共 57 個空殼歸零）。Flash Player 把這些交給作業系統的地區服務（Windows NLS／ICU）；本播放器在瀏覽器或桌面殼裡沒有逐地區的 OS 服務，因此把 Flash 會向 OS 讀的資料直接編進程式：`core/src/avm2/globals/flash/globalization/locale_data.rs` 收 22 個地區（en-US/GB/CA/AU、de-DE、fr-FR/CA、es-ES/MX、it-IT、pt-BR/PT、nl-NL、sv-SE、pl-PL、ru-RU、tr-TR、ja-JP、ko-KR、zh-CN/TW/HK）的數字分隔符、貨幣（ISO 碼、符號、小數位、正負版面）、月份／星期名稱、`DateTimeStyle` 的日期時間樣式與一週起始日。要求的地區不在表內時照 Adobe 文件退回：同語言其他地區 → `usingFallbackWarning`（fr-CH → fr-FR）、未知語言 → 播放器預設地區（由 `Capabilities.language` 推得）並回 `usingDefaultWarning`；`LocaleID.DEFAULT`（`i-default`）解析為播放器預設地區。沒有引入 ICU4X（體積與 API 成本太高，見下），只新增 `unicode-normalization`（Cargo.toml 要求 0.1.24，Cargo.lock 解析為 0.1.26；純 Rust，Collator 的 NFKD 分解用）。驗證：新 SWF 回歸測試 `globalization_members`（149 行輸出，en-US／zh-TW／ja／de 範例，逐行對照 Adobe 參考文件的範例）、既有 `collator_flags`、`collator_locale_ids_windows`、`collator_compare_basic`（已更新 `output.ruffle.txt`：é 現在排在 z 之前，與 Flash 的 `output.txt` 一致；忽略變音符號現在真的生效）。
- **第 5 組（網路／媒體／DRM）：`flash.net.NetStream` 4 缺 + 50 空殼、`NetStreamInfo.toString`／`NetStreamMulticastInfo.toString` 空殼、`NetGroup` 21 缺、`NetGroupInfo`（新類別，9 缺）、`GroupSpecifier`（新類別，22 缺）、`flash.net.drm` 的 `DRMManager` 12 缺、`DRMVoucher` 10 缺、`DRMPlaybackTimeWindow` 3 缺、`AddToDeviceGroupSetting`（新類別，3 缺）、`DRMContentData` 5 空殼、`DRMDeviceGroup` 4 空殼、`VoucherAccessInfo` 5 空殼（約 150 項）**：`NetStream` 在這個播放器的 FLV 漸進下載上成為真的實作——`audioCodec`／`videoCodec` 是串流的 FLV 編碼器 id、`decodedFrames` 真的數解碼的影格、`currentFPS` 是最近一秒串流時間內解碼的張數、`bufferLength`／`backBufferLength` 掃描緩衝區裡的 FLV tag 算出來、`bufferTime` 真的擋住開播（緩衝不到設定秒數且下載未完就不播，`NetStream.Buffer.Full` 改在開播那一刻送而不是每個下載區塊一次；斷流後重新緩衝再送一次）、`info` 的 `NetStreamInfo` 帶真的位元組數／緩衝秒數／每秒速率／`droppedFrames`／`metaData`／`xmpData`／`resourceName`，`soundTransform` 真的套到串流的聲音，`close()`／`dispose()` 真的停播、丟掉緩衝、時間歸 0（`dispose` 連畫面一起清），`step()` 在 `inBufferSeek` 下真的前進／倒退 n 張影格（倒退從前一個關鍵影格重解）並送 `NetStream.Step.Notify`，`inBufferSeek` 下的 seek 帶 `description "client-inBufferSeek"`，**資料產生模式**（`play(null)` + `appendBytes`／`appendBytesAction`）真的把位元組餵進 FLV 解析器（`RESET_BEGIN`／`RESET_SEEK`／`END_SEQUENCE` 都照文件），建構子與 `attach()` 照 Flash 要求已連線的 NetConnection（null `#2007`、未連線 `ArgumentError #2126`）；沒有 FMS／RTMFP 的成員照 `connect(null)` 連線上的 Flash：`audioReliable`／`videoReliable`／`dataReliable` 永遠 true（文件：沒有部分可靠性的協定上設 false 會被忽略）、`farID`／`farNonce`／`nearNonce`／`objectEncoding` 取自 NetConnection、`peerStreams` 空陣列、multicast 六個設定以 Flash 的預設值存放、`multicastInfo` 全 0、`publish`／`send`／`receiveAudio`／`receiveVideo`／`receiveVideoFPS`／`attachAudio(null)`／`attachCamera(null)`／`resetDRMVouchers` 沒有伺服器可送、`play2()` 在漸進下載上化成 `play(streamName)`（`stop` 轉場是 `close()`）、`onPeerConnect()` 預設回 true。`GroupSpecifier` 整個是真的資料類別（旗標、bootstrap peer、IP multicast 位址驗證、密碼 SHA-256、`makeUnique` 的 16 個強隨機位元組、`G:` + 十六進位選項的字串版面，`new GroupSpecifier("test")` 與 Flash 一樣得到 `G:0101010c050e74657374`）；`NetGroup` 建構子照參考文件在不是 RTMFP 的連線上丟 `ArgumentError #2126`、其餘成員以「未連線的群組」回答；`NetGroupInfo` 全 0 + `toString`。`flash.net.drm` 照沒有 Adobe Access 模組的 Flash：`DRMManager.isSupported` false、`getDRMManager()` 單例（直接 `new` 是 `#2012`）、每個操作先做參數檢查再非同步送對應的錯誤事件（`drmError`／`authenticationError`／`returnVoucherError`／`addToDeviceGroupError`／`removeFromDeviceGroupError`，`errorID` 3344「Missing Flash Access module」、`drmUpdateNeeded` true）、`DRMContentData` 用位元組建構丟 `IllegalOperationError #2014`、資料類別的 getter 讀存放的欄位。新測試 `netstream_members`（含 FLV 播放、步進、資料產生模式）、`netgroup_groupspecifier_members`、`drm_members`；既有 `netstream_*`／`video_*` 測試照常通過。沒有真 Flash 可量，所有未在文件裡寫明的行為都列在「已知與真 Flash 還不同的地方」。
- **第 2 組（文字）：`flash.text` 的 Font 1 空殼、TextField 2 缺 + 6 空殼、TextRenderer 1 缺 + 3 空殼、TextSnapshot 9 空殼**：`TextSnapshot` 整個成為真的實作（新物件 `TextSnapshotObject` 包住 `display_object::text::TextSnapshot`，`DisplayObjectContainer.textSnapshot` 不再是空殼）——`charCount`、`getText`、`findText`、`getSelected`／`setSelected`／`getSelectedText`／`setSelectColor`（選取狀態記在靜態文字物件上，選到的字後面真的畫出選取色的矩形）、`getTextRunInfo`（每個字一個物件：`indexInRun`、`selected`、`font`、`color`（含 alpha）、`height`、`matrix_a…ty`、`corner0x…corner3y`，座標在父容器空間）、`hitTestTextNearPos`（`maxDistance` 0 要落在字框內，否則取中心點最近的字）；`TextField.mouseWheelEnabled` 真的接到 `EditText` 的滾輪旗標（之前永遠回 true 且不存）、`useRichTextClipboard` 接到複製／剪下／貼上（開著時複製把選取範圍的 Flash HTML 放進剪貼簿的 `air:html`，貼上時讀回並保留格式）、`isFontCompatible` 查內嵌字型（不認識的 `fontStyle` `ArgumentError #2008`）、`textInteractionMode` 桌面版固定 `normal`、未文件化的 `getRawText`／`getXMLText`／`insertXMLText`（純文字、範圍的 Flash HTML、以 HTML 取代範圍並保留格式）；`getImageReference` 回 null（這個播放器不載入 `<img>`，見 CHANGES）；`TextRenderer.antiAliasType`（缺）、`displayMode`、`maxLevel`、`setAdvancedAntiAliasingTable` 照 AS3 參考驗證並存起來（`maxLevel` 只收 3／4／7、`displayMode` 只收 `TextDisplayMode` 的值、表格項目必須是 `CSMSettings`），這個播放器的光柵器沒有 CSM 階段所以不影響繪圖；`Font.enumerateFonts(true)` 列出這個播放器知道的裝置字型（已載入的加上內建名稱 `_sans`／`_serif`／`_typewriter`／日文三種的實作），不再標空殼。驗證：新測試 `text_members`（63 行，含滾輪輸入：`mouseWheelEnabled=false` 時 `scrollV` 不動、改 true 後捲到 4）、`textsnapshot_members`（44 行，用 Loader 載入 `static_text/test.swf` 的 DefineText）；既有 `textfield`（28）、`edittext`（123；`avm1/edittext_ime_focus_lost` 在未改的 PRO_bata 上就已失敗，與本批無關）、`static_text`、`textsnapshot`（gnash AVM1，8）、`clipboard` 測試通過；`cargo check`、`cargo clippy -p ruffle_core`（只剩工具鏈既有的 3 個錯誤）。
- **第 2 組／第 5 組（flash.ui、ByteArray、automation、printing、sampler、sensors）：17 個類別、89 項**：`Keyboard.capsLock`／`numLock` 真的追蹤鎖定狀態（鎖定鍵切換、打字的大小寫與數字鍵盤的按鍵校正，`core/src/input.rs`）、`hasVirtualKeyboard`／`physicalKeyboardType` 與 `Capabilities.touchscreenType` 同一來源；`ContextMenu.clone()`（自訂項目逐一複製、內建與剪貼簿項目組複製、`link` 帶過去）、`link`、`isSupported` true（這個播放器一定有右鍵選單）；`Multitouch` 5 個成員照無觸控主機（`maxTouchPoints` 0、`supportedGestures` null、`inputMode` 驗證 `#2008`）；`Mouse.supportsCursor`、`MouseCursorData` 成為純資料；`ByteArray.atomicCompareAndSwapIntAt`／`atomicCompareAndSwapLength`（單執行緒的比較交換，`#2004`／`#2006`）、`shareable` 存值；`flash.sampler` 17 個函式照 release 版 AVM（沒有取樣器：不動作、計數 -1／0、`getSamples` undefined），`getMemberNames`／`isGetterSetter`／`getSavedThis`／`getLexicalScopes` 用 vtable 與閉包真的反射（新檔 `flash/sampler.rs`）；`GameInputDevice`／`GameInputControl`、`PrintJob`（`isSupported` false、`start()` false、`addPage` `#2057`）、`ActionGenerator`／`Configuration`／`StageCapture`、`Accelerometer`／`Geolocation`（`muted` true、負間隔 `#2004`）、新類別 `GeolocationEvent` 都照「沒有該功能的 Flash」。驗證：新測試 `avm2/ui_members`、`avm2/nofeature_ui_members`，`cargo check -p ruffle_core` 通過。
- **第 2／5 組（系統、Worker）**：`flash.profiler.profile()`／`showRedrawRegions()`（發行版播放器的行為：接受呼叫、什麼都不做）；`flash.system.IME` 6 個空殼照「沒有 IME 的機器」實作（`isSupported`／`Capabilities.hasIME` false：getter 回 `enabled` false、`conversionMode` `"UNKNOWN"`，setter 與 4 個方法丟 `Error #2063`）；`Security.exactSettings`（預設 true，false 時 `SharedObject.getLocal` 改用 Flash 6 的上層網域規則，用過之後再改丟 `SecurityError #2054`）、`Security.disableAVM1Loading`（true 時 `Loader` 載入 AS1/AS2 SWF 在 `contentLoaderInfo` 送 `securityError` `#2111`、Loader 進入錯誤狀態）、`Security.loadPolicyFile()`（記錄網址、http(s) 的 policy 檔只抓一次、不強制）、`Security.showSettings()`（沒有設定面板：照 AIR 一樣沒有效果）；`SecurityDomain.domainID`（呼叫端 SWF 的來源）；新類別 `SystemUpdater`（沒有 DRM 模組與自我更新：`update()` 檢查參數後下一輪送 `status` `DRM.UpdateFailedNotSupported`／`error`，`cancel()` 取消）、`ApplicationInstaller`（只有 `AuthorizedFeatures.createApplicationInstaller()` 能建立而這裡永遠沒有授權：建構子 `#2012`、`install()` 檢查 `mode` 後 `#2014`、digest 兩個靜態方法 `#2014`）與 `ApplicationInstallerMode` 3 個常數、`AuthorizedFeatures.createApplicationInstaller()`（回 null）；第 5 組 Worker：`Worker.current` 是真的 primordial worker（`isPrimordial` true、`state` running、`start()` `#1511`、`terminate()` `#3732`）、共用屬性真的存（AMF3 複本，5 種共享型別以參照）、`WorkerDomain.createWorker()` 回 null（文件寫的「不支援並行」答案）、`listWorkers()` 列出 primordial worker、`MessageChannel` 的佇列／狀態／事件（`send` 複本、下一輪 `channelMessage`、`close` 的 closing→closed 與 `channelState`、關閉後 `#3738`、會卡住的等待立刻丟 `ScriptTimeoutError #1502`）、`Mutex`（鎖定計數、`tryLock` 永遠成功、沒鎖就 `unlock` 丟 `#1514`）、`Condition`（`#1515`～`#1519` 的檢查、`wait(timeout)` 真的暫停 timeout 毫秒後回 true）。驗證：新測試 `system_batch_members`（含 AVM1 SWF 被擋與解除後載入成功）、`worker_members`；`cargo check`、`cargo clippy -p ruffle_core`（只剩上游既有的錯誤）。
- **Stage3D API 補齊（第 4 組，部分）**：`Context3D` 新增 `totalGPUMemory`（真的統計此 context 持有的索引緩衝、頂點緩衝、貼圖、程式的位元組數；建立時加、`dispose()` 時減），`backBufferWidth`／`backBufferHeight`（最後一次成功 `configureBackBuffer()` 的大小，未設定前 0）、`maxBackBufferWidth`／`maxBackBufferHeight`（預設 16384 = 平台上限；設定值夾在「32 或最後一次成功設定的大小」與 16384 之間，`configureBackBuffer()` 超過上限會丟 #3780／#3781，SWF 30 以前 #3669）、`driverInfo`（由 wgpu 轉接器資訊組成 `"<API> (<模式>) Vendor=… Version=… Renderer=…"`，`dispose()` 後回 `"Disposed"`）、`createVideoTexture()`（本播放器沒有硬體影片轉貼圖，`supportsVideoTexture` 為 false，依文件回 `null`）、`dispose(recreate)`（真的釋放 wgpu 端 context 與所有資源，`Stage3D.context3D` 變 null，之後呼叫任何方法丟 Error #3694「The object was disposed by an earlier call of dispose() on it」；`recreate=true` 時以同一 profile 重新請求並在該幀結束時再次派送 `context3DCreate`）；`setSamplerStateAt` 的 anisotropic 過濾器 wgpu 早已套用（`anisotropy_clamp`），移除過時的空殼標記。`IndexBuffer3D`／`VertexBuffer3D`／`Program3D`／`TextureBase.dispose()` 真的丟掉 GPU 緩衝／著色器模組／貼圖（Rc／Box 釋放），之後上傳或綁定丟 #3694。`VideoTexture` 補齊 `attachCamera`／`attachNetStream`／`videoWidth`／`videoHeight`（永遠拿不到實例，見下）。`CubeTexture.uploadCompressedTextureFromByteArray` 的 `async` 參數改成和 `Texture` 一樣（複製資料、setTimeout 上傳、派送 `textureReady`）。驗證：`cargo check -p ruffle_core -p ruffle_render_wgpu` 通過；新增測試 `stage3d_members`（本機容器沒有 GPU，需要 Context3D 的路徑未能在此執行，見 (c)）。
- **flash.text.engine 補齊（ContentElement、GroupElement、GraphicElement、TextBlock、TextLine、TextLineMirrorRegion、TextJustifier、FontDescription、ElementFormat）**：`ContentElement.textBlock`／`groupElement`／`textBlockBeginIndex`／`rawText` 改成真的從元素樹算（GroupElement 插入／移除與 TextBlock.content 會記錄擁有者，GraphicElement 在 rawText 佔一個 U+FDEF）；GroupElement 新增 `getElementAtCharIndex`／`groupElements`／`ungroupElements`／`mergeTextElements`；GraphicElement 的 `graphic`／`elementWidth`／`elementHeight` 真的儲存；TextBlock 新增 `getTextLineAtCharIndex`、`findNext/PreviousAtomBoundary`（UAX #29 字素）、`findNext/PreviousWordBoundary`（UAX #29 字界）、`releaseLineCreationData`、`dump`，`firstInvalidLine`／`lastLine` 真的看行的 validity；`createTextLine（代理的行切割改動讓 Flash 導出的測試失敗，合併時還原，兩個方法仍是空殼）`／`recreateTextLine` 現在一行只放版面的第一視覺行（之前一個 TextLine 會含整段自動換行的文字）、`lineOffset` 當首行縮排、`fitSomething=false` 且放不下時回 null 與 `insufficientWidth`、`tabStops` 真的進版面、`lineRotation` 轉整個 TextLine；TextLine 的 atom 查詢（atomCount、getAtomBounds／Center／IndexAtPoint／IndexAtCharIndex／TextBlockBeginIndex／EndIndex／WordBoundaryOnLeft、getAtomGraphic、getAtomTextRotation、getAtomBidiLevel、hasGraphicElement、totalAscent／Descent／Height、unjustifiedTextWidth、getBaselinePosition）改成從實際字形位置算，新增 `mirrorRegions`／`getMirrorRegion`／`dump` 與真的 `TextLineMirrorRegion`；`TextJustifier.getJustifierForLocale`、`FontDescription.isFontCompatible`／`isDeviceFontCompatible`（查內嵌 CFF 字型／裝置字型）、`ElementFormat.getFontMetrics`（依字型 ascent/descent 與 OS/2 慣例比例）。驗證：`cargo check`；SWF 測試 `fte_members` 待跑（見上）。
- **AMF0 物件參照與 AuthorizedFeaturesLoader**：`ByteArray.writeObject`（AMF0）對同一物件/陣列的第二次出現與循環參照，改為依 AMF0 規格 2.9 寫出 `reference` 標記（0x07）加上「依出現順序」的參照表索引，不再重寫整個物件（原本是 Ruffle 最後一個 `writeObject` stub）；vendored flash-lso 的 AMF0 解碼器參照表改為只收複合物件（匿名/具型別物件、陣列）並標上 ObjectId，`readObject` 讀回同一實例。新增 `flash.system.AuthorizedFeaturesLoader`（本播放器不連 Adobe 授權伺服器：兩個 load 方法非同步派發 `error` 事件、`authorizedFeatures` 永遠 null、null ByteArray 丟 #2007）。驗證：`bytearray_amf0_references`（位元組依 AMF0 規格手算核對）、`authorized_features_loader_members`，既有 `amf` / `bytearray` / `shared_object` 套件維持原狀（`avm1/amf0_serde_suite`、`avm1/amf_array_serialization` 為既知失敗）。（合併時捨棄了 AMF0 物件參照的 commit：它讓 `shared_object_self_ref_avm1` 與 `localconnection_cyclic_args` 失敗；`ByteArray.writeObject` 仍是空殼）
- **第 3 組（文字引擎）：`flash.text.engine.TextBlock` 最後 3 個空殼（`createTextLine`、`recreateTextLine`、`bidiLevel` setter）**：`createTextLine`／`recreateTextLine` 現在真的照 `width` 斷行——一個 TextLine 最多一個視覺行：整段（到下一個明確換行為止）先用後備 EditText 以 `width` 自動換行排版，取它第一行的結尾（最後一個放得下的斷行機會，空白歸前一行）作為這一行的 `rawTextLength`，剩下的留給下一次 `createTextLine`；明確換行字元仍屬於前一行（Flash 錄的 `textline_splitting_basic`／`textline_raw_text_length` 黃金輸出不變）。`textLineCreationResult` 依 Adobe 參考：`success`、`emergency`（`width` 內沒有斷行機會、在字中間硬斷）、`insufficientWidth`（第一個 atom 都放不下且 `fitSomething` false → 回 null）、`complete`（沒有文字了）；`fitSomething` true 時至少放一個 atom。`bidiLevel` 用 `unicode-bidi`（新依賴，純 Rust）做 UAX #9：以 `bidiLevel` 為段落嵌入層級解析每一行，右到左的 run 反轉後交給後備 EditText 繪製，`TextLine.getAtomBidiLevel` 回每個 atom 解析出的層級，atom 的邊界由邏輯位置對應到視覺位置；改 `bidiLevel` 把已斷的行全設為 `invalid`（文件規定）。FTE 的 TextLine 排版寬度不再扣 EditText 的 2 px 邊溝（`width` 就是可用寬度）。驗證：新測試 `textblock_width_splitting`（Noto Sans 裝置字型，寬度由量到的 `textWidth` 推算：兩字／一字放得下、字寬剛好、字中硬斷、放不下＋`fitSomething`、明確換行混合、GroupElement、`recreateTextLine` 重斷、`bidiLevel` 0／1 的層級與視覺順序、負值 `ArgumentError #2004`、改值使行 invalid），既有 `textblock_*`／`textline_*`／`fte_members`／`text_engine_*` 全綠。
- **第 3 組（文字引擎）：`flash.text.engine.TextBlock` 最後 3 個空殼（`createTextLine`、`recreateTextLine`、`bidiLevel` setter）**：`createTextLine`／`recreateTextLine` 現在真的照 `width` 斷行——一個 TextLine 最多一個視覺行：整段（到下一個明確換行為止）先用後備 EditText 以 `width` 自動換行排版，取它第一行的結尾（最後一個放得下的斷行機會，空白歸前一行）作為這一行的 `rawTextLength`，剩下的留給下一次 `createTextLine`；明確換行字元仍屬於前一行（Flash 錄的 `textline_splitting_basic`／`textline_raw_text_length` 黃金輸出不變）。`textLineCreationResult` 依 Adobe 參考：`success`、`emergency`（`width` 內沒有斷行機會、在字中間硬斷）、`insufficientWidth`（第一個 atom 都放不下且 `fitSomething` false → 回 null）、`complete`（沒有文字了）；`fitSomething` true 時至少放一個 atom。`bidiLevel` 用 `unicode-bidi`（新依賴，純 Rust）做 UAX #9：以 `bidiLevel` 為段落嵌入層級解析每一行，右到左的 run 反轉後交給後備 EditText 繪製，`TextLine.getAtomBidiLevel` 回每個 atom 解析出的層級，atom 的邊界由邏輯位置對應到視覺位置；改 `bidiLevel` 把已斷的行全設為 `invalid`（文件規定）。FTE 的 TextLine 排版寬度不再扣 EditText 的 2 px 邊溝（`width` 就是可用寬度）。驗證：新測試 `textblock_width_splitting`（Noto Sans 裝置字型，寬度由量到的 `textWidth` 推算：兩字／一字放得下、字寬剛好、字中硬斷、放不下＋`fitSomething`、明確換行混合、GroupElement、`recreateTextLine` 重斷、`bidiLevel` 0／1 的層級與視覺順序、負值 `ArgumentError #2004`、改值使行 invalid），既有 `textblock_*`／`textline_*`／`fte_members`／`text_engine_*` 全綠。
- **DisplayObject.scale9Grid 真的做 9 格縮放；Stage3D 貼圖有完整 mip 鏈**：`scale9Grid` 不再只是存起來——物件被自己的矩陣縮放時，內容依九宮格分區各畫一次（每區一個仿射變換加上一個矩形 stencil 遮罩，沿用 scrollRect 的裁切機制），四角不縮、上下邊只橫向拉、左右邊只縱向拉、中央雙向拉；旋轉／斜切／3D 的物件、文字、點陣圖、影片、旋轉過或自帶格線的子物件照常縮放（Adobe 參考的規則）。setter 依 Adobe 參考驗證：矩形不在物件 bounds 內（含負尺寸、物件沒有內容）丟 ArgumentError #2004，null 清除。Stage3D：2 的冪次貼圖（Texture／CubeTexture）在 wgpu 建立完整 mip 鏈，`uploadFromBitmapData`／`uploadFromByteArray` 的 `miplevel` 寫入對應層（不存在的層丟 #3669），`createTexture`／`createCubeTexture` 接受 `streamingLevels`，ATF 檔案的每個面、每一層都上傳，`setSamplerStateAt` 的 mipfilter 真的生效（mipnone 綁定只含第 0 層的 view，避免沒上傳的層滲入；無效值 #2008）；`setRenderToTexture` 的 antiAlias 早已由 wgpu 的多重取樣貼圖＋resolve 實作，移除空殼標記。驗證：新測試 `scale9grid_members`（trace，通過）、`scale9grid_render`（BitmapData.draw + getPixel，需要 GPU）、`stage3d_leftovers`（需要 Context3D）；`-- stage3d` 的 38 支測試中 5 支非 GPU 通過、33 支 ignored；`cargo check -p ruffle_core -p ruffle_render -p ruffle_render_wgpu`（含 `--features ruffle_core/jpegxr`）通過。
- **mouse_amf0（flash.ui.Mouse 自訂游標、AMF0 物件參照）**：`Mouse.registerCursor`／`unregisterCursor`／`supportsNativeCursor` 真的生效——`MouseCursorData` 的影格（每張最多 32×32，讀成直通 alpha 的 RGBA）、`hotSpot`、`frameRate` 存進播放器的游標登錄表，`Mouse.cursor = 名稱` 透過新的 `UiBackend::set_custom_cursor` 顯示到宿主指標（網頁版 canvas 的 CSS `cursor: url(data:image/png;base64,…) x y, auto`，多張影格依 `frameRate` 以 `setInterval` 輪播；桌面版 winit `CustomCursor`，只顯示第一張），`auto`／內建名稱或 `unregisterCursor` 正在顯示的游標就回到內建游標；null 參數 `TypeError #2007`，`data` 為 null／空、影格已 dispose 或大於 32×32、名稱是內建名稱 → `ArgumentError #2004`（參考沒寫錯誤碼，見差異表）。`ByteArray.writeObject`（AMF0）的最後一個空殼移除（順帶：AMF0 下 `registerClassAlias` 的實例改寫成 typed object 0x10，讀回是該類別）：重複或循環的複合物件（Object／TypedObject／ECMAArray／StrictArray）依 AMF0 規格 2.9 寫成 `reference`（0x07）＋在「複合物件表」裡的索引（父先於子登記，所以自我參照是 `07 0000`）；讀回時 vendored flash-lso 的 AMF0 解碼器給每個複合物件 `ObjectId(2^32 + 索引)`，AVM2 與 AVM1 反序列化都查回**同一個**實例；AVM1 `.sol` 的「每個值都算一號」編號（真 Flash 寫出的 `shared_object_self_ref` 黃金檔就是這樣）維持不變，兩套編號並存。驗證：新測試 `mouse_register_cursor`（測試宿主 `supportsNativeCursor` false、所有錯誤、游標指定語意）與 `bytearray_amf0_references`（位元組逐一對照 AMF0 規格、讀回 identity），`flash_ui_mouse_cursor`、`-- mouse`、`-- amf`（只剩原本就失敗的 `avm1/amf0_serde_suite`、`avm1/amf_array_serialization`）、`-- bytearray`、`-- shared_object`（含 `shared_object_self_ref_avm1`）、`-- localconnection`（含 `localconnection_cyclic_args`）、`-- netconnection` 全綠；`cargo check -p ruffle_web --target wasm32-unknown-unknown` 通過；桌面版（winit）這個容器沒有 ALSA 無法編譯，未驗證。
- **第 2 組（繪圖：Graphics 剩餘 3 個空殼 + BitmapData.applyFilter）**：`Graphics.readGraphicsData(recurse)` 真的回傳繪圖紀錄（依真 Flash 32 量到的結構：每個填色群組 `[填色, GraphicsPath, GraphicsEndFill]`、該群組內的筆畫接在後面 `[GraphicsStroke, GraphicsPath(nonZero), GraphicsStroke(0)]`、每次 lineStyle 切一段、封閉迴圈從第二段起算並把第一段接到最後、lineTo 填色的筆畫含隱含封閉段而 drawPath 的不含、最後一項是筆畫時補一個 GraphicsEndFill、實心色經 8 位元預乘來回、漸層色 ARGB、點陣圖矩陣 ×4095/4096 且 repeat=true/smooth=false、`bitmapData` 是同一個物件、三次曲線拆成 4 條二次曲線、圓／橢圓／圓角矩形從 (x+w, y+h-ry) 順時針兩段曲線一角，`recurse` 把可見子物件的資料轉進被查詢物件的座標）；`beginShaderFill`／`lineShaderStyle`／`GraphicsShaderFill` 真的執行 Pixel Bender 著色器（第一次繪製時在填色範圍上算一次，結果當成不重複的點陣圖填色；null 著色器 TypeError #2007、沒有位元碼的 Shader ArgumentError #2004；渲染器跑不了著色器時填色登記但畫成透明，不會當掉）；`BitmapData.applyFilter` 的 ShaderFilter 不再限制 sourceRect 必須是整張來源（子矩形先複製到暫存點陣圖再跑著色器，寫到 destPoint）。驗證：新測試 `graphics_read_graphics_data`（254 行，結構行依 Flash 事實）、`graphics_shader_fill`、`bitmapdata_applyfilter_shader`（後兩者需要 GPU，本機未執行），既有 `graphics_*`／`bitmapdata_*`／`shape*`／`drawing*` 測試維持綠燈。
- **第 4 組（Stage3D）：貼圖格式**：`Context3D.createTexture`／`createCubeTexture` 的 `bgrPacked565`、`bgraPacked4444`、`compressed`、`compressedAlpha` 不再是空殼。打包格式存成 RGBA8，但每次上傳都量化成 5-6-5／4-4-4-4 再展開，取樣精度與 Flash 相同；`uploadFromByteArray` 照格式讀每像素 2（打包，小端 u16）、4（BGRA；壓縮格式亦同，執行期壓縮）或 8（半精度浮點，原樣送 GPU）位元組。壓縮格式在轉接器有 `TEXTURE_COMPRESSION_BC` 時真的存成 BC1／BC3（DXT1／DXT5），有 `TEXTURE_COMPRESSION_ETC2` 時存成 ETC2 RGB／RGBA，否則存 RGBA8；`uploadFromBitmapData`／`uploadFromByteArray` 對壓縮貼圖照桌面版 Flash 做執行期 DXT 壓縮（BC 儲存：以新寫的 BC1／BC3 編碼器壓；RGBA8 儲存：編碼再解碼，精度損失一樣），ETC2 儲存（Adobe 文件的「行動平台不支援執行期壓縮」）丟 `ArgumentError #3675`。`Texture`／`CubeTexture.uploadCompressedTextureFromByteArray` 的 ATF 容器完整解析：格式 3／5（RAW_COMPRESSED／RAW_COMPRESSED_ALPHA：DXT、PVRTC、ETC1、ETC2 四筆原始資料，版本 < 3 三筆）、格式 2（COMPRESSED：LZMA 查表 + JPEG-XR 端點重組成 DXT1，與既有 COMPRESSED_ALPHA 的 RGB 半邊相同作法）、格式 0／1／4 沿用；貼圖原生儲存 DXT 時直接上傳 DXT 資料、ETC2 時上傳 ETC2（沒有則 ETC1，RGBA 貼圖用不透明 EAC 區塊包起來），RGBA8 儲存時由新模組 `render/src/compressed.rs` 的 CPU 解碼器（DXT1 含 1 位元 alpha、DXT5、ETC1、ETC2 RGB／RGBA 含 T／H／平面模式與 EAC alpha、PVRTC 4bpp 含 Morton 排序、雙線性放大與 punch-through）解成 RGBA8；錯誤碼照 Adobe 文件：資料太短 `RangeError #3669`、解碼失敗或 ATF 版本高於 SWF 允許（v2 需 SWF ≥ 21、v3 需 ≥ 29）`#3677`、尺寸不符 `#3679`、格式不符（cube／非 cube、檔案沒有該貼圖能收的資料）`#3675`、`miplevel` 超出 `#3674`（之前用 #3669）。wgpu 的貼圖上傳對小於 4×4 的 mip 層與每列未對齊 256 的區塊資料也修正（之前 DXT5 小 mip 會觸發 wgpu 驗證錯誤）。驗證：`cargo test -p ruffle_render --lib compressed`（9 個手算向量的單元測試：565／4444 量化與位元組佈局、DXT1 四色／三色、DXT5 八階／六階 alpha、DXT 編碼往返、ETC1 個別／差分、ETC2 T／H／平面、EAC、PVRTC 單區塊與插值／Morton）、`cargo check` 三個 crate 與 wasm、clippy；新 SWF 測試 `stage3d_texture_formats`（需要 Context3D，本容器無 GPU 未執行）。
- **第 4 組（Stage3D：Context3D 的 configureBackBuffer wantsBestResolution、setRenderToTexture colorOutputIndex、drawToBitmapData）**：Context3D 最後三個空殼做成真的：`configureBackBuffer()` 的 `wantsBestResolution`／`wantsBestResolutionOnBrowserZoom` 依視埠的縮放係數（`Stage.contentsScaleFactor`，即裝置像素比×瀏覽器縮放）配置較大的後緩衝區並縮回原本的邏輯區域顯示，瀏覽器縮放改變時每幀重新配置；`setRenderToTexture()` 的 `colorOutputIndex` 1～3 做成多重繪製目標（wgpu 一個 render pass 最多四個色彩附件，AGAL 片段程式的 `oc0`～`oc3` 各對應一個輸出，`oc4` 以上照 Flash 丟 #3760），範圍外 #3770、baseline 系列 profile #3779、大小或位元深度不同 #3761；`drawToBitmapData(destination, srcRect, destPoint)` 用 GPU 紋理複製把後緩衝區（不是正在顯示的前緩衝區）搬進 BitmapData，走 `BitmapData.draw()` 同一條 GPU→CPU 同步路徑，不縮放、超出部分裁掉，`srcRect`／`destPoint` 超界或 NaN 丟 #3802，context 已 dispose #3694、BitmapData 已 dispose #2015；順便讓只呼叫 `clear()` 沒畫三角形的幀在 `present()`／`drawToBitmapData()` 前真的清掉（原本的 clear 是延遲到下一個 render pass）。驗證：`cargo check -p ruffle_core -p ruffle_render -p ruffle_render_wgpu -p naga-agal`、`cargo check -p ruffle_web --target wasm32-unknown-unknown`、`cargo test -p naga-agal`（新增 `test_multiple_color_outputs` 快照：三個輸出、補零到四個、裁到一個、`oc4` 錯誤）、clippy；SWF 測試 `stage3d_context_leftovers` 需要 GPU，在這台沒有 GPU 的機器上被跳過，預期輸出依 Adobe 文件語意寫成。
- **真 Flash 驗證（媒體／網路）**：用 Flash Player 32 逐項量過推定的錯誤碼與行為後改正：`new Camera()`／`new Microphone()` 不再丟錯（得到沒有裝置、一律回 0／null 的物件）、`selectedDeviceIndex` 超出清單是 `RangeError #1125`；`StageVideo` 的範圍錯誤是 `#2004`／`#2006`、zoom 上限 16、可用性事件每幀只送一次；AV 類別的回傳碼（17／6／0／57／19／21、移除插入回 null）、`AVURLLoader.stream`、`AuthorizedFeaturesLoader` 的 `#3727`；`maxPauseBufferTime` 預設 600、`appendBytes()` 不在資料產生模式丟 `TypeError #2004`、`play2()` 的轉場一律重播、`multicastInfo` null、`NetStreamInfo`／`NetStreamMulticastInfo`／`NetGroupInfo` 的建構子與 `srtt`、播完時 client 的 `onPlayStatus`、漸進下載的位元組統計為 0；`NetGroup`／帶 peer 的 `NetStream` 在非 RTMFP 連線上 `#2129`；`GroupSpecifier` 的字串逐位元組與 Flash 相同；DRM 參數檢查。4 個以真 Flash 錄製的新測試（`groupspecifier_options`、`stagevideo_bounds`、`av_drm_arguments`、`netstream_local_events`）
- **Loader 內容的建構時機對齊真 Flash（拿掉最後一個 Loader 空殼「addChild at the correct time」）**：用真 Flash 32 錄了 6 個時序黃金答案（difftest `ltload`、`ltload_orphan`、`ltload_big`、`ltload_grand`、`ltbytes`、`ltbytes_big`，各跑兩次以上相同；探針 `timffle/difftest/src/LTMain.hx` 與 `src/loadtime/`），Flash 是在位元組到齊後的下一個影格、`enterFrame` 廣播**之後**才建構內容（`enterFrame` 時 `content` 仍是 null，`frameConstructed` 時已掛上），內容第 1 幀腳本與該影格的影格腳本一起跑，`exitFrame` 之後發 `init`／`httpStatus`／`complete`；26344 是在影格開始的預載步驟（`enterFrame` 之前）建構。改成 `run_all_phases_avm2` 在 `enterFrame` 之後、construct 階段之前呼叫新的 `LoadManager::construct_parsed`，這樣建構的內容不再跳過下一次 `enterFrame`（`core/src/loader.rs`、`frame_lifecycle.rs`、`player.rs`）。新測試 `avm2/timffle_loader_timing_{load,load_orphan,load_grand,bytes,bytes_big}`（同一批 SWF 的 trace 版，影格以最後一個位元組的影格為基準，`output.txt` 由黃金答案轉出；修改前 5 支都失敗、修改後通過）；`from_shumway/as3-loader/LoaderTest` 因此通過（拿掉 known_failure）；`large_preload_from_url` 的 enterFrame／exitFrame trace 打開，`test.swf` 改用 asc 編、`output.txt` 用 Flash 32 debugger 重錄。仍不同：根 SWF 第一個影格發出的下載，Flash 晚一幀才送達（`loader_events_2` 等 4 支 known_failure 只差這一幀，`output.ruffle.txt` 已更新）。`cargo test -- load` 143 支只有 `loader_duplicate_class` 失敗、`-- avm2/` 1,237 支 13 個失敗都在未修改的基底上一樣。
- **GPU 驗證（GT 720／NVK）**：Stage3D、9 格縮放、著色器填色與 ShaderFilter 的測試第一次在 GPU 上跑，新測試的期望值改用 Wine 下的 Flash 32 錄；修正比 mip 層大的 BitmapData 被拒、CubeTexture side 6 讓 wgpu panic、小於 4×4 的 ATF mip 層解碼失敗（既有的 COMPRESSED_ALPHA 影像測試整張黑）、SWF 32 看不到 `totalGPUMemory`、`drawGraphicsData` 不套用 `GraphicsShaderFill`、沒有位元碼的 Shader 錯誤碼（#2171）、readGraphicsData 要省略著色器填色、`applyFilter(ShaderFilter)` 改照 Flash 量到的寫入範圍（沒有影像輸入的著色器 #2167）；`stage3d -- imgtests,jpegxr` 41／41、bitmapdata 64／64、graphics 14／14。
- **第 2 組（顯示）：`BitmapData.encode(…, JPEGXREncoderOptions)`——最後一個 BitmapData 空殼**：Rust 只有 JPEG XR 解碼器，所以寫了 Timffle 自己的純 Rust 編碼器（`core/src/avm2/globals/flash/display/bitmap_data/jpegxr_encode.rs`，照 ITU-T T.832 參考軟體逐步實作：色彩轉換、無重疊的兩級轉換、量化、DC／LP／AC 與 CBP 預測、自適應掃描順序與 VLC 表、flexbits），輸出與真 Flash 32 相同的格式：同樣的容器排法、不透明 24bppBGR、透明 32bppPBGRA 加交錯 alpha 平面、YUV 4:4:4、單一 tile、無重疊；`quantization` 對 QP 的表（0 無損、1–15 為 2q、16–48 為 q+18、49–100 為 q+20）與錯誤檢查順序（矩形 → quantization 超過 100 `RangeError #2006` → colorSpace null `TypeError #2007`／不認得 `ArgumentError #2004` → trimFlexBits 超過 15 `Error #3699`）都是量出來的；`trimFlexBits` 只用在不透明點陣圖（Flash 對透明的忽略）。同樣的像素時，產生的檔案與 Flash 的逐位元組相同（無損、有損、透明、不透明），只差 Flash 在碼流後多補 1～2 個 0。另外 `Loader.loadBytes` 載入不透明的 JPEG XR 時 `transparent` 改為 false（與 Flash 相同），有損透明檔解出顏色大於 alpha 時夾到 alpha。4:2:0／4:2:2 先以 4:4:4 寫出（檔案較大、畫質不差）。參考值取自 Wine 下真 Flash 32.0.0.465（`timffle/difftest/src/D63JpegXr.hx`、`D64JpegXrQp.hx`、`D65JpegXrMap.hx`）。驗證：Rust 單元測試（隨機圖與梯度圖 1×1～300×20 無損逐像素相同、q1／20／50／100 與 trimFlexBits 的 PSNR 門檻、Flash 產生的檔案解得回原圖且我們重新編出同樣的位元組），新 SWF 測試 `bitmapdata_encode_jpegxr`（output.txt 是同一支 SWF 在真 Flash 的輸出，46 行全同），既有 `loader_jpegxr`（含 imgtests）、`stage3d_texture_bytearray`、`display_misc_members`、`jpeg` 測試通過；`cargo check` core 與 wasm 目標（含 `--features jpegxr`）、`cargo clippy -p ruffle_core`（新程式沒有警告）。量測 99.98 %（4,560 項、0 缺少、1 空殼：`Loader.load()`）。
- **修好 API 補齊批次弄壞的上游回歸測試（以真 Flash 錄的輸出為準）**：`DRMManager`、`GameInputControl`、`TextSnapshot`、`TextLineMirrorRegion` 又是抽象類別（`new` 在任何建構子執行前丟 `#2012`、堆疊只有呼叫端；播放器自己的實例由 Rust 建立），`new TextSnapshot()` 不再可建；`flash.automation` 拿掉 API 版本標記（SWF 9 也看得到 `StageCapture`，與 Flash 32 的 playerglobal 相同）；`Context3D.drawToBitmapData` 只收 `destination`（`srcRect`／`destPoint` 是 AIR 25 才有）；`Stage.allowsFullScreenInteractive` 回 false（與 standalone Flash 32 相同）、`colorCorrection` 的錯誤從 setter 本身丟；測試框架把 `System` 的記憶體數字固定，`away3d_advanced_shallow_water_demo` 的黃金圖因為 `generateFilterRect` 與 mip 取樣都已照真 Flash 改正而標成已知差異（附 `output.ruffle.png`）。修好 `abstract_classes`、`all_classes/display3D/swf13`／`swf30`、`automation_classes`、`stage_properties`、`stage_properties2`，以及已知差異檔又對得上的 `all_classes/events/swf30`（`GESTURE_DIRECTIONAL_TAP` 改用 playerglobal 32 的 AIR 標記，Flash Player 內容看不到）與 `from_shumway/flash_net_SharedObject`。
- **flash.globalization 用真 Flash 32 驗證（zh-TW、zh-CN、en-US、ja-JP、de-DE）**：`medium` 日期時間樣式改用 long、Windows 沒有的模式字母（`Q w D F S z Z v`）回 `unsupportedError` 並輸出空白、NumberFormatter 小數位初值 2、`fractionalDigits` 負值回 `illegalArgumentError`、`negativeSymbol` 不可改（`unsupportedError`）、只寫語言時 `noError`、`CurrencyFormatter.parse()` 照正／負貨幣版面嚴格比對（空字串 `illegalArgumentError`、失敗時貨幣字串是空字串）、StringTools 的 null 改丟 `TypeError #2007`、`İ` 小寫成 `i`、連字型 `ﬁ` 大寫不變、Collator 的連字號／撇號與 `æ`＝`ae`、`ß`＝`ss`。新測試 `globalization_flash32`（地區資料仍有 Wine／Windows 差異，標 `known_failure`）。
- **文字成員用真 Flash 32 驗證**：`getXMLText`／`insertXMLText` 改成 Flash 的 `<flashrichtext>` 格式（不是 HTML；非這種文件 `Error #2138`、索引錯誤 `#2005`／`#2006`）、`getRawText` 的段落是 `\n`、`TextRenderer` 的 setter 不再丟 `#2008`（值照 Flash 的讀回規則）、`TextSnapshot.getTextRunInfo` 包含 `endIndex`、`indexInRun` 以行計、沒有版面資訊的字型四角為 0 且 `hitTestTextNearPos` 回 −1、`getImageReference(null)` 丟 `#2007`。新測試 `text_members_flash32`（裝置字型清單與 `<img>` 載入仍不同，標 `known_failure`）。
- **flash.ui／ByteArray 原子操作／automation／GameInput／PrintJob／sampler 用真 Flash 32 驗證**：`atomicCompareAndSwapIntAt` 的索引錯誤改成 `RangeError #1506`、`atomicCompareAndSwapLength` 負長度 `Error #1000`；`ActionGenerator` 收 null、`Configuration`／`StageCapture` 的初值照 Flash（`StageCapture` 拿掉擋住 SWF 9 的 API 版本，上游測試 `automation_classes` 恢復通過）；`GameInput.isSupported` true；`PrintJob.orientation` 唯讀、開始前 `"0"`；`flash.sampler` 全部回發行版播放器的值（`getSamples` undefined、`getSampleCount` −1、`getMemberNames` 等 null）。新測試 `ui_misc_flash32`（列印支援仍不同，標 `known_failure`）。
- **Worker／MessageChannel／Condition／SecurityDomain／SystemUpdater 用真 Flash 32 驗證**：`SecurityDomain.domainID` 改成主機名稱的 SHA-256（64 個大寫十六進位）；`new Condition(null)` 改丟 `ArgumentError #2007`；`wait()` 逾時後 mutex 不再拿回；`receive(true)` 空佇列回 null、`send()` 到 `queueLimit` 時不排入也不丟錯；`close()` 的 `channelState` 改在下一輪送一次；共用屬性每次讀都是新複本、key 可以是 null；`SystemUpdater.update()` 的錯誤碼改成 `#2202`／`#2203`／`#2205`（整個播放器一次一個更新）。新測試 `system_worker_flash32`（Worker 支援度仍不同，標 `known_failure`）。
- **TextBlock 斷行與 bidiLevel、Mouse.registerCursor 用真 Flash 32 驗證**：`createTextLine` 改成 Flash 的斷行機會（連字號、`/`、`?`、`!`、ZWSP 之後可斷，數字與標點內不斷，CJK 字間可斷、避頭尾），行尾空白懸在寬度外；`bidiLevel` 只看奇偶；`registerCursor` 的錯誤碼改成 Flash 的（空向量與負 `hotSpot` `#2008`，內建名稱與 null `data` 接受），`MouseCursorData.hotSpot = null` 丟 `#2007`、`frameRate` 負值讀回 0。新測試 `cursor_textblock_flash32`（`supportsNativeCursor` 由主機決定，標 `known_failure`）。
- **Graphics.readGraphicsData 用真 Flash 32 重錄**：每個填色子路徑報出封閉線段、`drawPath` 後只有隱含封閉段的筆畫不報、填色矩陣的平移取整數像素、焦點比例照 Flash 讀回。新測試 `graphics_read_graphics_data_flash32`（顏色往返與曲線座標捨入仍不同，標 `known_failure`），舊的推定測試 `graphics_read_graphics_data` 的預期輸出隨之更新。
- **合併後回歸修正：`Key.isToggled(Key.CAPSLOCK)`**：播放器自己看過某個鎖定鍵（Caps Lock／Num Lock）按下之後，只跟著那個鍵切換，打出來的字母大小寫不再覆寫它（真 Flash 錄的 `avm1/key_isToggled` 第 7 行又是 true）；還沒看過鎖定鍵時仍由字母／數字鍵盤推斷。
- **`from_gnash/misc-ming.all/NetStream-SquareTest` 已知差異檔更新**：NetStream 的 `NetStream.Buffer.Full` 改成緩衝滿 `bufferTime` 才送（e3ab43250）之後，AVM1 這支測試的 `Buffer.Full` 移到 `Play.Start` 之後，和真 Flash 錄的 `output.txt` 一樣（之前在 `Play.Start` 前面）；`output.ruffle.txt` 只有這 3 行換位置。
- **TextLine 的原點改成 roman 基線（真 Flash 32 量過）**：`getBaselinePosition` 改成真值之後，TLF 把行放在基線上，而 TextLine 還是從欄位左上角畫，`visual/definefont4` 的字整個低了一行；現在備援欄位往左上移動它的文字起點（2 px 邊距＋ascent）再畫，`getBounds`／atom 座標一起換算。真 Flash 在 Wine 下的畫面：墨跡列 31–71／84–117、欄 20–395，Ruffle 現在 31–69／84–117、20–394；上游由 Ruffle 畫的黃金圖是 33–73／87–120、22–396（低 2–3 px、右 2 px），所以這支改成 known failure（黃金圖不動，`output.ruffle.png` 是現在的畫面），等用 Flash 重錄。
- **`stage3d_bitmap` 與水面 demo 的 Flash 黃金圖改在裝了測試字型的 Wine 重錄，容許值縮小**：新腳本 `timffle/difftest/install_test_fonts.sh` 把測試框架的裝置字型（Ruffle 內嵌的 Noto Sans 子集）裝進 Wine prefix，並把 Arial、Times New Roman 等名稱替代過去，Flash 與 Timffle 的裝置字字形和字距相同；水面 demo 的統計面板在錄製用副本顯示框架的值。max_outliers 4500 → 2400、5400 → 4800（剩下的是字的點陣化、換層邊界的精靈與署名圖的反鋸齒）。
- **`stage3d_bitmap` 改用真 Flash 32 錄的黃金圖；Stage3D `mipnearest` 不再混合兩層**：線性過濾配 `mipnearest` 原本用 mip 過濾為 linear 的取樣器（等於 miplinear，縮小 0.6–0.9 倍的貼圖偏糊）；改用 mip 過濾為 nearest 的取樣器，與 Flash 32 相同。黃金圖由 Wine 下的 Flash Player 32.0.0.465 錄製（亂數換成測試框架的同一串、停在第 50 幀的狀態），拿掉 known_failure 與 `output.ruffle.png`；剩下的差異是標題的裝置字型與兩個在換層邊界的精靈。
- **`visual/definefont4` 改用真 Flash 32 錄的黃金圖；TextLine 不再裁切字形**：TextLine 透過備援欄位畫字時會被欄位的裁切框切掉下伸部（`g` 少 2 列），Flash 的 TextLine 不裁切，已改正（墨跡列 31–71／84–117 與 Flash 相同）。黃金圖由 Wine 下的 Flash Player 32.0.0.465 以低畫質錄製（與測試的畫質相同）。仍是 known_failure：Flash 的 TLF 會用字型的連字（"fi"），Timffle 逐字排版；`output.ruffle.png` 已更新。
- **`BitmapData.draw` 套用濾鏡；`away3d_advanced_shallow_water_demo` 改用真 Flash 32 錄的黃金圖**：被畫的物件與它的子物件的 `filters`（模糊、光暈、陰影、色彩矩陣…）現在會畫進去，位置與 Flash 32 相同（新測試 `bitmapdata_draw_filters_flash`；上游 `bitmapdata_draw_filters` 不再是 known failure）；不在舞台上的物件改了濾鏡之後，快取圖會重畫（先前沿用舊的）。水面 demo 的黃金圖由 Wine 下的 Flash Player 32.0.0.465 錄製（滑鼠以 XTest 在同一幀按下、停在第 19 次更新），拿掉 known_failure 與 `output.ruffle.png`；剩下的差異是統計面板、署名圖的反鋸齒與水滴倒影。
- **網頁版 `BitmapData.draw` 套用濾鏡的瀏覽器驗證**：無頭 Chrome 載入 `bitmapdata_draw_filters_flash` 的 SWF，預設的 WebGL2（`wgpu-webgl`，SwiftShader 與 GT 720）與 WebGPU（GT 720）印出的結果和 Flash 32 錄的逐字相同；舊的 WebGL 後端與 canvas 後端從上游起就不支援 `draw()` 畫顯示物件（腳本中止），不是「畫了但沒濾鏡」，文件已更正（見 CHANGES-FROM-RUFFLE 的已知差異表）。
- **三支已知失敗測試現在與真 Flash 相同**：`avm2/matrix3d_recompose_edge_cases`、`from_shumway/…/matrix3d/TransformBasics`、`from_shumway/flash_net_classes` 的輸出已與 Flash 錄的 `output.txt` 逐行相同，取消 `known_failure` 並刪除 `output.ruffle.txt`。
- **`from_shumway/flash_utils_Timer` 改跑 4 個 tick**：計時器在影格之前跑（26335）後，第一個影格在播放器時間 83 ms 才跑；`Timer` 本來就從 `start()` 起算（建立前的時間不算進去），200 ms 的計時器在 start 後 249 ms 的第 4 個 tick 觸發，與以前第 3 個 tick 的相對時間相同，Flash 的 `output.txt` 不變。
- **`Matrix3D.appendRotation` 的 NaN／無限大 pivot**：照 Flash 把 pivot 當成完整的 `T(p)·R·T(-p)` 乘積，pivot 有 NaN 或無限大時整個矩陣變成 NaN（原本第 4 列留著 0,0,0,1）；有限 pivot 的結果不變。`avm2/matrix3d_append_rotation` 與 Flash 的 `output.txt` 相同，取消 `known_failure`。
- **`TextBlock.recreateTextLine` 與 TextLine 子物件照真 Flash**：重建的行回到新行的顯示狀態（位置、縮放、旋轉、3D、alpha、混合模式、遮罩、visible、`cacheAsBitmap`、`opaqueBackground` 歸零，子物件移除、事件監聽者清掉，名稱與父物件保留）；原地重建時後面的行變成 invalid、連結不變，搬到別處時舊串列接起來並讓其後的行 invalid、新位置原本的行被換掉（invalid、斷開連結）；TextLine 現在真的是容器（`addChild` 有效、子物件畫在文字上面，`tabChildren` 固定 false）。`avm2/textblock_recreateline` 與 Flash 相同、取消 `known_failure`；`textblock_line_changes` 仍是已知失敗（`static` 行的情況，已知差異檔更新）。
- **ApplicationDomain：子網域自己先定義的類別不被父網域後來載入的同名類別蓋掉**：名稱查找仍然父網域優先（26292），但找到的名稱若子網域自己也有定義（只會發生在子網域先定義、父網域後來才載入同名定義時），回子網域自己的，與 Flash 相同；`avm2/loader_duplicate_class` 通過，其他 `loader*`、`*domain*` 測試照常通過。
- **`NetConnection.call` 的請求在同一個 tick 送出**：26335 把網路連線的更新移到影格之前後，影格裡排入的 AMF 請求要等到下一個 tick 才送，晚於同一影格送出的 LocalConnection 訊息；現在送出請求改在影格之後（只是發出請求，不影響畫面）。
- **AVM1 NetConnection／LocalConnection 的 AMF0 位元組與 Flash 相同**：巢狀陣列只有小於 `length` 的索引屬性時寫成 strict array（空洞寫 `undefined`；SharedObject 照 Flash 的 .sol 仍是 ECMA array），參考編號照 Flash 只算物件、陣列、Date 與 XML（被序列化的物件本身是 0），不再把數字、字串等也算進去（`vendor/rust-flash-lso` 加 `Amf0Writer::without_primitive_references`）。`avm1/amf_array_serialization`、`avm1/amf0_serde_suite`（追蹤輸出）、`avm1/netconnection_serialize_arrays` 與 Flash 相同，取消 `known_failure`；`amf0_serde_suite` 的 SharedObject 檔仍是已知差異。
- **`avm1/edittext_ime_focus_lost` 對齊 tick**：與 `flash_utils_Timer` 同一個原因（1 fps，計時器在影格之前跑，`setTimeout` 改在下一個 tick 開頭觸發，相對影格的順序不變）；`input.json` 在最後一個輸入法事件前多一個 Wait、`num_ticks` 9，Flash 的 `output.txt` 不變。
- **`NetStream` 的預設值照真 Flash 32（`connect(null)`）**：`bufferTime` 未設時讀 0、小於 0.1（含負數）變 0.1、NaN／無限大變 4294967.295、`play()` 把 0 變 0.1（AVM1 `setBufferTime` 同一套，緩衝實際仍是 0.1，`Buffer.Full` 時機不變）；`audioSampleAccess`／`videoSampleAccess` 讀寫丟 `ArgumentError #2154`；`multicast*` 六個設定讀回 0、設值無效；串流的 `farNonce`／`nearNonce` 是空字串；`MicrophoneEnhancedOptions.autoGain` 設值無效。新測試 `avm2/timffle_netstream_defaults`、`avm1/timffle_netstream_buffertime`（真 Flash 錄）。
- **下載結果送達的影格照真 Flash 32**：請求在某一幀裡發出，結果在那一幀 `exitFrame` 之後才送；在影格之間發出（另一個下載的 `complete` 裡、計時器…）的，等下一幀之後；根 SWF 第一幀發出的，等第 2 幀之後（Loader、URLLoader、URLStream、Sound、AVM1 LoadVars／XML／MovieClipLoader／loadMovie；`loadBytes` 與 NetStream 不受影響）；`enterFrame` 裡呼叫的 `loadBytes` 下一幀才建構；AVM2 Loader 下載的 AVM1 影片加入後立刻 `init`／`complete`；影格之間送給還沒人聽的名稱的 LocalConnection 訊息，下一幀連上的接收端仍收得到。`large_preload_from_url`、`loader_events_2`、`mixed_avm/avm2_loads_avm1_events`、`from_shumway/avm1/moviecliploader` 拿掉 known_failure；70 支既有測試只加了影格數（另 3 支點擊測試的輸入延後一幀）。新測試 `avm1/timffle_request_delivery_first_frame`、`_later_frame`（真 Flash 錄）。
- **同一幀到齊的 Loader、內容名稱與根 LoaderInfo 的事件照真 Flash 32**：幾個 Loader 同一幀到齊時，**後**呼叫 `load()`／`loadBytes()` 的先建構、先收 `init`／`complete`；內容的 `instanceN` 名字在呼叫 `load()`／`loadBytes()` 時就取；根 SWF 的 LoaderInfo 在 `init` 與 `complete` 之間收到一次 `progress`（全部位元組），沒有 `httpStatus`。`from_shumway/as3-loader/events/loader-events` 拿掉 known_failure；新測試 `avm2/timffle_loader_same_frame_order`、`_reload` 與送達影格的 AVM2 探針 `avm2/timffle_request_delivery_first`、`_later`、`_child`（真 Flash 錄）。

## 0.8.0.26347 — 2026-11-06（main）

**Flash 外掛先報 32，網站不收才自動換 34 再載一次**（tim：初次載入用 Flash 32、檔名全平台 `pepflashplayer.dll`、遊戲內版本 `WIN 32,0,0,465`；載入失敗就改用 34 再載入一次，要做成通用的，不要寫死特定網站）。小幫手仍是 **1.4.1**，不必重裝。

- **第一次載入**（新檔 `web/packages/core/src/flash-identity.ts`，`plugin-polyfill.ts` 使用）：外掛名稱 `Shockwave Flash`、描述 `Shockwave Flash 32.0 r0`、檔名在所有平台都是 `pepflashplayer.dll`（26346 依平台給 `.plugin`／`.so`，已拿掉；Linux 也不會再被要求升級）。
- **網站不收 32 時**：網頁讀了外掛版本、把剛放進去的 Flash 內容（有 SWF 網址的 `<embed>`／`<object>` 或 Timffle 播放器元素）在 2 秒內又拿掉、0.5 秒後頁面上沒有任何 Flash 內容、使用者也沒操作過這一頁，就把這個來源記成 34（`sessionStorage` 的 `timffle.flashVersion`，只在這個分頁的工作階段有效）並重新載入一次：描述 `Shockwave Flash 34.0 r0`、檔名同上。只重試一次，34 也不收就不再重載；`sessionStorage` 不能寫時也不重載（避免無限迴圈）。Flash 內容在頁面上待滿 5 秒就停止偵測。不看網址、不針對任何網站。
- **遊戲內看到的版本**（`core/src/system_properties.rs` 的 `version_string`、`player.rs` 的 `with_version_string`、`web/src/builder.rs` 的 `setVersionString`、`internal/builder.ts`）：網頁播放器的 `Capabilities.version`、AVM1 的 `$version` 與 `System.capabilities.version` 改成 `WIN 32,0,0,465`，換成 34 後是 `WIN 34,0,0,465`；影片的播放器版本（`playerVersion`）跟著是 32 或 34。設定裡明確指定 `playerVersion` 時用那個數字。桌面版不變。
- **驗證**：core 單元測試 98 通過（新增 `test/flash-identity.ts`），擴充功能單元測試 327 通過；Chrome 155 無頭實測：陸版 `http://mole.61.com/` 第一次被換成升級頁 → 自動以 34 重新載入 → `Client.swf` 開始載入；台服首頁維持 32、沒有重載；本機測試頁（版本是 32 就把 embed 換掉）同樣自動換 34；擴充功能內建播放器跑 `t0hello` 得到 `version=WIN 32,0,0,465`。**沒驗證**：換成 34 之後影片實際讀到的 `WIN 34,0,0,465`（無頭環境點不開網頁內嵌播放器，程式路徑與 32 相同）、陸版登入與 Socket、Firefox。

## 0.8.0.26346 — 2026-11-06（main）

**兩個網站載入問題**（tim：插件載入後網頁上方的導覽條不見；希望陸版摩爾莊園能載入）。小幫手仍是 **1.4.1**，不必重裝。兩項都對所有網站一樣，沒有針對特定網站的程式。

- **HTTPS 網頁裡用 HTTP 嵌入的框架改用 HTTPS 再載一次**（新檔 `web/packages/extension/src/mixed-frames.ts`，`content.ts` 呼叫）：Chrome 會擋掉 HTTPS 網頁裡所有 HTTP 的 `<iframe>`／`<frame>`（混合內容），畫面上只剩空白。這**不是插件造成的**：沒裝插件的 Chrome 也一樣（實測：台服首頁 `https://mole.61.com.tw/` 的導覽條 `http://mole.61.com.tw/topbar/top_bar.html` 被擋，主控台 `Mixed Content … This request has been blocked`）。現在插件把這種框架的網址改成 `https://` 重新載入；反正原本就被擋，伺服器沒有 HTTPS 也不會更糟。只在插件對該頁啟用時生效。
- **Flash 外掛改報 34.0、檔名照真的 Flash Player**（`web/packages/core/src/plugin-polyfill.ts`）：有些網站把 Flash 32（全球版最後一版，2021 年起停用）一律導到「請升級 Flash」頁，還會檢查外掛檔名是不是 `.dll`／`.plugin`。陸版摩爾莊園 `http://mole.61.com/` 就是這樣，原本裝了插件會跳到 `upgrade.html`，現在能載入到遊戲開始畫面（Chrome 155 無頭實測）。外掛描述改為 `Shockwave Flash 34.0 r0`，檔名依平台：Windows `pepflashplayer.dll`、macOS `PepperFlashPlayer.plugin`、其他 `libpepflashplayer.so`；任何「至少某版本」的檢查照樣通過。SWF 內的 `Capabilities.version` 不變。
- **Ruffle 怎麼認出自己的外掛**：原本靠檔名 `ruffle.js`，現在改看外掛物件上的標記 `Symbol.for("ruffle.plugin")`（`polyfills.ts` 的 `isFlashEnabledBrowser`）；Firefox 的舊路徑改看外掛陣列有沒有 `install`（`content.ts`）。
- **驗證**：擴充功能單元測試 327 通過（新增 `mixed-frames.test.mjs`）。

## 0.8.0.26345 — 2026-11-06（main）

**預設不再允許任何網站使用 Socket 連線**（tim：從現在起不預設放行任何網站，淘米台灣的四個遊戲也一樣，讓使用者自己決定）。小幫手仍是 **1.4.1**，不必重裝。

- **預設清單改成空的**：連線小幫手與自訂 WebSocket 代理兩種方式的「一律允許」清單，預設都不再有摩爾莊園、賽爾號、小花仙、彈彈堂（`mole`／`seer`／`hua`／`ddt.61.com.tw`，各含 http 與 https）。連線小幫手模式下，每個網站第一次要開 Socket 時都會跳出詢問視窗（拒絕（建議）／允許／一律拒絕／一律允許）；自訂代理模式不詢問，要使用者自己把網站加進代理的清單。
- **已安裝的使用者不受影響**（tim：所有已安裝用戶的白名單保留，不清除，只針對新用戶）：存過的清單原樣保留；從沒存過設定的舊安裝，更新時（`runtime.onInstalled` 的 `update`）把它一直在用的八個來源存下來，所以更新後照樣不必詢問。新安裝會寫一個標記 `timffleInstalledDefaultsVersion`，之後的更新不會再補。最早一版只有摩爾莊園兩個來源、又從沒存過版本的清單，照以前的規則補成八個。想移除可以到設定裡刪掉。
- **文字與說明**：設定頁「一律允許」清單下的說明改成「預設清單是空的」（`timffle_options_allowed_help`，36 種語言）；`README.md`、`README.zh-TW.md`、`README.zh-CN.md` 拿掉「淘米台灣的遊戲開箱即用」的標語、功能條目、快速開始的官網步驟與各遊戲的支援表，改寫成一般的 Flash 線上遊戲工具（打開遊戲網站 → 第一次連線時 Timffle 詢問 → 由你選擇），並補上舊版更新的規則；發行包裡的 `helper/README.zh-TW.txt`、`timffle/relay/README.zh-TW.md`（啟動腳本改成帶網站來源參數，例如 `start-relay.sh https://game.example`，原本的 `start-mole.*` 改名為 `start-relay.*`）、`timffle/docs/ARCHITECTURE.md` 與 `timffle/locales/README.md` 同步更新。
- **NOTICE.md**：拿掉與淘米和那四個遊戲名稱相關的聲明（tim：刪除）。
- **驗證**：擴充功能單元測試 325 通過（新增：新安裝只寫標記、舊安裝更新時補存清單且只補一次、存過的設定不動、清單永不被清空）；`tsc`、`sync_locales.py --check`、`rebrand.py --check` 通過；`ask-tests.mjs` 67/67（新安裝）。

## 0.8.0.26344 — 2026-11-05（main）

**修正：`Loader` 載入的內容在下一個影格開始時建構，`init`／`complete` 不會再被內容自己發出的請求搶先**（tim：摩爾報社的書櫃抽屜反覆進入兩次有高機率載不出文件）。`core/src/loader.rs`、`core/src/player.rs`。小幫手仍是 **1.4.1**，不必重裝。

- **現象**：摩爾報社（地圖 45）書櫃的年份抽屜開啟 `TimesArkPanel.swf`；面板的建構子先用 `URLLoader` 去抓 `resource/xml/TimesArk.xml`，年份則由客戶端在 `Loader` 的 `complete` 監聽器裡呼叫 `init(data)` 才交給面板。第二次以後 XML 已在瀏覽器快取，Ruffle 讓它的 `complete` 跑在 `Loader` 的 `init`／`complete` 之前，面板拿到 `null` 年份，`initNews()` 丟 `TypeError #1009`，抽屜是空的（本機私服重現：第三次開抽屜必現，主控台 `Error #1009 … TimesArkPanel/initNews()`）。
- **原因**：Ruffle 在下載回呼（兩個影格之間）就建構載入的內容並跑它的建構子，`init`／`complete` 卻要等下一個影格結束才發，中間隔了一個 tick：Socket／網路／計時器事件（26335 起在影格之前跑）與瀏覽器的 fetch 回呼都可以插隊。真 Flash（`loader_events_2`、`from_shumway/as3-loader/events/loader-events` 的黃金答案）是在位元組到齊後的**下一個影格**才建構內容、同一影格跑它的第一幀、影格結束就發 `init`／`httpStatus`／`complete`，中間沒有別的事件能插進來。
- **做法**：下載（或 `loadBytes`）解析完成時只記成「已解析」（新的 `LoaderStatus::Parsed`，連同 HTTP 狀態與轉址旗標），內容改在下一個影格開始的預載步驟（`LoadManager::preload_tick`，只有影格迴圈 `run_frame` 會建構，測試框架的影格外預載呼叫不會）才建構；之後的流程不變（第一幀、影格結束發 `init`／`complete`）。`loadBytes` 原本用「影格結束後的回呼」建構，改走同一條路。**只套用在 AVM2 的 `Loader`**；AVM1 的 `loadMovie`／`MovieClipLoader` 維持原本時機（它的測試記錄的是舊時序）。
- **測試**：新增 `tests/tests/swfs/avm2/loader_complete_before_child_requests`（子 SWF 的建構子發 `URLLoader` 請求；`Loader.load` 與 `loadBytes` 各一次；期望 `init`、`complete` 都在子 SWF 的資料到達之前——依 Flash 的規則推定，未用真 Flash 錄製）；修正前此測試失敗、修正後通過。`loader_try_click_root` 的輸入多等一個影格再點（內容現在在下一個影格才出現，`num_ticks` 2→3）；`from_shumway/as3-loader/events/loader-events`（known_failure）的 `output.ruffle.txt` 更新成兩個子內容一起在影格開始建構的順序（比之前更接近 Flash 的黃金答案）。`xml_appendchild_swf_v21`（`num_ticks` 1→2）與 `sandbox_type_remote`（2→4）同樣多給影格。`cargo test -- load` 135 支：134 通過，`avm2/loader_duplicate_class` 在未修改的 main 上就失敗（子網域查到父網域的類別，與本次無關）；整個 `avm2/` 1,200 支：1,193 通過，7 個失敗在未修改的 main 上也一樣（上述 1 個、4 個 known_failure，以及補影格前的那 2 個）。`cargo check` core 與 wasm32 `ruffle_web` 通過；clippy 只有既有的 3 個錯誤（`matrix3d_object.rs`×2、`avm2.rs`）。
- **驗證**：本機私服（無頭 Chrome、`wgpu-webgl`）用 26343 重現：第三次開抽屜空白、主控台 `TimesArkPanel/initNews()` 的 `#1009`；26344 連開四個抽屜都有報紙，主控台沒有 `#1009`。

## 0.8.0.26343 — 2026-11-04（main，正式版）

**繪圖後端改為 WebGPU 優先的第一個正式版。** 把 `webgpu` 與 `frame-interp` 兩個測試分支（0.8.0.26327～26342）併入主線 `main`，接續正式版 0.8.0.26326；**實驗性的補幀功能整個拿掉，「顯示幀數」保留**（tim：「現在版本我認為可以放入主線 main 了，但實驗性補幀功能拿掉，顯示幀率可以保留」）。小幫手仍是 **1.4.1**，不必重裝。

- **繪圖後端：WebGPU 優先**（26328）：網頁播放器的渲染器順序從「WebGL2 → WebGPU → WebGL → canvas」改成「**WebGPU → WebGL2** → WebGL → canvas」。拿不到 WebGPU 裝置的瀏覽器（Firefox、Linux 的 Chrome 多數情況、較舊的 Android）自動退回 WebGL2，行為和 26326 相同；選項頁手動選的渲染器仍以使用者為準。WebGPU 幾乎不佔主執行緒（Mac M2 實測主執行緒 99% → 約 20%），Flash 程式邏輯有更多時間可用，解析度放大（Retina）時幾乎不掉幀。
- **混合模式（Overlay、Hardlight 等）的畫法重做**（26327、26328、26331、26332；所有後端適用，畫面不變）：整張舞台的抗鋸齒解析只在真的需要時做，WebGPU 上只解析混合物件需要的那一小塊，每個混合物件的 render pass 少掉一半以上，混合物件讀父層像素不再複製貼圖。摩靈 關卡列表每幀整張解析 217 → 3 次；Mac M2 官方伺服器實測 關卡列表 15.9 → 24 幀（滿速）、Retina 8.7 → 22.9 幀。
- **WebGPU 的兩個擋路問題修好**（26329、26330）：`BitmapData.draw` 之後再用 CPU 讀像素（`getPixel`、`copyPixels`、`hitTest`…）在瀏覽器 WebGPU 上會讓整個分頁卡死 → 補上同步讀回（`OffscreenCanvas` 快照，結果逐位元相同）；Mac／Windows 真 GPU 上 PixelBender 混合模式（`BlendMode.SHADER`）把整個播放器畫黑（`Bgra8Unorm` 與 `Rgba8Unorm` 不能複製）→ 修好。PixelBender 濾鏡在 WebGPU 上原本整個畫成空白（上游既有問題）也一併修好（26328）。
- **畫面時序改為 Flash 的做法**（26335）：每個動畫幀改成「先跑 Socket／網路／計時器事件，再跑遊戲幀」，畫出來的永遠是一個完整幀跑完的狀態。26316 加的「幀與幀之間的 goto 先不畫」補丁（及 26334 的限縮）因此移除；摩靈 物件放上去第一幀沒上色、摩摩大賽車 每秒只畫 1 張，兩個問題都由這一個順序改動解決。補幀關閉時 242 個回歸 SWF 的截圖與 trace 和 26332 完全相同（26335 驗證）。
- **新增「顯示幀數」**（彈出選單與設定頁各一個勾選框，36 種語言；`web/packages/core/src/internal/ui/fps-overlay.ts`）：勾起來後遊戲角落出現半透明小方塊，大字是每秒實際畫出的張數，小字是遊戲本身的幀率與螢幕更新率（例如 `SWF 24 · 60 Hz`）；每 0.5 秒更新；只有把手會接滑鼠，拖到任一角落會記住；把手連點兩下多顯示一行「上一秒遲到的動畫幀百分比」。開關即時生效，不用重新載入，也不會讓「重新載入分頁」按鈕亮起。頁面設定 `showFps`（`window.RufflePlayer.config`）也可以開。
- **移除實驗性補幀**（26333～26342 的功能）：拿掉核心的 `interp` 模組與各繪圖點的可見內容計數（`core/src/display_object.rs` 等 8 個檔案回到 webgpu 分支的版本）、`RenderContext.interp`、`Player::frame_interpolation`／`wants_interpolated_render`／`interp_stats`；`web/src/interp.rs` 換成只算幀數的 `web/src/fps.rs`；播放器設定 `frameInterpolation`／`frameInterpolationFps`、公開 API `frameInterpolation` setter、`set_canvas_visible`（捲出視窗外的判斷）全部移除；擴充功能的「（實驗性）補幀功能」開關、「補幀」選單、自訂 fps 欄位與 `frameInterpolationEnabled` 設定移除，7 個相關文字從 36 種語言刪掉（`timffle_options_show_fps` 保留）。補幀之外的改動（tick 順序、`render_count`）保留。
- 其餘細節、數字與量測工具見下面 26327～26342 各節（測試版紀錄，照原樣保留）。
- **驗證**：`cargo check` core 與 wasm 目標通過；`web/src/fps.rs` 單元測試 2 項；擴充功能型別檢查與單元測試 320 項通過；`sync_locales.py --check`、`rebrand.py --check` 通過。本機私服冒煙測試（無頭 Chrome，這台機器拿不到 WebGPU、自動退回 `wgpu-webgl`）：登入、建角後進世界、走路都正常，幀數框顯示 `24`／`SWF 24 · 60 Hz`，主控台只有既知的良性錯誤，沒有 panic。242 個回歸 SWF 未重跑（本版只移除補幀）。
- 正式版 ZIP：`timffle-chrome-0.8.0.26343.zip`，sha256 `f0bcd20f237a598e7020d4eb167229d24aaefd286552557ec523130c2ab33f1b`；商店包 `timffle-chrome-store-0.8.0.26343.zip`，sha256 `d23a56dedb66540a26d6c6c0becfe296ee6214b11541ba696752a8a10475f971`（皆由標籤 `v0.8.0.26343` = `73426cee6` 的乾淨工作樹建置）。

## 0.8.0.26342 — 2026-11-04（frame-interp 分支，測試版）

**補幀只在畫面裡真的有東西在動時才多畫**（tim：「如果改成只有在遊戲視窗畫面中的才補幀會不會有更好的幫助」→ 量過之後改成這樣）。`core/src/display_object.rs`、`core/src/player.rs`、`web/src/lib.rs`、`web/packages/core/src/internal/player/inner.tsx`。

- **背景**：畫面外的物件本來就不會畫（Ruffle 以舞台可見範圍剔除葉子物件），所以「只補視窗內的物件」省不到什麼；補幀真正的成本是每張額外畫面都整個舞台重畫一次。但之前「要不要多畫一張」只看「上一幀有沒有任何物件改過位置／透明度」，看不見的東西在動（舞台外的預載動畫、隱藏選單的補間、沒被畫出來的物件）也會讓每個 rAF 都整張重畫。
- **做法**：每一幀自己的那張畫面在畫的時候，記錄「有沒有通過可見範圍剔除、而且位在被內插的物件（自己或祖先）底下的內容被畫出來」（形狀、點陣圖、文字、影片、變形形狀、cacheAsBitmap 的快取圖、MovieClip 自己的繪圖都算）；只有這一幀有這種「看得見的移動」才會畫額外的補幀畫面。計算只在真的有內插的物件底下才做，補幀關閉時完全不經過這段。
- **捲出視窗外也不補**：播放器元素被捲到瀏覽器視窗外（`IntersectionObserver`）時不畫額外畫面，影片本身照常跑、照常畫自己的幀，捲回來立刻恢復。
- **幀數浮動視窗的除錯列**（把手雙擊）多了統計：`chg 改過的幀/總幀 · vis 有可見移動的幀/總幀 · obj 改過的物件/被內插的物件/可見內容 · step≤½px ≤1px`。
- **量到的數字（本機私服、GT 720、固定 60）**：登入頁 570 幀裡只有 297 幀有看得見的移動（52%）；選伺服器頁 192 幀裡 0 幀（每幀都有東西在改，但全都看不見）；世界待機 30 秒兩次分別是 720 幀裡 402 幀（56%）和 688 幀（96%，剛建好角色、寵物在跑）；走路 312 幀裡 307 幀（98%）。沒有可見移動的幀以前都會多畫，現在不畫；有移動的幀照補。每幀最大的步距都超過 1 px，所以「步距太小不補」這條沒必要做。
- **驗證**：標準測試 SWF 固定 60：60 fps、40 張裡 30 個離格位置、精靈切換 0 混色、跳躍 {0,300}（跟 26341 一樣）；私服世界捲出視窗外→補幀耗時 0.0 ms、捲回→3.8 ms 恢復；補幀關閉時畫面 12 fps 格線上。沒有重跑 242 支 SWF 的回歸（關閉補幀時新程式碼只多了幾個不做事的判斷）；Mac 實機未測。
- 測試版 ZIP：`timffle-chrome-0.8.0.26342.zip`，sha256 `86173f8416f2b0fc03e301648cbb3a948be2c763802b573fa13036abe61644cc`（由 `6eae969e9` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26341 — 2026-11-04（frame-interp 分支，測試版）

**補幀再修兩個問題**（tim：登入時衣服一件一件飛向玩家；摩爾城堡的龍坐騎動作異常）。`core/src/display_object.rs`。

- **轉動的物件不再忽大忽小**：之前補幀把矩陣的 a/b/c/d 直接線性內插，物件一幀轉 60° 時，中間畫面會縮小到 cos(30°)≈0.87 倍，像龍這種四肢、翅膀不停轉動的東西就會看起來抖動、變形。現在改成 Flash 自己的分解方式（旋轉角、x 縮放、y 軸斜角、y 縮放）各自內插再組回矩陣，轉動時大小不變。一幀內轉超過 90°、縮放比超過 2 倍、左右翻面（行列式變號）仍視為切換、不補。
- **剛放上去的物件要在畫面上連續出現兩幀之後才補**（原本一幀）：換裝的衣服部件常是先放在 (0,0) 一幀、下一幀腳本才定位，之前這一步被當成「移動」補出一段飛行；現在不補。
- **驗證（本機，標準 SWF 連拍 40 張、量每個像素的變動）**：龍坐騎 1350130 的向量動畫，26339 開補幀比關閉多 55% 的不穩定度（9.59 對 6.18），26341 開關相同（7.27 對 7.12）；每幀重建／翻面／轉 100° 的測試 SWF 仍然全部正確，一般移動照常補幀（54/60）。
- 測試版 ZIP：`timffle-chrome-0.8.0.26341.zip`，sha256 `ae43bc5c21e35253877f60a292f271c227db2de63eb1da3bd6b5cef5d073dd6f`（由 `c8af92df4` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26340 — 2026-11-04（frame-interp 分支，測試版）

**修正：補幀開啟時，物件多的場景有東西閃進來、消失或變形**（tim：滑雪遇到北極熊滑雪板消失、觀眾變怪、結束時觀眾身體不見）。`core/src/display_object.rs`。

- **原因一（主要）**：每幀重新建立的物件（時間軸換關鍵影格、`gotoAndStop` 換圖、程式每幀 remove/add 的部件）第一次設定位置時，補幀把「原點、原大小」當成它上一幀的姿勢，於是在兩幀之間把它畫在原點和正確位置之間——看起來就是部件忽然跑掉或消失一瞬。現在每個物件記住自己在哪一幀被畫過，**只有上一幀真的畫過的物件才補**；新出現的物件直接畫在定位。
- **原因二**：左右翻面（scaleX 由正轉負）或一幀內轉超過 90° 的物件，矩陣線性內插會在中間經過「壓扁成一條線」的狀態。這類改變現在視為切換，不補（判斷：矩陣行列式變號，或新舊矩陣方向內積 ≤ 0）。
- **驗證**：新測試 SWF（`timffle-work/interp-adaptive/swf/Interp2.hx`，12 fps：每幀重建的藍方塊、每幀翻面的紅方塊、每幀轉 100° 的綠方塊、對照用的黑方塊）在 26339 上藍方塊 60 張截圖有 14 張畫在格線之間（重現），26340 為 0；黑方塊照樣補幀（54/60 在格線之間）；紅、綠方塊兩版都沒壓扁（原本的「一幀內縮放變化 >0.75 就不補」已擋住，這次的判斷是補強）。
- 滑雪本身沒有實機重跑（要官方帳號進小遊戲），請你再試一次。
- 測試版 ZIP：`timffle-chrome-0.8.0.26340.zip`，sha256 `b24b314ade468743f33e847a50040a15bacb27268e297e8d265ca01e7e7bf890`（由 `05db4c516` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26339 — 2026-11-04（frame-interp 分支，測試版）

- 補幀模式切換（含開關）時重新量螢幕更新率：之前關掉再打開，關閉期間變慢的動畫幀間隔還留在估計裡，剛打開那幾秒會把目標錯壓成 12 Hz。
- 「顯示幀數」與補幀開關／選單本來就不用重新載入（26336 起）；這次用真的彈出選單點擊再驗證一次：關→框消失、開→回來、補幀開關關→`OFF`、開→`AUTO`、選 30→`30 fps`，頁面沒有重新載入，「重新載入分頁」按鈕維持灰色。
- 測試版 ZIP：`timffle-chrome-0.8.0.26339.zip`，sha256 `8f21764fa0a50b9e2bf9a4cd3aecde4400a1c01b794aae3da1a0a660404109f1`（由 `0d0316f1e` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26338 — 2026-11-04（frame-interp 分支，測試版）

- 「（實驗性）補幀功能」開關**預設關閉**（tim）：新安裝或從未改過這個開關的人不補幀，選單維持黯淡；打開後預設「自動」。網頁自己給 `frameInterpolation` 的設定不受影響。其餘和 26337 相同。
- 測試版 ZIP：`timffle-chrome-0.8.0.26338.zip`，sha256 `54dab70fce19b514f63fe272051f33e38042bfd5b572ceb82e594433ddd7d5b0`（由 `66e77eb2c` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26337 — 2026-11-04（frame-interp 分支，測試版）

- 彈出選單與設定頁：「顯示幀數」移到「（實驗性）補幀功能」開關前面，名稱去掉括弧說明（36 種語言同步）。其餘和 26336 相同。
- 測試版 ZIP：`timffle-chrome-0.8.0.26337.zip`，sha256 `923e33bb2339b595634613ac55e46860c43da148deef51758d5fa4dfcfc0b527`（由 `cb693bf35` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26336 — 2026-11-04（frame-interp 分支，測試版）

**補幀開關和選單放進彈出選單，玩到一半也能切換。** tim 2026-11-04 早上要求。

- **彈出選單**（工具列圖示）在原本四個開關下面多了：「（實驗性）補幀功能」開關、「補幀」下拉選單（不限制／自動／144／120／60／30／自訂…／關閉）、自訂時的 fps 輸入框、「顯示幀數」開關。開關關閉時選單和輸入框變黯淡、不能點（`fi-dependent.dimmed`）。設定頁是同一組。
- **即時生效，不用重新載入**：這四個設定一改，內容腳本就把新值送進正在跑的頁面（`content.ts` → `settings` 訊息 → `ruffle.ts` 對每個播放器設 `frameInterpolation`／`showFps`，新增到播放器公開 API `v1.ts`），遊戲繼續跑；彈出選單的「重新載入分頁」按鈕也不會因為這幾項亮起來。
- 新的擴充功能設定 `frameInterpolationEnabled`（預設開）；關閉時播放器收到的值是 `off`，選單的值保留。
- 文字 `timffle_options_fi_enabled`，36 種語言。
- **驗證**：本機 e2e（`timffle-work/interp-adaptive/livetest.mjs`）：遊戲載入後依序切換 開關關→`OFF · 12`、固定 30→`30 fps`、自訂 45→`45 fps`、顯示幀數關→框消失、開→回來，頁面從頭到尾沒有重新載入，主控台無錯誤；彈出選單與設定頁的開關／黯淡／自訂欄位都跟著存的值走。擴充功能單元測試 320 項通過。
- 測試版 ZIP：`timffle-chrome-0.8.0.26336.zip`，sha256 `02703dc2f5acc41a4206c8398d56d744f188acdbea7a0fd3164fe122e586f479`（由 `03e92c328` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26335 — 2026-11-03（frame-interp 分支，測試版）

**補幀改為自適應，預設開啟；新增「顯示幀數」浮動視窗；畫面改為「幀結束時的狀態」。** tim 2026-11-03 睡前交辦（規格：補幀功能選單規格）。設定頁「進階選項」的「平滑畫面」勾選框改成「補幀」下拉選單，改完要重新載入遊戲頁面才生效。

- **補幀選單**（`web/packages/extension/assets/options.html`、`web/src/interp.rs`）：
  - **不限制**：依裝置效能盡可能提高，目標每次 ±10%，下限是遊戲原本的幀率。
  - **自動（預設）**：目標在 144 / 120 / 60 / 30 / 關閉 之間一次一檔自動調整：每 1 秒評估一次，連續 2 秒不好就降一檔（掉幀超過 5% 或補一張的時間超過目標間隔的八成），連續 10 秒都好才升一檔（掉幀少於 1% 且耗時少於一半）；剛降檔 15 秒內不升；升上去 5 秒內就不行的那一檔鎖 60 秒；關閉狀態每 30 秒再試 30。
  - **144 / 120 / 60 / 30 fps**、**自訂…（24–999）**：固定目標，不會自己降；達不到時浮動視窗顯示 ▼。
  - **關閉**：不補幀，遊戲原本的幀率。
  - 所有模式：目標不會超過螢幕更新率（用動畫幀的間隔估計，對齊常見的 60/120/144 Hz），目標低於或等於遊戲幀率時不補。補出來的畫面用相位累加器按目標節流（目標 30 就真的畫 30，不會因為對齊動畫幀而變 35）。
  - 舊設定 `frameInterpolation: true/false` 自動對應到 自動／關閉；頁面設定（`window.RufflePlayer.config`）可給 `"auto"`、`"unlimited"`、`"off"` 或數字，`frameInterpolationFps` 給自訂值，`showFps` 開浮動視窗。
- **顯示幀數**（`web/packages/core/src/internal/ui/fps-overlay.ts`）：勾起來後遊戲右上角出現半透明小方塊，兩行：每秒畫出的張數（大字）和模式／目標（小字，例如 `AUTO · 60`、`MAX · 88`、`144 fps`、`144 ▼`、`144 ▶ 60 Hz`、`24 ≥ 30`、`OFF · 24`）。每 0.5 秒更新；只有右上角的拖曳把手會接滑鼠，其餘地方點下去都是遊戲；拖到任一角落會記住（localStorage）；在把手上連點兩下多顯示一行除錯數字（掉幀%、補一張的毫秒、螢幕 Hz、遊戲幀率）。
- **畫面 = 幀結束時的狀態**（`core/src/player.rs`）：每個動畫幀改成「先跑 Socket／網路／計時器事件，再跑遊戲幀」，畫出來的永遠是一個完整幀跑完的狀態，和 Flash Player 一樣。26316 加的「幀與幀之間的 goto 先不畫，等下一幀」補丁（以及 26334 對它的限縮）因此不再需要，整段移除；摩靈 物件放上去第一幀沒上色、摩摩大賽車 被擋住不畫，兩個問題都由同一個順序改動解決。
- **數字（Mac mini M2，Chrome 156，WebGPU，官方 30 服，33347753；自動模式）**：世界 **60** 張／秒、走路 **60**（主執行緒 22%，GPU 程序 18%）；摩靈 主畫面 29.8（自動模式判定 GPU 負載高，停在 30 檔；GPU 程序 33%）、摩靈 關卡列表 23.5（GPU 瓶頸，不補）；摩摩大賽車 比賽中 **24**（26334 是 21.8；主執行緒 20%，GPU 6%）。這些是 26335 倒數第二次建置量的（和最終版只差下一點的啟動修正）。
- **固定 60 的實機數字（同一台 Mac，三個帳號 33347753／41294416／40817776 同場，帳號 33347753 設 60 fps）**：世界 **60**；摩摩大賽車 比賽中 **60 張／秒**（遊戲本身 24；主執行緒 15%，GPU 程序 14%），賽車是計時器驅動的移動，表示補幀的「幀」改以 tick 計算之後也補得到。自動模式在同一台 Mac 同時跑三個無頭 Chrome 加截圖時，登入途中掉幀率就超過 5%，依規則降到 30 檔（世界／賽車 24）；門檻是規格的建議初值，可再放寬。
- **規格裡沒做的**：裝置不支援時停用選單（瀏覽器都支援）、熱節流／低電量／GPU 使用率（瀏覽器沒有這些 API，降檔只看掉幀率和補幀耗時）、「建議改為自動」的一次性提示、固定檔位跑不滿的狀態列文字（只在浮動視窗標 ▼）。視窗在背景時本來就不畫也不評估。
- 修正（最終版）：自動／不限制模式剛載入時，螢幕更新率還沒量到（前 20 個動畫幀）就先畫出的遊戲幀會把下一張補幀的時間往後推 1 秒，結果補幀要等約 4 秒才開始（本機看到前 4 秒只有 12 張／秒）；現在沒有目標時不累加。`web/src/interp.rs` 的 5 個單元測試（含這個案例）用獨立 crate 跑過。
- **驗證**：本機測試 SWF（12 fps）：關閉 12 張／秒、紅色方塊只在格線上；自動 60（AUTO · 60）；30 → 30–31；自訂 45 → 44；不限制 60（MAX · 60）；浮動視窗 DOM 與文字正常。補幀關閉時 242 個回歸 SWF 的截圖與 trace 和 26332 完全相同（tick 順序改動沒有改變任何畫面或輸出）。擴充功能型別檢查與單元測試 320 項通過。36 種語言新增 7 個文字。
- 測試版 ZIP：`timffle-chrome-0.8.0.26335.zip`，sha256 `aec8bda6704bd611fb71546aba33e0df3bf6e10883bddcc2d4236a5f6a7af163`（由 `26470d0c3` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26334 — 2026-11-03（webgpu 分支，測試版）

**修正：摩摩大賽車 嚴重卡頓（每秒只畫 1 張）。** tim 回報 26332 和舊版 WebGL2 都一樣。

- **原因**：26316 加的修補「SWF 9 影片在幀與幀之間（計時器、Socket 事件裡）呼叫 `gotoAndStop` 時，先不畫，等下一幀跑完再畫」（為了 摩靈 剛放上去的物件第一幀沒上色）。賽車的遊戲迴圈是一個 21 毫秒的計時器，每次都對 5 個背景影片和車身做 `gotoAndStop`；Timffle 每個動畫幀的順序是「先跑遊戲幀、再跑計時器」，所以幾乎每次剛標記要畫，馬上又被計時器擋回去，只有計時器剛好沒跟到的那一輪才畫得出來。Mac mini M2 實測比賽中每秒畫 1.2 張（三個帳號 0.2～1.2），主執行緒只用 11%，GPU 1%——不是算不完，是不畫。
- **修法**（`core/src/frame_lifecycle.rs`）：只有在這次 goto 真的放上了「還沒建構的影片片段（MovieClip）」時才等下一幀；放上來的是圖形、點陣圖就不用等，因為它們建構前後畫起來一樣。背景換圖那種 goto 不再擋畫面；摩靈 那個案例（放上有 frame-1 腳本的片段）仍然會等。
- 順手：`render/wgpu/src/backend.rs` 的 `set_quality` 收到和目前一樣的品質就不重建表面（賽車每 21 毫秒設一次 `stage.quality`）。
- **數字（Mac mini M2，Chrome 156，WebGPU，官方 30 服，33347753／41294416／40817776 三個帳號同場）**：比賽中每秒畫出 **1.2 → 21.8 張**（另外兩個帳號 22.0／22.2），主執行緒 12%，GPU 程序 5%。賽車場、世界維持 24。
- 不影響其他改動；242 個回歸 SWF 未重跑（改動只在幀與幀之間的 goto 判斷）。
- 測試版 ZIP：`timffle-chrome-0.8.0.26334.zip`，sha256 `ce3a7660b6b327f0fa64e46f263469fd483da0e00474e4342e94b9edc0374ee7`（由 `8d695ba57` 的乾淨工作樹建置）。小幫手仍是 1.4.1。
## 0.8.0.26333 — 2026-11-03（frame-interp 分支，實驗性）

**新功能（實驗性，預設關閉）：平滑畫面（場景層補幀）。** 設定頁「進階選項」多了一個勾選框「平滑畫面（實驗性）」；勾起來之後重新載入遊戲頁面才生效。

- **做什麼**：遊戲仍照自己的幀率跑（摩爾莊園是 24），腳本、碰撞、網路完全不動。兩個遊戲幀之間，Timffle 照螢幕更新率（60 Hz 以上）多畫幾張畫面：這一幀有移動、縮放、旋轉或改透明度的物件，會依照「現在離上一幀過了多少比例」放在上一幀位置和這一幀位置之間（`core/src/display_object.rs` 的 `interp` 模組、`interpolate_transform`；`Player::render` 算比例；`web/src/lib.rs` 在有東西動過時每個動畫幀都重畫）。
- **怎麼記住「上一幀位置」**：每個物件在一個遊戲幀裡第一次改變矩陣或透明度時（`set_matrix`、`set_x/y`、`set_rotation`、`set_scale_x/y`、`set_color_transform`、3D 的設定），把改變前的矩陣和 alpha 記下來並標上幀號；沒動的物件什麼都不做，所以不用每幀走訪整個顯示清單。
- **不補的情況**：換圖的精靈動畫與逐格動畫（物件換掉了，不是移動）、3D 物件、一幀內移動超過 200 像素或縮放／旋轉分量變化超過 0.75 的跳躍（傳送、翻面、換場景）、`BitmapData.draw` 與 cacheAsBitmap 的離屏繪製（畫遊戲的精確狀態）。
- **已知限制**：畫面比遊戲狀態最多晚一個遊戲幀（24 fps 約 40 毫秒）；`mask` 遮罩和被遮罩的物件一起移動時，遮罩在幀與幀之間會差最多一小步；畫面次數變成原本的 2.5 倍，弱顯示卡可能反而掉幀。只改移動、縮放、旋轉、透明度，不會讓逐格動畫變順。
- 設定項目的文字在 `timffle/locales/*.json`（`timffle_options_frame_interpolation`，36 種語言）；頁面設定 `frameInterpolation`（`window.RufflePlayer.config`）也可以開。
- **驗證**：本機測試 SWF（12 fps，`timffle-work/frame-interp/swf/Interp.hx`）：關閉時紅色方塊只出現在 40 像素的格線上，開啟時出現在格線之間（8、48、88…）；換圖的精靈從沒被混在一起；透明度從 7 階變成連續；300 像素的跳躍不補。關閉時 242 個回歸 SWF 的截圖與 trace 和 26332 完全相同（本機 WebGL2）。擴充功能單元測試 320 項通過。
- **Mac mini M2（Chrome 156，WebGPU，官方 30 服，帳號 33347753）**：關閉／開啟：世界 24／**60** 幀、走路 24／**60** 幀（主執行緒 23%／22%，GPU 程序 10%／18%）、摩靈 主畫面 24／36 幀、摩靈 關卡列表 22.9／22.9 幀（這兩個場景 GPU 已經是瓶頸，多畫的幀畫不出來）。
- 測試版 ZIP：`timffle-chrome-0.8.0.26333.zip`，sha256 `9f5da5cf1689d9a3103a803e4c6b31d4b5645d6b21173e07dac39e976243f634`。小幫手仍是 1.4.1。

## 0.8.0.26332 — 2026-11-03（webgpu 分支，測試版）

**效能：混合物件不再複製父層的像素。** 改 `render/wgpu/shaders/blend/*.wgsl`（Alpha／Erase 以外的 7 個）、`render/wgpu/src/surface.rs`、`render/wgpu/src/surface/target.rs`；所有後端適用，畫面不變。

- **原本**：每個 Overlay／Multiply 之類的混合物件，合成前都要把父層對應的那一塊用 `copy_texture_to_texture` 複製到一張暫存貼圖，著色器再用 0–1 的貼圖座標去讀。Metal 上每次複製都是一個獨立的 blit encoder，夾在 render pass 之間，和一個 pass 的代價差不多；摩靈 關卡列表每幀約 175 次。
- **現在**：這 7 個混合著色器改用片段自己的位置（`textureLoad(parent, position)`）去讀父層像素，所以直接把父層的解析緩衝區綁進來就好（它和正在畫的多重取樣緩衝區是不同貼圖，可以同時讀寫），只要先確保需要的那一塊已解析（26328 的局部解析）。讀到的像素和原本一模一樣。
- **保留複製的情況**：Alpha／Erase（讀的是最近的 Layer，維持上游做法）；沒有多重取樣（品質設為低）時父層只有一張貼圖，仍複製整張；一個表面的最後一個繪圖 pass 會把結果解析進解析緩衝區，那一組混合物件也用整張複製。
- **髒區追蹤更聰明**（`CommandTarget::ensure_resolved_rects`）：整張都髒（例如剛畫完滿版背景）時，第一個要讀父層的混合物件改成用硬體整張解析一次，之後的混合物件只要自己的矩形沒再被畫過就不必再解析；局部解析過的矩形也會從髒區清掉。關卡列表那種「混合、蓋圖、混合、蓋圖」每個物件原本都要一個解析 pass，現在大多不用。
- 移除了 26327 加的 `copy_region`。
- **數字（Mac mini M2，Chrome 156，無頭，真 GPU）**：壓力測試頁 WebGPU 在 960×560／1920×1120／2880×1680 從 26331 的 14.6／14.1／13.7 幀到 **16.0／15.3／13.8 幀**。官方 30 服（帳號 33347753）摩靈 冒險關卡列表：**21.9 → 24 幀（滿速）**，Retina 2 倍 21.1 → 22.9 幀；世界、摩靈 主畫面維持 24。主控台無錯誤；兩種渲染器的 242 個回歸 SWF 比對和 26330 相同。這台機器（軟體模擬）的壓力測試頁每幀 pass 數不變（754）。
- **驗證**：wgpu 單元測試 13 項（新增髒區清除測試）；解析／讀回著色器測試在 lavapipe 與 GT 720 皆 0 差異；GT 720 與 lavapipe 畫面回歸各 4601 通過、6 項已知上游差異。
- 測試版 ZIP：`timffle-chrome-0.8.0.26332.zip`，sha256 `06934c2a736ff3f22693c7de0791ed0e02ffc3430caa70291648696e7cc2d3fe`（由 `a8eae2d93` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26331 — 2026-11-03（webgpu 分支，測試版）

**效能：每個混合物件少掉一半以上的 render pass。** 只改 `render/wgpu/src/surface.rs`、`render/wgpu/src/surface/target.rs`，所有後端（WebGPU、WebGL2、桌面）都適用，畫面不變。

- **為什麼**：在 Mac M2 上量 0.8.0.26330，WebGPU 的主執行緒只用兩成，慢在 GPU 那邊；壓力測試頁的幀數和解析度幾乎無關（960×560 與 2880×1680 都約 9 幀），表示成本不在填色，而在 render pass 的數量（Metal 上每個 pass 都要載入／存回附件）。26330 裡一個小的混合物件要 4 個 pass：畫子表面、解析子表面（延後解析留下的空 pass）、解析父層那一塊、合成。
- **改法一**：一個表面的最後一個繪圖 pass 直接順便做整張解析（上游本來每個 pass 都這樣做），結尾就不必再開一個空的解析 pass。混合物件的子表面幾乎都只有一個繪圖 pass，所以從 2 個 pass 變 1 個。
- **改法二**：等待中的混合物件（26327 起互不重疊的會一起延後）合併處理：父層需要的幾個矩形在同一個解析 pass 裡各畫一次（`CommandTarget::ensure_resolved_rects`），再在同一個合成 pass 裡各設一次 viewport／scissor／bind group 畫完（`Surface::flush_deferred`）。原本每個物件各 2 個 pass，現在一組只要 2 個。會讀到前一個混合結果的物件（矩形重疊）自動歸到下一組。
- **改法三**：讓一組混合物件停止等待的，通常是接著要蓋在它們上面的繪圖；只要那段繪圖不用模板（stencil），合成就直接放在那個繪圖 pass 的開頭（`Surface::prepare_deferred`／`composite_prepared`），不另開 pass。摩爾莊園的 摩靈 關卡列表就是「混合、蓋上圖、混合、蓋上圖」的型態，這一步對它最有感。
- **數字（這台機器，無頭 Chrome，WebGPU 軟體模擬）**：壓力測試頁（150 個方塊各帶 Overlay＋Hardlight）每幀 render pass 1353 → 754，2 秒內送出的幀數 11 → 16。
- **數字（Mac mini M2，Chrome 156，無頭，真 GPU）**：同一個壓力測試頁在 960×560／1920×1120／2880×1680：WebGPU 26330 是 9.5／9.1／9.1 幀，**26331 是 14.3／13.9／13.3 幀**（主執行緒仍只用約 12%）；WebGL2 兩版都約 12／8／4 幀（主執行緒 99%，這項改動幫不到它）。
- **官方伺服器（Mac mini M2，WebGPU，30 服，帳號 33347753）**：摩靈 冒險關卡列表每幀 render pass 768 → 504，每秒畫出 **15.9 → 21.9 幀**（Retina 2 倍：15.9 → 21.1）；世界、摩靈 主畫面、家園本來就滿 24 幀，不變。主控台無錯誤。兩種渲染器的 242 個回歸 SWF 比對和 26330 相同（170 個完全相同、64 個差 1 以內、8 個是真 GPU 的精度差）。
- **驗證**：`render/wgpu/tests/resolve.rs` 多了一個測試，在同一個 pass 裡解析三個矩形，矩形內和硬體解析逐像素相同、矩形外沒被寫到（lavapipe 與 GT 720 皆 0 差異）；wgpu 單元測試 12 項；GT 720 畫面回歸 4601 通過、只有 6 項已知上游差異。
- `timffle/scripts/verify-webgpu.sh` 第 2 步改為要求 3 個解析測試通過。
- 測試版 ZIP：`timffle-chrome-0.8.0.26331.zip`，sha256 `4bc08006c7cc17cd436dcf6646477feb52f8b61bc06399178cd638c42db97bde`（由 `248ed9e50` 的乾淨工作樹建置）。小幫手仍是 1.4.1。

## 0.8.0.26330 — 2026-11-03（webgpu 分支，測試版）

**修正：在 macOS（以及 Windows 真 GPU）的 WebGPU 上，用 PixelBender 混合模式（`BlendMode.SHADER`）的內容會讓整個播放器變黑。** 只改 `render/wgpu/src/pixel_bender.rs` 一處；權限、設定、文字都沒變，小幫手仍是 1.4.1。通用的修正，WebGL2 與桌面版行為不變。

- **原因**：混合著色器的輸入和輸出是同一張貼圖時，Ruffle 會先複製一份輸入。複本固定建成 `Rgba8Unorm`，但混合時的目標是畫面緩衝區，而瀏覽器 WebGPU 在 Metal（Mac）和 D3D12（Windows）上的畫布格式是 `Bgra8Unorm`。格式不同不能 `copyTextureToTexture`，整個指令緩衝區被判無效，那一幀什麼都沒畫出來。Linux 的軟體模擬畫布是 `Rgba8Unorm`，所以 26328/26329 的驗證沒抓到。
- **修正**：複本改用和目標相同的格式（取樣與格式無關，結果不變）。
- **實機驗證（Mac mini M2、macOS 26.3、Chrome 156，無頭 Chrome 走真的 Apple GPU：WebGPU 為 Metal 3，WebGL2 為 Metal 上的 ANGLE）**：瀏覽器差異測試 242 個回歸 SWF，兩種渲染器都 242 個有畫面、0 個主控台錯誤、WebGPU 242 個都確認 `Used renderer: webgpu`。26329：169 個逐像素相同、64 個差 1 以內、9 個有差，其中 `avm2/blend_shader_luma_lighten` 整個黑掉（主控台：`Bgra8Unorm` 與 `Rgba8Unorm` 不能複製）。26330：這個測試等待 2 秒後和 WebGL2 只差 43 個反鋸齒邊緣像素（第一次在 Metal 上編譯著色器較慢，只等 0.5 秒時還沒畫出來）。其餘 8 個差 2–5 階（`stage3d_blend` 5、斜角濾鏡 2–3、`hardlight`/`difference` 混合 2），是真 GPU 的浮點精度差，肉眼看不出。
- **Windows（QEMU 虛擬機、只有「Microsoft 基本顯示卡」、Chrome 156）**：WebGPU 拿不到裝置（`requestAdapter()` 回傳 null），選 WebGPU 時 242 個全部自動退回 `wgpu-webgl`、全部有畫面、0 個錯誤；退回路徑正常。這台沒有真 GPU，不能代表玩家的 Windows 電腦。
- **混合效果壓力測試頁**（150 個方塊各帶 Overlay＋Hardlight，SWF 24 fps，Mac M2）：WebGL2 在 960×560／1920×1120／2880×1680 是 11.7／7.4／3.6 幀，主執行緒 99% 忙；WebGPU 是 9.5／9.1／9.1 幀，主執行緒只忙 11%。同一台 Chrome 畫最簡單的 WebGPU 頁面可以跑滿 60 幀，所以 9 幀是這個測試頁本身在 GPU 上的負擔（混合物件很多），不是測試環境的限制。小畫面 WebGL2 幀數稍高，大畫面 WebGPU 明顯較好，而且 WebGPU 幾乎不佔主執行緒，Flash 的程式邏輯有更多時間可用。
- **官方伺服器實機數字（Mac mini M2，Chrome 156，無頭，30 服，2026-11-03）**：每秒畫出的幀數（摩爾莊園上限 24）與主執行緒忙碌比例。1 倍解析度：世界 WebGL2 24（25%）／WebGPU 24（21%）；摩靈 主畫面 24（32%）／24（22%）；冒險 關卡列表 18.5（99%）／15.9（21%）；家園 24（20%）／24（17%）。2 倍解析度（Retina）：摩靈 主畫面 WebGL2 **13.8（99%）**／WebGPU **24（21%）**；關卡列表 **8.7（99%）**／**15.9（22%）**。WebGL2 的瓶頸是主執行緒，WebGPU 的主執行緒只用兩成、慢在 GPU 本身，所以解析度翻倍時幾乎不掉幀。兩種渲染器畫面都正常，WebGPU 主控台無錯誤。量測工具：`timffle-work/realgpu-2026-11-03/mole-mac/driver-mac.mjs`（`/bench` 以 rAF 鉤子計算送出的幀數與主執行緒時間）。
- 工具：`timffle-work/realgpu-2026-11-03/bundle/realgpu.mjs`（可攜版差異測試＋壓力測試頁＋GPU 資訊，Mac 用 pipe、Windows 用 WebSocket 連 Chrome）。
- 測試版 ZIP：`timffle-chrome-0.8.0.26330.zip`，sha256 `c9235bc7a1509d20a40abadfe26c5a7db70121fac43d3dafb83f6e6eb75229f4`（由 `e9743506d` 的乾淨工作樹建置）。

## 0.8.0.26329 — 2026-11-03（webgpu 分支，測試版）

**WebGPU 渲染器不再因為「畫完再讀回」卡死：補上瀏覽器 WebGPU 的同步讀回。** 只改 Ruffle 的 wgpu 繪圖層（`render/wgpu/src/webgpu_readback.rs`、`render/wgpu/shaders/readback.wgsl` 新檔，`lib.rs`、`backend.rs`、`descriptors.rs`、`Cargo.toml` 小改）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。只影響 WebGPU 渲染器；WebGL2 與桌面版的讀回路徑完全沒動。通用的修正，任何在 `BitmapData.draw` 之後再用 CPU 讀像素的 Flash 內容都受益。

- **問題**：Flash 內容常先用 `BitmapData.draw` 畫到 GPU，再用 `getPixel`、`copyPixels`、`hitTest`、`threshold` 等在 CPU 端處理，Ruffle 這時要同步把 GPU 貼圖讀回。WebGL2 有同步的 `readPixels`；WebGPU 在瀏覽器主執行緒上只有非同步的緩衝區對應，Ruffle 的等待永遠不會結束，整個分頁卡死（26328 的已知限制；上游 Ruffle 強制用 WebGPU 也一樣）。
- **做法**：瀏覽器有一條同步拿到 GPU 像素的路——由 WebGPU 驅動的 `OffscreenCanvas` 可以用 `transferToImageBitmap()` 同步快照，再畫進 2D 畫布用 `getImageData()` 讀出。這條路只給 8 位元 RGB、alpha 固定為 1（畫布不透明），所以 `readback.wgsl` 把貼圖的**原始位元組**每趟三個寫進畫布的 RGB，CPU 端再拼回來：8 位元點陣圖兩趟（RGB、alpha），PixelBender 的 32 位元浮點輸出把每個通道位元轉成位元組、最多六趟。結果和原本緩衝區讀回**逐位元相同**，沒有預乘 alpha 的捨入誤差。需要讀回的貼圖本來就都在 GPU 上，記憶體沒有增加；畫布、管線與 uniform 只建一次重複使用。格式不支援或瀏覽器拒絕畫布操作時，記錄錯誤並回傳全零像素，寧可畫錯也不卡死。
- **效果**：26328 在 WebGPU 下 MISSING（卡死）的三個回歸 SWF（`avm2/bitmapdata_draw_alpha_erase`、`bitmapdata_draw_rotation`、`blend_scroll`）現在都能畫，而且和 WebGL2 逐像素相同。
- **驗證**：新的 `render/wgpu/tests/readback.rs`（`Rgba8Unorm`、`R32Float`、`Rg32Float`、`Rgba32Float` 的虛擬亂數內容，整張與子矩形各讀一次）在 lavapipe 與 GeForce GT 720（NVK）上都是 0 個錯誤位元組；`timffle/scripts/verify-webgpu.sh` 多了這一步（2b），而且瀏覽器差異測試不再放行任何 `MISSING`。瀏覽器差異測試（242 個靜態回歸 SWF，同一個無頭 Chrome 用 WebGL2 與 WebGPU 各畫一次）：**242 個全部有畫面，232 個逐像素相同、7 個差 1 以內、3 個只是載入時序**（`visual/video/vp6_dispsize`、`import_assets/avm1_imports_avm1`、`from_shumway/invalidClipDepth`，等待 3 秒重跑後逐像素相同），兩種渲染器都沒有主控台錯誤。wgpu 單元測試 12 通過。
- **官方伺服器實測**（摩爾莊園 30 服，無頭 Chrome 的 WebGPU 軟體模擬，主控台確認 `Used renderer: webgpu`）：登入、世界、地圖、家園庭院、進屋、開倉庫、把家具拿出來擺放與拖動都正常；拖動家具時客戶端做了 `BitmapData.draw` 後的 `hitTest`，實際走到新的讀回路徑 **10 次**（家具 46×20、地板 960×560、三面牆與側邊各一張，各兩趟），每次不到 0.2 ms（軟體模擬下），畫面沒有異常，沒有讀回錯誤、沒有 panic。26328 在這裡會整個分頁卡死。
- **仍待實機**：這台開發機的 Chrome 在 GT 720 上拿不到 WebGPU 裝置，瀏覽器端仍只用軟體模擬（SwiftShader）驗證；Windows、macOS、Android 的真實 GPU 請在實機上試。讀回的成本是每張貼圖兩趟小繪圖加一次畫布快照，大量連續讀回（每幀幾十次）的內容在真 GPU 上的實際耗時也請留意。
- 測試版 ZIP：`timffle-chrome-0.8.0.26329.zip`，sha256 `5d85af8b03abef5571e760986888607e23d8f2e87d4bd42b9aec78cffdfa984d`（由 `00aeb31e4` 的乾淨工作樹建置）。

## 0.8.0.26328 — 2026-11-02（webgpu 分支，測試版）

**繪圖後端改為 WebGPU 優先，並在 WebGPU 上只解析混合物件需要的那一塊：摩靈 主畫面每幀整張解析 118 → 1 次、關卡列表 217 → 3 次。** 改 Ruffle 的網頁播放器（wasm 的 `web/src/builder.rs`）與 wgpu 繪圖層（`render/wgpu/shaders/resolve.wgsl` 新檔、`descriptors.rs`、`layouts.rs`、`surface/target.rs`）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。通用的修正，沒有針對特定網站。

- **WebGPU 優先**：後端順序從「WebGL2 → WebGPU → WebGL → canvas」改成「**WebGPU → WebGL2** → WebGL → canvas」。沒有 WebGPU 的瀏覽器（Firefox、較舊的 Android）自動退回 WebGL2，行為與 26327 相同；選項頁手動選的渲染器仍以使用者為準。
- **只解析一小塊**：26327 把「整張解析」改成只在需要時做，但 WebGL2 每次解析仍是整張 960×560。WebGPU（與桌面版的 Vulkan／Metal／DX12）允許著色器直接讀取多重取樣的畫面，所以混合物件需要父層像素時，改用一個小的繪圖管線（`resolve.wgsl`：一個三角形、剪裁到那塊矩形、逐像素平均各取樣點）只解析那一塊；其餘區域維持「未解析」狀態，之後要用到再補。WebGL2 路徑維持 26327 的做法。
- **效果**（官方 30 服，無頭 Chrome 的 WebGPU 軟體模擬，每幀整張舞台解析次數）：世界 7 → 3（26327）→ **1**；摩靈 主畫面 118 → 84 → **1**；關卡列表 217 → 132 → **3**。剩下的 1 次是畫面完成時送到螢幕前的那一次。自製測試頁（150 個方塊各帶 Overlay＋Hardlight）451 → 152 → **1**。幀數：同一軟體模擬下關卡列表 10 秒內 10（26326）→ 17（26327）→ 22 幀，僅供參考；真實 GPU 要在實機上量。
- **驗證**：測試頁 WebGPU 截圖與 WebGL 26326 逐像素相同（著色器平均與硬體解析結果一致）；摩靈 關卡列表截圖除動畫部分外相同；Ruffle 畫面回歸在 Vulkan（會走新的解析路徑）4,599 通過，失敗 8 項與改前相同（6 項既有差異＋2 項滿載偶發的游標測試）；wgpu 單元測試 12 通過。
- **限制**：這台開發機的 GT 720 在 Chrome 的 WebGPU 下沒有裝置（Dawn 不接受開源 NVK 驅動），WebGPU 只用軟體模擬驗證過；**尚未在真實 GPU、Windows、macOS、Android 上測試**。Ruffle 上游把 WebGPU 標為開發中，實機若遇到畫面異常，可在選項頁把渲染器改回 wgpu-webgl。
- 量測工具：`timffle-work/webgpu-2026-11-02/`（bench-webgpu.mjs、hook-webgpu.js、moling/summary.md）。

**同日補充（自動化驗證與查證結果）：**

- **PixelBender 在 WebGPU 上原本整個不能用（上游既有問題），已修好**：`ShaderFilter`／`ShaderJob`／`BlendMode.SHADER` 在 WebGPU 渲染器下會畫成空白，WebGL 正常。兩個原因：（1）取樣用 `textureSample`，它需要螢幕空間導數，WebGPU（Dawn）禁止在非一致的分支裡呼叫，而幾乎每個 PixelBender 核心都有條件取樣；PixelBender 圖片沒有 mip，改用 `textureSampleLevel(…, 0)` 結果相同。（2）頂點進入點叫 `filter__vertex_entry_point`，wgpu 把 naga 模組寫成 WGSL 給 WebGPU 時，naga 會改寫含雙底線的識別字，管線就找不到它；改名為 `filter_vertex_entry_point`（`render/src/shader_filter_common.wgsl`、`render/naga-pixelbender/src/lib.rs`）。修正後 8 個 PixelBender 回歸 SWF 在 WebGPU 與 WebGL 下逐像素相同；原生 Vulkan 的 31 個 PixelBender 畫面測試照常通過。
- **自動化驗證**（`timffle/scripts/verify-webgpu.sh`，說明在 `timffle/docs/TESTING.md` 第 7 節）：wgpu 單元測試 12 → 新的 `render/wgpu/tests/resolve.rs`（著色器解析 vs 硬體解析，lavapipe 與 GeForce GT 720 都是 0 像素差）→ Ruffle 畫面回歸（lavapipe 4,601 通過；**GT 720 真實 GPU 4,601 通過**，都只剩 6 項既有差異）→ 瀏覽器差異測試 `timffle/tools/webgpu-diff/`（242 個靜態回歸 SWF 在同一個 Chrome 裡用 WebGL2 與 WebGPU 各畫一次：**228 個逐像素相同、8 個差 1 以內、3 個只是影片解碼時間差（等久一點就相同）、3 個 WebGPU 卡住**，見下）。
- **WebGPU 的硬限制（未解決，這是不能直接把 WebGPU 當預設的原因）**：`BitmapData.draw` 畫到 GPU 之後，只要再做 CPU 端的點陣操作（`copyPixels`、`getPixel`、`hitTest`、`threshold` 等），Ruffle 必須同步把 GPU 貼圖讀回；WebGL2 有同步的 `readPixels`，WebGPU 在瀏覽器主執行緒上只有非同步讀回，Ruffle 的 `capture_image` 會永遠等不到而卡死整個分頁。上游 Ruffle 也是如此（26326 強制用 WebGPU 一樣卡）。摩爾莊園客戶端的程式碼裡，`draw(` 與這類 CPU 讀取同時出現的檔案有 89 個，所以實際遊戲會踩到。用 2D canvas 的 `drawImage` 同步讀 WebGPU 畫布的替代做法試過，在無頭 Chrome 上讀到全零，未成功。
- **支援度查證**（`timffle-work/webgpu-2026-11-02/support-matrix.md`，各項附出處）：Chrome／Edge 113 起（Windows、macOS、ChromeOS）；Linux 的 Chrome 預設只開給 Intel 第 12 代以後（144）與 NVIDIA 官方驅動＋Wayland（147）；Android Chrome 121 起但只有 Android 12+ 的 Qualcomm／ARM GPU（PowerVR 要 Android 16+）；Firefox 僅 Windows（141）與 Apple Silicon macOS（145／147）；Safari 26。被封鎖時 `navigator.gpu` 存在但 `requestAdapter()` 回 null，Chrome 不會悄悄退回軟體 WebGPU，所以「先試 WebGPU、拿不到就退 WebGL2」是安全的。Android WebView（模擬器、WebView 155）同樣因模擬器 GPU 在封鎖名單而回 null，真手機未測。

## 0.8.0.26327 — 2026-11-02（PRO_bata 分支，測試版）

**混合模式的「整張舞台解析」只在真的需要時做：摩靈 關卡列表每幀 217 → 132 次、摩靈 主畫面 118 → 84 次、世界 7 → 3 次。** 只改 Ruffle 的 wgpu 繪圖層（wasm 的 `render/wgpu/src/surface.rs`、`surface/target.rs`、`surface/commands.rs`、`surface/bounds.rs`）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。通用的修正，任何大量使用 Overlay／Hardlight 等混合模式的 Flash 內容都受益，沒有針對特定網站。

- **原因**：Ruffle 每一個繪圖批次結束時，都把整個多重取樣（抗鋸齒）的畫面解析成一般貼圖；而每個複雜混合（Overlay 等）又各自是一個批次，所以 摩靈 這種一幀兩百多個混合物件的畫面，每幀要整張解析兩百多次，每次 960×560。混合物件其實只需要它自己那塊矩形底下的父層像素。
- **做法**：批次不再逐一解析，改為記錄每批畫到哪一塊（一般繪圖用指令的像素範圍，混合物件用它的矩形）；只有當某個混合物件要讀的父層區域、自上次解析後真的被畫過，才整張解析一次，畫面完成時再解析一次。走濾鏡與著色器混合的繪圖路徑照舊解析，不受影響。另外，沒有遮罩、只讀自己這一塊的混合物件，可以延後到有東西和它重疊時才合成（保持原本順序），讓相鄰不重疊的混合物件共用同一次解析；合成時加上剪裁框，只寫入它真的會改到的像素。
- **效果**：官方 30 服實測（無頭 Chrome，每幀整張解析次數）：關卡列表 217 → 132、摩靈 主畫面 118 → 84、世界 7 → 3，同時間內送出的幀數約 2 倍。自製測試頁（150 個方塊各帶 Overlay＋Hardlight）451 → 152；在 GT 720（Vulkan）上該測試頁每秒 2 幀 → 4.5 幀。**剩下的次數是疊在剛畫過內容上的混合物件，在 WebGL2 上沒有「只解析一小塊」的功能，這是目前的結構限制；WebGPU 路徑才有機會再降。**
- **驗證**：wgpu 單元測試 12 通過（含新的髒區追蹤與矩形測試）；Ruffle 畫面回歸 4,600 通過，失敗的 7 項與改前相同（6 項既有差異，加上 1 項只在滿載時偶發的 `visual/edittext/edittext_caret_*`，單獨重跑通過）；測試頁新舊版截圖逐像素相同；摩靈 關卡列表截圖除動畫部分外相同。
- 量測工具：`timffle-work/blend-resolve-2026-11-02/`（bench.mjs、bench-gpu.mjs、swf/BlendBench.hx、moling/summary.md）。

## 0.8.0.26326 — 2026-11-01（PRO_bata 分支，測試版）

**中文輸入法（26325 的做法，含選字時游標跟著走）改成所有平台都使用。** 只改網頁播放器（`web/packages/core` 的 `inner.tsx`，`web/src/lib.rs` 只改註解）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。通用的修正，沒有針對特定網站。

- **原因**：tim 發現 Windows 也有和 Mac 相同的問題，決定所有平台都用新做法。
- **手機與平板的例外**：Android、iPhone、iPad 這類用螢幕鍵盤的設備，Flash 密碼欄位不再把隱藏輸入框改成密碼類型。這類鍵盤遇到密碼框會鎖在英文，而且輸入框在取得焦點的狀態下改回文字類型時，鍵盤不會解鎖；這很可能就是 26320 在 Android 上「無法輸入中文、輸入法無法切換」的原因（推測，未在手機上重現）。桌機（Windows、Mac、Linux）仍會切換，密碼欄位照 Flash 的行為關掉輸入法。
- **驗證**：jsdom 單元測試 94 通過（Windows 走輸入法路徑；密碼類型只在桌機切換，Android 不切換）。無頭 Chrome 端對端以 CDP 模擬注音輸入法，模擬 Windows 與 Mac 都通過：組字中游標 3→2→1、選取 2–3、選字後 `a巴` 沒有重複符號。**尚未在真的 Windows、Mac、Android 上測試。**

## 0.8.0.26325 — 2026-11-01（PRO_bata 分支，測試版）

**中文輸入法（26320 加的）改成只在蘋果設備（macOS、iPhone、iPad）啟用，並修正 Mac 上選字時 Flash 文字框裡的游標不會跟著移動。** 只改網頁播放器（wasm 的 `web/src/lib.rs`、`web/packages/core` 的 `inner.tsx` 與 `static-styles.css`）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。通用的修正，沒有針對特定網站。

- **其他設備回到 26320 以前**：tim 實測 26320 在 Mac 可以打中文，但 Windows、Android 都不能用。現在用 `navigator.userAgentData.platform`／`navigator.platform` 判斷是否為蘋果設備；不是的話，隱藏輸入框的位置與樣式、按鍵處理（keyCode 229／`Process` 照原本送進播放器）、輸入框的 `input` 事件全部和 Ruffle 原版相同，不送任何輸入法事件。
- **Mac 游標不跟著的原因**：瀏覽器的 `compositionupdate` 事件比輸入框內容更新得早，26320 在這時讀到的游標位置永遠慢一步；在組字中用左右鍵移動選字時，文字沒變，瀏覽器也不會再發 `compositionupdate`，所以 Flash 文字框裡的游標一直停在原處，看不出選到哪個字。
- **做法**：輸入框更新後（`input`）、`selectionchange`／`keyup`／`select`，以及組字期間每一幀，都重新讀輸入框的游標與選取範圍，有變才送給播放器；輸入法若選取組字中的一段，Flash 文字框會反白那一段。
- **驗證**：jsdom 單元測試 94 通過（新增 4 項：游標慢一步、組字中左右移動、Windows 與 Android 維持原版行為）。無頭 Chrome 端對端（`timffle-work/ime-2026-11-01/e2e`，以 CDP 模擬注音輸入法）：模擬 Mac 時 12 項全過，組字中游標位置依序為 3→2→1、選取 2–3，選字後 `a巴` 沒有重複符號；同一套測試在 26320 上游標卡在 1 不動（即 tim 回報的現象）。模擬 Windows 時隱藏輸入框不再移動，行為與 26320 以前相同。**尚未在真的 Mac、Windows、Android 上測試。**

## 0.8.0.26324 — 2026-11-01（PRO_bata 分支，測試版）

**修正家園作物成熟後該有的黃色發光沒有出現。** 只改 Ruffle 的渲染（wasm 的 `render/src/filters.rs`，7 行）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。通用的修正，任何「空的影片片段帶著濾鏡」的 Flash 內容都受影響，沒有針對特定網站。

- **原因**：成熟又還有果實可收的作物，遊戲會在植物裡加一個發光元件；元件裡有一個**空的**子影片，它的 GlowFilter 由時間軸一幀一幀改變，每一幀的幀腳本再把這組濾鏡複製到植物本身。Ruffle 計算「濾鏡外擴後的範圍」時沒有排除空範圍：空矩形一外擴就變成座標上限附近的巨大矩形，植物因此被判定「太大、不能快取」，而濾鏡要靠快取才畫得出來，所以植物的發光從來沒畫出來。濾鏡值本身是對的：逐幀讀回來和真實 Flash 的輸出逐行相同。
- **做法**：濾鏡外擴時，空範圍維持空範圍（所有呼叫處一起修好：一般顯示物件、AVM2 按鈕）。
- **查證經過**：用遊戲本身的發光元件做測試，真實 Flash 32（Wine）有光、Timffle 26316 與 26323 都沒有；修正後 Timffle 也有光。另外把 152 種家園種子的成熟幀（直接跳到第 5 幀，以及照遊戲的 4→5→4→5 連跳）排成網格，和真實 Flash 逐張比對，**畫面都一樣**：作物本身的成熟光暈（Overlay 混合）與亮點（GlowFilter）原本就正常。
- **注意**：這個黃色脈動光只在伺服器標記「可被搶收」（`Can_thief`）且還有果實時才會加；自己家園的一般作物是否會被標記，取決於官方伺服器。
- **驗證**：新畫面測試 `visual/filters_parent_with_empty_filtered_child`（沒有子物件、空子物件帶發光、帶模糊、空子物件裡再有空子物件），期望圖取自真實 Flash 32：修正前 7,428 個像素不同，修正後在容許值內（最大差 3）。含畫面比對的完整回歸 **4,606 通過**，失敗是原本的 6 項已知差異，加上那個只在滿載時偶發的游標測試 `visual/edittext/edittext_caret_empty`。
- **走路動畫卡住（玩家回報）**：用帳號 33347753 在官方 30 服連續走了幾段，主控台沒有圖集載入錯誤或逾時，這次沒有重現。走路動畫由各部位的 `SheetPlayer` 換圖，換動作或方向時要非同步載入該動作的圖集，載入完成前會停在舊的那張圖，所以卡住多半是某次圖集載入沒有完成；需要玩家提供在哪張地圖、做了什麼之後發生，以及主控台內容才能追。

## 0.8.0.26323 — 2026-11-01（PRO_bata 分支，測試版）

**XML 查表再快約 3 倍：摩爾商城打開時最長凍住從 4.5 秒（26322）降到 2.3 秒（26321 是 8.6 秒）。** 只改 Ruffle 核心（wasm 的 `core/src/avm2/activation.rs`、`e4x.rs`、`object/xml_object.rs`）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。通用的修正，對任何用 E4X 查 XML 表的 Flash 網站都一樣，沒有針對特定網站的判斷。

- **原因**：26322 之後剩下的時間，來自 `for (…) if (id == list[i].@ID)` 這種查表寫法每一圈都為 `.@ID` 建一個新的 XMLList（一個 GC 物件加一個陣列），只比較一次就丟掉；另外商城每查一件商品都重新取一次 `表.Item`，每次都把 3,757 個子節點的名稱全部比一遍。
- **做法**：(1) 取屬性後緊接著做相等比較時（不論 `值 == xml.@屬性`，還是 `xml.@屬性 == 常數或區域變數`），直譯器把兩步併成一步：直接找到屬性、拿它的文字比較，不建 XMLList。結果和原本的 XMLList 比較規則逐條相同（沒有這個屬性時只等於 `undefined`、一個時比文字、多個時不等於非 XMLList 的值）；對方是 XML／XMLList、名稱是數字、對象不是 XML 時照舊走原路徑；`!=` 與 `if` 分支經驗證器後也是同一種比較，一併適用。(2) 子節點 64 個以上的節點會記住上一次「依名稱取子節點」的結果；任何 XML 有任何修改（子節點、屬性、改名、改命名空間）都會讓記住的結果失效，所以腳本看不出差別。(3) 掃屬性時先比名稱字串，符合才做完整的命名空間檢查。
- **實測**：照商城寫法做的測速 SWF（3,757 筆的表裡查 1,892 次，無頭 Chrome）3.18 秒 → 1.10 秒，其中取 `.Item` 337 → 56 毫秒、逐筆比對 2.5 → 0.97 秒。官方 30 服（帳號 33347753）打開商城錄 15 秒 profile：最長連續忙碌 4.47 → 2.29 秒、總忙碌 7.1 → 5.3 秒；XML 相關的配置與名稱比對合計剩約 0.1 秒，剩下的是直譯器逐條執行遊戲那個迴圈本身（約 350 萬圈），這部分要靠 JIT 或改遊戲程式才能再降。商城畫面正常。
- **驗證**：新測試 `avm2/xml_attribute_compare_and_child_cache`（兩種比較順序配字串、整數、uint、浮點、布林、null、undefined、有 toString 的物件；缺少／空白／不同命名空間的同名屬性、`@*`、XML 對象、`!=` 與分支；`appendChild`、`delete`、取代、`insertChildBefore`、`setLocalName`、`setNamespace`、`copy`、`setChildren`、清單指定、預設 XML 命名空間之後再取子節點），`output.txt` 由改動前的程式產生，改動後逐行相同。XML 相關測試 106 項全過；完整 SWF 回歸 **4,286 通過**，6 個失敗仍是原本的已知差異。`cargo fmt` 乾淨，clippy 沒有新警告。

## 0.8.0.26322 — 2026-11-01（PRO_bata 分支，測試版）

**兩項效能修正：混合模式不再每次都用整個舞台大小的離屏畫布（摩靈傳說這類大量使用 Overlay 的介面幀數約 2.5 倍），以及大型 XML 表的查詢少配置很多物件（摩爾商城打開時的卡頓從 8.6 秒降到 4.5 秒）。** 只改 Ruffle 核心與 wgpu 渲染器（wasm）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。兩項都是通用的修正，對任何 Flash 網站都一樣，沒有針對特定網站的判斷；Timffle Browser 更新子模組後也會得到。

- **混合模式的離屏畫布縮到物件大小**（`render/wgpu/src/surface/bounds.rs` 新檔、`surface.rs`、`surface/commands.rs`、`surface/target.rs`、`mesh.rs`、`backend.rs`）：上游碰到一般以外的混合模式，一律把物件畫到和父畫布一樣大（通常是整個舞台）的離屏畫布，再整張貼回；Overlay、Multiply、Difference 這類複雜混合還要把父畫布整張複製一次。一個 40×40 的發光按鈕也要付整個舞台的代價。現在先算出這些繪製指令會碰到的像素範圍（形狀在細分時記下頂點範圍；點陣圖、矩形、線段用矩陣換算；巢狀混合與 alpha 遮罩遞迴），範圍明顯比父畫布小時就用剛好的大小：裡面的繪製依畫布原點平移（套在世界矩陣上，對投影矩陣也正確）；簡單混合（Add、Screen、Layer…）把小圖貼回原位；複雜混合只複製父畫布的那一塊、以 viewport 限定在那一塊上畫，混合著色器完全不動；完全落在父畫布外的混合直接略過。看不懂的情況一律保留整張大小：3D 變形、Stage3D、著色器混合、Alpha／Erase、以及含有 Alpha／Erase 的非 Layer 混合。尺寸取整到少數幾級（64、128、256、512，之後每 256 一級），因為貼圖池會記住每種見過的尺寸。
- **混合模式的實測**（官方 30 服，帳號 33347753，無頭 Chrome + SwiftShader 軟體繪圖，960×560，同一時段同一畫面各量 10 秒，26321 → 26322）：大地圖畫出的幀 26 → 42；摩靈傳說主畫面 9 → 22；摩靈選關 6 → 16；每幀整張複製父畫布的次數從約 90～150 次降到 0。選關畫面的截圖和 26321 逐像素相同（差異 >32 的像素 0 個）。剩下的整張處理是父畫布每個繪製段結束時的 MSAA resolve（每個複雜混合一次），wgpu 不提供只 resolve 一塊，這版沒有處理。這是軟體繪圖下的相對數字，真機的省電程度還沒量。
- **大型 XML 表查詢少配置物件**（`core/src/avm2/activation.rs`、`e4x.rs` 等）：常見寫法 `for (i…) if (id == list[i].@ID)` 在幾千筆的表裡找一筆；每一圈原本要配置約 4 個 GC 物件加一個字串（整數索引先轉成字串名稱再解析回來、每個節點包一個新的 XML 物件、`==` 再把屬性包一次並把整數轉成字串）。現在 `XMLList` 的整數索引直接處理、E4X 節點（弱）記住替它建過的 XML 物件以便重用（腳本分不出差別：`===` 本來就比節點）、`XMLList == 非 XML` 直接比單一節點、`XML == int` 直接比數字不配置字串。新測試 `avm2/xml_list_index_fast_path`（超出範圍、小數／負數／字串索引、`===`、整數／數字／前導零比較、指定值），改動前後輸出相同。
- **商城的實測**（同上環境，打開商城後錄 15 秒 CPU profile，26321 → 26322）：最長的連續忙碌（畫面凍住的時間）8.6 秒 → 4.5 秒，主執行緒總忙碌 11.4 秒 → 7.1 秒，垃圾回收從約 14% 降到 1.4%。剩下的時間主要在 AVM2 直譯與 E4X 名稱比對。
- **背包**：玩家回報東西多時打開背包會卡。測試帳號背包只有 7 件，重現不出來；開啟流程裡逐項的處理都是字典查詢，不會隨數量變成平方級。需要東西多的帳號才能量。
- **驗證**：`ruffle_render_wgpu` 新增 6 個單元測試（範圍取整、不超出父畫布、原點換算、大範圍退回整張、畫面外略過、旋轉矩陣範圍）；**含影像比對的完整回歸**（`--features imgtests`，lavapipe）**4,603 通過**，所有混合模式、遮罩、cacheAsBitmap、濾鏡的影像測試都過；8 個失敗中 6 個是原本的已知差異，另 2 個 `visual/edittext/edittext_caret_*` 是游標閃爍時機在滿載平行時的偶發，單獨重跑通過（未改動的程式也一樣單獨通過）。`cargo fmt` 乾淨，clippy 沒有新警告。

## 0.8.0.26321 — 2026-10-31（PRO_bata 分支，測試版）

**減少文字一閃一閃的畫面（傷害數字、計數器、聊天行）耗用的 CPU：裝置字型的字形不再每出現一次就重新點陣化一次。** 只改 Ruffle 核心與網頁播放器（wasm 的 `core/src/font/font_renderer.rs`、`web/src/ui/canvas_font_renderer.rs`）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。這是通用的修正，對任何用裝置字型（系統字型）顯示文字的 Flash 網站都一樣；Timffle Browser 更新子模組後也會得到。

- **發現經過**：tim 回報官方伺服器的摩靈傳說特別耗資源。用帳號實際登入官方 30 服（無頭 Chrome + 26320）打開摩靈傳說並錄 CPU profile：主畫面、新手戰鬥、一般戰鬥三段，主執行緒有 38%～50% 的時間花在 `getImageData`，也就是字形點陣化後從畫布讀回像素。
- **原因**：上游的字形快取每次有新字形加入的那一幀，就把「上一幀之後沒用到」的字形與字距全部丟掉（上游 250d221e4 自己註明了文字消失又出現時這樣不理想）。戰鬥中的傷害數字、倒數、提示文字一下出現一下消失，同一批字形就被反覆丟掉又重畫；網頁版每畫一個字形就是一次 `getImageData`，而且字形畫布預設在 GPU 上，每次讀回都要等遊戲自己的 WebGL 畫完（Chrome 也在主控台警告這件事）。
- **做法**：(1) 快取項目改記「最後使用的幀」，連續 600 個繪製幀（約 25 秒，以 24 fps 計）都沒用到才丟；強制清除（除錯介面）仍只保留當幀用到的；快取大小因此受「最近用過的字」限制，而不是「此刻畫面上的字」。(2) 網頁版的字形畫布加上 `willReadFrequently`，留在 CPU 記憶體，讀回不再和遊戲的 GPU 繪製同步。
- **驗證**：同一帳號、同一畫面用這版重錄，戰鬥中 `getImageData` 從主執行緒的 50% 降到 profile 裡看不到，主執行緒忙碌率 55% → 24%（無頭 Chrome、SwiftShader 軟體繪圖，數字只能比較相對差異）。`ruffle-core` 新增 2 個單元測試（字形在其他字出現的幀之間保留、超過 600 幀才淘汰），字型相關單元測試 15 通過；完整 SWF 回歸 **4,284 通過**，6 個失敗與 26320 相同，是原本的已知差異。沒有在真機上量。

## 0.8.0.26320 — 2026-10-29（PRO_bata 分支，測試版）

**修正中文輸入法：在 Flash 文字欄位用注音（或倉頡、拼音、日文、韓文等任何組字式輸入法）打字，原本只會跑出重複的注音符號（「ㄅㄅ」）、永遠選不了字；現在組字過程會顯示在欄位裡，選字後正確送入。** 只改網頁播放器（wasm 的 `web/src` 與 `web/packages/core`）：擴充功能的權限、設定、文字都沒變，小幫手仍是 1.4.1。這是通用的修正，對任何 Flash 網站、任何瀏覽器（Chrome／Edge／Safari／Firefox）與 Android WebView 都一樣；Timffle Browser 更新子模組後也會得到。

- **原因**：Ruffle 的網頁版只把 `keydown` 當文字輸入，沒有接瀏覽器的組字事件。tim 在 macOS 上打注音時，輸入法已經處理掉的按鍵仍被當成一般按鍵送進 Flash（第一個「ㄅ」），接著原本給手機虛擬鍵盤用的隱藏 `<input>` 收到組字中的文字又把它當成按鍵重送一次（第二個「ㄅ」），然後把 `<input>` 清空、組字就被打斷，所以候選字永遠出不來。
- **做法**：Ruffle 核心本來就有桌面版用的 IME 事件（`ImeEvent::Preedit`／`Commit`）與「文字欄位取得焦點」的通知（`ImeNotification`），這版把它們接到網頁版：(1) 輸入法消耗掉的按鍵（`isComposing`、`keyCode` 229、`key === "Process"`）不再送進 Flash、也不再 `preventDefault()`（`web/src/lib.rs`）；(2) 隱藏 `<input>` 的 `compositionstart`／`compositionupdate`／`compositionend` 轉成 `ime_preedit`／`ime_commit`，組字期間的 `input` 事件不再重放成按鍵（`inner.tsx`）；(3) 核心的 IME 通知透過新的通知通道在每個 tick 轉給 JS（`builder.rs`／`lib.rs`），隱藏 `<input>` 會被移到文字欄位的位置（舞台座標經視圖矩陣與 devicePixelRatio 換算成 CSS px），所以候選字視窗會出現在欄位旁邊；密碼欄位會把 `<input>` 切成 `type=password`，瀏覽器會照慣例停用輸入法，和 Flash 一樣；(4) 隱藏 `<input>` 加上 `pointer-events: none` 等樣式，移到欄位上也不會擋住滑鼠。取消組字（Esc）會把預覽文字收回；焦點離開欄位時核心照舊把組字中的文字提交。
- **驗證**：`cargo check`（wasm32）與 `cargo fmt --check` 乾淨；`ruffle-core` 的 mocha 單元測試 **90 通過**（86 + 4 新：`test/ime-composition.ts`，用 jsdom 重演「ㄅ→ㄅㄚ→巴」的事件流、取消組字、虛擬鍵盤純文字輸入、`<input>` 定位與密碼模式）；eslint／prettier 乾淨。**端對端（這個建置）**：無頭 Chrome 載入 0.8.0.26320 擴充功能，開一個只有一個輸入文字欄位的測試 SWF（Haxe，`timffle-work/ime-2026-10-29/e2e`），用 DevTools 協定照 macOS 注音輸入法的事件序列打字（每個鍵 `keyCode` 229、`Input.imeSetComposition` 做預覽、`Input.insertText` 選字）：**12 項全過**——點欄位後隱藏 `<input>` 取得 DOM 焦點且位置與欄位重合（±2 px）、一般按鍵 `a` 只打一次、預覽「ㄅ」→「ㄅㄚ」逐步取代、選字後欄位是「a巴」（預覽消失、不重複）、接著打「ㄋㄧˇ」→「你」接在後面（`a巴你`）、Esc 取消的預覽收回、Backspace 刪掉最後一個字、整段沒有任何重複符號；截圖 `outputs/ime-e2e-final-26320.png`。第一次建置時選字會變成「巴巴」、下一個字會蓋掉前一個字——`Commit` 之前要像 winit 一樣先送空的 `Preedit` 清掉預覽，已修在這個 commit 裡。沒有在真的 macOS 上測——tim 測試後補記在下面。

## 0.8.0.26319 — 2026-10-29（PRO_bata 分支，測試版）

**接著 26318 再從上游撿回 `TextField` 文字格式的 7 項修正與 AVM1 `BitmapData.hitTest` 的預設值，連同上游的 7 個回歸測試。** 只改 Ruffle 核心（wasm）：8 個程式 commit，擴充功能、小幫手（仍是 1.4.1）、文字、權限、設定都沒變。都是通用的 Flash 行為修正（Kamil Jarosz、Ethan Sifferman，2026-10-18～10-23 合併上游），保留上游作者與 `(cherry picked from …)` 標記。

- **`setTextFormat`／`getTextFormat` 的索引處理照真實 Flash**（AVM1 與 AVM2 各一組）：負數、超出長度、`beginIndex > endIndex`、非整數的索引原本有的被夾到錯的範圍、有的套到整段文字；現在與 Flash 一致，空範圍不動格式（`FormatSpans::set_text_format`）。聊天框、公告這類一邊打字一邊套格式的文字欄位最常碰到。AVM2 版對 `null` 格式與 `defaultTextFormat = null` 改成丟 TypeError #2007，之前是默默當成沒事。
- **AVM1 `BitmapData.hitTest` 的 `secondAlphaThreshold` 預設值改為 1**（上游 `8b25621fc`）：原本預設 0，任何透明像素都算打到。
- **沒撿**：`eb1384150`「堆疊追蹤不印非 public 的類別命名空間」及其測試——它的期望輸出依賴另一個尚未撿的 `Array.sort`／`Vector.sort` 改動（`a3fb7a350`），測試檔衝突；屬外觀，等整批跟進上游。
- **驗證**：`cargo fmt --check` 乾淨；完整 SWF 回歸 **4,284 通過**（4,277 + 7 新：`avm1/textfield_set_text_format_args`、`avm1/textfield_set_text_format_text_change`、`avm1/textfield_get_text_format_args`、`avm2/textfield_set_text_format_args`、`avm2/textfield_get_text_format_args`、`avm2/textfield_default_text_format_null`，以及 hitTest 那個），6 個失敗仍是原本的已知差異。沒有真實帳號測試。
- **看過、刻意不改**：Timffle 的 `world_bounds` 3D 分支（26311）對純 2D 物件每幀多走一次父鏈判斷有沒有 3D（`chain_has_3d`），和原本算 `local_to_global_matrix` 的那次走訪深度相同、只是指標比較，剔除時的額外成本遠小於畫一次；不值得為它合併兩次走訪。

## 0.8.0.26318 — 2026-10-29（PRO_bata 分支，測試版）

**從上游 Ruffle（2026-10-15～10-20 之間）撿回 4 項小而獨立的修正，一項省 CPU、一項省記憶體、兩項修當機與消失。** 只改 Ruffle 核心（wasm）：4 個程式檔共約 46 行，另加 4 個上游的回歸測試；擴充功能、小幫手（仍是 1.4.1）、文字、權限、設定都沒變。這些都是通用的 Flash 行為，與任何特定網站無關。每個 commit 保留上游作者與 `(cherry picked from commit …)` 標記。26317 這個號碼留給擱置中的「背景幀率」分支（`bg-framerate-26317`），沒有發行也不併入。

- **舞台外的靜態文字不再送去畫**（上游 `06957005b`，Redu667）：`Graphic`、`EditText`、`Bitmap`、`Video` 畫之前本來就會先看世界範圍有沒有碰到舞台，只有 `DefineText` 的靜態文字每一幀都把每個字形送給渲染器；現在一樣先檢查。真實 Flash 也是用 `DefineText` 標籤裡存的範圍跳過舞台外的文字。對捲動清單、超出畫面的介面省下每幀的繪製呼叫。
- **錯誤的堆疊追蹤最多留 64 層**（上游 `e9bc6242c`，Kamil Jarosz）：真實 Flash 擷取堆疊時只留最內層 64 幀（含原生幀）；Ruffle 原本整條都存，深遞迴丟出的錯誤會帶著幾千層字串。新測試 `avm2/error_stack_trace_limit`。
- **有 `scrollRect` 的物件的世界範圍不再把捲動位移算兩次**（上游 `5e2d01f73`，Kamil Jarosz）：範圍被移到看不見的位置，結果這類物件會被剔除而消失，`hitTestPoint`／`hitTestObject` 也對不到。Timffle 這裡的 `world_bounds` 多了 3D 投影分支（26311），這一段是手動合進去的：3D 路徑不變，2D 路徑改用不含自身捲動位移的矩陣。新測試 `avm2/hit_test_scroll_rect`、`visual/scroll_rect_culling`（視覺測試需要 GPU，在本機標 ignored）。
- **`Array.join`／`Vector.join` 期間元素的 `toString` 改動陣列不再 panic**（上游 `308ad70ae`，Kamil Jarosz）：原本一邊借著儲存區一邊轉字串，`toString` 裡改陣列就撞 RefCell；現在照 Flash 的做法先讀一次長度、逐個取元素，`Vector` 缺元素丟 RangeError #1125。新測試 `avm2/array_join_reentrant`、`avm2/vector_join_reentrant`。
- **驗證**：`cargo fmt --check` 乾淨；`ruffle_core` 單元測試 135；完整 SWF 回歸 **4,277 通過**（4,273 + 4 新），6 個失敗仍是原本的已知差異（3 個 Matrix3D、`textblock_recreateline`、`flash_net_classes`、`loader_duplicate_class`）。**沒有**跑真實帳號測試、沒有量 CPU 數字——這一版的改動都是上游已合併、行為對照真實 Flash 的修正，風險在於 Timffle 自己的 3D 範圖分支，而 3D 測試（38 項）與 Timffle 的 5 個測試都過。
- **看過但沒撿的上游改動**（同一段期間共 129 個 commit）：wgpu 渲染器合併繪製呼叫的整組重構（Nathan Adams，約 40 個 commit，與 Timffle 的「低 uniform 上限 GPU」修補在同一處 `MAX_TRANSFORMS_PER_CHUNK` 相撞，要等下次整批跟進上游）；`removeChild`／`removeChildren` 事件順序與 Error #2094（改變遊戲可觀察的行為，需要先對真實 Flash 比對）；`Context3D` 修正（摩爾莊園等不用 Stage3D）；AVM1 的 `BitmapData.hitTest` 預設值、`ExternalInterface` 搬到 AS；文字格式索引修正（`setTextFormat`／`getTextFormat`，共 6 個 commit，可能影響聊天框，下一輪連測試一起撿）。

## 0.8.0.26316 — 2026-10-28（正式版）

**正式版：把 `PRO_bata` 的 0.8.0.26311–26315（記憶體優化、載入過的 SWF 會釋放、`Loader.unloadAndStop()`、摩爾莊園餐廳員工拉姆閃白）合併回主線發行。小幫手有更新（1.4.1）**：版本字串從 1.4.0 改成 1.4.1，安裝檔重新發佈到 `Im-Tim-mI/Timffle-Helper` 的 `v1.4.1`；程式的改動就是 26311 記的那些（每筆資料往返的配置大幅減少、讀取緩衝延後配置、拒絕連線依 errno 判斷、同版本重裝不動執行中的檔案），通訊協定仍是 2，**和 1.4.0 完全互通**：1.4.0 的小幫手配這一版的擴充功能照樣能用（區網架站要求的最低版本仍是 1.4.0），重跑安裝程式只是換成較省記憶體的版本，不是必要。**沒有新權限、沒有新設定、沒有新文字**。

- **與 0.8.0.26310 相比**（細節見下面 26311–26315 各段）：
  - Ruffle 核心（wasm）：載入過的 SWF 沒人引用時會釋放（26312）；回收器知道大緩衝與 SWF 庫解碼後的大小（26311、26313）；`Loader.unloadAndStop()` 依 Adobe 文件完整實作（26313）；圖片與聲音的位元組不再存兩份（26313）；`Sound` 物件被回收時從混音器解除註冊（26311）；3D 改用每物件旗標，純 2D 內容回到快路徑，並修好 `matrix3D` 自我 `append` 會當掉（26311）；SWF 9 的 goto 時機與真實 Flash 相同，修好摩爾莊園餐廳員工拉姆閃白（26315）。
  - 擴充功能：載入中被移除的播放器會被銷毀、離開頁面時解除監聽器、送往小幫手的資料編碼更快（26311）；「直接下載安裝程式」改從 `v1.4.1` 下載（`HELPER_RELEASE`）。
  - 小幫手 1.4.1：見上。
- **26314** 是只在開發機的診斷版，沒有發行也不併入。
- **文件**：三種語言 README、`BUILD.md`、`PROTOCOL.md`、ZIP 內 `README.txt` 的版本號。

## 0.8.0.26315 — 2026-10-28（PRO_bata 分支，測試版）

**修正摩爾莊園餐廳員工拉姆閃白（身體變白、只剩帽子）。** 只改 Ruffle 核心（wasm）：兩個時機、共 4 個檔案約 50 行；擴充功能、小幫手（仍是 1.4.0）、文字、權限、設定都沒變。

- **起因**：作者在 26312／26313 看到餐廳的員工拉姆一直閃白。查證後**不是 26312 記憶體修補的回歸**——26311 的截圖裡也有（10/27 第一次餐廳測試的 46 張截圖裡至少 3 張），只是之前沒人僱過員工所以沒發現；把庫釋放整個關掉、把回收器換回原本的、分段標記，白的比例都一樣（86 幀裡 15–18 幀）。真正的機制：員工每秒換一次走路目標，換方向時主程式對拉姆骨架（`lamubone.swf`，**SWF 第 9 版**）的方向影片片段呼叫 `gotoAndStop`，新方向的身體符號在建構式裡 `addFrameScript(0, …)`，第 1 幀腳本透過 `loaderInfo.sharedEvents` 送事件回主程式、主程式才套上顏色（`ColorTransform`）。Ruffle 對 SWF 9 的 AS3 影片在腳本觸發的 goto 不跑巢狀幀階段（上游 2023 年為 who_killed_travolta 等遊戲加的特例，作者自註「不是 100% 正確」），結果 goto 放進顯示清單的新身體要到**下一幀**的建構階段才建 AS3 物件、再下一個腳本階段才跑第 1 幀腳本——中間畫了一幀沒上色的白身體；在 24 fps 就是每次換方向閃一下。
- **用真實 Flash 32（Wine）量出的規則**：SWF 9 從**幀腳本階段**發出的 goto，Flash 會在那段腳本返回之後、同一幀的 `exitFrame` 之前，建構 goto 放進來的子物件並跑它們的第 1 幀腳本（沒有重新廣播 frameConstructed、也不重跑舞台的幀腳本——上游特例那部分是對的）；從 `enterFrame`、`exitFrame` 或 Timer 發出的 goto 則留到下一幀（Ruffle 原本就一致）。SWF 10 以上走完整的巢狀幀（Ruffle 原本就一致）。
- **修法**：`UpdateContext` 多一個 `goto_construct_queue`；SWF 9 的 goto 若發生在幀腳本階段就把影片片段排進去；幀腳本階段結尾（`exitFrame` 之前）對排隊的片段跑 `construct_frame`，建構式裡的 `addFrameScript` 會落進原本就有的 `frame_script_cleanup_queue`，接著立刻執行——順序與 Flash 完全相同。其他版本、其他階段的 goto 不動。
- **測試**：新增 `avm2/timffle_goto_child_framescript_v9` 與 `_v10`（同一份 Haxe 原始碼分別以 SWF 9／10 編譯；期望輸出是真實 Flash 32 的結果，兩次執行一致）：修前 v9 差在「goto 之後 BodyC ctor／frame1 晚一幀」，修後 v9 與 v10 都與 Flash 逐行相同。上游的 `swf_9_goto_in_enter_frame`、`swf_9_goto_in_construct_frame`、`movieclip_queued_noop_goto_swf9/10`、`swf_9_queued_goto_scripts*` 仍過。完整 SWF 回歸 **4,273 通過**（4,271 + 2 新），6 個失敗仍是原本的已知差異；`ruffle_core` 單元測試 135；`cargo fmt --check` 乾淨。
- **第二個時機（同一版一起修）**：驗證第一個修法時白拉姆還在（86 幀裡 24 幀），再加「goto 發生在哪個幀階段」的紀錄才看到：這個遊戲的換方向大多是由**計時器／Socket 事件**在兩幀之間觸發的（`Idle` 階段），而不是幀腳本。真實 Flash 對這種 goto 一樣把新子物件留到下一幀建構，但 Flash 只在跑完一幀的各階段之後才畫面；Ruffle 的 `tick` 是先跑幀、再跑計時器與 Socket，接著就渲染，於是把「已放進顯示清單、建構式與第 1 幀腳本都還沒跑」的身體畫了一幀。修法：SWF 9 在 `Idle` 階段的 goto 設定 `render_waits_for_frame`，下一幀跑完之前 `needs_render()` 回 false（也就是和 Flash 一樣，計時器改的畫面要到下一幀才看得到）；跑完一幀就清掉。其他版本與階段不受影響。
- **真實帳號驗證**（同一帳號、同一餐廳、重新僱用小米與賽利各 1,000 摩爾豆、同一套 15 分鐘每 10 秒截圖的流程，白斑偵測器 + 肉眼逐張確認）：**87 幀裡 0 幀白**；之前 26311–26314 各版都是 86 幀裡 15–26 幀。兩個員工整段都在走動、顏色正常，食譜面板正常，主控台沒有新的錯誤類別。只修第一個時機時仍是 86 幀裡 24 幀白，確認兩個修法都需要。
- **順帶**：這一輪為了找原因做的分段標記（26314，未發行）不併入；量測與診斷版都只在開發機。

## 0.8.0.26313 — 2026-10-28（PRO_bata 分支，測試版）

**接著 26312 的三項：回收器知道解碼後的大小、`Loader.unloadAndStop()` 完整實作、圖片與聲音的位元組不再存兩份。** 只改 Ruffle 核心（wasm）；擴充功能、小幫手（仍是 1.4.0，執行檔與 26311 相同）、文字、權限、設定都沒變。

- **回收器知道一個 SWF 庫解碼後有多大**：gc-arena 只算物件數，26311 起只多報了 SWF 位元組；現在預載每個定義標籤時依類型估算解碼後的大小一起報給回收器——形狀／變形／字型／靜態文字 6 × 標籤長度、DoAbc 8 ×、圖片與聲音 1 ×，四種 DefineBits 另加精確的 寬 × 高 × 4。只改回收的**時機**，不改釋放什麼。沒有動全域的回收節奏（`sleep_factor`）：那會讓完全閒置的場景也多花一倍標記時間；按載入量計費則只在有載入時才加速。測試 `timffle_library_pacing`（連續載入 12 次含 1024×1024 圖的子 SWF，不強制回收）：原本整段只完成 1 次回收、13 個庫全堆著；現在 9 次、同時最多 4 個。
- **`Loader.unloadAndStop(gc)` 不再只是 `unload()`**，依 Adobe 文件分四步：(a) 停掉子內容底下所有 `MovieClip` 時間軸與聲音（時間軸聲音，以及子 SWF 程式用 `Sound.play()` 拿到的每個 `SoundChannel`——`SoundChannel` 現在記得是哪個 SWF 建的）；(b) 移除子 SWF 建立的 `Timer`／`setTimeout`／`setInterval`（計時器記得建立者），其 `Timer.running` 讀到 false；(c) 從 Stage 拆掉子 SWF 註冊的所有監聽器，從每個廣播物件拆掉它的 `enterFrame`／`exitFrame`／`frameConstructed`（判定方式：監聽函式所屬的 SWF；`render` 與掛在其他物件上的監聽器照 Adobe 文件不動）；(d) `gc=true` 時這一幀結束的回收跑完整一輪（SWF 看不到半途狀態）。「子 SWF 的」以 SWF 身分判定而不是 ApplicationDomain，所以載進父層網域的內容也不會動到父層的監聽器、計時器、聲音；只停內容子樹的時間軸。**沒做**：activate／deactivate（Ruffle 本來就不派發）、Camera／Microphone、NetConnection／NetStream／Socket 的關閉（這些物件還沒有「誰建的」紀錄）。新測試 `avm2/timffle_unload_and_stop`（期望輸出依 Adobe 文件寫成，沒有用真實 Flash 比對）。
- **內嵌圖片與聲音的壓縮位元組改成指向 SWF 資料的視圖**（`CharacterBytes`、`SoundData`），不再各複製一份；只有舊式 `DefineBits` 真的要把 `JPEGTables` 黏進去時才保留一份複本。解碼結果逐位元組相同（單元測試比對無損 v1/v2、含表 JPEG、含 alpha 的 JPEG3、三種 DefineSound，與 1 秒混音輸出）。量到的：`bitmapbuttons` 12 張圖原本多存 14,211 B、`sound_play` 3 個聲音多存 19,880 B，現在都是 0——一個庫從約 1.8–1.9 倍 SWF 大小變成 1 倍。取捨：movie 已被釋放但還在播的聲音，會在剩餘播放時間內留住整個 SWF 緩衝（之前是永遠留住 SWF 加一份聲音複本，所以每種狀態都比以前少）；無限迴圈的聲音由 `unloadAndStop()` 處理。
- **測試**（合併後的樹）：`ruffle_core` 單元測試 135（含 `audio,mp3` 141）、`ruffle_common` 12、`swf` 95+33；**完整 SWF 回歸 4,271 項通過**，6 個失敗全是原本就標示的已知差異（3 個 Matrix3D 邊界、`textblock_recreateline`、`flash_net_classes`）與 `loader_duplicate_class`；`cargo fmt --check` 乾淨。注意：多個工作樹共用同一個 cargo target 時，`ruffle_core` 的 build script 輸出（playerglobal 與原生函式表）會互相覆蓋，驗證前要 `touch core/build.rs`。
- **真實帳號第三次對照**（同帳號、同餐廳、同一套 10 回合步驟，31 分鐘；三版並列）：
  - SWF 庫數：26311 漲到 184 不降；26312 每約 6 分鐘降回 71–73；**26313 每 4–5 分鐘降回 72–79**（回合內 5 次）。
  - wasm：26311 479→1,783 MB；26312 487→1,041；**26313 441→930**（同樣回合數 +488 vs +554 MB，再少 12%；對 26311 少 60%）。**出現兩段整整 6 分鐘 wasm 一個位元組都沒漲**（含最後六個回合），閒置回合 +0；換地圖仍會漲。最大程序常駐 2,046 → 1,412 → **1,301 MB**。
  - CPU：十回合腳本時間 506 → 473 秒（−6.5%），沒有量到更頻繁回收帶來的額外成本（單次量測，不當定論）。
  - 食譜面板 6 個圖示齊全、員工都在、顧客會動、沒有凍結、Chrome 正常結束、沒有新的錯誤類別。遊戲載入次數不變（246 次／97 個網址）。
- **還沒做**：Windows、macOS 實機（要作者實測）；NetConnection／Socket 的 `unloadAndStop` 關閉；更長時間（數小時）的餐廳場景。

## 0.8.0.26312 — 2026-10-28（PRO_bata 分支，測試版）

**載入過的 SWF 現在會釋放了。** 這一版只改 Ruffle 核心（wasm）；擴充功能、小幫手（仍是 1.4.0，執行檔與 26311 相同）、文字、權限、設定都沒變。沒有任何一項改變 SWF 看得到的行為：還被 `Loader`／`LoaderInfo`／`ApplicationDomain`／顯示物件／類別引用的內容照常留著，`new 符號類別()` 仍可用，重新載入同一個 SWF 仍得到全新的類別與靜態變數（不會依網址或內容去重）。

- **起因（在真實遊戲量到的）**：作者要求查「摩爾莊園餐廳僱兩個員工跑會不會崩」。26311 跑 53 分鐘沒崩，但遊戲分頁的轉譯程序從 703 MB 漲到 2.93 GB、每分鐘約 44 MB、從不下降。用量測版（每 60 秒印 SWF 庫數量、SWF 位元組、聲音數、wasm 記憶體）重跑 31 分鐘：**漲的 99% 是 wasm 線性記憶體**（程序裡 wasm 以外的部分固定約 220 MB，JS 堆 5–6 MB）；SWF 庫 52 → 219 從不減少；**遊戲本身的寫法就是反覆載入同樣的 SWF**——顧客拉姆的骨架 `lamubone.swf` 每 25 秒載一次（30 分鐘 55 次）、開一次食譜面板重載 7 個 SWF（面板 + 6 個菜色圖示）、寵物技能特效每次都重載；HTTP 快取有命中，但 Ruffle 每次都解析成新的 movie 並永遠留著。**每次載入約留下 8 MB wasm**（是 SWF 檔本身的 15 倍），所以漏的是解碼後的資料（形狀與網格、點陣圖與 GPU 貼圖、字型、ABC 類別與 `ApplicationDomain`），不是 SWF 位元組。聲音數與 GC 物件數都是平的。上游 Ruffle 知道這個問題（2026-10-07 把 `SwfMovie` 改成 GC 指標是「修正 movie 記憶體洩漏的必要一步」），但至今沒有修法。
- **做法**：`library.rs` 的 movie → 庫對照表與 `SymbolClass` 的類別 → 符號對照表改成 **ephemeron**（只弱引用鍵）。回收器標記完成後多一回 finalization（`Player::gc_step` 取代原本的 `collect_debt`）：凡是從別處仍可達的 movie，它的庫才被「復活」並接著標記（庫的內容可能連到別的 movie——父網域、父類別、登錄在別的 movie 類別上的符號——所以重複到不再有變化為止）；沒人引用的 movie 的庫在 **sweep 之前**就移除，不會留下懸空指標；被移除的庫裡的 `DefineSound` 交給音訊管理器，等沒有在播放時解除註冊。庫本身用 `Box` 配置、以 `NonNull` 持有，由一個懶配置的 `Gc<LibraryAnchor>` 代表它接受追蹤；不變量（單一擁有者、追蹤與變動不重疊、死的 anchor 與它的項目在同一回收週期內一起消失、purge 在 sweep 之前所以 movie 位址不會被重用到舊項目、增量標記時 root 會重新變灰）寫在 `library.rs` 檔頭與開發機 `timffle-work/mem-2026-10-27/reports/impl-w6.md`；零 `unsafe` 的寫法（值改成 `Gc<RefLock<MovieLibrary>>`）可行但要改幾十個呼叫端，留待後續。新增 `Player::force_full_gc()`（只給測試用）。
- **測試**：新增 `tests/tests/library_release/`（同一個子 SWF 載入 4 次、卸載、強制完整回收，庫數 1→5→3→1）與 `avm2/timffle_library_release`（輸出比對）。過程中發現 Haxe 編譯的 SWF 會把閉包裝在共用的 `Array.prototype`／`Math`／`Date` 上，所以最後載入的那一份會被合法地留住——真實 Flash 也一樣；測試把這些拆掉之後 4 份全部釋放。`ruffle_core` 單元測試 132、SWF 回歸 loader 49（另 1 個是早就有的父層優先網域查詢差異）、unload 14、loaderinfo 11、symbol_class 5、font 24、sound 42、bitmapdata 34、applicationdomain 2、26311 新增的 3 個 3D 測試全過；`cargo fmt --check` 乾淨。
- **真實帳號對照**（無頭 Chrome、SwiftShader、Linux；同一帳號、同一餐廳、同一套 10 回合步驟：8 回合開食譜面板 5 秒再關、2 回合只晃滑鼠，每回合等 2 分鐘，最後換地圖到淘淘樂街再回來；各 31 分鐘）：
  - **SWF 庫數會降了**：每約 6 分鐘一次回收把它拉回 71–73（77→72、87→73、92→72、90→71），換地圖回來一分鐘後 124→87；26311 是 52→219 從不減少。SWF 位元組 42→54 MB（26311：41→108 MB）。
  - **wasm 記憶體**：487→1,081 MB（+594，每分鐘 22 MB）；26311 是 479→1,811 MB（+1,331，每分鐘 49 MB），**少 55%**。每回合開食譜面板平均 +49 MB（原 118 MB），**只晃滑鼠的回合從 +47 MB 降到 +1.5 MB**（閒置成長幾乎消失）。wasm 線性記憶體不會縮，剩下的成長是每次回收之間活著的約 20 個 movie（約 160 MB）造成的高水位與碎片，階梯愈來愈小（+82、+112、+63、+40、+15 MB），有兩段 4 分鐘完全不漲；31 分鐘還不夠說它已到頂，但已不是線性成長。
  - 最大程序常駐記憶體 755→1,412 MB（原 695→2,046 MB）。聲音數 22、GC 物件數、JS 堆都平的，和原本一樣。
  - **沒有壞掉**：食譜面板每次開都 6 個菜色圖示齊全（換地圖回來再開也是）、顧客拉姆持續進門且會動、兩個員工都在、每 60 秒的計數器準時、沒有凍結、Chrome 正常結束；主控台只有原本就有的良性錯誤。遊戲的載入次數不變（238 次、105 個網址，`lamubone` 57 次、食譜組 9 次）——遊戲還是一直重載，只是庫現在會放手。
- **還沒做／下一步**：讓回收更快跟上（目前回收器只知道 SWF 位元組數，不知道解碼後的 8 MB，所以兩次回收之間堆積約 160 MB；可在建庫時向回收器報告解碼後的大小）；`unloadAndStop()` 仍只做 unload；圖片與聲音的位元組仍各存兩份；餐廳以外的長時間場景、Windows 與 macOS 實機都還沒量。

## 0.8.0.26311 — 2026-10-27（PRO_bata 分支，測試版）

**記憶體處理與釋放的優化（作者要求的主題）。這一版建在 `PRO_bata` 分支：它等於主線 0.8.0.26310 加上優化；主線（商店版）沒有改。** Ruffle 核心（wasm）、擴充功能、小幫手程式都有改；通訊協定仍是 2，**小幫手版本字串仍是 1.4.0，但 ZIP 裡的小幫手執行檔內部有改**（只減少配置，與已發佈的 1.4.0 安裝檔互通；正式發行時再改成 1.4.1 並重發安裝檔）；**沒有新權限、沒有新設定、沒有新文字**。沒有任何一項改變 SWF 看得到的行為（API 語意、事件順序、數值），只改記憶體何時釋放與怎麼配置。

- **起因與做法**：三個調查（Rust 核心、擴充功能、小幫手）先各自讀完程式找出「永不釋放」「釋放得太晚」「每次都多複製」的地方（報告在開發機 `timffle-work/mem-2026-10-27/reports/`），再分四個工作樹實作。結論：擴充功能的 Socket 橋接與小幫手都**沒有會隨時間累積的洩漏**；真正的問題在播放器的 JS 膠合層與 Ruffle 核心。
- **Ruffle 核心（wasm）**：
  - **聲音會從混音器解除註冊了**：`Sound.load`／`loadCompressedDataFromByteArray` 載入的 MP3 原本永遠留在 wasm 堆（混音器沒有「解除註冊」）；現在 AVM2 與 AVM1 的 `Sound` 物件被回收或重新載入時釋放，還在播放的聲音等播完才釋放，SWF 內建（`DefineSound`）的聲音不動。
  - **回收器知道大緩衝的大小了**：gc-arena 原本只算物件數，一張 2.4 MB 的 `BitmapData` 和一個小物件算一樣，所以沒 `dispose()` 的大圖、`ByteArray`、載入的 SWF 要等很久才回收，而 wasm 的記憶體長大後不會縮回去。現在建立或放大 `BitmapData`、載入 SWF、`ByteArray` 長到 64 KiB 以上時都向回收器報告位元組數（每 256 位元組算一個物件，`BYTES_PER_GC`），只改回收的時機。
  - **共用 `BitmapData` 的死連結會清掉**：每個 `new Bitmap(shared)` 都在共用圖上留一筆弱參考，`Bitmap` 被回收後那筆仍留著、釘住它的記憶體，而且每次改像素都要走一遍；現在清單長到 8 之後、每次長一倍時先把死掉的清掉。
  - **離開舞台時釋放 `cacheAsBitmap`／濾鏡的貼圖**：關掉但還被引用的面板、提示框，原本一直佔著和它一樣大的 GPU 貼圖；現在離開顯示清單就丟掉貼圖（設定保留），加回來時重畫一次。
  - **GPU 回讀緩衝池不再永遠留著最大的那一塊**（WebGL 時那一塊住在 wasm 堆：對 2048×2048 的圖讀一次像素就留 16 MiB）：超過 4 MiB 的不回池、池裡最多 2 塊。
  - **合併上游 2026-10-16 的音訊修正**（`45366370e`）：`onended` 閉包的 `Rc` 循環，原本同一頁重建或重載播放器時整個混音器連同所有聲音都留著。
  - **Socket 送出時不再複製**（`mem::take`），空的接收緩衝超過 1 MiB 時縮回 64 KiB，關閉時釋放。
  - **3D 的每物件旗標取代永不清除的全域 `ANY_3D`**（10/22 稽核留下、這次完成）：原本任何物件做過 3D 之後，整個工作階段每次 `getBounds`／座標轉換／命中測試都走慢路徑；現在每個容器記自己底下有沒有 3D 子孫，純 2D 的內容又回到快路徑。順便修了對 `transform.matrix3D` 做 `m.append(m)` 會當掉（RefCell 重複借用）的問題。新增三個回歸測試：`matrix3d_live_self_append` 與真實 Flash 完全一致；`display_object_3d_leave_restores_2d`、`display_object_3d_projected_bounds` 的期望輸出改成真實 Flash 32（Wine）的結果並標為已知差異——Ruffle 的 3D 模型仍有幾處與 Flash 不同（`pixelBounds` 的捨入、`concatenatedMatrix` 的單精度、3D 物件的 `hitTestPoint`、`matrix3D = null` 之後保留什麼），留待後續。
  - **刻意不做**：「保留的 `Matrix3D` 改成弱參考」——真實 Flash 本身就讓保留的 `transform.matrix3D` 把已移除的物件留住，而且再指派給別的物件仍丟 Error #2189，改了會被 SWF 看出來。**載入過的 SWF 永不釋放**（`library`，上游也還沒解）與 `unloadAndStop()` 只做了 unload 這兩項是最大的記憶體問題，但要先量再動：見「沒有驗證」。
- **擴充功能與播放器膠合層**：
  - **載入中被移除的播放器會被銷毀**：`<ruffle-object>` 在 wasm 下載／建立期間被頁面移走時（換頁、重新登入重建 DOM、廣告頁框拆掉），原本 `destroy()` 已經跑過卻沒東西可銷毀，之後建好的實例連同 wasm 堆、音訊、rAF 迴圈與 Socket 一直跑到關閉分頁；現在每次載入有編號，每個 `await` 之後檢查元素還在頁面上且沒有更新的載入，否則安靜地把剛建好的實例銷毀。還在頁面上的元素行為完全不變，包括載入中被移動的元素。
  - **播放器離開頁面時解除三個監聽器**（`languagechange`、`pointerdown`、`visibilitychange`），原本每個都把整個播放器物件留住；用一個 `AbortController`，加回頁面時重新掛上。
  - **polyfill 的 `MutationObserver` 不再每筆變動配置陣列**（判斷結果相同）；播放器的 shadow 範本改成第一次用到才建（原本每個頁框載入時就建）。
  - **送往小幫手的資料用原生 `Uint8Array.prototype.toBase64` 編碼**，沒有時用分塊 `apply` 加一次 `join`；輸出逐位元組相同（測試和舊實作比對 0、1、2、3、100、65536 位元組）。Node 24 量 2000 次 64 KiB：舊 11 s、備援 2.1 s、原生 0.05 s。
  - `player.html` 的 `loadedmetadata` 改成單一具名處理器。
- **小幫手（Go）**：每一筆資料往返的配置從 35 KB 降到 1.3 KB（100 位元組）、45 KB 降到 5 KB（1400 位元組）、299 KB 降到 100 KB（32 KiB）；讀取緩衝第一次讀才配置（只送 `hello` 的探測程序仍約 2.8 KB）；新增基準測試。唯一的線上差異是訊框的 JSON 欄位順序（`type` 在前），擴充功能是以物件接收，不受影響。順便修好一個測試（`TestCopyMismatchDoesNotReplaceOwnedBinary`）：0.8.0.26308 之後「同版本重裝不動執行中的檔案」讓測試注入的壞複本從來沒被用到，測試改成安裝不同的建置；保證本身沒變。
- **驗證**（開發機，Linux x64）：擴充功能單元測試 **320 項**（原 318）、核心（`web/packages/core`）mocha **86 項**（原 65）全過，型別檢查與 ESLint 乾淨；小幫手 `go test -race ./...`、`-tags localtest`、`gofmt`、`go vet` 全過；Rust：`ruffle_core` 單元測試 132 項、`ruffle_common` 11、`ruffle_render_wgpu` 2 全過，SWF 回歸測試 sound 42、socket 16、bitmapdata 34、3d 38（另 3 個是早就標為已知差異的 Matrix3D 邊界案例，仍差一行）、loader 49（另 1 個是父層優先網域查詢的已知差異）全過；`cargo fmt --check` 乾淨，wasm32 的 `cargo check` 通過。
- **真實帳號的遊戲測試**（無頭 Chrome、SwiftShader、Linux，機器負載約 16；0.8.0.26308 的 ZIP 當對照，各跑一次同一套步驟：登入 → 快速開始 → 進入世界 → 閒置 30 秒 → 滑鼠掃動 20 秒 → 走路 → 開地圖 → 掃動 15 秒 → 閒置 60 秒）：26311 登入、進入世界、走路、開地圖都正常，主控台只有原本就有的良性錯誤。Chrome 全部程序的常駐記憶體峰值：26308 **2,497 MB**、26311 **2,431 MB**；最大的那個程序（遊戲分頁的轉譯程序）：26308 **870 MB**、26311 **783 MB**（少約 10%；只各跑一次、機器有其他負載，當作方向而不是精確值）。主執行緒的腳本時間：世界閒置 30 秒 14.7 s → 13.2 s、掃動 20 秒 8.8 s → 8.8 s、地圖掃動 15 秒 9.1 s → 9.1 s、閒置 60 秒 24.0 s → 20.8 s（世界裡掃動滑鼠的成本沒有變：3D 旗標幫到的是登入轉盤之後的純 2D 內容，這套步驟量不到）。
- **測試時發現、沒有修（兩版都有）**：擴充功能剛載入後馬上開遊戲頁，有時頁面看到的是「遊戲下載」的備援畫面而不是遊戲——背景服務是在啟動時才向 Chrome 註冊要注入到頁面的腳本（`registerContentScripts`，之後 Chrome 會記住），註冊還沒完成就載入的那一頁沒有 Flash 外掛的模擬，頁面因此判定沒有 Flash；重新整理就正常。短測各跑 4 次：26308 4 次都正常，26311 2 次遇到（樣本太小，不能說是這一版變差）。只影響安裝或更新擴充功能之後的第一次載入。
- **沒有驗證**：**wasm 線性記憶體本身沒有量**（上面量的是整個程序；要分辨「載入過的 SWF 永不釋放」占多少，需要在遊戲裡玩一小時、每分鐘記錄 SWF 庫的數量與大小、聲音數與 wasm 記憶體，這也是決定要不要動它的依據）；Windows 與 macOS 實機。
- **另外發現、沒有修**：上游的問題——`Sound.load` 還在載入時呼叫 `loadCompressedDataFromByteArray` 會以 "Tried to replace sound" 當掉。

## 0.8.0.26310 — 2026-10-26

**羅技優惠碼區塊的聲明改成揭露分潤**：「使用此優惠碼購物時，Timffle 作者會獲得分潤。Timffle 不是羅技的產品，也沒有得到羅技背書。」取代原本的「Timffle 這個專案與羅技毫無關係」。只有英文與中文（`en`、`zh_TW`、`zh_CN`）的這一句文字、README 與文件改變；小幫手仍是 1.4.0（**不需要重跑安裝程式**）；**沒有新權限、沒有新設定**。

- **起因**：作者說明有人用 `LOGITIM` 購物時，他會獲得分潤。Chrome 線上應用程式商店的政策規定聯盟計畫要在商店頁、使用者介面與安裝前清楚說明，原本「與羅技毫無關係」的說法也就不正確了。
- **改了什麼**：`timffle_promo_disclaimer`（英文、繁體中文、簡體中文）；三種語言 README 的「羅技優惠碼」一節、`NOTICE.md`、`ARCHITECTURE.md`、`timffle/locales/README.md`。
- **小幫手下載倉庫公開**：`Im-Tim-mI/Timffle-Helper` 從這天起是公開倉庫，「直接下載安裝程式」按鈕對所有人都能用（程式沒改）。
- **驗證**：從 tag 的乾淨工作目錄建置（`47e0ab0e4`，ZIP 內嵌的 commit 編號就是它），擴充功能單元測試 **312 項**全過，打包前後的路徑檢查都通過。發行 ZIP `timffle-chrome-0.8.0.26310.zip`（SHA-256 `04776b6d07c6239f7ebfcc62dd0219a82790faaf981d740c7bff5f89cfa3a912`）和 0.8.0.26309 的 99 個檔案比對：**89 個逐位元組相同**（含 wasm 與 7 個小幫手執行檔）；不同的是 `NOTICE.md`、三種語言的 `messages.json`（只有 `timffle_promo_disclaimer`）、`manifest.json`（只有版本號）與 5 個 JS（只有內嵌的建置時間與 commit 編號）。商店 ZIP `timffle-chrome-store-0.8.0.26310.zip`（85 個檔案，SHA-256 `9afc6169ccd7522a31891f02779cc563996755cb0904c21dafb5a291d17c1e66`）在無頭 Chrome 載入成功，英文與繁體中文介面的彈出視窗與設定頁都顯示新的聲明。

## 0.8.0.26309 — 2026-10-26

**給 Chrome 線上應用程式商店的版本：程式與 0.8.0.26308 完全相同，只有版本號不同。** 商店每次上傳的版本號都要比前一次大，建立商店項目時用的是 0.8.0.26308，所以送審從這一版開始；GitHub 的發行 ZIP 也同步成這一版。小幫手仍是 1.4.0（**不需要重跑安裝程式**）；**沒有新權限、沒有新設定、沒有新文字**。

- **商店用的套件**：新增 `timffle/scripts/package-store.py`，從發行 ZIP 做出商店要的 ZIP：擴充功能放在最上層、`manifest.json` 拿掉 `key` 欄位（商店不接受，也用不到）、附上 `LICENSES/` 與 `NOTICE.md`；連線小幫手、安裝程式與 `README.txt` 不放。結果含 PEM 私鑰、執行檔或安裝腳本，或沒通過 `check-no-build-paths.py` 時拒絕產出。
- **擴充功能 ID 不變**：商店項目的 ID 就是原本的 `eandddnbchclalbjkhfelhjhpijifcog`（建立項目的第一次上傳附了私鑰，商店依它沿用原本的 ID），所以小幫手 1.4.0 也接受商店版。
- **說明文件**：三種語言 README 的版本號與建置指令、`BUILD.md`（新增「Chrome 線上應用程式商店的套件」一節）、兩個建置腳本的用法說明。
- **驗證**：從 tag 的乾淨工作目錄建置（`e3d7d920e`，ZIP 內嵌的 commit 編號就是它），擴充功能單元測試 **312 項**全過，打包前後的路徑檢查都通過。發行 ZIP `timffle-chrome-0.8.0.26309.zip`（SHA-256 `2850c1051a4abdbc990788b55e600c44cb6cf21db78ebb5fedcaf48cb8b89608`）和 0.8.0.26308 的 99 個檔案比對：**93 個逐位元組相同**（含 wasm 與 7 個小幫手執行檔），`manifest.json` 只差版本號，另外 5 個 JS 只差內嵌的建置時間與 commit 編號。商店 ZIP `timffle-chrome-store-0.8.0.26309.zip`（85 個檔案，SHA-256 `d78bd75e9c9660d40d1fdebcae44eadd403e95f92da22afcd96e3dd381cd5f46`）在無頭 Chrome 載入成功：背景服務啟動，彈出視窗與設定頁正常顯示版本。`package-store.py` 另以反例確認：含 PEM 私鑰或執行檔時拒絕並刪掉輸出、不覆寫既有檔案、不是發行 ZIP 時拒絕。程式與 26308 相同，所以端對端測試沒有重跑。

## 0.8.0.26308 — 2026-10-21

**「請先安裝連線小幫手」視窗偵測到小幫手之後，最上面那一格直接改寫成「已偵測到小幫手（版本 …）。按「繼續」重新載入遊戲頁面。」，下面原本另外顯示這句的那一格拿掉。** 只有視窗的程式、樣式、文件與測試改變；沒有新文字（用的是原本那一句）；小幫手仍是 1.4.0（**不需要重跑安裝程式**）；**沒有新權限、沒有新設定**。

- **起因**：作者看了 0.8.0.26307 偵測到小幫手後的視窗：上面那一格還寫著「尚未安裝連線小幫手，線上遊戲無法連線。」，下面另一格卻寫「已偵測到小幫手（版本 1.4.0）。按「繼續」重新載入遊戲頁面。」，前後矛盾。要求：裝好之後上面那一格改成「已偵測到…」，下面那一格移除。
- **改了什麼**：`showHelperReady`（`helper-wait.ts`）把「已偵測到小幫手（版本 …）。按「繼續」重新載入遊戲頁面。」寫進上方寫問題的那一格（`#helper-text`，原本就是 `role=status`，讀螢幕程式會念出新內容），並把等待那一行（`#helper-wait`）收起來（`hidden`；它的 `data-state` 仍改成 `ready`，給測試讀）；「繼續」啟用並亮起、下載鈕退回一般樣式，都和之前一樣。**還在等待時視窗完全沒變**：上方寫問題，下面那一行寫「等待安裝完成中…」。不相容（`incompatible`）與區網舊小幫手的視窗一樣：偵測到可用的小幫手後，上方那一格改寫成「已偵測到…」。`prompt.css` 拿掉用不到的「亮起時等待行加外框」規則。
- **說明文件**：`ARCHITECTURE.md` 3b、`TESTING.md`。
- **驗證**：擴充功能單元測試 **312 項**全過（數目不變；改寫了 `showHelperReady` 的測試：上方那格的文字、等待行收起與它的狀態，以及提示頁的接線與樣式規則），型別檢查與 ESLint 乾淨。端對端測試的期望值一併改成新的樣子（`browser-auto-tests.mjs` 的 `isReady`、`lan-tests.mjs`、`locale-tests.mjs` 的「亮起」版面）。
- **發行包**（tag `v0.8.0.26308` = `5258f1be9`，GitHub Release，2026-10-22）：`timffle-chrome-0.8.0.26308.zip`（16,399,209 位元組，SHA-256 `68b334fed8844d3d60168af3e0601e9e21af00b4f1353e2df351471b5d8dad63`）。從 tag 的乾淨工作目錄建置，ZIP 內嵌的 commit 編號就是這個提交；建置時的單元測試 312 項全過，打包前後的路徑檢查通過（78 與 99 個檔案），另以獨立腳本掃描整個 ZIP，上傳後下載回來（與上傳的逐位元組相同）再檢查一次也通過，沒有使用者名稱或家目錄路徑。先交給作者測試的那一份（16,399,208 位元組，SHA-256 `138acb0dcca7fda7218287f0f72cdb16170f0e693d0cbb947f0a119968bbd092`）是同一份原始碼：99 個檔案中 94 個逐位元組相同，不同的 5 個 JS 只差內嵌的建置時間與 commit 編號，所以下一項的驗證也適用於發行包。與 0.8.0.26307 相比：99 個檔案中 91 個逐位元組相同，包含 `ruffle_web_bg.wasm`、七個小幫手執行檔（仍是 1.4.0）與 36 個語言檔；不同的 8 個是 `manifest.json`（只有版本）、`prompt.css`、`prompt.js`，以及只差內嵌建置時間與 commit 編號的 `ruffle.js`、`player.js`、`popup.js`、`options.js`、`onboard.js`。
- **對這個 ZIP 跑的驗證**（解開後的擴充功能；Chrome 155 無頭模式、Linux x64，機器負載約 22）：`missing` 以繁體中文介面（`TEST_LOCALE=zh_TW`）**104 項**全過（數目不變；三項「亮起」檢查現在要求上方那格是「已偵測到…」、等待行看不見），肉眼看過偵測到之後的截圖：上方那格寫「已偵測到小幫手（版本 1.4.0）。按「繼續」重新載入遊戲頁面。」，下面沒有第二格；`locale-tests.mjs` 繁中、日文、英文 **105 項**全過（亮起狀態的視窗變矮：繁中 509→446 px、日文 605→523 px、英文 540→458 px）。**依作者要減少測試的要求，這一輪沒有跑**：`incompatible`、`lan-tests.mjs`（兩者走同一個 `showHelperReady`，只改了期望值，語法檢查過）、`localtest`、`production`、`delayed`、`manual`、`ask`（程式沒動），以及其餘 33 種語言的版面。
- **推送**（2026-10-21）：0.8.0.26304 到 26308 的提交一起推送到 GitHub（之前都只在本機）。推送前把這段提交改寫過一次，只改了這份 CHANGELOG 裡的一句話、程式碼沒有變，所以 0.8.0.26305 到 26308 先交給作者測試的 ZIP 內嵌的 commit 編號，和 GitHub 上對應的提交不同；這份紀錄裡寫的建置提交都是 GitHub 上的編號。
- **小幫手 1.4.0 的安裝檔已發佈**（2026-10-22）：`Im-Tim-mI/Timffle-Helper` 的 release `v1.4.0`（七個安裝檔、`SHA256SUMS.txt`、`LICENSES.txt`；用 `package-helper-installers.sh` 從 `a659269cf` 做出，裡面的程式與這個發行包的 `helper/bin/` 逐位元組相同），上傳後下載回來比對雜湊並掃描過路徑。插件的「直接下載安裝程式」因此不再是 404，**但倉庫仍是私人的**：只有登入且有權限的人下載得到，其他人會看到 GitHub 的「找不到頁面」。

## 0.8.0.26307 — 2026-10-21

**「請先安裝連線小幫手」視窗現在會自己等安裝完成：視窗每 2 秒檢查一次，偵測到小幫手裝好，「繼續」按鈕就亮起，按下去遊戲頁面重新載入、連線重新開始。** 視窗裡也直接寫了這個系統怎麼執行安裝程式。只有 Chrome 擴充功能的程式、三句新文字、文件與測試改變；小幫手仍是 1.4.0（**不需要重跑安裝程式**）、通訊協定不變；**沒有新權限、沒有新設定**。

- **起因**：作者的要求：在詢問視窗按「允許」之後，如果沒有裝小幫手，要有一個頁面提醒「要裝了才能連線」、指導安裝、並在頁面上等待，偵測到裝好時讓「繼續」亮起；按「拒絕」、或本來就不允許的網站維持原樣、不提示；已經允許的網站一有 TCP 請求也要偵測。
- **什麼時候出現（沒有改，0.8.0.26305 起就是這樣）**：只有通過允許檢查的網站（清單上的，或在詢問視窗答了「允許」的），Socket 因為找不到小幫手（或版本不相容）而失敗的那一刻，才開這個視窗；按「拒絕」、一律拒絕、Socket 被關掉的網站完全看不到它。已經允許的網站每次頁面載入一有 TCP 請求同樣會走到這裡。
- **視窗新增的內容**：這個系統怎麼執行安裝程式的一句步驟（Windows、macOS、Linux 各一句，Linux 直接給出指令；和安裝頁同一批文字）；**等待安裝的一行**（`role=status`，讀螢幕程式會念）；**「繼續」按鈕**，一開始是停用的。視窗每 2 秒向背景服務問一次小幫手的狀態（同一個只送 `hello`、不開 TCP 的探測；視窗取得焦點時馬上多問一次），偵測到已安裝，那一行換成「已偵測到小幫手（版本 …）」、「繼續」啟用並亮起（「直接下載安裝程式」這時退回一般樣式，不搶焦點），之後不再詢問。原本下載後把句子換成「已開始下載…」的做法拿掉了（等待句已經說明接下來怎麼做；彈出視窗與設定頁的按鈕不變）。視窗因此是 540×680（原 540×620），視窗裡不再放「為什麼需要小幫手」那一段（安裝頁仍有）。
- **「繼續」做什麼**：只送出這個視窗自己的編號（`socket_helper_continue`，網頁與其他頁面送了沒有作用）；背景服務確認它是這個視窗的、把視窗關掉，**只有在那個分頁目前的網址來源仍等於當初需要小幫手的網站時**（頁框內嵌時是外層頁面的來源）才把分頁重新載入、帶到前面並讓它的視窗取得焦點；分頁已經去了別處或已關閉，就只關視窗。一樣要過輸入保護（視窗出現後 0.7 秒內、失去焦點時、腳本產生的點擊都不算）。重新載入是新的一次頁面載入：小幫手若還是不在，照常再開一個視窗。為什麼要重新載入：小幫手裝好之後，已經失敗的連線不會自己重來。
- **區域網路舊小幫手**：比 1.4.0 舊的小幫手擋下區網網站連回自己的位址時（0.8.0.26306 的情形）開出來的視窗帶著 `minVersion`（1.4.0）：舊的小幫手雖然「已安裝」，視窗仍等到 1.4.0 以上出現，「繼續」才亮。
- **安裝頁**（`helper.html`）：頁面在前景而且小幫手還沒裝好時，每 3 秒自己再檢查一次，只在結果改變時才改動狀態列（不閃「檢查中…」，讀螢幕程式也不會重複念），裝好之後就不再問；「重新檢查」按鈕與回到分頁時的檢查照舊。
- **背景服務**：`socket_helper_status` 也接受等待視窗（`/prompt.html`）的最上層頁框來問；新的 `socket_helper_continue` 只接受那個視窗，且編號與視窗要對得上；管理器的 `continue()` 一次有效（用掉就丟）。新模組 `helper-wait.ts`（輪詢與亮起的邏輯，可用假計時器單元測試）。
- **介面文字**：三句新的（`timffle_helper_continue`、`timffle_helper_waiting`、`timffle_helper_ready`）在 36 種語言都有（共 96 句；折扣碼的 6 句仍只有英文與中文）。**英文與繁體中文由作者撰寫、簡體中文手寫為大陸用語，其餘 33 種語言是機器翻譯、沒有請母語人士審閱**（由 Opus 代理寫成並複查；檢查腳本確認每種語言的「繼續」字樣與按鈕完全相同、`$VERSION$` 只在「已偵測到」那句出現一次）。
- **說明文件**：`ARCHITECTURE.md` 3b 與風險 6、三份 README 的步驟 4、`helper/README.zh-TW.txt`、`TESTING.md`。
- **驗證**（Chrome 155 無頭模式、Linux；用對工作目錄另外建出來的擴充功能）：
  - 擴充功能單元測試 **312 項**全過（原 268；新增 44 項：等待與亮起的邏輯、管理器的 `continue()`、背景的「繼續」處理、提示頁與安裝頁），型別檢查乾淨，`sync_locales.py --check` 通過。
  - 真 Chrome：`missing` **104** 項（原 80；新增：等待句與步驟句、狀態詢問的頻率、裝好之後亮起且不搶焦點、真的按「繼續」之後遊戲分頁重新載入並回到最前面、分頁已去別處不重新載入、別的頁面或編號送「繼續」沒有作用、安裝頁自己更新、**什麼時候不出現**：一律拒絕、Socket 關掉、在詢問視窗按「拒絕」都沒有視窗，按「允許」才有）、`incompatible` **65** 項（原 53）、區網端對端 `lan-tests.mjs` **66** 項（原 61；舊的 1.3.0 回應了視窗仍等待、換成 1.4.0 才亮），全部第一次就通過。
  - 視窗的版面：最長的 9 種語言（英、繁中、日、德、義、波蘭、俄、阿拉伯、烏克蘭）用 `locale-tests.mjs` 量過「等待」與「亮起」兩種狀態、三種系統步驟句，內容高度都在 640 px 內（日文最高 610），315 項全過；其餘語言見下面「對這個 ZIP 重跑的驗證」。肉眼看過繁體中文的視窗截圖：「繼續」亮起、等待句有外框、指令清楚。
- **發行包**：`timffle-chrome-0.8.0.26307.zip`（16,399,203 位元組，SHA-256 `97c1d5cd2f7c16122dd924dc7ea51dd49a91845a3285b434a9f03fe07ccc7ae6`），從乾淨的提交 `681b3a8db` 建置；ZIP 內嵌的 commit 編號就是它，之後的提交只改這份 CHANGELOG。**沒有打標籤、沒有 GitHub release**（2026-10-21 與 0.8.0.26308 一起推送）。打包前後的路徑檢查通過（78 與 99 個檔案，沒有家目錄或使用者名稱），另以獨立腳本掃描整個 ZIP（0 個命中）。與 0.8.0.26306 相比：99 個檔案中 51 個逐位元組相同，包含 `ruffle_web_bg.wasm`（Ruffle 核心沒有動）與七個小幫手執行檔（仍是 1.4.0）；不同的 48 個是 36 個語言檔、`manifest.json`（版本）、`README.txt`、`prompt.html`、`prompt.css` 與八個 JS。
- **對這個 ZIP 重跑的驗證**（解開後的擴充功能與 ZIP 裡的正式版小幫手；Chrome 155 無頭模式、Linux x64，機器負載 45～50）：`production` 22 項、`locale-tests.mjs` 36 種語言 **1128** 項（原 1096；多的 32 項是每種有 Chrome 介面的語言一項「亮起狀態的視窗放得進 540×680」），全部第一次就通過；`localtest` 第一次在已知負載計時檢查 `local-close-no-remote-close-event` 失敗（歷來新舊版都一樣），**單獨重跑 37 項全過**（原 36；多一項「小幫手正常時沒有視窗」）。**沒有對這個 ZIP 重跑**：`missing` 104、`incompatible` 65、`lan-tests.mjs` 66、九種語言的版面是對「同一份原始碼、只差下載鈕退回一般樣式這一行」的測試建置跑的（那一行有單元測試）；`delayed`、`manual`、`ask` 這一輪沒有跑（它們測的程式沒有改：詢問視窗、延遲的小幫手、自訂代理）。
- **沒有驗證**：Windows 與 macOS 實機（視窗的位置與標題列、真的執行安裝程式後 Chrome 是否馬上認得小幫手——等待句寫了「安裝程式跑完後如果還是沒有反應，請完全結束 Chrome 再重新啟動」）；真的 GitHub 下載（**小幫手 1.4.0 的安裝檔還沒有發佈到 `Timffle-Helper`，所以視窗裡的下載按鈕在發佈前是 404**；請用發行 ZIP 裡的 `helper/`）；機器翻譯的母語審閱。

## 0.8.0.26306 — 2026-10-21

**區域網路上的網站可以連回它自己的位址。小幫手有更新（1.4.0）：區網裡每一台要玩的電腦都要重跑一次小幫手的安裝程式**（只更新擴充功能不夠，見下面「舊小幫手」）。Ruffle 核心（wasm）沒有動；通訊協定仍是 2；**沒有新權限、沒有新設定**。

- **起因**：作者在區網架了自己的遊戲伺服器（網頁、登入與遊戲的 Socket 都在同一台主機，例如 `http://192.168.0.163/`）。區網其他電腦的 Timffle 就算在詢問視窗按了「允許」，遊戲還是連不上；同一批電腦用原版 Flash 可以玩。原因是小幫手只連**公開**位址（`policy.go`、`connect.go`，ARCHITECTURE 第 4 節）：`192.168.x.x` 一律回 `blocked`，連詢問視窗都寫了「連不到你的區域網路與這台電腦」。這是刻意的安全設計（被允許的網站不能把小幫手當成打進內網的跳板），不是壞掉，但它也擋掉了「網站和遊戲伺服器在同一台區網主機」這個正當的用法。用 0.8.0.26305 的擴充功能加 1.3.0 的小幫手重現：小幫手對 `192.168.0.163:1863` 與 `:80` 回 `blocked`（對公開位址則連得上）；真實遊戲停在登入頁，伺服器日誌裡完全沒有這個帳號的連線。
- **做了什麼（刻意縮到最小，沒有設定頁、沒有清單）**：一條自動的例外——**網站本身的來源是區域網路的 IP 位址（`10.x.x.x`、`172.16.x.x`～`172.31.x.x`、`192.168.x.x`，或 IPv6 的 `fc00::/7`）、而且使用者已允許這個網站時，它除了公開位址，還可以連到「那一個位址」（任何連接埠）。** 其他一律照舊擋：區網的其他裝置、本機（`127.0.0.1`／`localhost`）、連結本地、CGNAT、解析到其他私網位址的名稱。用**名稱**開的網站（`http://mole.lan/`）沒有這個例外（沒有 DNS 參與，所以 DNS rebinding 用不上）；要用 IP 位址開網頁，遊戲也要連同一個 IP。位址是擴充功能從瀏覽器提供的網站來源算出來的，**網頁無法指定**，小幫手再驗證一次。
- **小幫手 1.4.0**：`open` 多一個選用欄位 `lanHost`（一個 IP 字面值）。只接受上面的範圍；迴路、連結本地、CGNAT、多播、公開位址、IPv4 對映的 IPv6、帶區域或方括號或連接埠的寫法、帶前導零、名稱、空字串、超過 64 個字元一律回 `invalid`（失敗就關，不忽略）；不是 `open` 的訊息帶 `lanHost` 也是 `invalid`。連線時**每一個**解析出來的位址都要驗證：公開，或剛好等於 `lanHost`；還是釘住驗證過的位址撥號，不把主機名稱交給撥號函式。環境變數 `TIMFFLE_SOCKET_HELPER_ALLOW_PRIVATE` 在正式版仍然無效（測試證明）。`-tags localtest` 版本沒有改。舊的小幫手（`json.Unmarshal`）直接忽略這個欄位，行為跟以前一樣。
- **擴充功能**：新的純函式模組 `socket-lan.ts`（`lanHostOf`、`isLanDestination`、`versionAtLeast`）；`socket-bridge-background.ts` 在 `onConnect` 用瀏覽器給的 sender 來源算出 `lanHost`（**頁框自己的來源**，不是分頁最上層的網址，也不是頁面傳來的欄位）並放進 `open`；頁面多帶的欄位（`lanHost`、`allowPrivate`…）仍然一個都不轉發。
- **舊小幫手**：只更新擴充功能、沒有重跑安裝程式時，區網網站連自己的位址仍然被 1.3.0 擋下（`blocked`）。這種情況下（`blocked` ＋ 這個頁框有 `lanHost` ＋ 目的地就是它自己 ＋ 小幫手版本低於 1.4.0）擴充功能把失敗改報為 `helper_incompatible`，所以出現「請先安裝連線小幫手」視窗（內容是「小幫手與這個插件不相符，請重新下載並執行安裝程式」）和工具列的紅色「!」。其他的 `blocked`（新小幫手、別的位址、公開網站…）原樣交給頁面；舊小幫手連公開位址仍然正常（不因版本拒絕任何東西）。
- **詢問視窗與設定頁的文字**：網站在區網 IP 上時，詢問視窗的說明換成新的一句 `timffle_prompt_what_lan`（「…這個網站位於你的區域網路上（192.168.0.163）…允許後，它可以連到 192.168.0.163（這個網站所在的那台電腦）以及網際網路上的任何伺服器；區域網路上的其他裝置仍然連不到。」），因為原句寫著「連不到你的區域網路」，對這種網站已經不是事實；設定頁那句 `timffle_note_public` 補上例外。兩句在 36 種語言都有（共 93 句；折扣碼的 6 句仍只有英文與中文）。**英文與繁體中文由作者撰寫、簡體中文手寫為大陸用語，其餘 33 種語言是機器翻譯、沒有請母語人士審閱**（這次由 Opus 代理一次寫完，檢查腳本確認 `$ADDRESS$` 次數、保留字、阿拉伯文與希伯來文的方向記號、沒有留英文句子）。
- **說明文件**：`PROTOCOL.md`（`lanHost`、錯誤碼、位址政策、版本）、`ARCHITECTURE.md`（第 4 節的例外與新的殘餘風險 7、第 3b 節、圖）、`HELPER-DOWNLOADS.md`、`TESTING.md`、三份 README（安全設計、設定頁的警告、詢問視窗、疑難排解的「區網架站」一列）與 `helper/README.zh-TW.txt`。**新的殘餘風險（寫在文件裡）**：你允許的區網網站可以連它那台機器的任何連接埠；若區網裡有被入侵的裝置，而你開了它架的網頁並按了允許，它只能碰到它自己，碰不到區網的其他裝置。
- **驗證**（Chrome 155 無頭模式、Linux；用對工作目錄另外建出來的擴充功能與小幫手）：
  - 小幫手 `go vet`、`gofmt -l` 乾淨，`go test -count=1` 預設版 62 項、`-tags localtest` 版 61 項全過（新增 10 項：29 組「允許／拒絕」的位址組合、74 種非法的 `lanHost`、DNS 各種答案組合、逐幀檢查、真的 TCP 往返、正式版入口忽略環境變數）；19 個手做的錯誤版本，16 個被抓到，沒被抓到的 3 個是等價的多餘防線（區域、IPv4 對映與長度上限在另一道檢查前就已經不可能出現）。
  - 擴充功能單元測試 **268 項**全過（原 258；新增 10 項），型別檢查乾淨，`sync_locales.py --check` 通過；30 個手做的錯誤版本（背景接線、`socket-lan`、語系檔、提示頁）全被抓到。
  - 新的端對端測試 `timffle/tools/native-regress/lan-tests.mjs`：正式版小幫手加真 Chrome，網頁從這台機器的區網位址送出，**61 項全過**（網站連回自己、迴路與其他區網位址與名稱被拒、頁面偽造 `lanHost` 無效、詢問視窗的文字、舊小幫手的提示與徽章、對小幫手直接下的非法寫法）；6 個手做的錯誤版本全被抓到；對 0.8.0.26305 加 1.3.0 跑，需要新功能的檢查（連回自己、詢問視窗的區網文字、舊小幫手的提示）失敗，該被拒絕的全部通過。
  - 既有回歸（對這一版的擴充功能與新的小幫手）：localtest 36、production 22、missing 80、delayed 21、incompatible 53、manual 8、ask 67、`locale-tests.mjs` 36 種語言 1064 項（最後對發行包重跑：多一項「區網版的詢問說明放得進視窗」，每種有 Chrome 介面的語言一項，共 1096 項），**全部通過**。
  - **真實遊戲**：新的小幫手加新的擴充功能，從 `http://192.168.0.163/` 登入區網上的遊戲伺服器並進到遊戲世界（伺服器日誌有這個帳號的登入與上線）；同樣的流程用 1.3.0 停在登入頁，伺服器完全沒收到連線。另用一個獨立的 docker 容器（另一個 IP）當作「另一台電腦」跑小幫手：1.4.0 加 `lanHost` 連得上 `192.168.0.163:843` 並收到遊戲的政策檔回應，沒有 `lanHost` 或用 1.3.0 都是 `blocked`。
  - **獨立審查**（Opus，2026-10-21，只看程式與規格、沒有讀作者的自我評估；在工作副本裡跑對小幫手二進位檔的原始訊息探測、2 萬個隨機來源的模糊測試、對小幫手與擴充功能各做手做的錯誤版本）：**沒有高風險，沒能讓任何頁面碰到「公開位址加它自己的那一個區網位址」以外的東西**；1 個中、2 個低、5 個小項：
    1. 中（發行順序，不是程式）：`HELPER_RELEASE` 指向的 `v1.4.0` 還沒有發佈到 `Timffle-Helper`（倉庫是私人的，只有 `v1.3.0`），所以插件裡「直接下載安裝程式」的按鈕與安裝頁的連結在發佈前是 404。**2026-10-22 發佈了 `v1.4.0`**（見 0.8.0.26308；倉庫仍是私人的，要讓別人點得開得改成公開，等作者決定）；區網的電腦請用發行 ZIP 裡的 `helper/`。
    2. 低：舊小幫手（1.3.0）加區網網站時，只有「請先安裝連線小幫手」視窗與紅色「!」提示更新，彈出視窗與設定頁的狀態檢查只看 `protocol`，仍顯示「已安裝（版本 1.3.0）」。**不處理，已寫進文件**（ARCHITECTURE 風險 6）：要改得新增一句 36 種語言的文字與分頁到彈出視窗的傳遞，超出這一版的範圍。
    3. 低：這一版以前就在「一律允許」清單裡的區網 IP 網站，升級後自動取得連回自己的例外，不會再問一次。**已寫進文件**（ARCHITECTURE 風險 7；預設清單只有淘米的四個網站，不受影響）。
    4. 小項：舊小幫手的提示只認標準寫法的位址（已寫進 PROTOCOL 第 6 節）；沒用到卻過期的 `HELPER_VERSION` 常數（已刪除）；本紀錄與 `MODIFIED-FILES.md`（這個提交處理）；`parseLANHost` 三道多餘的防線沒有測試釘住（刻意留著）。
    審查者另外列出「接受的殘餘風險」，已寫進 ARCHITECTURE 風險 7：被允許的區網網站可以連它那台機器的任何連接埠；位址不是穩定的身分（換了網路、走 Proxy）；Timffle 沒有實作 Flash 的 Socket 政策檔，之後可以讓這個例外只連政策檔列出的連接埠。
  - **翻譯檢查**（Opus，另請 3 位獨立複查）：33 種機器翻譯的兩句新文字，沒有一種有語意錯誤（區網網站、「可以連到那個位址與網際網路上的任何伺服器」、「區網的其他裝置連不到」、例外只有一個位址都對）；`$ADDRESS$` 次數、`TCP`／`Flash`／例子網址保留、沒有留英文句子都用腳本確認。修了 4 處：阿拉伯文與希伯來文的例子網址最後的 `/` 在由右到左的設定頁會跑到網址前面（要在 `/` 後面再放一個 U+200E，規則、單元測試與 `en.json` 的說明都已更新）、匈牙利文一個格位、泰文「會」與「可以」的差別。其餘零星的措辭建議（法文、韓文、波蘭文、葡萄牙文、羅馬尼亞文、斯洛維尼亞文、韃靼文）不影響理解，沒有改。
- **發行包**：`timffle-chrome-0.8.0.26306.zip`（16,390,953 位元組，SHA-256 `c794f4b38e019e91d066d3ec7e0ca273b34ad954ecf07f768d1f385673695d3b`），從乾淨的提交 `e0c430790` 建置；ZIP 內嵌的 commit 編號就是它，之後的提交只改測試與這份 CHANGELOG。**沒有打標籤、沒有 GitHub release**（2026-10-21 與 0.8.0.26308 一起推送）。打包前後的路徑檢查通過（78 與 99 個檔案，沒有家目錄或使用者名稱），另以獨立腳本掃描整個 ZIP（0 個命中）。與 0.8.0.26305 相比：99 個檔案中 44 個逐位元組相同；不同的 55 個是 `ruffle_web_bg.wasm`（同一段時間另一個提交 `2c4a6d9aa`「背景分頁不畫圖」改了 Ruffle 核心，所以 wasm 也變了）、七個小幫手執行檔（1.4.0）、36 個語言檔、`manifest.json`、`README.txt` 與擴充功能的頁面與 JS。
- **對這個 ZIP 重跑的驗證**（解開後的擴充功能與 ZIP 裡的正式版小幫手；Chrome 155 無頭模式、Linux x64，機器負載 50～60）：production 22、missing 80、delayed 21、incompatible 53、ask 67、`locale-tests.mjs` 1096、區網端對端 `lan-tests.mjs` 61（含舊小幫手那一組），全部第一次就通過；localtest 第一次在已知負載計時檢查 `local-close-no-remote-close-event` 失敗（舊版也一樣），**單獨重跑 36 項全過**；manual 第一次 8 項都過、結束時清理 `browser-manual/profile` 回報 ENOTEMPTY 而回傳 1（已知），單獨重跑 8 項、回傳 0。封裝測試 24、路徑檢查 13、安裝程式測試 24（Wine 那一項沒有跑，小幫手的安裝程式碼沒有改）。**真實遊戲**：用 ZIP 裡的擴充功能與小幫手，從 `http://192.168.0.163/` 登入並進到遊戲世界，伺服器日誌有這個帳號的登入與上線。
- **沒有驗證**：另一台實體電腦（Windows／macOS 的小幫手安裝與 Chrome；只用容器模擬過「另一個 IP」）；網頁放在 IPv6 ULA 位址上（`http://[fd00::5]/`）的端對端（單元測試與小幫手的離線測試有涵蓋）；https 的區網網站；用名稱開網頁（刻意不支援）；機器翻譯的母語審閱；Android 版（Timffle-Browser 的橋接有同樣的「只連公開位址」限制，這一版沒有動它）。
- **使用方式（區網的每一台電腦）**：換上這一版的擴充功能，**再執行一次發行 ZIP 裡 `helper/` 的安裝程式**（選項頁要顯示「已安裝（版本 1.4.0）」），用 IP 位址開網頁（`http://192.168.0.163/`），第一次連線時在詢問視窗按「允許」。

## 0.8.0.26305 — 2026-10-19

**小幫手沒裝好時，遊戲需要 TCP 連線的那一刻，插件會彈出視窗「請先安裝連線小幫手」**（和「要不要允許 TCP」的詢問視窗是同一種做法：擴充功能自己的視窗，開在遊戲視窗旁，網頁碰不到），視窗裡有「直接下載安裝程式」按鈕。只有 Chrome 擴充功能的程式、一句文字、文件與測試改變；小幫手仍是 1.3.0（**不需要重跑安裝程式**）、通訊協定不變；Ruffle 核心（wasm）沒有動（與 0.8.0.26304 逐位元組相同）；**沒有新權限**。

- **什麼時候出現**：某個頁面的 Socket 因為找不到小幫手（`helper_missing`）或小幫手版本不相容（`helper_incompatible`）而失敗的當下——也就是遊戲真的需要 TCP 連線、而小幫手不在的時候。走得到這一步的只有已通過允許檢查的網站：清單上的（預設的淘米四個遊戲網站），或在詢問視窗按了「允許」的；所以需要先詢問的網站仍然**先問「要不要允許」，允許之後**才會看到這個視窗，被拒絕的網站不會看到它。其他種失敗（伺服器拒絕、小幫手啟動後當掉、頁面離開）不開視窗；瀏覽器沒有原生訊息（Firefox 建置）時也不開，因為那裡沒有小幫手可裝。工具列圖示上的紅色「!」與彈出視窗的提示照舊，視窗不取代它們。
- **視窗的內容**（版面沿用詢問視窗）：標題「請先安裝連線小幫手」、是哪個網站的遊戲需要它（網站來源只用 `textContent` 顯示；頁框嵌在別的網站的頁面裡時另寫一行「嵌入在以下網站的頁面中」）、出了什麼問題（彈出視窗提示的句子：「尚未安裝連線小幫手…」或「連線小幫手與這個插件不相符…」）、為什麼需要小幫手與安裝程式的保證（安裝頁的句子）、**「直接下載安裝程式」**（先判斷好系統，下面寫「適用於 …」，和彈出視窗是同一段程式；點了視窗不關，句子換成「已開始下載。下載完成後請執行安裝程式，再重新整理遊戲頁面。」）、「其他系統與安裝說明」（在瀏覽器的一般視窗開安裝頁）與「關閉」。**沒有要回答的事，所以不儲存任何東西。**
- **不洗版**：一次只開一個視窗（幾條 Socket 同時失敗共用它）；**同一次頁面載入只提示一次**（用瀏覽器給的 `documentId`，沒有就用「頁框＋來源」）——關掉視窗後同一頁再連線不會再開，重新整理那一頁才又開；「已提示過」記在 `storage.session`，服務工作者重啟也記得，分頁關閉時忘記；**還開著的視窗會讓位給下一次頁面載入的視窗**（重新整理、或另一個分頁的遊戲再失敗時，舊視窗關掉、開一個新的，所以被忘在瀏覽器後面的視窗不會讓之後的提示都消失；同一次頁面載入不會換掉自己的視窗），分頁關閉時、或把 Timffle 關掉時，它的視窗一起關（請求還在決定、視窗還沒開的那一小段時間分頁就被關掉，也不會為已經不在的頁面開窗）；全部分頁合計每分鐘最多 3 個（**這個計數只在服務工作者活著時記得，重啟後從零算**；「已提示過」不受影響）；先記下再開視窗，所以開不了視窗的瀏覽器不會被每個失敗的 Socket 重試。
- **輸入保護**沿用詢問視窗的：視窗出現或取得焦點後 0.7 秒內的點擊與按鍵不算、按下要發生在那之後、失去焦點就不算、腳本產生的點擊不算、**按鍵的自動重複不算按下**（遊戲裡按住的鍵會一直重複到剛拿到焦點的視窗：過了那一刻，它不會關掉視窗，也不會按下有焦點的按鈕；詢問視窗同樣——以前按住 Enter／空白鍵或 Escape 重複進來，0.7 秒一過就等於「拒絕這一次」，現在不會；單獨按一下的 Escape 與 Enter 不變）；有焦點的是「關閉」。這裡的按鈕只是動作、不是安全決定，所以過了那一刻鍵盤也能操作（詢問視窗的「允許」仍只接受指標點擊）；**Escape 也要等過那一刻**才關視窗（詢問視窗的 Escape 不變：關掉就是拒絕），免得一個給遊戲的按鍵把這一次的提示弄丟；視窗已經在前面夠久之後再回到前面（例如從安裝頁回來），第一下點擊就算，不必再等 0.7 秒——詢問視窗不變。視窗有自己的標題「請先安裝連線小幫手」（不再沿用詢問視窗的「Socket 請求」）；「已開始下載…」那一句是 `role=status`，讀螢幕程式會念出來。
- **實作**：新的 `helper-prompt.ts`（視窗的管理與「已提示過」的儲存）；`prompt.html`／`prompt.ts`／`prompt.css` 兩種視窗共用（詢問的流程抽出共用的輸入保護與保持背景存活，行為不變）；`socket-bridge-background.ts` 把「小幫手有問題」的失敗接到視窗（`helperProblem(code)`）、對 `socket_prompt_get` 先查詢問再查這個視窗、分頁與視窗被關掉或玩家被關掉時通知它；`prompt-guard.ts` 多一種「動作」；`prompt.ts` 的輸入保護多了 `refocusMs`、`escapeWaits` 兩個選項（安裝視窗用 0 與 true，詢問視窗用預設值）、兩種視窗都忽略自動重複的按鍵（`event.repeat`）；`helper-download.ts` 的 `bindHelperDownload` 多一個 `accepts` 條件。
- **介面文字**：一句新的（標題 `timffle_helper_prompt_title`）在 36 種語言都有（共 92 句；折扣碼的 6 句仍只有英文與中文），其餘全部沿用現有的句子。**英文與繁體中文由作者撰寫，簡體中文為手寫的大陸用語，其餘 33 種語言是機器翻譯、沒有請母語人士審閱**；標題照各語言原本對「連線小幫手」的用字。
- **說明文件**：`docs/ARCHITECTURE.md` 3b（第五個地方）與風險 6、`docs/HELPER-DOWNLOADS.md`、`docs/TESTING.md`、三份 README 的安裝步驟（簡體版重新產生）。
- **驗證**（Chrome 155 無頭模式、Linux；用對工作目錄另外建出來的擴充功能，不是發行包）：
  - 單元測試 **258 項**全過（原 214 項；新增 44 項：視窗管理、背景接線、與詢問視窗並存的整合、提示頁的元素對照、輸入保護、下載條件）；型別檢查乾淨；eslint 對 `src/` 沒有問題（`tests/` 裡有 prettier 的排版提示，包含這一版新增的測試，沒有處理）；stylelint 對這一版改的 `prompt.css` 沒有問題（`common.css`、`popup.css` 各有舊的排版提示）。
  - 手做的錯誤版本：在副本裡對視窗管理、背景接線與輸入保護各拿掉或改掉一個部分，共 30 個，**27 個被單元測試抓到**。沒被抓到的 3 個是同一類：視窗在瀏覽器回報它的編號之前就被關掉的記帳（`earlyRemovals`、`closing`）。自從「還開著的視窗讓位」之後，這幾處在對外的行為上沒有可觀察的差別（殘留的項目有上限，視窗編號不會重複使用），所以沒有補測試。
  - **第二次獨立審查**（2026-10-19 08:02–08:25，只看第一次審查之後的修改；審查者沒有改動工作目錄，在副本裡跑單元測試與手做的錯誤版本）：**沒有高、中風險，認為可以當測試版**。第一次審查的 7 項都確認修好（第 4 項，每分鐘 3 個的計數在服務工作者重啟後歸零，以文件說明處理，審查者認為可以接受）。另外留下 6 個低風險，這一版處理其中 3 項，其餘 3 項決定不改：
    1. 已處理：請求還在決定時（讀 `storage.session`、寫下頁面載入）分頁被關掉，視窗仍會為這個已不在的頁面開出來，而且沒有東西會再關它。現在分頁關掉的那一刻就記下，兩個等待之後都檢查：不再寫「已提示」，也不開窗。單元測試涵蓋兩個等待點與「別的分頁關掉不受影響」，4 個手做的錯誤版本全被抓到。
    2. 已處理：按鍵自動重複（見上面的「輸入保護」）。真的 Chrome 的 `Input.dispatchKeyEvent`（`autoRepeat: true`）檢查在 `missing`、`incompatible`（安裝視窗）與 `ask`（詢問視窗）各有一項；拿掉 `event.repeat` 的版本這些檢查都失敗。
    3. 已處理：兩個測了等於沒測的單元測試（一個拿掉 `earlyRemovals` 仍通過、一個把同一個斷言寫了兩遍）改成真的檢查；`TESTING.md` 表格過期的數字也改了。
    4. **不處理**：輸入保護的算術（`refocusMs`、`escapeWaits`、`seen`）在 `prompt.ts` 裡，單元測試碰不到——審查者做的 10 個輸入保護錯誤版本中，單元測試抓不到 8 個。標準的無頭 e2e 抓得到其中大多數，抓不到的是「視窗回到前面時第一下點擊就算」（無頭 Chrome 的彈出視窗永遠有焦點，沒有真的失去與取回焦點），所以發行前的回歸多跑一次有畫面的 `missing`（`CHROME_HEADED=1 CHROME_WINDOW_SIZE=none xvfb-run -a …`）：這一版 81 項全過；把「回到前面第一下就算」拿掉的版本會在 `notice-window-closes-with-its-button` 失敗。要讓單元測試也涵蓋，得把這段算術搬進 `prompt-guard.ts` 的純函式，這一版沒做。
    5. **不處理**：`closing`、`earlyRemovals` 等多餘的記帳（移除後對外行為不變，無害；5 個相關的錯誤版本沒被抓到，原因就在這裡）。
    6. **不處理，刻意的取捨**：每次新的頁面載入都取代還開著的視窗（每分鐘最多 3 次），會自己一直重新整理的遊戲會讓視窗一再跳出來，訪客正要按「下載」時它也可能被換掉；若改成把舊視窗帶到前面，視窗取回焦點後第一下點擊就算，更糟。
  - 整合測試：localtest 36、production 22、missing **80**（原 61，新增 19 項視窗檢查，含第一刻的真實點擊與 Escape、視窗被下一次頁面載入取代、只是自動重複的按鍵）、delayed 21、incompatible **53**（原 34）、manual 8、ask **67**（原 66；多一項：自動重複的按鍵不回答詢問），全部通過。localtest 的 `local-close-no-remote-close-event` 是已知對機器負載敏感的計時檢查：這台機器負載 40～60 時會失敗，重跑就過，舊版與新版都一樣。
  - 這一輪還發現：瀏覽器測試等「下載完成」只等 8 秒，這台機器現在 Chrome 要更久才存完一個 48 位元組的檔案（連 0.8.0.26304 的擴充功能也一樣失敗，給 20 秒就通過），所以放寬成 30 秒（`browser-auto-tests.mjs`；一有檔案就結束等待，不會變慢）。
  - `locale-tests.mjs`：36 種語言 **1064** 項全過（原 968；每種有 Chrome 介面的語言多 3 項：視窗放得進 540 × 620 的視窗［內容高度不超過 580 px］、標題與「嵌入在…」那一行、三個控制項由上而下）。
  - 肉眼看過截圖：英文、阿拉伯文（由右到左）、日文、德文、繁體中文、泰文的視窗。
  - **沒有驗證**：Windows 與 macOS 實機（視窗的位置、標題列的高度、HTML 全螢幕的遊戲裡新視窗會不會讓它離開全螢幕）；真的 GitHub 下載；機器翻譯的 33 種語言的語意；Firefox（沒有原生訊息，不會開這個視窗）。
- **發行包**：`timffle-chrome-0.8.0.26305.zip`（16,374,892 位元組，SHA-256 `ba9d39e0fc29f0c5b7d48c70744409de89579f852ce5edbdc9d1ee5ef5413557`），從乾淨的提交 `8dd6956d8` 建置；ZIP 內嵌的 commit 編號就是它，之後的提交只改這份 CHANGELOG。**沒有打標籤、沒有 GitHub release**（2026-10-21 與 0.8.0.26308 一起推送）。打包前後的路徑檢查通過（78 與 99 個檔案，沒有家目錄或使用者名稱），另以獨立腳本掃描整個 ZIP（沒有使用者名稱或家目錄路徑）。與 0.8.0.26304 相比：99 個檔案中 52 個逐位元組相同（含 `ruffle_web_bg.wasm`，Ruffle 核心沒有動，以及七個小幫手執行檔，小幫手仍是 1.3.0）；不同的 47 個是 36 個語言檔（多了視窗標題那一句）、`prompt.html`、`prompt.css`、七個 JS（背景、頁面、彈出視窗與選項頁等，其中也有建置時間與 commit 編號）、`README.txt`（多提一句新視窗）與 `manifest.json`（只有版本號不同，權限與主機權限都沒變）。未簽章、未公證。
- **對這個 ZIP 重跑的驗證**（解開後的擴充功能；Chrome 155 無頭模式、Linux x64，機器負載約 45～50）：localtest 36（第一次跑在 `local-close-no-remote-close-event` 失敗——上面說的已知負載計時檢查——單獨重跑全過）、production 22（用 ZIP 裡的正式版 Linux x64 小幫手）、missing 80、delayed 21、incompatible 53、manual 8（第一次 8 項都過、程式結束時清理 `browser-manual/profile` 回報 ENOTEMPTY 而回傳 1，單獨重跑回傳 0）、ask 67、`locale-tests.mjs` 1064，其餘第一次就全部通過；另外有畫面的（xvfb）`missing` 81 項全過、`TEST_LOCALE=zh_TW` 的 `missing` 80 項全過；封裝測試 24、路徑檢查 13；小幫手 `go vet`、`gofmt -l` 乾淨，`go test -count=1`（預設與 `-tags localtest`）全過。**沒有重跑**：Wine 下的安裝／移除測試（小幫手原始碼與執行檔和 0.8.0.26304 相同，封裝腳本只有用法說明裡的版本號不同）。肉眼看過這個版本的視窗截圖：英文（真實 540 × 620 視窗）與繁體中文（無頭模式）。

## 0.8.0.26304 — 2026-10-19

**小幫手還沒裝好時，插件直接替使用者下載安裝程式：彈出視窗與設定頁的按鈕是「直接下載安裝程式」，點之前就判斷好使用者的系統，一點就開始下載；安裝檔放在 GitHub 的專屬下載位置。**插件同時會告訴使用者「還沒安裝連線小幫手」：彈出視窗的提示、設定頁的同一顆按鈕、一個列出所有安裝檔的安裝頁，以及遊戲分頁工具列圖示上的紅色「!」。**小幫手有更新（1.3.0）**：多了「不帶引數直接執行（雙擊）就安裝」的模式；Chrome 叫用小幫手的方式與通訊協定（protocol 2）都沒有變，所以**已經裝好 1.2.0 的人不需要重跑安裝程式**。Ruffle 核心（wasm）沒有動。尚未編號、尚未打包。

- **按鈕**：彈出視窗的提示（小幫手找不到或版本不相容時才出現）與設定頁的同一顆按鈕，文字是「直接下載安裝程式」（英文 *Download the installer*）。按鈕下面一行寫著它會下載給哪個系統（「適用於 Windows 64-bit」），旁邊是「其他系統與安裝說明」（開安裝頁）。一點就開始下載，彈出視窗不關，提示的句子換成「已開始下載。下載完成後請執行安裝程式，再重新整理遊戲頁面。」。按鈕只接受真的點擊，兩秒內重複的點擊算同一次。判斷不出系統（Chrome OS、Android、沒有處理器資訊的 Mac）時沒有按鈕，只剩「其他系統與安裝說明」。
- **點之前先判斷系統**（`helper-download.ts`）：用 `navigator.userAgentData` 的作業系統與處理器——Windows 64-bit／ARM64／32-bit、macOS Apple silicon／Intel、Linux x64／ARM64（共 7 種安裝檔）。Mac 只看處理器、不看 User-Agent（Apple silicon 的 Mac 上 User-Agent 也寫 Intel）；沒有處理器資訊就不猜。沒有 `userAgentData` 的瀏覽器退回讀 User-Agent。每一種都用真的 Chrome 以 `Emulation.setUserAgentOverride` 模擬過。
- **專屬下載位置**：GitHub 倉庫 [`Im-Tim-mI/Timffle-Helper`](https://github.com/Im-Tim-mI/Timffle-Helper)，**只放安裝檔**（release 的檔案），不放原始碼。每個小幫手版本一個 release，標籤 `v1.3.0`；插件釘在這一個標籤（不是「最新版」），所以舊插件永遠下載它所對應的小幫手。**倉庫目前是私人的**：只有登入作者帳號的瀏覽器下載得到，其他人按按鈕會看到 GitHub 的「找不到頁面」，改成公開之前按鈕對別人無效（`gh repo edit Im-Tim-mI/Timffle-Helper --visibility public`）。
- **下載方式**：`tabs.create({ url, active: false })` 開一個背景分頁到檔案位址；GitHub 把檔案當附件回應，Chrome 存檔、顯示自己的下載提示並自己關掉那個分頁（在 Chrome 155 實測）。**沒有新權限**（不需要 `downloads`）；插件不抓取、不檢查、不解壓縮、不執行檔案，只是請瀏覽器下載。代價：沒有事先檢查，檔案不存在時分頁會停在 GitHub 的「找不到頁面」而提示仍寫「已開始下載」（有測試記錄這個行為）。
- **小幫手 1.3.0**：不帶任何引數執行（Windows 與 macOS 的雙擊）就是互動式安裝——印出說明、替目前使用者安裝、有終端機時等 Enter 才關視窗（失敗時也等，才讀得到錯誤）；`--install`、`--uninstall`、`--version` 與 Chrome 的叫用都和以前一樣。Chrome 叫用小幫手時一定把呼叫者的 origin 當第一個引數，所以這個新入口不可能由網頁或 Chrome 觸發。Windows 的 `.exe` 因此本身就是安裝程式；macOS 與 Linux 的下載檔是只含小幫手的 zip／tar.gz（瀏覽器下載的檔案沒有可執行權限，壓縮檔才保得住）。發行 ZIP 裡的啟動檔（`install-*.cmd` 等）照舊。
- **安裝檔怎麼做**：`timffle/scripts/package-helper-installers.sh`（`helper/package-installers.py`）：用 `build.sh` 交叉編譯、檢查每個檔案的處理器標頭與私鑰標記、寫出 7 個安裝檔＋`LICENSES.txt`＋`SHA256SUMS.txt`（zip 與 tar.gz 可重現），並用 `check-no-build-paths.py` 掃整個輸出（現在也看一般檔案、zip、tar.gz），發現建置機的路徑或使用者名稱就刪掉整份輸出。流程、檔名與發佈步驟見 [`docs/HELPER-DOWNLOADS.md`](docs/HELPER-DOWNLOADS.md)。
- **設定頁與安裝頁**：設定頁的按鈕與一行說明同彈出視窗；點了之後狀態列改成「已開始下載…」。安裝頁（`helper.html`）改成每個系統一組：該系統每個安裝檔的直接下載連結（**這台電腦的排最前並加框**）＋一行怎麼執行（Linux 那行直接給出可複製的指令）；原本指向下載包 `helper` 資料夾的三行說明移除。
- **介面文字**：8 句改寫（按鈕、不相容的提示、「尚未安裝」狀態、設定頁說明、安裝頁的 Windows／macOS／Linux 三行與底部連結）、4 句新增（按鈕下面一行、「其他系統與安裝說明」、「已開始下載」、安裝頁的引導句），36 種語言都有（共 91 句；折扣碼的 6 句仍只有英文與中文）。**英文與繁體中文由作者撰寫，簡體中文為手寫的大陸用語，其餘 33 種語言是機器翻譯、沒有請母語人士審閱**；翻譯照各語言原本的用字（小幫手、安裝程式、macOS 設定名稱）。
- **說明文件**：三份 README（簡體版重新產生）、`docs/ARCHITECTURE.md` 3b、新的 `docs/HELPER-DOWNLOADS.md`、`docs/PROTOCOL.md`（版本）、`helper/README.zh-TW.txt`、`docs/TESTING.md`。公開倉庫的 README 樣本在 `helper/downloads-repo/`。
- **簡體中文說明文件的用詞對齊簡體介面**：`README.zh-CN.md` 一律寫「助手」（簡體介面 `zh_CN.json` 的字），不是「小帮手」；只換了這個詞，其餘轉換不變。簡體版由 `README.zh-TW.md` 經 OpenCC（tw2sp）加一份用詞規則表產生（產生程式不在這個倉庫裡，規則記在這裡：其他轉換做完之後全文把「小帮手」換成「助手」，並把「安装档」換成「安装文件」；安裝程式印出的「已安裝連線小幫手」是繁體中文原文，維持原樣）。
- **之前發現並修好的一個錯誤**（彈出視窗提示的樣式）：提示的樣式一開始寫成 `.helper-notice { display: flex }`，贏過 `.hidden`，結果小幫手**正常**時彈出視窗也畫出一個空的提示框；補上 `.helper-notice.hidden { display: none }`，測試改成量「真的畫出來了沒有」。這次新增的兩個元素（按鈕下面那行、設定頁那行）用同樣的方式處理 `hidden`，並有測試。
- **驗證**（Chrome 155 無頭模式、Linux；用對工作目錄另外建出來的擴充功能，不是發行包；下載走假的 GitHub：`tools/native-regress/fake-github.mjs` 用 TLS 與 `--host-resolver-rules` 把 `github.com` 與檔案伺服器導到本機，另加 `--ignore-certificate-errors`）：
  - 擴充功能單元測試 **214 項**全過（原 198 項，多了 16 項（其中 2 項是審查期間補的）：系統判斷的對應表、Mac 只看處理器、沒有提示時什麼都不猜、下載方式與網址、檔名與釘住的版本和 `main.go`、封裝腳本一致；彈出視窗的提示換成新的行為：每種系統的標籤、只有真的點擊會下載、重複點擊算一次、下載失敗時不謊稱開始、沒有安裝檔的系統沒有按鈕）。型別檢查、eslint 乾淨。
  - 整合測試（真 Chrome＋真小幫手或模擬小幫手）：localtest **36**、production **22**、missing **61**（審查期間補了 6 項檢查）、delayed **21**、incompatible **34**、manual **8**、ask **66**，全部通過。新增的項目：七種系統（用 `userAgentMetadata` 模擬）各自按一次真的按鈕，檢查存下來的檔名與向假 GitHub 要的路徑；Chrome OS、Android、處理器不明的 Mac 沒有按鈕、不下載；腳本產生的點擊不下載；兩次連點只下載一次；下載後提示換句子、分頁自己關掉；連結開安裝頁；設定頁的按鈕與連結；安裝頁七個連結的網址、順序與標記；點安裝頁的連結真的下載；release 不存在（404）時沒有存任何檔案、分頁停在 GitHub 的頁面。
  - `locale-tests.mjs`：36 種語言 **968 項**全過（原 936 項；每種有 Chrome 介面的語言多檢查按鈕下面那一行與「其他系統」連結都放得進提示框，並更新安裝頁的結構檢查）。
  - 小幫手（`timffle/helper`）：`go vet` 與 `gofmt -l` 乾淨，`go test`（預設與 `-tags localtest`）在這一版的最終提交上全過。
  - 肉眼看過截圖：英文、繁體中文、阿拉伯文（由右到左）的彈出視窗與安裝頁。
  - **沒有驗證**：Windows 與 macOS 實機（按鈕、雙擊安裝、SmartScreen／Gatekeeper 的實際畫面都沒看到過；Windows 的安裝程式只在 Wine 測過）；有畫面的（非無頭）Chrome；Chrome 在真的使用者手上對 `.exe` 的「不常被下載」警告長什麼樣；機器翻譯的 33 種語言的語意；Firefox（沒有原生訊息，提示與按鈕都不出現）。
- **發行包**：`timffle-chrome-0.8.0.26304.zip`（16,370,505 位元組，SHA-256 `5cf21c99ca4e75175ae499b4c5b3006301f5c55ce8adf17e019245bfd07a8c8a`），從乾淨的提交 `6cda32bbf` 建置；ZIP 內嵌的 commit 編號就是它，之後的提交只改這份 CHANGELOG。**沒有打標籤、沒有 GitHub release**（2026-10-21 與 0.8.0.26308 一起推送）。打包前後的路徑檢查通過（78 與 99 個檔案，沒有家目錄或使用者名稱），另以獨立腳本掃描整個 ZIP（沒有使用者名稱或家目錄路徑）。與 0.8.0.26303 相比：99 個檔案中 41 個逐位元組相同（含 `ruffle_web_bg.wasm`，Ruffle 核心沒有動）；新增 `helper.html`、`css/helper.css`、`dist/helper.js`（它們在 0.8.0.26303 裡還沒有）；其餘是 36 個語言檔、彈出視窗與設定頁的頁面和樣式、背景與頁面的 JS、七個小幫手執行檔（1.3.0）與 `README.txt`；`manifest.json` 只有版本號不同（權限與主機權限都沒變）。ZIP 裡的小幫手與 Timffle-Helper `v1.3.0` 的安裝檔是同一個程式（Windows 三個 `.exe`、Linux x64 與 macOS Apple silicon 逐位元組相同；Linux ARM64 與 macOS Intel 沒有逐一比對）。未簽章、未公證。
- **對這個 ZIP 重跑的驗證**（解開後的擴充功能；Chrome 155 無頭模式、Linux x64）：上面的整套測試（單元測試除外，它在建置時跑）數字相同、全部通過——localtest 36、production 22（用 ZIP 裡的正式版 Linux x64 小幫手）、missing 61、delayed 21、incompatible 34、manual 8、ask 66、`locale-tests.mjs` 968；封裝測試 24、安裝檔封裝與真的建置＋解開＋執行（含 Wine 下的下載情境，沒有跳過）24、路徑檢查 13；Wine 下對 ZIP 裡 Windows x64 小幫手的安裝／移除回歸（2 組）也通過。
- **獨立審查（2026-10-19，對這一版的程式；沒有高風險問題）留下、尚未處理的項目**——所以這一版是**測試版**；審查者建議（2）到（4）修好之前不要公開發行，（1）是前提（倉庫公開、`v1.3.0` 存在），不是程式的問題：
  1. 按鈕只有在 `Im-Tim-mI/Timffle-Helper` 公開、且 `v1.3.0` 的七個檔名都存在時，對作者以外的人才有效（倉庫目前是私人的）。
  2. 「已開始下載」在知道結果之前就顯示（`helper-download.ts`），下載失敗時只有一個背景分頁停在 GitHub 的錯誤頁；建議改成等 `tabs.onRemoved`，逾時就把那個分頁帶到前景並換成失敗的句子。
  3. 安裝檔沒有雜湊檢查，而 GitHub release 的檔案可以被有寫入權限的人換掉；建議開啟不可變 release（或至少標籤保護），並把每個檔案的 SHA-256 放進 `HELPER_INSTALLERS` 與安裝頁。
  4. 安裝檔名不含版本：同一個檔案下載第二次會被 Chrome 存成 `… (1).tar.gz`，安裝頁的 Linux 指令會解開舊的那個。
  5. 取不到 client hints 時（`userAgentData` 被拒絕或沒有處理器資訊），程式退回讀 Chrome 凍結的 User-Agent，Linux ARM64 與 Windows ARM64／32-bit 會被選成 x64 的檔案；這與 `ARCHITECTURE.md` 3b 的「不猜」不符。
  6. 重複點擊的防護用牆上時鐘（`helper-download.ts`），系統時間往回調之後按鈕會暫時失效；應改用 `performance.now()`。
  7. README 寫 Chrome「只在啟動時」讀小幫手的註冊；審查者在 Chrome 155／Linux 實測，小幫手在 Chrome 執行中才註冊，「重新檢查」就偵測到了，不用重開（Windows 與 macOS 沒測）。
  - 測試缺口：沒有測試涵蓋「同一個檔案下載第二次」與「下載失敗時的句子」；23 個人造錯誤中有 1 個（「·」出現但沒有「適用於 …」標籤，`popup.css`、`options.css`）兩套測試都抓不到，只影響外觀。

## 0.8.0.26303 — 2026-10-18

**羅技優惠碼：彈出視窗裡的區塊改成預設展開，不再折疊。**只有 Chrome 擴充功能的彈出視窗與文件、測試改變；小幫手仍是 1.2.0（**不需要重跑安裝程式**）、通訊協定不變；Ruffle 核心（wasm）沒有動（與 0.8.0.26302 逐位元組相同）。

- **改了什麼**：0.8.0.26302 的彈出視窗把折扣區塊收合成一行（標題列「羅技九折優惠碼 LOGITIM」，點開才看得到橫幅），作者要的是展開。現在 `popup.html` 的 `<details>` 預設 `open`；按標題列仍然可以折疊。只有英文與中文介面看得到這個區塊（其他語言沒有，沒變）。設定頁本來就完整顯示，沒有改。
- **代價（照實說）**：展開後彈出視窗的內容比 Chrome 的 600 px 上限高（英文 867 px、繁體與簡體中文 841 px），所以彈出視窗固定在 600 px 並出現捲軸：橫幅、連結與聲明在摺線之下，要捲動才看得到完整；區塊之上的控制項與標題列仍在前 600 px 內（英文到 539 px、中文到 550 px 為止）。出現捲軸時 Chrome 會把彈出視窗加寬 15 px，內容維持 340 px，沒有橫向溢出（在 Linux 的無頭 Chrome 量到的）。折疊後回到一行（英文 522 px、中文 533 px）。想讓整個區塊不用捲動也看得到，得把區塊往上移或縮小橫幅，這次沒有做。
- **其他語言不變**：沒有這個區塊，彈出視窗高度與 0.8.0.26301 相同（阿拉伯文 569 px、日文 563 px、俄文 546 px）。
- **驗證**（Chrome 155 無頭模式、Linux；對最終的發行包）：
  - 擴充功能單元測試 179 項全過（`locales.test.mjs` 的區塊測試多檢查彈出視窗的 `<details>` 有 `open`）。
  - 整合測試：localtest 28、missing 12、delayed 13、incompatible 12、manual 8、ask 66，全部通過。`ask-tests.mjs` 的真彈出視窗檢查改成：英文與中文——區塊之上加標題列放得進 600 px、展開的區塊可以捲到最底且沒有橫向溢出、真的按標題列可以折疊且折疊後不超過 600 px；其他語言照舊檢查整個彈出視窗不超過 600 px 與沒有區塊。
  - `locale-tests.mjs`：36 種語言 616 項全過（英文、繁體與簡體中文的彈出視窗：區塊預設展開、標題列一行不被截斷、內容與設定頁相同、折疊後頁面縮小至少 140 px；其他 29 種有 Chrome 介面的語言看不到區塊）。
  - 肉眼看過真彈出視窗的截圖（355 × 510：捲軸在右邊、內容沒被切）與英文、繁體中文展開的彈出視窗頁面截圖。
  - **沒有驗證**：沒有在有畫面的 Chrome（macOS、Windows）上看過；無頭模式的真彈出視窗只有 510 px 高（有畫面時最高 600 px），所以「區塊之上的部分在 600 px 內」是用量到的位置判斷的，不是看到的。
- **發行包**（tag `v0.8.0.26303` = `7191d69aa`，GitHub Release）：`timffle-chrome-0.8.0.26303.zip`，SHA-256 `8099774b6d52633c2716c0ce0310ed2a4ba9a07bdc0a44e41327967dc32ef47e`。從 tag 的乾淨工作目錄建置，ZIP 內嵌的 commit 編號就是這個提交；打包前後的路徑檢查通過（75 與 96 個檔案），另以獨立腳本掃描整個 ZIP，上傳後下載回來（與上傳的逐位元組相同）再檢查一次也通過，沒有使用者名稱或家目錄路徑。上面的驗證數字都是對這份 ZIP 跑的。與 0.8.0.26302 相比：小幫手與 wasm 相同，`popup.html` 多一個 `open`、`popup.css` 只改一段註解，其餘差異只有 `manifest.json` 與各 JS 檔裡的版本號。未簽章、未公證。
  - 先交給作者的那份 ZIP（SHA-256 `930819be848a5f75f24eeccc5ba323fda9a188f027c160f0db4fd6fa5a044888`）是在提交之前、從有未提交變更的工作目錄建置的，內嵌的 commit 編號是上一個提交 `eea663f53`。兩份逐檔比對過：只有五個 JS 檔裡的建置時間與 commit 編號不同，其餘檔案（wasm、小幫手、頁面、樣式、語言目錄、圖片）逐位元組相同。

## 0.8.0.26302 — 2026-10-18

**羅技優惠碼：設定頁與彈出視窗多了一個折扣區塊（連結、橫幅與聲明），只有英文與中文介面顯示；三份 README 也加了。**只有 Chrome 擴充功能與文件、腳本改變；小幫手仍是 1.2.0（**不需要重跑安裝程式**）、通訊協定不變；Ruffle 核心（wasm）沒有動（`ruffle_web_bg.wasm` 與 0.8.0.26301 逐位元組相同，SHA-256 `872668b0…f5652`）。

- **內容**：作者提供的羅技（Logitech）台灣官方線上商城折扣碼 `LOGITIM`（電競類別九折，可用到 2026/12/31）、連結 `https://store.logitech.tw/discount/LOGITIM`（Shopify 的折扣連結：用 curl 看過，會轉到商城首頁並設定 `discount_code=LOGITIM` 的 cookie），以及作者提供的兩張橫幅（中文、英文，720×405，放在擴充功能的 `images/promo-logitech-zh.png`、`promo-logitech-en.png`）。每個出現橫幅的地方（設定頁、彈出視窗、三份 README）都有聲明：「此為羅技（Logitech）官方線上商城的九折優惠碼。Timffle 這個專案與羅技毫無關係。」`NOTICE.md` 另加商標說明（「Logitech」「Logi」「羅技」與橫幅圖中的羅技產品名稱與照片屬於羅技；本專案沒有隸屬、背書或贊助關係）。
- **只有英文與中文介面會看到**（這是台灣商店的優惠，不需要每種語言都有）：區塊在 HTML 裡預設 `hidden`，並標 `data-i18n-languages="en zh"`；`localizePage()` 取 `browser.i18n.getUILanguage()` 的第一段（`en-GB` → `en`、`zh-TW` → `zh`）比對，符合才顯示。其他語言（Chrome 的另外 29 種介面語言，以及 Chrome 沒有介面的波士尼亞文、世界語、加利西亞文與韃靼文）完全看不到，也沒有這幾句文字：六句 `timffle_promo_*` 只在 `en`、`zh_TW`、`zh_CN` 三個目錄裡，其他語言的目錄與 0.8.0.26301 逐位元組相同。`sync_locales.py` 對這六句另有規則：只有那三種語言可以有、也必須有，其他語言帶有這些鍵會讓 `--check` 失敗。文字由作者撰寫（繁體中文與英文），簡體中文由繁體轉換；橫幅是中文介面用中文那張、英文介面用英文那張。
- **位置**：設定頁最下面（「重設設定」之後、頁尾聲明之前）一個有框的區塊：標題、可點的橫幅、文字連結與聲明。彈出視窗底部一列**預設收合**的「羅技九折優惠碼 LOGITIM」（`<details>`），點開才顯示標題、橫幅、連結與聲明。預設收合是因為 Chrome 的彈出視窗最高 600 px，裝不下一張展開的橫幅；展開後比 600 px 高就捲動（`popup.css` 的 `body` 原來是 `overflow: hidden`，超出的部分會被直接切掉，現在可以垂直捲動）。連結一律 `target="_blank" rel="noopener noreferrer"`；擴充功能的程式碼不會連到商城，橫幅圖在套件裡，頁面不從網路載入任何東西，只有使用者點連結才會開新分頁。
- **實作**：`src/i18n.ts` 多三種標記：`data-i18n-alt`（設定 `alt`）、`data-i18n-image`（訊息的內容是 `images/` 裡的檔名，只接受 `[\w-]+\.(png|svg|jpg|webp)`，指不到別處）、`data-i18n-languages`（上一條）。另把 `popup.css` 裡「雙語」的舊註解改成現況。
- **驗證**（Chrome 155 無頭模式、Linux；對最終的發行包）：
  - 擴充功能單元測試 **179 項**全過（原 172 項；新增：只有英文與中文有那六句、其他每種語言正好是原來的鍵、橫幅檔案存在且英文／中文各用對的那張、PNG 為 720×405 且 HTML 寫了寬高、兩個區塊預設 `hidden` 且標 `en zh`、連結網址／`target`／`rel` 一字不差、HTML 沒有遠端載入、`src/*.ts` 不提到商城、`en-GB`／`zh-TW`／`ZH-tw` 顯示而 `ja`／`ar`／`pt-BR`／`es-419` 與空字串不顯示、`alt` 與橫幅圖的取用、圖片檔名不合格的訊息被忽略）。
  - `locale-tests.mjs`：36 種語言 **616 項檢查全過**。英文、繁體中文與簡體中文：設定頁的標題、聲明、替代文字是該語言的文字，橫幅是對的那一張且以 720×405 載入，兩個連結一字不差；彈出視窗的區塊收合成一行（不被截斷、不超過 28 px），展開後內容相同。其他 29 種有 Chrome 介面的語言：設定頁與彈出視窗都確認看不到區塊（隱藏、不繪製、高度 0）。
  - 整合測試（對最終的發行包）：localtest 28、missing 12、delayed 13、incompatible 12、manual 8、ask 65，全部通過（`local-close-no-remote-close-event` 這次通過）。`ask-tests.mjs` 的真彈出視窗：收合時英文 522 px、繁體與簡體中文 533 px，其他語言沒有區塊，高度與以前相同（阿拉伯文 569、日文 563、俄文 546 px），都在 600 px 內；新增 `popup-discount-box-opens-and-scrolls-inside-the-limit`：英文與中文在真的彈出視窗裡展開區塊（內容 867 px，視窗高度不夠），可以捲到最底、整個聲明看得到、沒有橫向溢出；其他語言改檢查沒有這個區塊。
  - 反向對照：讓日文檔帶一句 `timffle_promo_*`，或讓繁體中文少一句，`sync_locales.py --check` 都失敗；拿掉彈出視窗區塊的 `hidden`，單元測試失敗。
  - 肉眼看過截圖：英文與繁體中文的設定頁（橫幅、聲明）、簡體中文展開的彈出視窗、日文的設定頁（沒有區塊）。
  - 三份 README 的連結與錨點檢查通過（各 43 個連結、27 個標題）；簡體版仍由繁體版轉換產生。
  - **沒有驗證**：折扣碼在商城結帳時是否真的套用、價格是否仍如橫幅所示（橫幅上是製作當天的價格；折扣碼到 2026/12/31，之後要手動移除或更新，目前不會自動隱藏）；沒有在 macOS、Windows 或有畫面的 Chrome 上看過；簡體中文的文字沒有請母語人士看過。
- **發行包**：`timffle-chrome-0.8.0.26302.zip`（SHA-256 `7bb63319dc42b950c7b84caba344175eeb24e2a45313b8cce084d73ab62b24fc`）。打包前後的路徑檢查通過（75 與 96 個檔案，沒有家目錄或使用者名稱），另以獨立腳本掃描整個 ZIP（沒有使用者名稱或家目錄路徑）。與 0.8.0.26301 相比：小幫手與 wasm 相同，新增兩張橫幅，其餘變動只有擴充功能的頁面、樣式、`manifest.json` 的版本、`NOTICE.md` 與 `en`、`zh_TW`、`zh_CN` 三個訊息目錄。未簽章、未公證。

## 0.8.0.26301 — 2026-10-18

**介面語言：Timffle 的頁面跟著瀏覽器的語言，支援和 Ruffle 擴充功能一樣的 36 種語言。**只有 Chrome 擴充功能與文件、腳本改變；小幫手仍是 1.2.0（**不需要重跑安裝程式**）、通訊協定不變；Ruffle 核心（wasm）沒有動（`ruffle_web_bg.wasm` 與 0.8.0.26300 逐位元組相同，SHA-256 `872668b0…f5652`）。

- **問題**：Ruffle 的選項、彈出視窗標題等用 Chrome 的訊息目錄，已經有 36 種語言；但 Timffle 自己加的畫面（Socket 設定、彈出視窗的 Socket 區塊、第一次連線的詢問視窗、頁尾聲明）全是寫死的「繁體中文／English」對照，其他語言的使用者看不懂。詢問視窗尤其重要：它是要使用者做安全決定的地方。
- **改法**：這些文字全部移進訊息目錄，語言跟著瀏覽器的介面語言；語言取自 Ruffle：`ar bs ca cs de en eo es fi fr gl he hr hu id it ja ko nb nl pl pt_BR pt_PT ro ru sk sl sr sv th tr tt uk vi zh_CN zh_TW`。
  - **75 句文字**，鍵以 `timffle_` 開頭，來源放在新的 [`locales/`](locales/)（每種語言一個檔案，英文是完整來源，帶給翻譯者的說明與佔位符），由新的 `scripts/sync_locales.py` 複製進各語言的 `messages.json`；`build-extension.sh` 在建置前跑 `--check`。分開存放是因為跟進上游時 `messages.json` 一律取上游版本（見 [`docs/UPSTREAM.md`](docs/UPSTREAM.md)），寫在裡面的文字會消失。`rebrand.py` 不改 `timffle_` 開頭的訊息（頁尾聲明刻意提到 Ruffle）。
  - 設定頁、彈出視窗、詢問視窗的 HTML **不再自帶這些文字**（改標 `data-i18n`／`data-i18n-rich`），新增 `src/i18n.ts` 在載入時填入；`popup-socket.ts`、`proxy-options.ts`、`prompt.ts` 裡寫死的雙語字串全部換成訊息目錄的鍵。找不到的鍵顯示鍵名，不會留白。
  - `setPageLanguage()` 多設 `dir`：阿拉伯文與希伯來文**由右至左**排版（詢問視窗的按鈕順序跟著反過來）；網址、來源清單、範例網址固定由左到右（`dir="ltr"`），阿拉伯文與希伯來文裡的 `ws://`、`wss://` 後面放了由左到右標記，否則 `://` 會被排反。拿掉這些區塊的 `translate="no"`（以前是為了避免 Chrome 把雙語文字翻壞，現在文字本來就是使用者的語言）。
  - 詢問視窗的「出現在這個頁面中：網址」改成「標籤」與「網址」兩個元素，網址不會被翻譯或打亂順序。
- **翻譯品質（照實說）**：英文與繁體中文由作者撰寫；簡體中文由繁體轉換後逐句改成大陸慣用說法；**其餘語言是機器翻譯**，沒有請母語人士審閱，可能有不自然或錯誤的地方，尤其是韃靼文。測試只能檢查結構、佔位符、技術用詞與用字，檢查不出語意是否通順。Ruffle 原有的文字（一般選項、播放器訊息）維持 Ruffle 的翻譯，完整程度和 Ruffle 一樣：世界語、加利西亞文、挪威文、泰文、韃靼文等在 Ruffle 補完之前仍有英文的地方。
- **限制**：Chrome 沒有波士尼亞文、世界語、加利西亞文與韃靼文的介面語言，這四種在 Chrome 上顯示英文（翻譯仍附上，和 Ruffle 一樣）。連線小幫手安裝程式的訊息仍是繁體中文＋英文雙語；獨立播放器頁（`player.html`）Ruffle 原本就沒有翻譯。README 與設定頁截圖：英文版用英文介面，繁體／簡體版用各自語言的介面（`docs/images/zh-TW/`、`docs/images/zh-CN/`）。
- **說明文件**：`README.md` 改成英文（預設），繁體中文移到 `README.zh-TW.md`，新增簡體中文 `README.zh-CN.md`（`README.en.md` 移除）。重心改成「Flash 線上遊戲」：TCP Socket 連線、線上遊戲需要的相容性修正、看得到中文；淘米台灣的四個遊戲改寫成預設放行的現成範例，不再是整份說明的主題。支援狀態新增「玩其他 Flash 線上遊戲」的做法，已知限制新增三項：沒有 Socket 政策檔（遊戲伺服器沒有否決權）、`XMLSocket` 沒有測試過、文字位置的精確度。摩爾莊園的驗證說明改成「0.8.0.26294 是這裡記錄的最後一次完整的真實帳號測試」（原本寫「之後的版本行為相同」，已經不成立）。三份說明的標題層級、表格、程式碼區塊、圖片與連結一一對應，相對連結與錨點用檢查腳本核對過（各 41 個連結）；簡體版是繁體版經 OpenCC（tw2sp）轉換、再人工修正用詞，**沒有請母語人士校對**。
- **驗證**（Chrome 155 無頭模式、Linux；對最終的發行包）：
  - 擴充功能單元測試 **172 項**全過（原 152 項；新增 `i18n.test.mjs`、`locales.test.mjs`、`popup-socket-text.test.mjs`：36 種語言每一句都有且沒有多的、佔位符與 `{host}`／`{port}`／`<n>` 標記沒被翻掉、名稱與技術用詞保留、說明裡引用的按鈕用詞與按鈕一致、各語言用自己的文字、頁面與程式用到的鍵都存在且沒有沒人用的鍵、遊戲名稱與預設主機和程式裡的預設清單同步、彈出視窗每種狀態在每種語言都有文字）；`sync_locales.py --check`、`rebrand.py --check`、封裝測試 24 項、本機代理 10 項、比對工具測試通過；README 三份的連結與錨點檢查通過（各 41 個連結、26 個標題）。
  - **新的 `locale-tests.mjs`**：36 種語言各開一個真 Chrome（以 `LANGUAGE=<語言>` 啟動），共 **552 項檢查全過**：Chrome 真的在那種語言下執行、設定頁與詢問視窗每個標記的元素都是該語言目錄裡的文字、`lang` 與 `dir`、頁尾聲明的兩個連結、粗體警告的位置、沒有水平溢出或被截斷的按鈕、按鈕順序跟著閱讀方向（阿拉伯文與希伯來文相反）。波士尼亞文、世界語、加利西亞文與韃靼文只確認 Chrome 退回英文且頁面顯示英文而不是鍵名。另外用肉眼看過其中幾種的截圖（不是全部）：詢問視窗的阿拉伯文、希伯來文、芬蘭文、泰文、繁體與簡體中文，設定頁的英文與阿拉伯文，彈出視窗的阿拉伯文、德文與繁體中文；阿拉伯文與希伯來文的版面是鏡像的、沒有錯位或被截斷。
  - **整合測試**：`ask-tests.mjs`、`browser-auto-tests.mjs` 改成從訊息目錄取預期的文字（`catalog.mjs`），不再寫死語言，並能以 `TEST_LOCALE` 指定瀏覽器語言。對最終的發行包：localtest 28、missing 12、delayed 13、incompatible 12、manual 8、ask 64，全部通過；`ask-tests.mjs` 另以繁體中文與阿拉伯文各跑一遍（64 項全過，日文也在稍早的同一份原始碼上通過）。
  - **測試節奏**：擴充功能每分鐘最多開 6 個詢問視窗。英文時每次開彈出視窗，測試都要多等幾秒（頁面文字剛好和預設的英文相同，測試等不到「文字改變」），其他語言不用等，整套測試只要約 1 分 20 秒（英文約 3 分鐘）；第一次用繁體中文跑時，短時間內開的詢問視窗超過上限，後面的問題就沒有視窗了。`ask-tests.mjs` 現在自己控制節奏（還有 5 個視窗年輕於 62 秒就等），這是測試的問題，不是擴充功能的問題。
  - **已知會偶爾失敗的一項**：`browser-auto-tests.mjs` localtest 情境的 `local-close-no-remote-close-event`。用 0.8.0.26300 與舊腳本跑 8 次失敗 4 次，所以與這次改動無關；重跑通常就過，這次的最終發行包對它跑過一次是通過的。原因還沒查清（見 [`docs/TESTING.md`](docs/TESTING.md)）。
  - **沒有驗證**：沒有在 macOS、Windows 或有畫面的 Chrome 上看過各語言的版面；沒有請母語人士看過任何一種翻譯；沒有在 Firefox／Safari 試過。
- **發行包**：`timffle-chrome-0.8.0.26301.zip`（SHA-256 `13f6618d22fa3c060d8c8e943c6ebb5f3206452ee2194bb169e064f91d13e781`）。打包前後的路徑檢查通過（73 與 94 個檔案，沒有家目錄或使用者名稱），另以獨立腳本掃描整個 ZIP（沒有使用者名稱或家目錄路徑）。未簽章、未公證。

## 0.8.0.26300 — 2026-10-18

**修正：沒有裝遊戲指定的 Windows 字型的電腦上，文字的位置更貼近原版 Flash**（愛心廣場標題文字與它下方的倒數時間偏離原版）。擴充功能與 Ruffle 的網頁部分（wasm）有改變；小幫手仍是 1.2.0（**不需要重跑安裝程式**）、通訊協定不變。

- **問題**（0.8.0.26299 回報）：愛心廣場標題下方的倒數時間，位置和原版 Flash 不同。Flash 排文字時用的是它指定的那個 Windows 字型的上緣（ascent）與下緣（descent）：第一行的基線在「欄位頂端 2 px ＋ 上緣」，行高是上緣＋下緣＋行距。這點用真的 Flash Player（在 Wine 下）量過：Tahoma、Liberation、Noto Sans CJK 的欄位，純文字或 HTML 段落、有沒有行距，基線都是 2 ＋ 上緣，Ruffle 的 canvas 字型在同一批字型都裝了的情況下與它相差不到 1 px。但瀏覽器沒有那個字型時會拿別的字型頂替，頂替字型的上下緣可能差很多：在這台 Linux 上，SimSun（0.86 ＋ 0.14 em）被系統對應成 Noto Serif CJK（1.16 ＋ 0.29 em），標題文字比原版低 1.5–2.7 px 並被欄位底邊切掉一截；Arial Black（1.10 ＋ 0.31 em）被換成矮得多的字型，倒數時間比原版高 5 px。
- **修正**：`web/src/ui/canvas_font_renderer.rs` 先用字型**名稱**查表（SimSun 系列含 宋体／宋體／新宋体／新宋體、Microsoft YaHei、Arial Black、Tahoma、Verdana、Arial、Times New Roman、Courier New），用 Windows 給那個字型的上下緣排版，頂替字型只負責畫字形。SimSun 系列一律用表（它在系統裡常常只是被對應到別的字型，反而用到錯的數值）；其他字型只在瀏覽器沒有那個字型時才用表，已經有的就保留它自己的數值。不在表裡的字型行為與 0.8.0.26299 相同。
- **驗證**：以原版 Flash Player 的截圖為準，在 Linux 上用 Ruffle 載入同一個 `topUI.swf` 量位置：標題文字的上下緣（舞台像素）原版 7.3–20.2；修正前 10.0–21.7（偏低且被切）、修正後 6.3–19.0（差約 1 px，不再被切）。倒數時間數字的底邊原版 54.3；修正前 49.3、修正後 52.3（剩下的約 2 px 差距內建字型模式也一樣，已查過不是版面規則：Flash 與 Ruffle 對 HTML 段落與行距的處理相同）。表裡 Tahoma、Arial、Times New Roman、Courier New 的數值對照過字型檔（Wine 的 Tahoma、與 Arial／Times New Roman／Courier New 度量相容的 Liberation）；Arial Black、Verdana、SimSun、Microsoft YaHei 沒有原字型檔可對照，數值來自這些字型已公開的表格。
- **沒有驗證**：沒有在 macOS 上看過。Mac 上 Arial Black 等多半有裝，所以這個修正在 Mac 上的預期改變不大；若 Mac 上的倒數時間或標題仍然偏離，需要該畫面的截圖與該瀏覽器回報的字型數值才能判斷。

## 0.8.0.26299 — 2026-10-18

**修正：網站被詢問、被拒絕、或停用 Socket 連線時，遊戲裡的中文不再消失。**只有 Chrome 擴充功能改變；小幫手仍是 1.2.0（**不需要重跑安裝程式**）、通訊協定不變、Ruffle 核心（wasm）沒有動。

- **問題**（0.8.0.26298 回報）：遊戲裡用裝置字型（SimSun、`_sans` 等）寫的中文，例如摩爾莊園選伺服器畫面的伺服器名稱，在某些狀態下整段消失，只剩英文與數字。Ruffle 內建的文字引擎沒有中文字，裝置字型要交給瀏覽器的字型來畫（Canvas 裝置字型渲染）才會顯示中文；但擴充功能以前只對「一律允許 Socket」的網站這樣設定。所以選「每次造訪時詢問」再按「允許」（頁面載入的當下，這個網站還是詢問狀態）、按「拒絕」或「一律拒絕」、或停用 Socket 連線，進遊戲後中文都會缺失；「一律允許」則正常。
- **修正**：裝置字型改用瀏覽器字型，不再看 Socket 的任何決定——所有網頁預設都是。使用者在選項頁自己選了「Device font renderer」時仍以他的選擇為準；選項頁的初始顯示現在也如實顯示 Canvas（以前顯示 Embedded，和實際行為不符）。對照：同一個含中文裝置字型文字的頁面，修正前只有「一律允許」畫得出中文，其他三種狀態只剩 `~ Abc 123`；修正後四種狀態逐像素相同。
- **影響範圍**：所有網站的 Flash 文字現在都用瀏覽器字型畫（以前只有「一律允許」的網站）。Ruffle 把這個渲染方式標為實驗性；若某個網站的文字出現異常，可以在選項頁把「Device font renderer」改回 Embedded。
- 驗證：`ask-tests.mjs` 新增 `fonts` 區段 2 項（共 64 項）：同一個網站在「一律允許」「每次造訪時詢問」「一律拒絕」「停用 Socket」四種狀態下，頁面收到的 `deviceFontRenderer` 都是 `canvas`；使用者明確選的渲染器仍然優先。對照實驗：同一個測試在 0.8.0.26298 上失敗（只有「一律允許」是 `canvas`，其餘三種沒有）。另外用含中文裝置字型文字的 SWF 在無頭 Chrome 截圖比對，修正前三種狀態缺中文，修正後四種狀態逐像素相同。

## 0.8.0.26298 — 2026-10-18

**第一次連線時的詢問、「一律拒絕」清單，以及彈出視窗的一鍵允許。**只有 Chrome 擴充功能改變；小幫手仍是 1.2.0（**不需要重跑安裝程式**）、通訊協定不變、Ruffle 核心（wasm）沒有動。

- **第一次連線時的詢問**：不在「一律允許」也不在「一律拒絕」清單的網站，第一次嘗試使用 Socket 連線時，Timffle 會跳出**插件自己的視窗**（獨立視窗，網頁無法遮住或替你按），警告「預設建議拒絕，只有線上遊戲可以允許」，並提供「拒絕（建議）」「允許」「一律拒絕」「一律允許」。「允許」「拒絕」只對這個分頁這次造訪有效（存在 `storage.session`：關閉分頁或最上層頁面換到別的網站後清除，重新整理同一頁不算；service worker 重啟後還在）；「一律」存進設定。直接關掉視窗＝拒絕這次造訪。淘米的四個遊戲網站仍在預設允許清單，不會被問。只有「連線小幫手」模式會問；「自訂 WebSocket 代理」模式不問，沒列出的網站一律拒絕（代理網址含 token，不給沒被允許的網站）。
- **彈出視窗**：新增「Socket 連線」區塊，顯示目前分頁的網站。「**允許此網站使用 Socket 連線**」一鍵加進「一律允許」清單，不必輸入網址；下拉選單可改成「**每次造訪時詢問**」（從清單移除）、「一律允許」、「一律拒絕」；這個分頁裡被詢問過的其他網站的頁框也會列出，各有按鈕。存不了時（例如自訂代理模式下拿掉最後一個允許的網站）會顯示原因。彈出視窗改為 340 px 寬、標頭與狀態列壓縮，高度維持在 Chrome 彈出視窗的 600 px 上限內（ask 狀態 527 px，有回歸檢查）。
- **選項頁**：新增「一律拒絕的網站來源」清單；同一個來源同時在「允許」與「拒絕」清單時儲存會提醒（真的同時存在時拒絕優先）。helper 模式不再要求至少一個允許的來源（沒有就全部詢問）；自訂代理模式仍要。**兩種連線方式各有自己的「一律允許」清單**（見下），切換方式時文字方塊換成該方式的清單；表單載入後如果設定在別處（彈出視窗、詢問視窗）被改過，儲存會被拒絕並改為顯示最新設定，沒有編輯過的表單則自動跟著更新。
- **設定格式**：新增 `deniedOrigins`（這個欄位出現之前存的設定視為空清單）與 `proxyOrigins`（自訂代理的「一律允許」清單；沒有這個欄位的舊設定兩種方式沿用同一份清單，行為與以前完全相同；連「從沒改過的舊預設清單（只有摩爾莊園）跟著新預設」的升級也是兩種方式各自套用）。
- **頁面端**：只會被詢問的網站，不會一載入就被換掉 `WebSocket`：轉接要等 Ruffle 第一次讀 `socketProxy`（電影要載入之前）才安裝，所以沒有 Flash 內容的網頁保有原生 `WebSocket`（網頁含同源 `iframe` 時，Ruffle 的頁框偵測會讀設定而提早安裝，行為仍與原生相同）。已允許的網站行為與以前完全相同（立刻安裝、不詢問）。
- **防護**：一次只開一個視窗；同一個網站的多條連線共用一個問題；排隊上限 8 個網站；每個分頁每次造訪最多 3 個視窗、整個擴充功能每分鐘最多 6 個（只有真的要開的視窗才算進這 6 個；已經用完 3 個的分頁再問，會當場被拒絕，不排隊、不佔等待中的 Socket 名額）；預設選取的是「拒絕」；背景服務只接受來自「那個問題自己的視窗」的回答；詢問視窗開著時用一個 Port 保持 MV3 service worker 不被閒置回收（對照實驗：拿掉這個 Port，等 75 秒後回答會失敗）。輸入要符合的條件見下一條。
- **發行前的獨立安全審查與修正**（沒有 critical／high；4 個 medium 與其餘 low 都處理了，沒處理的列在 [`ARCHITECTURE.md`](docs/ARCHITECTURE.md) 的「詢問機制的已知限制」）：
  1. **沒人回答的問題不再佔住連線名額**：等待回答的 Socket 不算進全域 16 條／每頁框 8 條的上限，另有上限（每分頁 4 條、全部 8 條）；以前一個沒人理的問題最多可佔住 16 個名額，讓已允許網站（例如摩爾莊園）的 Socket 拿到 `socket_limit`，選項頁的小幫手檢查也被擋（審查重現過）。回答「允許」時名額已滿就回 `socket_limit`，不會卡住。
  2. **擴充功能自己的頁面不能被網頁嵌進頁框**：manifest 的 `web_accessible_resources` 從 `*` 縮到 `dist/*`（Ruffle）與 `player.html`（SWF 連結導向的獨立播放器）。以前網頁可以把設定頁嵌進頁框、蓋上假畫面，騙人在「允許的網站」文字方塊裡打字再按儲存；現在彈出視窗、設定頁、歡迎頁與詢問頁都載不進頁框。設定頁、詢問頁、彈出視窗的 Socket 區塊在被嵌入時仍什麼都不顯示（雙重防護）。
  3. **自訂代理的 token 只給它自己清單裡的網站**：以前兩種方式共用一份「一律允許」清單，在小幫手模式按過「允許」的網站，使用者之後切到自訂代理就會立刻拿到帶 token 的代理網址（審查重現）。現在 `proxyOrigins` 另立一份。另外，詢問開著時把設定切到自訂代理或停用 Socket，問題現在會自動結束（以前視窗不關、Socket 繼續等，還能在自訂代理的設定下被存成「一律允許」）；收到答案時會先確認模式沒變，寫入時再檢查一次。
  4. **設定頁的舊表單不再悄悄把「一律拒絕」改回去**：以前表單開著時，在彈出視窗把某網站設成「一律拒絕」，回到舊表單按儲存會把它放回允許清單。現在所有設定寫入都在一個跨頁面共用的 Web Lock 裡（不會互相蓋掉），設定頁儲存前比對設定有沒有被改過。
  5. **輸入防護不再只靠時間**：按下要發生在視窗出現／取得焦點後 0.7 秒之後（按著鍵進來、之後才放開不算）；**「允許」只接受指標點擊，鍵盤永遠不能允許**（Tab、Enter、Space 是遊戲登入常打的鍵），滑鼠或觸控筆必須在那 0.7 秒之後在那顆按鈕上移動過；視窗沒有焦點時完全不算。「拒絕」任何輸入都可以。鍵盤使用者要允許請用彈出視窗的按鈕。
  6. 其餘：Ruffle 讀設定時橋接安裝失敗不再讓 Ruffle 的載入跟著失敗；視窗在瀏覽器回報視窗 ID 前就被關掉不再讓問題佇列卡死；瀏覽器沒有 `windows` 事件（Safari）時不再讓整個背景腳本中止；`tabs.onReplaced` 會結束被換掉的分頁的問題；沒有 `nativeMessaging` 的建置（Firefox）不再問一個無法兌現的問題；玩家開關被關掉時問題結束；彈出視窗存不了時不再出現沒處理的錯誤；瀏覽器不告訴分頁網址時，彈出視窗只採用最上層頁框回報的來源（不再採用第一個回應的頁框）。
  7. **第二輪複審**（沒有 critical／high）找到上面修正帶進來的兩個回歸，都修了：(a) 被拒絕的問題也會消耗整個擴充功能每分鐘 6 個視窗的額度——一個已用完 3 個視窗的分頁一直問，就能讓別的分頁的問題都被拒絕；現在只有真的要開的視窗才算進去（沒有開成的問題不算，也不消耗分頁自己的 3 個），已用完額度的分頁再問會當場被拒絕。(b) 舊設定（一份「只有摩爾莊園」的清單、沒有 `defaultsVersion`）加上自訂代理模式時，預設清單的升級只套用在小幫手的清單，自訂代理的清單從 8 個預設網站變成 2 個，與「行為與以前完全相同」不符；現在兩份清單各自判斷、各自升級（使用者改過的清單仍然不動）。
- **沒有改**：Android 版 Timffle 瀏覽器——它固定使用舊版 Timffle，沒有詢問視窗與彈出視窗，預設允許清單的行為不變。
- **打包**：發行 ZIP 的打包腳本（`timffle/helper/package.py`）的擴充功能檔案允許清單少了詢問視窗的頁面 `prompt.html`，所以這一版的擴充功能一度做不出發行 ZIP（腳本以「Unexpected extension asset」拒絕）；已補上，封裝測試新增「擴充功能的每個頁面都在允許清單裡」一項（共 24 項），以後新增頁面忘了補清單會在測試就失敗，不會等到打包發行時才發現。
- 驗證：擴充功能單元測試 152 項（新增：單次造訪紀錄、詢問管理、背景判斷與清理路徑、設定的三態與相容性、兩種方式各自的清單與舊設定的升級、名額與上限、輸入防護規則、設定寫入的鎖與比對、橋接安裝）；`ask-tests.mjs` 62 項（無頭 Chrome 155＋真的測試版小幫手，**詢問視窗與彈出視窗都是真的**：四種回答、重新整理／另一個分頁／關窗、彈出視窗按鈕與選單、網頁無法嵌入擴充功能的頁面、腳本點擊／鍵盤／沒有移動指標的點擊都不能允許、設定頁的清單切換與舊表單、75 秒後仍可回答）；原有整合測試 73/73（`manual` 預期的設定多了 `allowedOrigins`／`proxyOrigins` 兩份清單；`unapproved-origin` 走詢問路徑，結果仍是沒有連線）；在有畫面的 Chrome（Xvfb）確認詢問視窗 540×680 不需要捲動；型別檢查、品牌檢查通過。**沒有**在 Windows、macOS、Firefox、Safari 驗證，**沒有**用真實遊戲帳號跑，沒有在全螢幕遊戲中試（新視窗可能使全螢幕結束）。

## 0.8.0.26297 — 2026-10-18

- **wgpu 渲染器在只有 256 個頂點 uniform 向量的 GPU 上不再當掉**（Android 模擬器與許多手機 GPU 都是這個 WebGL 2 最低值）。上游 Ruffle 從 2026-09 起每次繪製把最多 200 組 transform 放進一個 uniform 陣列（約 1200 個向量）；有些 WebGL 實作會把它算進 `GL_MAX_VERTEX_UNIFORM_VECTORS`，建立管線時驗證失敗，播放器整個停掉。網頁版建立 wgpu-webgl 前先查這個上限，每次繪製的 transform 數改成「(上限 − 64) ÷ 6」（256 時為 32），超出的照常分批畫；上限夠大的裝置（一般 PC 是 4096）維持 200，行為不變。改動在 `render/wgpu/src/dynamic_transforms.rs`、`render/wgpu/src/lib.rs`、`web/src/builder.rs`。
- **系統語言是中文的 Android 上，遊戲的裝置字型文字不再偏低**（例如摩爾莊園登入失敗提示框的文字）。遊戲指定的 SimSun 在 Android 上不存在，瀏覽器改用 Noto Sans CJK，它的行高是 1.16 + 0.29 em，比 Flash 排版時用的 Windows SimSun（0.86 + 0.14 em）高很多，基線因此往下約 0.28 個字高（12px 字約 3 px）。現在只有在「要求的字型不存在或是 `_sans` 這類通用字型」而且瀏覽器實際用的字型行高超過 1.25 em 時，才改用該字型的中文字框（以 ideographic 基線為底：0.88 + 0.12 em）；裝了該字型的電腦與一般的退回字型（例如 Arial、Roboto）不受影響。改動在 `web/src/ui/canvas_font_renderer.rs`。驗證：Android 模擬器把 App 語言設成 zh-TW 時，提示框文字比修正前高約 4 個 CSS 像素，且比英文系統（Roboto）略高，符合 SimSun 的上緣比 Roboto 低；英文系統下行為不變（判斷不觸發）。**沒有**在實體手機與 Windows 上比對。
- 驗證：在回報 256 的 Android 模擬器（`-gpu swiftshader_indirect`）裡，原本 wgpu-webgl 會 panic，改後能建立渲染器並載入摩爾莊園，Timffle 瀏覽器的 10 項裝置測試（含 Ruffle 的 8 個 socket SWF）通過；該模式的 GPU 轉譯層連一般 WebGL 都畫不對，所以畫面另外在桌面無頭 Chrome 把上限假裝成 256 檢查（每次 32 組）：摩爾莊園首頁與真實上限（200 組）的畫面一致。回報 4096 的 `-gpu swangle_indirect` 模擬器畫面正常。**沒有**在實體手機上試、沒有跑完整上游測試。

- 發行驗證：擴充功能單元測試 38/38、封裝測試 23/23、品牌檢查、本機代理 10/10、比對工具、小幫手 `go test`（含 localtest）通過；對最終 ZIP 的整合測試 73/73；無頭 Chrome 載入這份擴充功能跑 8 個差異測試（3D、透視、drawBitmap、Utils3D、pointTowards、AMF、URLLoader 時序）全部與真 Flash 相同（URLLoader 時序第一次誤判，之後 3 次相同）。小幫手仍是 1.2.0，不需要重裝。
- **發行包**（tag `v0.8.0.26297` = `44f25d94b`）：打包前後的路徑檢查通過，上傳後下載回來再檢查一次也通過。未簽章、未公證。發行包 SHA-256：`d279fa1a10c33f47d5504963f5e953dacf21ab34935b64fb2ac4eef7ae1eeb36`。

## 0.8.0.26296 — 2026-10-17（Timffle 第一版）

**專案改名為 Timffle，並改成 Ruffle 的完整分支。** 行為與 0.8.0.26295 相同，只有名稱、圖示、連結與 repo 結構改變。

- **Repo 結構**：不再是「補丁組」，而是 Ruffle 的完整原始碼樹＋完整 git 歷史（到 `nightly-2026-10-13`，保留所有 Ruffle 貢獻者的作者紀錄），前身的五份補丁變成之後的 commit；rust-flash-lso 以 git subtree（含歷史）收錄在 `vendor/rust-flash-lso/`，`Cargo.toml` 直接指向它。原本的小幫手、代理、差異測試、工具與文件移到 `timffle/`。不再需要 `setup-ruffle.sh`／`make-patches.sh`。
- **品牌**：擴充功能名稱「Timffle - Flash Emulator」、Timffle 自己的圖示（天藍色圓角方塊上的白色「T」加一個黃色播放三角形）、載入畫面字標與藍色播放鍵（取代 Ruffle 的橘紅色漸層）、擴充功能介面的強調色改用圖示的黃色（取代 Ruffle 的橘色）、所有語系的介面文字、「關於」與「更新」連結、Firefox 附加元件 ID；錯誤畫面的「回報錯誤」改開 Timffle 的 issue（不再送到 Ruffle）。選項頁加上「Ruffle 的非官方分支」聲明與致謝。程式碼識別名稱與公開 API（`window.RufflePlayer` 等）不變。見 `timffle/docs/BRANDING.md`；`timffle/scripts/rebrand.py` 可在跟進上游後重新套用並檢查。
- **小幫手有更新（1.2.0）**：改名為 `timffle-socket-helper`（Native Messaging `timffle_socket_helper`、資料夾 `TimffleSocketHelper`、測試用環境變數 `TIMFFLE_SOCKET_HELPER_ALLOW_PRIVATE`）。功能與 1.1.0 相同，但**名稱不同，必須重跑安裝程式**；前身專案留下的舊小幫手（`ruffle-socket-helper`）請用它自己的移除程式移除。擴充功能 ID 不變。
- **發行 ZIP**：改名 `timffle-chrome-<版本>.zip`（根資料夾 `timffle/`），並附上 `NOTICE.md` 與 `LICENSES/`（Ruffle 的 `LICENSE.md`／`web/LICENSE.md`、Timffle 的 MIT／Apache-2.0、rust-flash-lso 的 MIT、Go 標準函式庫的 BSD-3-Clause）——補上前身的待辦。
- **授權**：Ruffle 的 `LICENSE.md` 留在根目錄原處；Timffle 的 `LICENSE-MIT`／`LICENSE-APACHE` 在 `timffle/`；新增 `NOTICE.md`、`timffle/MODIFIED-FILES.md`（Apache-2.0 第 4(b) 條的修改清單，腳本產生）。
- **說明文件**：`README.md`、`README.en.md` 改寫成正式發布版——簡介、特色、快速開始、支援狀態、安裝、設定（附選項頁截圖）、疑難排解、運作原理與安全設計、已知限制，開發相關內容移到最後；隨 ZIP 發出的 `README.txt` 同步整理。圖示的設計與色彩見 `timffle/docs/BRANDING.md`。
- **GitHub**：移除 Ruffle 的 CI workflow、dependabot 與 FUNDING 設定（它們屬於 Ruffle 的帳號與服務）；issue／PR 範本換成 Timffle 的。`CONTRIBUTING.md`、`CODE_OF_CONDUCT.md` 開頭加上 Timffle 的說明。
- 已知問題（沿用自 0.8.0.26295）：網域名稱「一律先父網域」的解析方式會讓上游的 `avm2/loader_duplicate_class` 測試失敗；改用混合規則的計畫見 `timffle/docs/UPSTREAM.md`「已知待辦」。
- 驗證：在本 repo 的樹上完整建置 wasm 與擴充功能成功（型別檢查、單元測試 38/38）；小幫手 `go test`（含 localtest）通過、Wine 上的 Windows 登錄測試通過；封裝測試 23/23；對最終 ZIP 的整合測試 73/73（高負載下一個計時敏感項目失敗過一次，重跑 3 次皆通過）；本機代理 10/10、比對工具 11/11、品牌檢查通過。**沒有重跑**對真 Flash 的差異測試（核心程式碼未變）、完整上游 `cargo test`、真實帳號登入。詳見 `timffle/docs/BUILD.md` 第 3 節。
- **發行包**（tag `v0.8.0.26296` = `d45117e93`）：wasm 以 `--remap-path-prefix` 編譯，`build-extension.sh` 預設就會這樣做；`package-release.sh` 在打包前後用 `check-no-build-paths.py` 檢查，ZIP 裡沒有建置機的家目錄或使用者名稱（先前一份未發布的 ZIP 有帶，沒有上傳）。逐檔掃描也沒有私鑰、憑證區塊與遊戲內部名稱。與那份未發布的 ZIP 相比，91 個檔案中只有 wasm（路徑）、`NOTICE.md`、`README.txt`、介面 CSS、5 張圖示與 5 個 JS 檔（建置資訊，其中 2 個再加播放鍵顏色）不同；小幫手與安裝程式位元組相同，所以整合測試 73/73 沒有重跑。在無頭 Chrome 載入這份擴充功能跑 8 個差異測試：6 個與真 Flash 逐行相同，另 2 個只差已知的 `playerType` 與 LocalConnection 的 release／debugger 錯誤字樣（一個以 400 ms 計時的測試在同一份 wasm 的另一次執行中偶發誤判過一次，之後 4 次通過）。未簽章、未公證。發行包 SHA-256：`3b1f1909e569ee687237f123b1d888e03b82120ce22025861b124610a4745f60`。

## 0.8.0.26295 — 2026-10-17

選項頁的遊戲名稱正名。

- 選項頁「Socket 連線」的說明在英文那一半寫的是英文遊戲名，而頁面語言被設成瀏覽器介面語言，Chrome 自動翻譯整頁時把遊戲名翻錯（出現「鼴鼠世界、先知、花和蛋蛋堂」）。現在兩半都用正確的中文名（摩爾莊園、賽爾號、小花仙、彈彈堂）加主機名稱，並對整個區塊加上 `translate="no"`。
- 只改 `options.html` 與版本號；Ruffle 核心（wasm）與小幫手沒有動。與 26294 相比，84 個檔案中只有 3 個不同。
- 驗證：擴充功能型別檢查與單元測試 38/38；對最終 ZIP 的整合測試 73/73。
- 發行包 SHA-256：`ae829fa8aa3e31d001fb79a3b2575aaac412a46602ef403cea53ee5b8ab01d64`。

## 0.8.0.26294 — 2026-10-16

補齊 3D。

- `rotationX`／`rotationY`／`rotationZ`／`scaleZ`／`z`，`transform.matrix3D`（與物件即時連動），容器的 `getBounds`／`hitTestPoint`／`getObjectsUnderPoint`／`mouseX/Y` 納入子物件的投影。
- `Matrix3D`：`pointAt` 補實作；`recompose`／`decompose`／`interpolate`／`appendRotation` 邊界行為對齊 Flash。`Utils3D`：新增 `pointTowards`，`projectVector(s)` 對齊。
- `BitmapData.draw` 畫 3D 內容依投影繪製。
- 差異測試黃金答案從 21 項增為 33 項（新增 12 項），桌面版 33/33 與真 Flash 相同；網頁版 20 項逐行相同。
- 第一次用**真實帳號**驗證：登入、本地帳號頁、進入世界、走路、換地圖、賽車座位都正常（Linux＋Chrome 155）。
- 只動 Ruffle 核心與版本號；小幫手與安裝檔沒有動。

## 0.8.0.26293 — 2026-10-16

- 登入畫面的 3D 轉盤：補上 `z` 的透視（`perspectiveProjection`），圓圈排成弧形而不是一排；對真 Flash 逐項驗證。
- 預設允許的網站清單加入賽爾號、小花仙、彈彈堂（摩爾莊園本來就有），各含 `http` 與 `https`；舊版沒改過的預設清單會自動升級，使用者自訂的清單不動。
- 調查賽車地圖可走格 4744 對 4734：原因是 Flash 的 `hitTestPoint` 以整數像素量化、Ruffle 用精確座標；**刻意不修**（見 `docs/FLASH-NOTES.md`）。

## 0.8.0.26292 — 2026-10-16

- 網域名稱查找改成**先找父網域**（與 Flash 相同）：修正賽車座位點了沒反應——載入進子網域的函式庫定義了與內建同名的 `flash.system.trace`，蓋掉了內建函式。
- 網頁版 AS3 遞迴深度保護（上限 900 層，丟可被 `catch` 的 `StackOverflowError`），避免 WebAssembly 堆疊溢位後整個播放器死掉。
- 包含 26291 與 26290 的修正。

## 0.8.0.26291 — 2026-10-16

- `Loader.close()`／`URLLoader.close()` 真正取消載入並壓住之後的事件。
- `URLLoader` 的 `open` 事件改在收到回應標頭時就發（原本等整個內容下載完）；請求失敗或非 2xx 不發 `open`。

## 0.8.0.26290 — 2026-10-16

- canvas 裝置字型模式下，`_sans`／`_serif`／`_typewriter` 通用字型不再綁在只含拉丁字母的內建字型，修正 NPC 對話選項中文整段消失。

## 0.8.0.26289 — 2026-10-16

第一個「自動版」：不需要 Node.js、不需要填代理網址。

- 連線小幫手 1.1.0（protocol 2）：Chrome 的 Native Messaging，每個 Socket 一個程序，不監聽連接埠、不裝服務；只連公開網路位址。
- 每個平台的安裝／移除程式（每個使用者，不需要系統管理員）。
- 預設只允許摩爾莊園（`http` 與 `https`）。

## 0.8.0.26287 ～ 0.8.0.26288 — 2026-10-14 ～ 15

- 第一批 Ruffle 修補：`LocalConnection`（循環參照、原始型別 `client`、訊息大小上限）、`URLStream` 漸進傳輸、AMF3 參照索引（`flash-lso`）。
- 「自訂 WebSocket 代理」模式與本機代理 `relay/`（需要 Node.js）。
