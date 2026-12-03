param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Label,
    [int]$Runs = 5,
    [string]$Out = 'C:\Users\justi\FirnCompare\results',
    [string]$ShotDir = ''
)
$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class Probe
{
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, int data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);

    static Bitmap Grab(IntPtr h)
    {
        RECT r;
        if (!GetWindowRect(h, out r)) return null;
        int w = r.R - r.L, ht = r.B - r.T;
        if (w < 100 || ht < 100) return null;
        var bmp = new Bitmap(w, ht, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(r.L, r.T, 0, 0, new Size(w, ht));
        return bmp;
    }

    public static int Green(IntPtr h)
    {
        using (var bmp = Grab(h))
        {
            if (bmp == null) return 0;
            int w = bmp.Width, ht = bmp.Height;
            var d = bmp.LockBits(new Rectangle(0, 0, w, ht), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            byte[] buf = new byte[d.Stride * ht];
            Marshal.Copy(d.Scan0, buf, 0, buf.Length);
            bmp.UnlockBits(d);
            int n = 0;
            for (int y = 0; y < ht; y += 3)
                for (int x = 0; x < w; x += 3)
                {
                    int i = y * d.Stride + x * 4;
                    if (buf[i + 1] > 170 && buf[i + 2] < 110 && buf[i] < 150 && buf[i + 1] - buf[i + 2] > 90) n++;
                }
            return n;
        }
    }

    public static void Save(IntPtr h, string path)
    {
        using (var bmp = Grab(h)) { if (bmp != null) bmp.Save(path, ImageFormat.Png); }
    }

    public static int[] ClientOrigin(IntPtr h)
    {
        POINT p = new POINT();
        ClientToScreen(h, ref p);
        return new int[] { p.X, p.Y };
    }

    public static void Click(int x, int y)
    {
        SetCursorPos(x, y);
        mouse_event(0x2, 0, 0, 0, UIntPtr.Zero);
        mouse_event(0x4, 0, 0, 0, UIntPtr.Zero);
    }

    public static void Wheel(int x, int y, int delta)
    {
        SetCursorPos(x, y);
        mouse_event(0x800, 0, 0, delta, UIntPtr.Zero);
    }
}
'@
[Probe]::SetProcessDPIAware() | Out-Null
$exeDir = Split-Path $Exe
New-Item -ItemType Directory -Force $Out | Out-Null
if ($ShotDir -ne '') { New-Item -ItemType Directory -Force $ShotDir | Out-Null }
$screens = @{ 1 = 'mods'; 2 = 'sync'; 3 = 'friends'; 4 = 'creator'; 5 = 'settings'; 0 = 'home' }

function Get-Tree([int]$rootPid) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
    $ids = New-Object System.Collections.Generic.List[int]
    $ids.Add($rootPid)
    for ($i = 0; $i -lt $ids.Count; $i++) {
        foreach ($c in $all) {
            if ($c.ParentProcessId -eq $ids[$i] -and -not $ids.Contains([int]$c.ProcessId)) { $ids.Add([int]$c.ProcessId) }
        }
    }
    return $ids
}

function Get-Usage($ids) {
    $ws = 0; $priv = 0; $cpu = 0.0; $n = 0
    foreach ($id in $ids) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($p) { $ws += $p.WorkingSet64; $priv += $p.PrivateMemorySize64; $cpu += $p.TotalProcessorTime.TotalSeconds; $n++ }
    }
    [pscustomobject]@{ WsMb = [math]::Round($ws / 1MB, 1); PrivMb = [math]::Round($priv / 1MB, 1); Cpu = $cpu; Procs = $n }
}

function Visit-Screens($h, $o, $s) {
    foreach ($i in 1, 2, 3, 4, 5, 0) {
        [Probe]::Click([int]($o[0] + 100 * $s), [int]($o[1] + (83 + 46 * $i) * $s))
        Start-Sleep -Milliseconds 700
        if ($ShotDir -ne '') { [Probe]::Save($h, "$ShotDir\$Label-$($screens[$i]).png") }
        if ($i -eq 1) {
            [Probe]::Click([int]($o[0] + 942 * $s), [int]($o[1] + 198 * $s))
            Start-Sleep -Milliseconds 900
            if ($ShotDir -ne '') { [Probe]::Save($h, "$ShotDir\$Label-mods-results.png") }
        }
    }
}

$rows = @()
for ($run = 1; $run -le $Runs; $run++) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process $Exe -WorkingDirectory $exeDir -PassThru
    $tWin = -1; $tContent = -1
    while ($sw.ElapsedMilliseconds -lt 30000) {
        $p.Refresh()
        $h = $p.MainWindowHandle
        if ($tWin -lt 0 -and $h -ne [IntPtr]::Zero -and [Probe]::IsWindowVisible($h)) { $tWin = $sw.ElapsedMilliseconds }
        if ($tWin -ge 0 -and [Probe]::Green($h) -gt 150) { $tContent = $sw.ElapsedMilliseconds; break }
        Start-Sleep -Milliseconds 10
    }
    Start-Sleep -Seconds 5
    $u0 = Get-Usage (Get-Tree $p.Id)
    $idleStart = $sw.Elapsed.TotalSeconds
    Start-Sleep -Seconds 10
    $u1 = Get-Usage (Get-Tree $p.Id)
    $idleSpan = $sw.Elapsed.TotalSeconds - $idleStart
    $cpuPct = [math]::Round(($u1.Cpu - $u0.Cpu) / $idleSpan * 100, 2)
    $h = $p.MainWindowHandle
    [Probe]::SetForegroundWindow($h) | Out-Null
    $o = [Probe]::ClientOrigin($h)
    $s = [Probe]::GetDpiForWindow($h) / 96.0
    Visit-Screens $h $o $s
    Start-Sleep -Seconds 2
    $u2 = Get-Usage (Get-Tree $p.Id)
    $rows += [pscustomobject]@{ Label = $Label; Run = $run; WinMs = $tWin; ContentMs = $tContent; WsIdleMb = $u1.WsMb; PrivIdleMb = $u1.PrivMb; Procs = $u1.Procs; CpuIdlePct = $cpuPct; WsNavMb = $u2.WsMb; PrivNavMb = $u2.PrivMb; ProcsNav = $u2.Procs; Dpi = $s }
    taskkill /PID $p.Id /T /F | Out-Null
    Start-Sleep -Seconds 2
}
$rows | Export-Csv -NoTypeInformation "$Out\$Label.csv"
"DONE $Label"
