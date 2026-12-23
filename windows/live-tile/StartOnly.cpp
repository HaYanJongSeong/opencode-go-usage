#define UNICODE
#include <windows.h>
#include <string>
#include <cstdio>
static HANDLE running = nullptr;

static void Log(const wchar_t* msg) {
    wchar_t base[MAX_PATH]{};
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", base, MAX_PATH);
    if (!n || n >= MAX_PATH) return;
    std::wstring path(base);
    path += L"\\Packages\\OpenCode.QuotaTile_b4bwgjge8dcjj\\LocalState\\start-only.log";
    FILE* f = nullptr;
    if (_wfopen_s(&f, path.c_str(), L"a, ccs=UTF-8") == 0 && f) {
        SYSTEMTIME st{}; GetLocalTime(&st);
        fwprintf(f, L"%04u-%02u-%02u %02u:%02u:%02u %s\n", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, msg);
        fclose(f);
    }
}

static void Launch() {
    if (running) {
        if (WaitForSingleObject(running, 0) != WAIT_OBJECT_0) return;
        CloseHandle(running);
        running = nullptr;
    }
    wchar_t path[MAX_PATH]{};
    DWORD size = GetModuleFileNameW(nullptr, path, MAX_PATH);
    if (!size || size >= MAX_PATH) { Log(L"module path failed"); return; }
    std::wstring file(path, size);
    file.resize(file.find_last_of(L'\\') + 1);
    file += L"TilePublisher.exe";
    std::wstring command = L"\"" + file + L"\" --refresh " + std::to_wstring(GetTickCount64());
    STARTUPINFOW si{}; si.cb = sizeof(si);
    PROCESS_INFORMATION pi{};
    if (CreateProcessW(file.c_str(), command.data(), nullptr, nullptr, FALSE, CREATE_NO_WINDOW, nullptr, nullptr, &si, &pi)) {
        CloseHandle(pi.hThread);
        running = pi.hProcess;
        Log(L"launched");
    } else {
        Log(L"create failed");
    }
}

int WINAPI wWinMain(HINSTANCE, HINSTANCE, PWSTR, int) {
    wchar_t base[MAX_PATH]{};
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", base, MAX_PATH);
    if (n && n < MAX_PATH) {
        std::wstring path(base);
        path += L"\\Packages\\OpenCode.QuotaTile_b4bwgjge8dcjj\\LocalState\\start-only.log";
        DeleteFileW(path.c_str());
    }
    HANDLE single = CreateMutexW(nullptr, FALSE, L"Local\\OpenCode.QuotaTile.StartOnly");
    if (!single || GetLastError() == ERROR_ALREADY_EXISTS) return 0;
    Log(L"armed");
    bool wasDown = false;
    for (;;) {
        bool down = ((GetAsyncKeyState(VK_LWIN) & 0x8000) != 0) || ((GetAsyncKeyState(VK_RWIN) & 0x8000) != 0);
        if (down && !wasDown) { Log(L"win down"); Launch(); }
        wasDown = down;
        Sleep(25);
    }
}
