# Opens the real app over a green page and closes it: the old settings have to come along, and the
# window has to shrink to a circle, with the green showing around it. window.ps1 <exe>
param($exe)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class win {
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint how);
}
'@
$env:APPDATA = "$env:RUNNER_TEMP\home"
New-Item -ItemType Directory "$env:APPDATA\CoDebug", window -Force | Out-Null
'{"ready":true,"intro":false,"reach":false}' | Set-Content "$env:APPDATA\CoDebug\settings.json"

$page = New-Object Windows.Forms.Form -Property @{ FormBorderStyle = 'None'; WindowState = 'Maximized'; BackColor = 'Lime' }
$page.Show()
function rest($ms) { $end = (Get-Date).AddMilliseconds($ms); do { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 5 } while ((Get-Date) -lt $end) }
rest 500
$app = Start-Process $exe -PassThru
rest 10000
$app.Refresh()
if (!$app.MainWindowHandle) { throw 'no window' }
# in front of everything, at a known place
[win]::SetWindowPos($app.MainWindowHandle, [IntPtr](-1), 40, 40, 900, 620, 0x40) | Out-Null
rest 2000

$pic = New-Object Drawing.Bitmap 980, 700
$g = [Drawing.Graphics]::FromImage($pic)
function shoot($n) { $g.CopyFromScreen(0, 0, 0, 0, $pic.Size); $pic.Save("$pwd\window\$n.png") }
function green($x, $y) { $c = $pic.GetPixel($x, $y); $c.G -gt 240 -and $c.R -lt 20 -and $c.B -lt 20 }
shoot 'open'
if (green 490 350) { throw 'the app is not on the screen' }

$app.CloseMainWindow() | Out-Null
$round = 0
for ($i = 0; $i -lt 150 -and !$app.HasExited; $i++) {
    shoot ('close-{0:000}' -f $i)
    # empty in all corners, along the top edge and next to the circle, and the logo still in the middle
    if ((green 44 44) -and (green 934 654) -and (green 700 350) -and (green 490 40) -and !(green 490 350)) { $round++ }
    rest 15
}
rest 1500
shoot 'gone'
"$round frames with a circle"
if (!$app.HasExited) { throw 'it did not close' }
if (!(Test-Path "$env:APPDATA\Duobug\settings.json") -or (Test-Path "$env:APPDATA\CoDebug")) { throw 'the old settings did not come along' }
if ($round -lt 2) { throw 'the window never became a circle' }
