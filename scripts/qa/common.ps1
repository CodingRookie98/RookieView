#requires -Version 5.1
<#
.SYNOPSIS
    Shared helper functions and Win32 P/Invoke interop for RookieView QA acceptance scripts.
#>

function Resolve-RepoPath {
    param([string]$Path, [string]$BaseDir)
    if ([string]::IsNullOrWhiteSpace($Path)) { throw 'Path must not be empty.' }
    if ([System.IO.Path]::IsPathRooted($Path)) { return [System.IO.Path]::GetFullPath($Path) }
    return [System.IO.Path]::GetFullPath((Join-Path $BaseDir $Path))
}

function Read-SharedText {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return '' }
    $fs = $null
    $sr = $null
    try {
        $fs = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        $sr = [System.IO.StreamReader]::new($fs, [System.Text.Encoding]::UTF8, $true)
        return $sr.ReadToEnd()
    } catch {
        return ''
    } finally {
        if ($null -ne $sr) { try { $sr.Dispose() } catch { } }
        if ($null -ne $fs) { try { $fs.Dispose() } catch { } }
    }
}

function ConvertTo-NonEmptyLines {
    param([string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return @() }
    $lines = @()
    foreach ($line in ($Text -split "\r?\n")) {
        if ($line -ne '') { $lines += $line }
    }
    return $lines
}

function Add-TrackedProcessId {
    param([int]$ProcessId)
    if (-not $script:TrackedProcessIds.Contains($ProcessId)) {
        [void]$script:TrackedProcessIds.Add($ProcessId)
    }
}

function Test-ProcessAlive {
    param([System.Diagnostics.Process]$Process)
    if ($null -eq $Process) { return $false }
    try { $Process.Refresh() } catch { return $false }
    try { return (-not $Process.HasExited) } catch { return $false }
}

function Get-ProcessExitCodeSafe {
    param([System.Diagnostics.Process]$Process)
    if ($null -eq $Process) { return $null }
    try { $Process.Refresh() } catch { }
    try {
        if ($Process.HasExited) { return $Process.ExitCode }
    } catch { }
    return $null
}

function Stop-HarnessProcess {
    param([System.Diagnostics.Process]$Process)
    if ($null -eq $Process) { return $true }
    try { $Process.Refresh() } catch { }
    $alive = $true
    try { $alive = -not $Process.HasExited } catch { $alive = $false }
    if ($alive) {
        try { [void]$Process.Kill() } catch { }
        try { [void]$Process.WaitForExit(5000) } catch { }
        try { $Process.Refresh(); $alive = -not $Process.HasExited } catch { $alive = $false }
    }
    if ($alive) {
        $pidValue = 0
        try { $pidValue = $Process.Id } catch { $pidValue = 0 }
        if ($pidValue -gt 0) {
            try { Stop-Process -Id $pidValue -Force -ErrorAction SilentlyContinue } catch { }
            try { [void]$Process.WaitForExit(2000) } catch { }
            try { $Process.Refresh(); $alive = -not $Process.HasExited } catch { $alive = $false }
        }
    }
    return (-not $alive)
}

function Get-RookieviewProcesses {
    $procs = @()
    try { $procs = @(Get-Process -Name 'rookieview' -ErrorAction SilentlyContinue) } catch { $procs = @() }
    return $procs
}

function Get-MainWindowHandleSafe {
    param([System.Diagnostics.Process]$Process)
    if ($null -eq $Process) { return [IntPtr]::Zero }
    $primary = [IntPtr]::Zero
    try { $Process.Refresh(); $primary = $Process.MainWindowHandle } catch { $primary = [IntPtr]::Zero }
    try {
        if ($null -eq ('RvQa.NativeMethods' -as [type])) { Initialize-QaNativeMethods }
        if ($null -ne ('RvQa.NativeMethods' -as [type])) {
            $preferred = [RvQa.NativeMethods]::FindPreferredWindow([uint32]$Process.Id)
            if ($preferred -ne [IntPtr]::Zero) { return $preferred }
            if ($primary -ne [IntPtr]::Zero -and [RvQa.NativeMethods]::GetWindowClass($primary) -eq 'ConsoleWindowClass') {
                return [IntPtr]::Zero
            }
        }
    } catch { }
    return $primary
}

function Get-QaHostInfo {
    $hostInfo = [ordered]@{
        machineName       = [System.Environment]::MachineName
        osVersion         = [System.Environment]::OSVersion.VersionString
        psVersion         = $PSVersionTable.PSVersion.ToString()
        logicalProcessors = [System.Environment]::ProcessorCount
        is64BitProcess    = [System.Environment]::Is64BitProcess
    }
    try {
        $osInfo = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
        $hostInfo['osCaption'] = [string]$osInfo.Caption
        $hostInfo['totalVisibleMemoryBytes'] = ([int64]$osInfo.TotalVisibleMemorySize) * [int64]1024
    } catch { }
    return $hostInfo
}

function Initialize-QaNativeMethods {
    if ($null -ne ('RvQa.NativeMethods' -as [type])) { return }
    $nativeSource = @'
using System;
using System.Text;
using System.Runtime.InteropServices;

namespace RvQa
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT
    {
        public int X;
        public int Y;
    }

    public static class NativeMethods
    {
        public const uint MOUSEEVENTF_LEFTDOWN = 0x0002;
        public const uint MOUSEEVENTF_LEFTUP = 0x0004;
        public const uint MOUSEEVENTF_WHEEL = 0x0800;
        public const uint KEYEVENTF_EXTENDEDKEY = 0x0001;
        public const uint KEYEVENTF_KEYUP = 0x0002;

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern int GetWindowTextLength(IntPtr hWnd);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);

        public static string GetWindowTitle(IntPtr hWnd)
        {
            if (hWnd == IntPtr.Zero) return string.Empty;
            int len = GetWindowTextLength(hWnd);
            int cap = len > 0 ? len + 2 : 512;
            StringBuilder sb = new StringBuilder(cap);
            int n = GetWindowText(hWnd, sb, sb.Capacity);
            if (n <= 0 && len > 0)
            {
                sb = new StringBuilder(len + 64);
                GetWindowText(hWnd, sb, sb.Capacity);
            }
            return sb.ToString();
        }

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool ClientToScreen(IntPtr hWnd, ref POINT lpPoint);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool SetCursorPos(int X, int Y);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern void mouse_event(uint dwFlags, uint dx, uint dy, int dwData, UIntPtr dwExtraInfo);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);

        public static void PressKey(byte vk, byte scan, bool extended)
        {
            uint flags = extended ? KEYEVENTF_EXTENDEDKEY : 0u;
            keybd_event(vk, scan, flags, UIntPtr.Zero);
            System.Threading.Thread.Sleep(35);
            keybd_event(vk, scan, flags | KEYEVENTF_KEYUP, UIntPtr.Zero);
        }

        [DllImport("user32.dll")]
        public static extern IntPtr GetForegroundWindow();

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool SetForegroundWindow(IntPtr hWnd);

        [DllImport("user32.dll")]
        private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);

        [DllImport("user32.dll")]
        private static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);

        [DllImport("user32.dll")]
        private static extern bool BringWindowToTop(IntPtr hWnd);

        [DllImport("kernel32.dll")]
        private static extern uint GetCurrentThreadId();

        public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

        [DllImport("user32.dll")]
        private static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

        [DllImport("user32.dll")]
        private static extern bool IsWindowVisible(IntPtr hWnd);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);

        public static string GetWindowClass(IntPtr hWnd)
        {
            if (hWnd == IntPtr.Zero) return string.Empty;
            StringBuilder sb = new StringBuilder(256);
            GetClassName(hWnd, sb, sb.Capacity);
            return sb.ToString();
        }

        // A release build uses the CUI subsystem, so the first main window handle of the
        // process can be its console host. Prefer the visible non-console RookieView window.
        public static IntPtr FindPreferredWindow(uint targetProcessId)
        {
            IntPtr best = IntPtr.Zero;
            int bestScore = int.MinValue;
            EnumWindows(delegate(IntPtr hWnd, IntPtr lParam)
            {
                uint pid;
                GetWindowThreadProcessId(hWnd, out pid);
                if (pid != targetProcessId) return true;
                if (!IsWindowVisible(hWnd)) return true;
                if (GetWindowClass(hWnd) == "ConsoleWindowClass") return true;
                string title = GetWindowTitle(hWnd);
                if (String.IsNullOrEmpty(title)) return true;
                int score = 1;
                if (title.IndexOf("RookieView", StringComparison.OrdinalIgnoreCase) >= 0) score += 10;
                if (title.IndexOf(".exe", StringComparison.OrdinalIgnoreCase) >= 0) score -= 5;
                if (score > bestScore) { bestScore = score; best = hWnd; }
                return true;
            }, IntPtr.Zero);
            return best;
        }

        public static bool ForceForeground(IntPtr hWnd)
        {
            if (GetForegroundWindow() == hWnd) return true;
            SetForegroundWindow(hWnd);
            if (GetForegroundWindow() == hWnd) return true;
            IntPtr fg = GetForegroundWindow();
            uint pid;
            uint currentThread = GetCurrentThreadId();
            uint targetThread = GetWindowThreadProcessId(hWnd, out pid);
            uint fgThread = fg == IntPtr.Zero ? 0 : GetWindowThreadProcessId(fg, out pid);
            bool attachFg = fgThread != 0 && fgThread != currentThread && AttachThreadInput(currentThread, fgThread, true);
            bool attachTarget = targetThread != 0 && targetThread != currentThread && AttachThreadInput(currentThread, targetThread, true);
            try
            {
                BringWindowToTop(hWnd);
                SetForegroundWindow(hWnd);
                System.Threading.Thread.Sleep(40);
                return GetForegroundWindow() == hWnd;
            }
            finally
            {
                if (attachTarget) AttachThreadInput(currentThread, targetThread, false);
                if (attachFg) AttachThreadInput(currentThread, fgThread, false);
            }
        }
    }
}
'@
    Add-Type -TypeDefinition $nativeSource -Language CSharp | Out-Null
}
