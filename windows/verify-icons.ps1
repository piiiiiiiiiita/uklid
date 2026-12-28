# Run on an interactive Windows desktop from the repository root.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class UklidIcons {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr kind, IntPtr dpi);
}
'@

$exe = Get-Item (Join-Path 'build\windows' "$([char]0xda)klid.exe")
$proof = (New-Item -ItemType Directory -Force 'build\icons').FullName
function Save-Icon([Drawing.Icon]$icon, [string]$file) {
    $bitmap = $icon.ToBitmap()
    try { $bitmap.Save((Join-Path $proof $file), [Drawing.Imaging.ImageFormat]::Png) }
    finally { $bitmap.Dispose() }
}
function Save-Button($element, [string]$file) {
    $rect = $element.Current.BoundingRectangle
    if ($rect.IsEmpty -or $rect.Width -gt 450 -or $rect.Height -gt 250) { throw "Invalid bounds for $file" }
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
if (!$tray -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted') {
    Start-Process explorer.exe
    Start-Sleep 5
    $tray = $desktop.FindFirst([Windows.Automation.TreeScope]::Children, $trayClass)
}
Write-Host "Interactive: $([Environment]::UserInteractive) - taskbar present: $([bool]$tray)"
$app = Start-Process -FilePath $exe.FullName -WorkingDirectory $exe.DirectoryName -PassThru
try {
    for ($attempt=0; $attempt -lt 45; $attempt++) {
        Start-Sleep 1
        $app.Refresh()
        if ($app.HasExited) { throw "Application exited: $($app.ExitCode)" }
        if ($app.MainWindowHandle -and $app.MainWindowTitle -eq $exe.BaseName) { break }
    }
    if (!$app.MainWindowHandle -or $app.MainWindowTitle -ne $exe.BaseName) { throw 'No main window' }
    Start-Sleep 2
    foreach ($kind in 0, 1) {
        $handle = [UklidIcons]::SendMessage($app.MainWindowHandle, 0x7f, [IntPtr]$kind, [IntPtr]::Zero)
        if ($handle -ne [IntPtr]::Zero) { Save-Icon ([Drawing.Icon]::FromHandle($handle)) "window-$kind.png" }
    }
    if (!$tray) { throw 'No Explorer taskbar in this session' }
    $elements = $tray.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
    $button = $elements | Where-Object { $_.Current.Name -like "*$($exe.BaseName)*" -and !$_.Current.IsOffscreen } | Select-Object -First 1
    if (!$button) { throw 'Taskbar button unavailable' }
    Save-Button $button 'taskbar.png'
    Write-Host "Captured $($button.Current.Name) from the Windows taskbar"
} finally {
    if (!$app.HasExited) { [void]$app.CloseMainWindow() }
}
