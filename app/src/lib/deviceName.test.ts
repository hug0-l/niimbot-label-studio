import { describe, expect, it } from 'vitest';
import {
  formatBleDevice,
  formatConnectedLabel,
  formatLastLinkLabel,
  formatSerialDevice,
  mergeBleDevices,
  modelLabelForHardwareCode,
  parseLastLink,
  parseRememberedBle,
  prettyModelName,
  reconnectDelayMs,
  serializeLastLink,
  serializeRememberedBle,
} from './deviceName';
import type { PrinterInfo, SerialDeviceInfo } from './tauri';

function serial(overrides: Partial<SerialDeviceInfo> = {}): SerialDeviceInfo {
  return {
    port: 'COM11',
    kind: 'bluetooth',
    description: null,
    vid: null,
    pid: null,
    manufacturer: null,
    product: null,
    niimbot_model: null,
    niimbot_serial: null,
    ...overrides,
  };
}

function info(overrides: Partial<PrinterInfo> = {}): PrinterInfo {
  return {
    address: 'COM11',
    name: null,
    protocol_version: 3,
    max_send_size: 2400,
    message: '',
    link: 'serial',
    model: null,
    serial_number: null,
    gray_supported: null,
    ...overrides,
  };
}

describe('friendly device names', () => {
  it('prefers the NIIMBOT handshake, then the OS description, then a fallback', () => {
    // 531 is the D11 Pro hardware code (PrinterInfo 0x08).
    expect(
      formatSerialDevice(serial({ niimbot_model: 531 })),
    ).toBe('NIIMBOT D11 Pro (COM11)');
    // Model codes absent from the catalog still identify a NIIMBOT printer.
    expect(
      formatSerialDevice(serial({ port: 'COM7', niimbot_model: 65000 })),
    ).toBe('NIIMBOT printer (COM7)');
    expect(
      formatSerialDevice(
        serial({ description: 'Standard Serial over Bluetooth link (COM11)' }),
      ),
    ).toBe('Standard Serial over Bluetooth link (COM11)');
    expect(
      formatSerialDevice(
        serial({ description: 'USB Serial Port', manufacturer: 'FTDI' }),
      ),
    ).toBe('USB Serial Port (COM11)');
    expect(formatSerialDevice(serial({ port: 'COM10' }))).toBe('unknown device (COM10)');
    expect(
      formatSerialDevice(serial({ port: 'COM10' }), { unknownSerial: '未知裝置' }),
    ).toBe('未知裝置 (COM10)');
    // An empty OS description still falls back.
    expect(formatSerialDevice(serial({ description: '   ' }))).toBe('unknown device (COM11)');
  });

  it('formats BLE names with the address and handles unnamed devices', () => {
    expect(
      formatBleDevice({ address: 'C0:AF:5C:01:04:69', name: 'NIIMBOT D11' }),
    ).toBe('NIIMBOT D11 (C0:AF:5C:01:04:69)');
    expect(formatBleDevice({ address: 'C0:AF:5C:01:04:69', name: null })).toBe(
      'Unnamed device (C0:AF:5C:01:04:69)',
    );
    expect(
      formatBleDevice(
        { address: 'C0:AF:5C:01:04:69', name: 'c0:af:5c:01:04:69' },
        '未命名裝置',
      ),
    ).toBe('未命名裝置 (C0:AF:5C:01:04:69)');
    expect(
      formatBleDevice({ address: 'AA:BB', name: '' }, 'Unnamed BT device'),
    ).toBe('Unnamed BT device (AA:BB)');
  });

  it('resolves the connected printer name with its technical id in brackets', () => {
    expect(
      formatConnectedLabel(
        info({ model: 531, serial_number: 'IB27010469' }),
        [serial()],
        [],
      ),
    ).toBe('NIIMBOT D11 Pro (COM11)');
    // Even without the port list, the model from connect fills the name.
    expect(formatConnectedLabel(info({ model: 531 }), [], [])).toBe(
      'NIIMBOT D11 Pro (COM11)',
    );
    expect(
      formatConnectedLabel(
        info({
          link: 'ble',
          address: 'C0:AF:5C:01:04:69',
          name: 'NIIMBOT D11 Pro',
        }),
        [],
        [],
      ),
    ).toBe('NIIMBOT D11 Pro (C0:AF:5C:01:04:69)');
    const ble = formatConnectedLabel(
      info({
        link: 'ble',
        address: 'C0:AF:5C:01:04:69',
        name: null,
        model: 531,
      }),
      [],
      [],
    );
    expect(ble).toBe('NIIMBOT D11 Pro (C0:AF:5C:01:04:69)');
    const unnamed = formatConnectedLabel(
      info({ link: 'ble', address: 'AA:BB:CC', name: null }),
      [],
      [],
      { unnamedBle: 'Unnamed device' },
    );
    expect(unnamed).toBe('Unnamed device (AA:BB:CC)');
  });

  it('maps catalog names and hardware codes', () => {
    expect(prettyModelName('D11_Pro')).toBe('D11 Pro');
    expect(modelLabelForHardwareCode(531)).toBe('D11 Pro');
    expect(modelLabelForHardwareCode(512)).toBeTruthy();
    expect(modelLabelForHardwareCode(65000)).toBeNull();
  });

  it('labels the remembered last link', () => {
    expect(
      formatLastLinkLabel({ link: 'serial', port: 'COM11' }, [serial()], []),
    ).toBe('unknown device (COM11)');
    expect(
      formatLastLinkLabel(
        { link: 'serial', port: 'COM3' },
        [serial({ port: 'COM3', niimbot_model: 531 })],
        [],
      ),
    ).toBe('NIIMBOT D11 Pro (COM3)');
    expect(
      formatLastLinkLabel(
        { link: 'ble', address: 'C0:AF:5C:01:04:69' },
        [],
        [{ address: 'C0:AF:5C:01:04:69', name: 'NIIMBOT D11 Pro', rssi: null }],
      ),
    ).toBe('NIIMBOT D11 Pro (C0:AF:5C:01:04:69)');
  });
});

describe('remembered links and devices', () => {
  it('round-trips the last link and rejects malformed values', () => {
    const serialLink = { link: 'serial' as const, port: 'COM11' };
    expect(parseLastLink(serializeLastLink(serialLink))).toEqual(serialLink);
    const bleLink = { link: 'ble' as const, address: 'C0:AF:5C:01:04:69' };
    expect(parseLastLink(serializeLastLink(bleLink))).toEqual(bleLink);
    expect(parseLastLink(null)).toBeNull();
    expect(parseLastLink('not json')).toBeNull();
    expect(parseLastLink('{"link":"serial","port":"  "}')).toBeNull();
    expect(parseLastLink('{"link":"wifi","port":"COM1"}')).toBeNull();
    expect(parseLastLink('[]')).toBeNull();
  });

  it('round-trips remembered BLE devices and drops bad entries', () => {
    const devices = [
      { address: 'C0:AF:5C:01:04:69', name: 'NIIMBOT D11', rssi: -50 },
      { address: 'AA:BB:CC', name: null, rssi: null },
    ];
    const parsed = parseRememberedBle(serializeRememberedBle(devices));
    expect(parsed).toEqual([
      { address: 'C0:AF:5C:01:04:69', name: 'NIIMBOT D11', rssi: null },
      { address: 'AA:BB:CC', name: null, rssi: null },
    ]);
    expect(
      parseRememberedBle(
        JSON.stringify([
          { address: 'AA', name: 'one' },
          { address: 'aa', name: 'duplicate' },
          { address: '', name: 'empty' },
          null,
        ]),
      ),
    ).toEqual([{ address: 'AA', name: 'one', rssi: null }]);
    expect(parseRememberedBle(null)).toEqual([]);
    expect(parseRememberedBle('{}')).toEqual([]);
  });

  it('merges fresh scans before remembered devices', () => {
    const remembered = [
      { address: 'AA', name: 'Old name', rssi: null },
      { address: 'BB', name: 'Offline', rssi: null },
    ];
    const fresh = [
      { address: 'aa', name: null, rssi: -60 },
      { address: 'CC', name: 'New', rssi: -70 },
    ];
    expect(mergeBleDevices(fresh, remembered)).toEqual([
      { address: 'aa', name: 'Old name', rssi: -60 },
      { address: 'CC', name: 'New', rssi: -70 },
      { address: 'BB', name: 'Offline', rssi: null },
    ]);
    expect(mergeBleDevices(fresh, remembered, 2)).toHaveLength(2);
  });
});

describe('reconnect backoff', () => {
  it('doubles the delay and caps it at 30 seconds', () => {
    expect([1, 2, 3, 4, 5, 6, 7].map((n) => reconnectDelayMs(n))).toEqual([
      1000, 2000, 4000, 8000, 16000, 30000, 30000,
    ]);
    expect(reconnectDelayMs(0)).toBe(1000);
    expect(reconnectDelayMs(Number.NaN)).toBe(1000);
  });
});
