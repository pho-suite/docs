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
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@
$procs = Get-Process WINWORD -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 }
if (-not $procs) { throw 'No Microsoft Word window (WINWORD) found. Open Word and drive it to the target state first.' }
$proc = $procs | Select-Object -First 1
[void][PhoWordRef]::SetForegroundWindow($proc.MainWindowHandle)
Start-Sleep -Milliseconds 600
$rect = New-Object PhoWordRef+RECT
if (-not [PhoWordRef]::GetWindowRect($proc.MainWindowHandle, [ref]$rect)) { throw 'GetWindowRect failed.' }
$width = $rect.Right - $rect.Left
$height = $rect.Bottom - $rect.Top
if ($width -le 0 -or $height -le 0) { throw "Invalid Word window size ${width}x${height}." }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$path = Join-Path $OutDir "word-$Name.png"
$bmp = New-Object System.Drawing.Bitmap $width, $height
try {
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try { $g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $bmp.Size) } finally { $g.Dispose() }
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
} finally { $bmp.Dispose() }
$hash = (Get-FileHash -Algorithm SHA256 $path).Hash.ToLowerInvariant()
Write-Output "$path $width x $height sha256=$hash"
