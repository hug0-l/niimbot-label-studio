# 動態分析計畫（等 D11 Pro / Android 手機）

目標：補齊靜態分析拿不到的部分 - 真實 BLE 流量、DexVMP 執行時行為、RFID 內容、列印時序。

## 需要的器材

- NIIMBOT D11 Pro + 一捲標籤
- 一支可安裝官方 App 的 Android 手機（已配對印表機）
- USB 線（手機）
- 可選：root 或可跑 `frida-server` 的裝置（非 root 可用 gadget 但較麻煩）

## A. BLE 流量擷取（不需要 root，最優先）

1. 手機「開發人員選項」→ 開啟 **Bluetooth HCI snoop log**
2. 用官方 App 列印一張我們已知內容的標籤
3. `adb pull /sdcard/btsnoop_hci.log`（或 `/data/misc/bluetooth/logs/`）
4. Wireshark 開啟，過濾 ATT；找出 write/notify 的 characteristic
5. 與我們的 `niimbot_lab.py --dry-run` 封包逐位元組比對

預期收穫：確認 GATT UUID、MTU、PrintStart/PageSize 變體、列印時序。
注意：只能擷取自己的裝置與帳號流量。

## B. Frida 觀察（需要可執行 frida-server 的裝置）

已從字串池知道 SDK 的類別/方法名稱，可直接 hook：

```js
// 封包寫入/通知
Java.perform(() => {
  const Gatt = Java.use('android.bluetooth.BluetoothGatt');
  Gatt.writeCharacteristic.overload('android.bluetooth.BluetoothGattCharacteristic')
    .implementation = function (c) {
      console.log('[BLE write]', c.getUuid().toString(),
                  bytesToHex(c.getValue()));
      return this.writeCharacteristic(c);
    };
});

// 加解密觀察（不修改結果，只記錄）
const Cipher = Java.use('javax.crypto.Cipher');
Cipher.doFinal.overload('[B').implementation = function (input) {
  const out = this.doFinal(input);
  console.log('[cipher]', this.getAlgorithm(), bytesToHex(input), '->', bytesToHex(out));
  return out;
};
```

也可 hook `NiimbotFrame` 的 `parseHead`/`getChecksum`/`DataCheck`（名稱已知）。

## C. DexVMP 執行時

- 這是 App 的保護機制。只在**你自己的裝置與帳號**、且僅為互通性研究的前提下進行。
- 方法：hook `DexHelper` 載入點與 `ClassLoader.loadClass`，觀察解密後的 class 載入；不修改、不散布。
- 風險：可能違反 App 使用條款；需你自行確認授權範圍。
- 我們目前的報告都沒有做過這一步。

## D. RFID

- 用印表機的 `0x1a` 讀取（已有實作）。
- 若要看加密區內容，需要手機 NFC + 4-byte key（未公開），不在計畫內。

## E. 韌體

- 修正版本比對時只做**解析**（`cargo run -p niimbot-protocol --example fw_check -- file.bin`）。
- 刷機是另一個高風險決策，需要你明確同意，且只使用同型號、同大版本的檔案。

## 驗收標準

- 官方 App 的一張標籤流量，能被我們的 codec 完整解析
- 我們的列印工作與官方流量在 PrintStart/PageSize/row 封包上逐欄位一致
- RFID 讀取結果與實際紙捲資訊相符
