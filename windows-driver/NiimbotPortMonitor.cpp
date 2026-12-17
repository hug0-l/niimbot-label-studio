// NIIMBOT D11 Pro port monitor.
//
// Loaded by the Windows Print Spooler.  The Unidrv minidriver emits a simple
// raster protocol on the NIIMBOT_NATIVE port:
//
//   NIIRASTER
//   NIIROW<decimal byte count>:<row bytes>   (repeated, with 0D separators)
//   NIIEND
//
// This monitor collects the spooled job, extracts the 1-bpp rows and sends
// them straight to the paired NIIMBOT SPP port (no helper process or bridge).

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <winspool.h>
#include <winsplp.h>
#include <algorithm>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <string>
#include <vector>

namespace {

using Bytes = std::vector<uint8_t>;

const wchar_t* kConfigKey = L"SOFTWARE\\NIIMBOT\\NativeDriver";
const wchar_t* kLogDir = L"C:\\ProgramData\\NIIMBOT";
const wchar_t* kLogPath = L"C:\\ProgramData\\NIIMBOT\\spooler.log";
const wchar_t* kDumpPath = L"C:\\ProgramData\\NIIMBOT\\last-job.bin";

// D11 Pro print head: 144 dots = 18 bytes per row, 40 mm feed = 472 rows.
const size_t kRowBytes = 18;
const unsigned kHeadWidthDots = 144;
const unsigned kExpectedRows = 472;

const uint8_t kOpcPrintStart = 0x01;
const uint8_t kOpcPrintStartResp = 0x02;
const uint8_t kOpcSetPageSize = 0x13;
const uint8_t kOpcSetPageSizeResp = 0x14;
const uint8_t kOpcSetDensity = 0x21;
const uint8_t kOpcSetDensityResp = 0x31;
const uint8_t kOpcSetLabelType = 0x23;
const uint8_t kOpcSetLabelTypeResp = 0x33;
const uint8_t kOpcPrintRow = 0x85;
const uint8_t kOpcPrintStatus = 0xA3;
const uint8_t kOpcPrintStatusResp = 0xB3;
const uint8_t kOpcStatusData = 0xA5;
const uint8_t kOpcStatusDataResp = 0xB5;
const uint8_t kOpcConnect = 0xC1;
const uint8_t kOpcConnectResp = 0xC2;
const uint8_t kOpcPrinterFree = 0xC3;
const uint8_t kOpcPrinterFreeResp = 0xC4;
const uint8_t kOpcHeartbeat = 0xDC;
const uint8_t kOpcPageEnd = 0xE3;
const uint8_t kOpcPageEndResp = 0xE4;
const uint8_t kOpcPrintEnd = 0xF3;
const uint8_t kOpcPrintEndResp = 0xF4;

std::mutex g_log_mutex;
std::mutex g_port_mutex;

void EnsureLogDir() {
    CreateDirectoryW(L"C:\\ProgramData", nullptr);
    CreateDirectoryW(kLogDir, nullptr);
}

void LogLine(const char* fmt, ...) {
    std::lock_guard<std::mutex> lock(g_log_mutex);
    EnsureLogDir();
    FILE* f = nullptr;
    if (_wfopen_s(&f, kLogPath, L"a") != 0 || !f) return;
    SYSTEMTIME st;
    GetLocalTime(&st);
    fprintf(f, "%04u-%02u-%02u %02u:%02u:%02u ", st.wYear, st.wMonth, st.wDay, st.wHour,
            st.wMinute, st.wSecond);
    va_list args;
    va_start(args, fmt);
    vfprintf(f, fmt, args);
    va_end(args);
    fputc('\n', f);
    fclose(f);
}

bool ReadRegDword(HKEY root, const wchar_t* subkey, const wchar_t* name, DWORD& value) {
    HKEY h = nullptr;
    if (RegOpenKeyExW(root, subkey, 0, KEY_READ, &h) != ERROR_SUCCESS) return false;
    DWORD type = 0, size = sizeof(value);
    LONG rc = RegQueryValueExW(h, name, nullptr, &type, reinterpret_cast<LPBYTE>(&value), &size);
    RegCloseKey(h);
    if (rc != ERROR_SUCCESS || type != REG_DWORD || size != sizeof(value)) return false;
    return true;
}

bool ReadRegString(HKEY root, const wchar_t* subkey, const wchar_t* name,
                   std::wstring& value) {
    HKEY h = nullptr;
    if (RegOpenKeyExW(root, subkey, 0, KEY_READ, &h) != ERROR_SUCCESS) return false;
    DWORD type = 0, size = 0;
    LONG rc = RegQueryValueExW(h, name, nullptr, &type, nullptr, &size);
    if (rc != ERROR_SUCCESS || (type != REG_SZ && type != REG_EXPAND_SZ) || size == 0) {
        RegCloseKey(h);
        return false;
    }
    std::vector<wchar_t> buf(size / sizeof(wchar_t) + 1, L'\0');
    rc = RegQueryValueExW(h, name, nullptr, &type, reinterpret_cast<LPBYTE>(buf.data()), &size);
    RegCloseKey(h);
    if (rc != ERROR_SUCCESS) return false;
    value.assign(buf.data());
    return true;
}

bool IsConfigFlag(const wchar_t* name) {
    DWORD value = 0;
    return ReadRegDword(HKEY_LOCAL_MACHINE, kConfigKey, name, value) && value != 0;
}

std::wstring QueryPortName(const std::wstring& instanceKey) {
    std::wstring sub = instanceKey + L"\\Device Parameters";
    std::wstring port;
    if (ReadRegString(HKEY_LOCAL_MACHINE, sub.c_str(), L"PortName", port)) return port;
    return L"";
}

bool StartsWithNoCase(const std::wstring& value, const wchar_t* prefix) {
    size_t n = wcslen(prefix);
    if (value.size() < n) return false;
    return _wcsnicmp(value.c_str(), prefix, n) == 0;
}

// Resolve the Bluetooth SPP COM port.  An explicit HKLM\SOFTWARE\NIIMBOT\
// NativeDriver\Port value wins; otherwise we scan the paired Bluetooth SPP
// instances for the D11 Pro classic address (00:AF:5C:69:04:01) and finally
// fall back to the first SPP COM port.
std::wstring ResolvePort() {
    std::wstring overridePort;
    if (ReadRegString(HKEY_LOCAL_MACHINE, kConfigKey, L"Port", overridePort) &&
        !overridePort.empty()) {
        return overridePort;
    }

    std::wstring fallback;
    HKEY bthenum = nullptr;
    if (RegOpenKeyExW(HKEY_LOCAL_MACHINE, L"SYSTEM\\CurrentControlSet\\Enum\\BTHENUM", 0,
                      KEY_READ, &bthenum) == ERROR_SUCCESS) {
        for (DWORD i = 0;; ++i) {
            wchar_t svc[512];
            DWORD svcLen = 512;
            LONG rc = RegEnumKeyExW(bthenum, i, svc, &svcLen, nullptr, nullptr, nullptr, nullptr);
            if (rc == ERROR_NO_MORE_ITEMS) break;
            if (rc != ERROR_SUCCESS) continue;
            std::wstring svcName(svc);
            if (!StartsWithNoCase(svcName, L"{00001101-0000-1000-8000-00805F9B34FB}")) continue;

            HKEY hs = nullptr;
            if (RegOpenKeyExW(bthenum, svcName.c_str(), 0, KEY_READ, &hs) != ERROR_SUCCESS) {
                continue;
            }
            for (DWORD j = 0;; ++j) {
                wchar_t inst[512];
                DWORD instLen = 512;
                LONG rc2 = RegEnumKeyExW(hs, j, inst, &instLen, nullptr, nullptr, nullptr, nullptr);
                if (rc2 == ERROR_NO_MORE_ITEMS) break;
                if (rc2 != ERROR_SUCCESS) continue;
                std::wstring full = svcName + L"\\" + inst;
                std::wstring port = QueryPortName(full);
                if (port.empty()) continue;
                if (fallback.empty()) fallback = port;
                if (wcsstr(inst, L"00AF5C690401") != nullptr) {
                    RegCloseKey(hs);
                    RegCloseKey(bthenum);
                    return port;
                }
            }
            RegCloseKey(hs);
        }
        RegCloseKey(bthenum);
    }
    if (!fallback.empty()) return fallback;
    return L"COM4";
}

Bytes BuildFrame(uint8_t cmd, const Bytes& data, bool connectPrefix = false) {
    Bytes body;
    body.reserve(data.size() + 2);
    body.push_back(cmd);
    body.push_back(static_cast<uint8_t>(data.size()));
    body.insert(body.end(), data.begin(), data.end());

    Bytes out;
    out.reserve(body.size() + 6);
    if (connectPrefix) out.push_back(0x03);
    out.push_back(0x55);
    out.push_back(0x55);
    out.insert(out.end(), body.begin(), body.end());
    uint8_t bcc = 0;
    for (uint8_t b : body) bcc ^= b;
    out.push_back(bcc);
    out.push_back(0xAA);
    out.push_back(0xAA);
    return out;
}

struct Page {
    std::vector<Bytes> rows;
};

size_t FindTag(const Bytes& data, const char* tag, size_t from) {
    const size_t n = strlen(tag);
    if (from >= data.size() || n > data.size()) return std::string::npos;
    for (size_t i = from; i + n <= data.size(); ++i) {
        bool match = true;
        for (size_t j = 0; j < n; ++j) {
            if (data[i + j] != static_cast<uint8_t>(tag[j])) {
                match = false;
                break;
            }
        }
        if (match) return i;
    }
    return std::string::npos;
}

// Extract raster pages from the Unidrv stream.  Row data is skipped using the
// explicit decimal length so arbitrary pixel bytes cannot confuse the parser.
bool ParsePages(const Bytes& data, std::vector<Page>& pages, std::string& error) {
    const size_t npos = std::string::npos;
    size_t pos = 0;
    while (true) {
        size_t start = FindTag(data, "NIIRASTER", pos);
        if (start == npos) break;
        pos = start + strlen("NIIRASTER");
        Page page;
        while (true) {
            size_t rowPos = FindTag(data, "NIIROW", pos);
            size_t endPos = FindTag(data, "NIIEND", pos);
            if (endPos == npos) {
                error = "missing NIIEND";
                return false;
            }
            if (rowPos == npos || endPos < rowPos) {
                pos = endPos + strlen("NIIEND");
                break;
            }
            size_t p = rowPos + strlen("NIIROW");
            if (p >= data.size() || data[p] < '0' || data[p] > '9') {
                pos = rowPos + 1;
                continue;
            }
            size_t rowLen = 0;
            while (p < data.size() && data[p] >= '0' && data[p] <= '9') {
                rowLen = rowLen * 10 + (data[p] - '0');
                ++p;
                if (rowLen > 100000) {
                    error = "row length overflow";
                    return false;
                }
            }
            if (p >= data.size() || data[p] != ':') {
                error = "malformed NIIROW marker";
                return false;
            }
            ++p;
            if (p + rowLen > data.size()) {
                error = "truncated raster row";
                return false;
            }
            page.rows.emplace_back(data.begin() + p, data.begin() + p + rowLen);
            pos = p + rowLen;
        }
        if (page.rows.empty()) {
            error = "page has no raster rows";
            return false;
        }
        pages.push_back(std::move(page));
    }
    if (pages.empty()) {
        error = "no NIIRASTER page found";
        return false;
    }
    return true;
}

void DumpSpool(const Bytes& data) {
    if (!IsConfigFlag(L"DumpSpool")) return;
    EnsureLogDir();
    FILE* f = nullptr;
    if (_wfopen_s(&f, kDumpPath, L"wb") == 0 && f) {
        if (!data.empty()) fwrite(data.data(), 1, data.size(), f);
        fclose(f);
    }
}

class SerialPort {
public:
    ~SerialPort() { Close(); }

    bool Open(const std::wstring& portName, std::string& error) {
        std::wstring path = L"\\\\.\\" + portName;
        h_ = CreateFileW(path.c_str(), GENERIC_READ | GENERIC_WRITE, 0, nullptr,
                         OPEN_EXISTING, 0, nullptr);
        if (h_ == INVALID_HANDLE_VALUE) {
            error = "CreateFile failed for " + Narrow(portName) + " (" +
                    std::to_string(GetLastError()) + ")";
            return false;
        }
        SetupComm(h_, 8192, 8192);
        DCB dcb{};
        dcb.DCBlength = sizeof(dcb);
        if (!GetCommState(h_, &dcb)) {
            error = "GetCommState failed";
            Close();
            return false;
        }
        dcb.BaudRate = CBR_115200;
        dcb.fBinary = TRUE;
        dcb.fParity = FALSE;
        dcb.fOutxCtsFlow = FALSE;
        dcb.fOutxDsrFlow = FALSE;
        dcb.fDtrControl = DTR_CONTROL_ENABLE;
        dcb.fDsrSensitivity = FALSE;
        dcb.fOutX = FALSE;
        dcb.fInX = FALSE;
        dcb.fRtsControl = RTS_CONTROL_ENABLE;
        dcb.fAbortOnError = FALSE;
        dcb.ByteSize = 8;
        dcb.Parity = NOPARITY;
        dcb.StopBits = ONESTOPBIT;
        if (!SetCommState(h_, &dcb)) {
            error = "SetCommState failed";
            Close();
            return false;
        }
        COMMTIMEOUTS timeouts{};
        timeouts.ReadIntervalTimeout = MAXDWORD;
        timeouts.ReadTotalTimeoutMultiplier = 0;
        timeouts.ReadTotalTimeoutConstant = 100;
        timeouts.WriteTotalTimeoutMultiplier = 0;
        timeouts.WriteTotalTimeoutConstant = 3000;
        if (!SetCommTimeouts(h_, &timeouts)) {
            error = "SetCommTimeouts failed";
            Close();
            return false;
        }
        PurgeComm(h_, PURGE_RXCLEAR | PURGE_TXCLEAR);
        return true;
    }

    void Close() {
        if (h_ != INVALID_HANDLE_VALUE) {
            CloseHandle(h_);
            h_ = INVALID_HANDLE_VALUE;
        }
    }

    bool WriteAll(const Bytes& bytes, std::string& error) {
        size_t offset = 0;
        while (offset < bytes.size()) {
            DWORD written = 0;
            DWORD chunk = static_cast<DWORD>(std::min<size_t>(bytes.size() - offset, 4096));
            if (!WriteFile(h_, bytes.data() + offset, chunk, &written, nullptr)) {
                error = "WriteFile failed (" + std::to_string(GetLastError()) + ")";
                return false;
            }
            if (written == 0) {
                error = "WriteFile wrote 0 bytes";
                return false;
            }
            offset += written;
        }
        return true;
    }

    bool ReadSome(Bytes& buffer, std::string& error) {
        uint8_t temp[4096];
        DWORD read = 0;
        if (!ReadFile(h_, temp, sizeof(temp), &read, nullptr)) {
            error = "ReadFile failed (" + std::to_string(GetLastError()) + ")";
            return false;
        }
        if (read > 0) buffer.insert(buffer.end(), temp, temp + read);
        return true;
    }

private:
    static std::string Narrow(const std::wstring& w) {
        std::string out;
        for (wchar_t c : w) out.push_back(c < 128 ? static_cast<char>(c) : '?');
        return out;
    }

    HANDLE h_ = INVALID_HANDLE_VALUE;
};

class PrinterLink {
public:
    bool Open(std::string& error) {
        std::wstring port = ResolvePort();
        Log("using port %s", Narrow(port).c_str());
        return serial_.Open(port, error);
    }

    void Close() { serial_.Close(); }

    bool Connect(std::string& error) {
        Bytes data;
        if (!Request(kOpcConnect, Bytes{0x01}, kOpcConnectResp, 2000, 3, data, error, true)) {
            return false;
        }
        if (data.empty() || (data[0] != 1 && data[0] != 2 && data[0] != 3)) {
            error = "connect rejected";
            return false;
        }
        if (!Request(kOpcStatusData, Bytes{0x01}, kOpcStatusDataResp, 2000, 3, data, error)) {
            return false;
        }
        return true;
    }

    bool SendPage(const Page& page, unsigned pageNumber, std::string& error) {
        if (page.rows.empty()) {
            error = "empty page";
            return false;
        }
        if (page.rows.size() > 65535) {
            error = "page too tall";
            return false;
        }

        Bytes response;
        if (!Request(kOpcSetLabelType, Bytes{0x01}, kOpcSetLabelTypeResp, 2000, 1, response,
                     error) ||
            !ExpectOk(response, kOpcSetLabelType, error)) {
            return false;
        }
        if (!Request(kOpcSetDensity, Bytes{0x03}, kOpcSetDensityResp, 2000, 1, response, error) ||
            !ExpectOk(response, kOpcSetDensity, error)) {
            return false;
        }

        // PrintStart (9-byte variant): pages:u16, four zero bytes, colour,
        // speed, zero.
        Bytes start = {0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00};
        if (!Request(kOpcPrintStart, start, kOpcPrintStartResp, 2000, 1, response, error) ||
            !ExpectOk(response, kOpcPrintStart, error)) {
            return false;
        }

        // One-way progress probe, mirroring the verified sequence.
        SendOneWay(BuildFrame(kOpcPrintStatus, Bytes{0x01}));

        const unsigned rows = static_cast<unsigned>(page.rows.size());
        const unsigned cols = kHeadWidthDots;
        Bytes sizePayload;
        AppendBe16(sizePayload, static_cast<uint16_t>(rows));
        AppendBe16(sizePayload, static_cast<uint16_t>(cols));
        AppendBe16(sizePayload, 1);  // copies
        AppendBe16(sizePayload, 0);  // cut height
        sizePayload.push_back(0);    // cut type
        sizePayload.push_back(0);
        sizePayload.push_back(0);  // send all
        AppendBe16(sizePayload, 0);  // part height

        if (!Request(kOpcSetPageSize, sizePayload, kOpcSetPageSizeResp, 2000, 1, response,
                     error) ||
            !ExpectOk(response, kOpcSetPageSize, error)) {
            return false;
        }

        // Rows: 0x85 payload = row:u16, counts[3], repeat:u8, 18 pixel bytes.
        Bytes batch;
        for (unsigned i = 0; i < rows; ++i) {
            Bytes pixels(kRowBytes, 0);
            const Bytes& src = page.rows[i];
            size_t copyLen = std::min<size_t>(src.size(), pixels.size());
            memcpy(pixels.data(), src.data(), copyLen);

            Bytes payload;
            payload.reserve(6 + kRowBytes);
            AppendBe16(payload, static_cast<uint16_t>(i));
            uint8_t counts[3] = {0, 0, 0};
            const size_t chunk = 6;  // 18 / 3
            for (size_t part = 0; part < 3; ++part) {
                unsigned ones = 0;
                for (size_t b = part * chunk; b < (part + 1) * chunk; ++b) {
                    ones += PopCount(pixels[b]);
                }
                counts[part] = static_cast<uint8_t>(std::min(ones, 255u));
            }
            payload.insert(payload.end(), counts, counts + 3);
            payload.push_back(0x01);  // repeat
            payload.insert(payload.end(), pixels.begin(), pixels.end());

            Bytes frame = BuildFrame(kOpcPrintRow, payload);
            if (!batch.empty() && batch.size() + frame.size() > 384) {
                if (!serial_.WriteAll(batch, error)) return false;
                batch.clear();
            }
            batch.insert(batch.end(), frame.begin(), frame.end());
        }
        if (!batch.empty() && !serial_.WriteAll(batch, error)) return false;

        // PageEnd waits up to 10 s; the printer starts printing before it
        // replies.
        if (!Request(kOpcPageEnd, Bytes{0x01}, kOpcPageEndResp, 10000, 1, response, error) ||
            !ExpectOk(response, kOpcPageEnd, error)) {
            return false;
        }

        // Poll PrintStatus until page >= 1 and both percentages reach 100 %.
        const int kPollIntervalMs = 200;
        const int kMaxPolls = 100;
        bool complete = false;
        for (int poll = 0; poll <= kMaxPolls; ++poll) {
            if (!Request(kOpcPrintStatus, Bytes{0x01}, kOpcPrintStatusResp, 2000, 1, response,
                         error)) {
                return false;
            }
            if (response.size() >= 4) {
                uint16_t donePages =
                    static_cast<uint16_t>((response[0] << 8) | response[1]);
                uint8_t printPercent = response[2];
                uint8_t feedPercent = response[3];
                if (donePages >= 1 && printPercent == 100 && feedPercent == 100) {
                    complete = true;
                    break;
                }
            }
            if (poll < kMaxPolls) Sleep(kPollIntervalMs);
        }
        if (!complete) {
            error = "print did not reach 100%";
            return false;
        }

        // PrintEnd, retried while the printer answers "still printing" (0x00).
        bool finished = false;
        for (int poll = 0; poll <= kMaxPolls; ++poll) {
            if (!Request(kOpcPrintEnd, Bytes{0x01}, kOpcPrintEndResp, 2000, 3, response, error)) {
                return false;
            }
            if (response.empty() || response[0] == 0x01) {
                finished = true;
                break;
            }
            if (poll < kMaxPolls) Sleep(kPollIntervalMs);
        }
        if (!finished) {
            error = "PrintEnd did not finish";
            return false;
        }

        // Best-effort heartbeat and PrinterFree.
        SendOneWay(BuildFrame(kOpcHeartbeat, Bytes{0x01}));
        Bytes ignored;
        std::string ignoredError;
        Request(kOpcPrinterFree, Bytes{0x01}, kOpcPrinterFreeResp, 1000, 1, ignored,
                ignoredError);
        Log("page %u sent (%u rows x %u dots)", pageNumber, rows, cols);
        return true;
    }

private:
    static std::string Narrow(const std::wstring& w) {
        std::string out;
        for (wchar_t c : w) out.push_back(c < 128 ? static_cast<char>(c) : '?');
        return out;
    }

    static void Log(const char* fmt, ...) {
        char buf[512];
        va_list args;
        va_start(args, fmt);
        vsnprintf(buf, sizeof(buf), fmt, args);
        va_end(args);
        LogLine("%s", buf);
    }

    static void AppendBe16(Bytes& out, uint16_t value) {
        out.push_back(static_cast<uint8_t>(value >> 8));
        out.push_back(static_cast<uint8_t>(value & 0xFF));
    }

    static unsigned PopCount(uint8_t b) {
        unsigned count = 0;
        while (b) {
            count += b & 1u;
            b >>= 1;
        }
        return count;
    }

    void SendOneWay(const Bytes& frame) {
        std::string ignored;
        serial_.WriteAll(frame, ignored);
    }

    bool ExpectOk(const Bytes& response, uint8_t cmd, std::string& error) {
        if (response.empty() || response[0] == 0x01) return true;
        char buf[96];
        snprintf(buf, sizeof(buf), "printer rejected 0x%02x with code 0x%02x", cmd,
                 response[0]);
        error = buf;
        return false;
    }

    // Parse one complete frame from rx_. Returns false if more bytes are
    // needed; sets fatal=true if the stream is malformed beyond recovery.
    bool TryParseFrame(uint8_t& cmd, Bytes& data) {
        size_t start = std::string::npos;
        for (size_t i = 0; i + 1 < rx_.size(); ++i) {
            if (rx_[i] == 0x55 && rx_[i + 1] == 0x55) {
                start = i;
                break;
            }
        }
        if (start == std::string::npos) {
            if (rx_.size() > 1) rx_.erase(rx_.begin(), rx_.end() - 1);
            return false;
        }
        if (start > 0) rx_.erase(rx_.begin(), rx_.begin() + start);
        if (rx_.size() < 5) return false;
        cmd = rx_[2];
        size_t n8 = rx_[3];
        if (rx_.size() >= n8 + 7 && rx_[n8 + 5] == 0xAA && rx_[n8 + 6] == 0xAA) {
            uint8_t bcc = 0;
            for (size_t i = 2; i < n8 + 4; ++i) bcc ^= rx_[i];
            if (bcc == rx_[n8 + 4]) {
                data.assign(rx_.begin() + 4, rx_.begin() + 4 + n8);
                rx_.erase(rx_.begin(), rx_.begin() + n8 + 7);
                return true;
            }
        }
        size_t n16 = (static_cast<size_t>(rx_[3]) << 8) | rx_[4];
        if (rx_.size() >= n16 + 8 && rx_[n16 + 6] == 0xAA && rx_[n16 + 7] == 0xAA) {
            uint8_t bcc = 0;
            for (size_t i = 2; i < n16 + 5; ++i) bcc ^= rx_[i];
            if (bcc == rx_[n16 + 5]) {
                data.assign(rx_.begin() + 5, rx_.begin() + 5 + n16);
                rx_.erase(rx_.begin(), rx_.begin() + n16 + 8);
                return true;
            }
        }
        // Header present but frame is not valid yet.  If the buffer already
        // holds a complete 8-bit frame with a bad checksum, drop the bogus
        // header byte and keep scanning.
        if (rx_.size() >= n8 + 7) rx_.erase(rx_.begin());
        return false;
    }

    bool WaitFrame(uint8_t expected, DWORD timeoutMs, Bytes& data, std::string& error) {
        ULONGLONG deadline = GetTickCount64() + timeoutMs;
        while (true) {
            uint8_t cmd = 0;
            Bytes frameData;
            while (TryParseFrame(cmd, frameData)) {
                if (cmd == expected) {
                    data = std::move(frameData);
                    return true;
                }
                // Unrelated frame (e.g. the 0xB3 reply to our one-way probe).
            }
            ULONGLONG now = GetTickCount64();
            if (now >= deadline) {
                error = "timeout waiting for response";
                return false;
            }
            if (!serial_.ReadSome(rx_, error)) return false;
        }
    }

    bool Request(uint8_t cmd, const Bytes& payload, uint8_t expected, DWORD timeoutMs,
                 int attempts, Bytes& response, std::string& error, bool connectPrefix = false) {
        Bytes frame = BuildFrame(cmd, payload, connectPrefix);
        for (int attempt = 0; attempt < attempts; ++attempt) {
            rx_.clear();
            if (!serial_.WriteAll(frame, error)) return false;
            if (WaitFrame(expected, timeoutMs, response, error)) return true;
        }
        return false;
    }

    SerialPort serial_;
    Bytes rx_;
};

struct PortState {
    Bytes data;
    DWORD job_id = 0;
};

BOOL WINAPI EnumPorts(HANDLE, LPWSTR, DWORD level, LPBYTE ports, DWORD cbBuf,
                      LPDWORD needed, LPDWORD returned) {
    if (!needed || !returned) {
        SetLastError(ERROR_INVALID_PARAMETER);
        return FALSE;
    }
    const wchar_t* port = L"NIIMBOT_NATIVE";
    const wchar_t* monitor = L"Niimbot Port";
    const wchar_t* desc = L"NIIMBOT label printer";
    DWORD portBytes = static_cast<DWORD>((wcslen(port) + 1) * sizeof(wchar_t));
    DWORD monitorBytes = static_cast<DWORD>((wcslen(monitor) + 1) * sizeof(wchar_t));
    DWORD descBytes = static_cast<DWORD>((wcslen(desc) + 1) * sizeof(wchar_t));
    if (level == 1) {
        DWORD total = static_cast<DWORD>(sizeof(PORT_INFO_1W)) + portBytes;
        *needed = total;
        *returned = 0;
        if (cbBuf < total || !ports) {
            SetLastError(ERROR_INSUFFICIENT_BUFFER);
            return FALSE;
        }
        auto* info = reinterpret_cast<PORT_INFO_1W*>(ports);
        LPBYTE end = ports + cbBuf;
        end -= portBytes;
        memcpy(end, port, portBytes);
        info->pName = reinterpret_cast<LPWSTR>(end);
        *returned = 1;
        return TRUE;
    }
    if (level == 2) {
        DWORD total = static_cast<DWORD>(sizeof(PORT_INFO_2W)) + portBytes + monitorBytes +
                      descBytes;
        *needed = total;
        *returned = 0;
        if (cbBuf < total || !ports) {
            SetLastError(ERROR_INSUFFICIENT_BUFFER);
            return FALSE;
        }
        auto* info = reinterpret_cast<PORT_INFO_2W*>(ports);
        LPBYTE end = ports + cbBuf;
        end -= portBytes;
        memcpy(end, port, portBytes);
        info->pPortName = reinterpret_cast<LPWSTR>(end);
        end -= monitorBytes;
        memcpy(end, monitor, monitorBytes);
        info->pMonitorName = reinterpret_cast<LPWSTR>(end);
        end -= descBytes;
        memcpy(end, desc, descBytes);
        info->pDescription = reinterpret_cast<LPWSTR>(end);
        info->fPortType = PORT_TYPE_WRITE | PORT_TYPE_READ;
        info->Reserved = 0;
        *returned = 1;
        return TRUE;
    }
    *needed = 0;
    *returned = 0;
    SetLastError(ERROR_INVALID_LEVEL);
    return FALSE;
}

BOOL WINAPI OpenPort(HANDLE, LPWSTR, PHANDLE pHandle) {
    *pHandle = reinterpret_cast<HANDLE>(new PortState());
    return TRUE;
}

BOOL WINAPI OpenPortEx(HANDLE, HANDLE, LPWSTR, LPWSTR, PHANDLE pHandle, LPMONITOR2) {
    *pHandle = reinterpret_cast<HANDLE>(new PortState());
    return TRUE;
}

BOOL WINAPI ClosePort(HANDLE hPort) {
    delete reinterpret_cast<PortState*>(hPort);
    return TRUE;
}

BOOL WINAPI StartDocPort(HANDLE hPort, LPWSTR, DWORD jobId, DWORD, LPBYTE) {
    auto* state = reinterpret_cast<PortState*>(hPort);
    if (!state) return FALSE;
    std::lock_guard<std::mutex> lock(g_port_mutex);
    state->data.clear();
    state->job_id = jobId;
    return TRUE;
}

BOOL WINAPI WritePort(HANDLE hPort, LPBYTE pBuffer, DWORD cbBuf, LPDWORD pcbWritten) {
    auto* state = reinterpret_cast<PortState*>(hPort);
    if (!state || (!pBuffer && cbBuf > 0)) {
        if (pcbWritten) *pcbWritten = 0;
        return FALSE;
    }
    try {
        std::lock_guard<std::mutex> lock(g_port_mutex);
        if (cbBuf > 0) state->data.insert(state->data.end(), pBuffer, pBuffer + cbBuf);
    } catch (...) {
        if (pcbWritten) *pcbWritten = 0;
        return FALSE;
    }
    if (pcbWritten) *pcbWritten = cbBuf;
    return TRUE;
}

BOOL WINAPI ReadPort(HANDLE, LPBYTE, DWORD, LPDWORD pcbRead) {
    if (pcbRead) *pcbRead = 0;
    return FALSE;
}

BOOL WINAPI EndDocPort(HANDLE hPort) {
    auto* state = reinterpret_cast<PortState*>(hPort);
    if (!state) {
        SetLastError(ERROR_INVALID_HANDLE);
        return FALSE;
    }
    Bytes data;
    DWORD jobId = 0;
    {
        std::lock_guard<std::mutex> lock(g_port_mutex);
        data.swap(state->data);
        jobId = state->job_id;
    }
    if (data.empty()) {
        LogLine("job %lu has no spool data", jobId);
        return TRUE;
    }
    DumpSpool(data);

    std::vector<Page> pages;
    std::string error;
    if (!ParsePages(data, pages, error)) {
        LogLine("job %lu parse error: %s", jobId, error.c_str());
        SetLastError(ERROR_INVALID_DATA);
        return FALSE;
    }
    size_t totalRows = 0;
    for (const Page& page : pages) totalRows += page.rows.size();
    const bool dryRun = IsConfigFlag(L"DryRun");
    LogLine("job %lu parsed %zu page(s), %zu rows%s", jobId, pages.size(), totalRows,
            dryRun ? " (dry run)" : "");
    if (dryRun) return TRUE;

    PrinterLink link;
    if (!link.Open(error)) {
        LogLine("job %lu open serial failed: %s", jobId, error.c_str());
        SetLastError(ERROR_OPEN_FAILED);
        return FALSE;
    }
    if (!link.Connect(error)) {
        LogLine("job %lu handshake failed: %s", jobId, error.c_str());
        link.Close();
        SetLastError(ERROR_GEN_FAILURE);
        return FALSE;
    }
    unsigned pageNumber = 1;
    for (const Page& page : pages) {
        if (!link.SendPage(page, pageNumber, error)) {
            LogLine("job %lu page %u failed: %s", jobId, pageNumber, error.c_str());
            link.Close();
            SetLastError(ERROR_GEN_FAILURE);
            return FALSE;
        }
        ++pageNumber;
    }
    link.Close();
    LogLine("job %lu completed", jobId);
    return TRUE;
}

BOOL WINAPI GetPrinterDataFromPort(HANDLE, DWORD, LPWSTR, LPWSTR, DWORD, LPWSTR, DWORD, LPDWORD) {
    return FALSE;
}

BOOL WINAPI AddPort(HANDLE, LPWSTR, HWND, LPWSTR) {
    SetLastError(ERROR_NOT_SUPPORTED);
    return FALSE;
}

BOOL WINAPI AddPortEx(HANDLE, LPWSTR, DWORD, LPBYTE, LPWSTR) {
    SetLastError(ERROR_NOT_SUPPORTED);
    return FALSE;
}

BOOL WINAPI ConfigurePort(HANDLE, LPWSTR, HWND, LPWSTR) {
    SetLastError(ERROR_NOT_SUPPORTED);
    return FALSE;
}

BOOL WINAPI DeletePort(HANDLE, LPWSTR, HWND, LPWSTR) {
    SetLastError(ERROR_NOT_SUPPORTED);
    return FALSE;
}

BOOL WINAPI SetPortTimeOuts(HANDLE, LPCOMMTIMEOUTS, DWORD) { return TRUE; }

BOOL WINAPI XcvOpenPort(HANDLE, LPCWSTR, ACCESS_MASK, PHANDLE phXcv) {
    *phXcv = reinterpret_cast<HANDLE>(1);
    return TRUE;
}

DWORD WINAPI XcvDataPort(HANDLE, LPCWSTR, PBYTE, DWORD, PBYTE, DWORD, PDWORD needed) {
    if (needed) *needed = 0;
    return ERROR_NOT_SUPPORTED;
}

BOOL WINAPI XcvClosePort(HANDLE) { return TRUE; }

VOID WINAPI Shutdown(HANDLE) {}

DWORD WINAPI SendRecvBidiDataFromPort(HANDLE, DWORD, LPCWSTR, PBIDI_REQUEST_CONTAINER,
                                      PBIDI_RESPONSE_CONTAINER*) {
    return ERROR_NOT_SUPPORTED;
}

DWORD WINAPI NotifyUsedPorts(HANDLE, DWORD, PCWSTR*) { return ERROR_SUCCESS; }
DWORD WINAPI NotifyUnusedPorts(HANDLE, DWORD, PCWSTR*) { return ERROR_SUCCESS; }
DWORD WINAPI PowerEvent(HANDLE, DWORD, POWERBROADCAST_SETTING*) { return ERROR_SUCCESS; }

static MONITOR2 g_monitor2 = {
    sizeof(MONITOR2),
    EnumPorts,
    OpenPort,
    OpenPortEx,
    StartDocPort,
    WritePort,
    ReadPort,
    EndDocPort,
    ClosePort,
    AddPort,
    AddPortEx,
    ConfigurePort,
    DeletePort,
    GetPrinterDataFromPort,
    SetPortTimeOuts,
    XcvOpenPort,
    XcvDataPort,
    XcvClosePort,
    Shutdown,
    SendRecvBidiDataFromPort,
    NotifyUsedPorts,
    NotifyUnusedPorts,
    PowerEvent,
};

}  // namespace

LPMONITOR2 WINAPI InitializePrintMonitor2(PMONITORINIT, PHANDLE phMonitor) {
    if (phMonitor) *phMonitor = reinterpret_cast<HANDLE>(1);
    return &g_monitor2;
}

BOOL WINAPI DllMain(HINSTANCE, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        // Keep the log directory available for the first job.
        EnsureLogDir();
    }
    return TRUE;
}
