# Capture only the disposable GitHub runner's taskbar.
$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Requires a GitHub-hosted Windows desktop' }
Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class UklidIcons {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr kind, IntPtr dpi);
    [DllImport("user32.dll")]
    public static extern bool MoveWindow(IntPtr hwnd, int x, int y, int width, int height, bool repaint);
}
'@

$exe = Get-Item (Join-Path 'build\windows' "$([char]0xda)klid.exe")
$proof = (New-Item -ItemType Directory -Force 'build\icons').FullName
function Save-Icon([Drawing.Icon]$icon, [string]$file) {
    $bitmap = $icon.ToBitmap()
    try { $bitmap.Save((Join-Path $proof $file), [Drawing.Imaging.ImageFormat]::Png) }
    finally { $bitmap.Dispose() }
}
function Save-Taskbar([string]$file) {
    $rect = $tray.Current.BoundingRectangle
    if ($rect.IsEmpty -or $rect.Height -gt 120) { throw "Invalid taskbar bounds: $rect" }
    $bitmap = [Drawing.Bitmap]::new([int]$rect.Width, [int]$rect.Height)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen([int]$rect.Left, [int]$rect.Top, 0, 0, $bitmap.Size)
        $bitmap.Save((Join-Path $proof $file), [Drawing.Imaging.ImageFormat]::Png)
    } finally { $graphics.Dispose(); $bitmap.Dispose() }
}
Save-Icon ([Drawing.Icon]::ExtractAssociatedIcon($exe.FullName)) 'exe.png'
$desktop = [Windows.Automation.AutomationElement]::RootElement
$trayClass = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ClassNameProperty, 'Shell_TrayWnd')
$tray = $desktop.FindFirst([Windows.Automation.TreeScope]::Children, $trayClass)
if (!$tray) {
    Start-Process explorer.exe
    Start-Sleep 5
    $tray = $desktop.FindFirst([Windows.Automation.TreeScope]::Children, $trayClass)
}
if (!$tray) { throw 'No Explorer taskbar in this session' }
Save-Taskbar 'before.png'
$app = Start-Process -FilePath $exe.FullName -WorkingDirectory $exe.DirectoryName -PassThru
try {
    for ($attempt=0; $attempt -lt 45; $attempt++) {
        Start-Sleep 1
        $app.Refresh()
        if ($app.HasExited) { throw "Application exited: $($app.ExitCode)" }
        if ($app.MainWindowHandle -and $app.MainWindowTitle -eq $exe.BaseName) { break }
    }
    if (!$app.MainWindowHandle -or $app.MainWindowTitle -ne $exe.BaseName) { throw 'No main window' }
    # The 1180 x 860 startup window can cover the taskbar on the runner's 1024 x 768 screen.
    $bar = $tray.Current.BoundingRectangle
    if (![UklidIcons]::MoveWindow($app.MainWindowHandle, 16, 16, $bar.Width - 32, $bar.Top - 32, $true)) {
        throw 'Could not fit the window above the taskbar'
    }
    Start-Sleep 4
    Save-Taskbar 'taskbar.png'
    foreach ($kind in 0, 1) {
        $handle = [UklidIcons]::SendMessage($app.MainWindowHandle, 0x7f, [IntPtr]$kind, [IntPtr]::Zero)
        if ($handle -eq [IntPtr]::Zero) { throw "Missing window icon $kind" }
        Save-Icon ([Drawing.Icon]::FromHandle($handle)) "window-$kind.png"
    }
    Write-Host "Captured Windows taskbar before and after launching $($app.MainWindowTitle)"
} finally {
    if (!$app.HasExited) { [void]$app.CloseMainWindow() }
}
