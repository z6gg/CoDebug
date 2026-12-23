# What the app takes while it is open and nobody does anything, with the cursor in the text box.
# measure.ps1 <name> <exe>
param($name, $exe)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Runtime.InteropServices;
public class mouse {
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint how);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
}
'@
$env:APPDATA = "$env:RUNNER_TEMP\measure-$name"
New-Item -ItemType Directory "$env:APPDATA\Duobug" -Force | Out-Null
'{"ready":true,"intro":false,"outro":false,"reach":false,"updates":false,"seen":"2.2.0"}' | Set-Content "$env:APPDATA\Duobug\settings.json"
$app = Start-Process $exe -PassThru
Start-Sleep 10
$app.Refresh()
[mouse]::SetWindowPos($app.MainWindowHandle, [IntPtr](-1), 40, 40, 900, 620, 0x40) | Out-Null
Start-Sleep 2
[mouse]::SetCursorPos(560, 262) | Out-Null
Start-Sleep -Milliseconds 300
[mouse]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [mouse]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 300
[mouse]::SetCursorPos(1000, 700) | Out-Null
function used($secs) {
    $app.Refresh(); $a = $app.TotalProcessorTime.TotalSeconds
    Start-Sleep $secs
    $app.Refresh(); [math]::Round(($app.TotalProcessorTime.TotalSeconds - $a) / $secs * 100, 1)
}
Start-Sleep 3
$one = used 8
Start-Sleep 15
$two = used 8
$app.Refresh()
Add-Type -AssemblyName System.Drawing
$pic = New-Object Drawing.Bitmap 980, 700
[Drawing.Graphics]::FromImage($pic).CopyFromScreen(0, 0, 0, 0, $pic.Size)
New-Item -ItemType Directory window -Force | Out-Null
$pic.Save("$pwd\window\measure-$name.png")
$line = "${name}: $one% of a core just after a click, $two% half a minute later, $([int]($app.PrivateMemorySize64 / 1MB)) MB of memory, exe $([math]::Round((Get-Item $exe).Length / 1MB, 1)) MB"
$line
$line >> $env:GITHUB_STEP_SUMMARY
Stop-Process $app
