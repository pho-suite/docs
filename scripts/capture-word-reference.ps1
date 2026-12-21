# PHO Docs fixed-reference capture helper (run on the reference Windows 11 + Microsoft Word box).
# Protocol: docs/DESIGN-POLISH.en.md §7 (Word 365 Win11 English, 1920x1080, 100% scale, Light then Dark,
# Print Layout, expanded ribbon, A4 default margins). Capture only after recording Word/OS build, scale,
# theme and locale; never copy Microsoft assets into the product.
param(
    [Parameter(Mandatory = $true)][string]$OutDir,
    [Parameter(Mandatory = $true)][string]$Name
)
$ErrorActionPreference = 'Stop'
if ($Name -notmatch '^[a-z0-9][a-z0-9-]{1,60}$') { throw 'Name must be a safe screen slug (a-z, 0-9, -).' }
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class PhoWordRef {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT point);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
"@
$procs = Get-Process WINWORD -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 }
if (-not $procs) { throw 'No Microsoft Word window (WINWORD) found. Open Word and drive it to the target state first.' }
$proc = $procs | Select-Object -First 1
$handle = $proc.MainWindowHandle
if (-not [PhoWordRef]::SetForegroundWindow($handle)) { throw 'SetForegroundWindow failed.' }
Start-Sleep -Milliseconds 600
if ([PhoWordRef]::GetForegroundWindow() -ne $handle) { throw 'Word window did not become the foreground window; refusing to capture another window.' }
$client = New-Object PhoWordRef+RECT
if (-not [PhoWordRef]::GetClientRect($handle, [ref]$client)) { throw 'GetClientRect failed.' }
$width = $client.Right - $client.Left
$height = $client.Bottom - $client.Top
if ($width -le 0 -or $height -le 0) { throw "Invalid Word client size ${width}x${height}." }
$origin = New-Object PhoWordRef+POINT
$origin.X = 0
$origin.Y = 0
if (-not [PhoWordRef]::ClientToScreen($handle, [ref]$origin)) { throw 'ClientToScreen failed.' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$path = Join-Path $OutDir "word-$Name.png"
$bmp = New-Object System.Drawing.Bitmap $width, $height
try {
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try { $g.CopyFromScreen($origin.X, $origin.Y, 0, 0, $bmp.Size) } finally { $g.Dispose() }
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
} finally { $bmp.Dispose() }
$hash = (Get-FileHash -Algorithm SHA256 $path).Hash.ToLowerInvariant()
Write-Output "$path $width x $height client sha256=$hash"
