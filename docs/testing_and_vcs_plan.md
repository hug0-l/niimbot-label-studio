# 測試與版本控制計畫

Date: 2026-12-14

## 1. 測試金字塔

| 層級 | 範圍 | 工具 | 現況 |
|---|---|---|---|
| 單元 | Rust crate、Python codec/mock、React 元件與純函式 | cargo test、unittest 風格腳本、vitest | 已有 |
| 整合 | 渲染 → 封包 → 虛擬印表機；Tauri 指令 + mock transport | Python 腳本、Rust integration tests、cargo test | 部分 |
| E2E（UI） | 完整編輯器流程 | Playwright | 待建 |
| 實機 | D11 Pro 列印 | 手動清單 + lab CLI | 待硬體 |

目前數量：Rust workspace 約 50+ 測試、Python mock self-test、vitest 11 測試。

## 2. E2E 回歸（Playwright，web 模式）

在 `app/` 加 `@playwright/test`（devDependency），用 Vite dev server 跑，不需要印表機。

必測情境：
1. **啟動**：頁面載入、預設標籤尺寸、元素數、無 console error。
2. **模板**：開 Templates → 分類篩選 → 搜尋 → 排序 → 載入 → 畫布與 footer 更新。
3. **元素**：新增文字/QR/條碼/DataMatrix、拖曳、縮放、改屬性、刪除、複製、z-order。
4. **Values**：改數值 → 畫布即時更新；`{key}` 未定義時保留原文。
5. **圖層**：改名、拖曳排序、隱藏/鎖定、鍵盤 Alt+↑/↓。
6. **專案檔**：Save project → 下載 JSON → Open project → 文件/圖層/選取/zoom 還原。
7. **Autosave**：編輯後重載 → 出現還原提示 → 取消後不再重複詢問。
8. **i18n**：EN ↔ 繁中切換、持久化、無溢出。
9. **1:1**：切換實際大小、校正值持久化。
10. **郵件合併**：匯入 CSV、欄位對應、列導航、匯出全部 PNG。
11. **列印面板**：瀏覽器模式顯示 desktop-only；Tauri 模式用 mock 印表機跑一次列印。

CI 只在有 GUI 的 runner 上跑 E2E（windows-latest 可），失敗上傳 screenshot/trace。

## 3. 整合測試（不需 GUI）

- `tests/e2e_pipeline.py`：模板 JSON → `label_render` → rows → frames → `MockPrinter` → 重建 rows 必須完全相同；另測灰階列。
- Rust：`PrinterSession` + `MockTransport` 全流程（已存在），補 `print_batch` 與 `read_table`。
- Tauri：以 mock transport 測 `print_label` / `print_batch`。

## 4. 實機清單（D11 Pro）

1. `niimbot_lab.py scan` 找到裝置
2. `status` 取得 protocol version / max send size
3. 印一張 12 mm 測試標籤（`--width 142`）
4. 連續 20 張批次
5. RFID 讀取紙張資訊
6. 失敗時抓 btsnoop 與我們的封包 diff

## 5. 版本控制

- **分支**：trunk-based，`main` 受保護；功能用短命分支 + PR。
- **Commit**：Conventional Commits（feat/fix/docs/test/chore/refactor）。
- **版本**：SemVer；每次里程碑打 tag（目前 `v0.1.0`），release notes 由 CHANGELOG 產生。
- **鎖定檔**：`app/package-lock.json` 已提交；`rust/Cargo.lock` 也應提交以確保可重現建置。
- **CI 必需檢查**：rust、python、app 三個 job 全綠才能合併。
- **大型/專有檔案**：XAPK、解包內容、渲染語料一律 gitignore（見 `.gitignore`）。
- **發佈**：`v0.1.0` 起以 GitHub Releases 附上 CLI 執行檔與 Tauri 安裝包（待簽章）。

## 6. 家務清單

- [x] `.gitattributes`、`.editorconfig`
- [x] `CHANGELOG.md`、`ROADMAP.md`
- [x] 更新 CI（Rust / Python / App）
- [ ] 提交 `rust/Cargo.lock`
- [ ] Playwright E2E
- [ ] LICENSE 檔（MIT OR Apache-2.0，與 workspace 宣告一致）
- [ ] 清理 `%TEMP%\opencode\nb` 舊工作區（已完整複製到專案目錄後）
