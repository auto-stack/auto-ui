# PLAN-132: capture the Iced sheet open/close interaction evidence.
#
# Run from an interactive desktop session with no always-on-top window covering
# the ACE window (the capture script raises the window, moves the cursor and
# sends real mouse clicks; a covering app would receive them instead).
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File capture-sheet-open.ps1
#
# The same script drives the original Widgets Gallery (AC-08/09 re-check). Its
# trigger sits at another place and it loads slowly, so pass the coordinates
# and a longer hold (the trigger is at logical 944,491 in a 1600x1100 client):
#   ... -AppAt D:/autostack/auto-os/widgets-gallery/src/front/app.at -Prefix gallery
#       -OutDir D:/autostack/plan-artifacts/plan-132/gallery/open-state
#       -OpenClick 944,491 -HoldMs 45000 -SettleMs 4000
#
# PLAN-136: a closed sheet now returns the focus to its trigger (a ring stays on
# it), so "closed" here means "the panel is gone", not "byte-identical to fresh".
# The ring itself is verified by focus_return.py.
#
# Outputs to -OutDir (default: plan-artifacts/plan-132/open-state):
#   <prefix>-sheet-open-dark.png / -light.png   the sheet open in both themes
#   <prefix>-sheet-closed-after-dark.png        the sheet closed again via its X
#   summary.json                                 verdicts and SHA-256 of every image
#
# The script prints one line per capture and exits 0 only if every capture
# looks like what it claims to be.

param(
    [string]$Exe      = "D:\autostack\.wt\ui-132\auto-ui\target\debug\examples\ace_node_desktop_window.exe",
    [string]$DemoRoot = "D:\autostack\.wt\ui-132\auto-ui\examples\ui\ace-base-style-parity",
    # The .at entry to drive: the parity demo by default, or the original Gallery.
    [string]$AppAt    = "",
    [string]$Prefix   = "iced",
    [string]$OutDir   = "D:\autostack\plan-artifacts\plan-132\open-state",
    [string]$Size     = "1600x1100",
    [int]$HoldMs      = 15000,
    [int]$SettleMs    = 2500,
    # Centre of the "Open" trigger in the preview card (logical client coords).
    [string]$OpenClick = "800,632",
    # Bottom-right of the sheet panel's close button (logical client coords).
    [string]$CloseClick = "1562,38",
    [string]$Python = "python",
    [switch]$SkipVerify
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

function Get-Sha256([string]$Path) {
    (Get-FileHash -Algorithm SHA256 -Path $Path).Hash.ToLowerInvariant()
}

function Get-Pixel([string]$Path, [int]$X, [int]$Y) {
    $image = [System.Drawing.Bitmap]::FromFile($Path)
    try {
        $pixel = $image.GetPixel($X, $Y)
        return @($pixel.R, $pixel.G, $pixel.B)
    } finally {
        $image.Dispose()
    }
}

function Get-ImageSize([string]$Path) {
    $image = [System.Drawing.Bitmap]::FromFile($Path)
    try {
        return @($image.Width, $image.Height)
    } finally {
        $image.Dispose()
    }
}

# A sheet is open when the right edge shows the panel or the scrim, i.e. the
# pixel near the right border differs from the page background in the corner.
function Test-SheetOpen([string]$Path) {
    $size = Get-ImageSize $Path
    $w = $size[0]; $h = $size[1]
    # Page background: the left page margin at mid height (the sheet opens on the
    # right; the scrim darkens everything else, so this point moves too).
    $background = Get-Pixel $Path 4 ([int]($h / 2))
    $right = Get-Pixel $Path ($w - 40) ([int]($h / 2))
    $diff = 0
    for ($i = 0; $i -lt 3; $i++) { $diff = [Math]::Max($diff, [Math]::Abs($right[$i] - $background[$i])) }
    return @{ Open = ($diff -gt 8); Background = $background; Right = $right; Diff = $diff }
}

# PowerShell resolves "D:relative" against the drive's own current directory; require
# an absolute, normalised output directory so the images cannot land somewhere else.
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
if (-not [System.IO.Path]::IsPathRooted($OutDir)) { throw "OutDir must be an absolute path: $OutDir" }
if (-not (Test-Path $Exe)) { throw "window example not found: $Exe (build it: cargo build -p auto-ui-runtime --features ace-bridge --example ace_node_desktop_window)" }
if (-not (Test-Path (Join-Path $DemoRoot "src\front\app.at"))) { throw "demo app.at not found under $DemoRoot" }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$tool = Join-Path $DemoRoot "tools\capture_window.py"
$appAt = if ($AppAt) { $AppAt } else { Join-Path $DemoRoot "src\front\app.at" }
if (-not (Test-Path $appAt)) { throw "app.at not found: $appAt" }

function Invoke-Capture([string]$Name, [string]$Theme, [string[]]$Clicks) {
    $out = Join-Path $OutDir "$Name.png"
    $arguments = @($tool, $Exe, "--out", $out, "--$Theme", "--size", $Size,
        "--project", $appAt, "--hold-ms", "$HoldMs", "--settle-ms", "$SettleMs",
        "--script", "3:navigate:/sheet")
    foreach ($click in $Clicks) { $arguments += @("--click", $click) }
    Write-Host "== $Name ($Theme, clicks: $($Clicks -join ' | '))"
    & $Python @arguments | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "capture $Name failed with exit code $LASTEXITCODE" }
    if (-not (Test-Path $out)) { throw "capture $Name produced no image" }
    return $out
}

$summary = [ordered]@{}

foreach ($theme in @("dark", "light")) {
    $name = "$Prefix-sheet-open-$theme"
    $path = Invoke-Capture $name $theme @($OpenClick)
    $status = Test-SheetOpen $path
    $summary[$name] = [ordered]@{
        open       = $status.Open
        background = $status.Background
        right_edge = $status.Right
        size       = (Get-ImageSize $path)
        sha256     = (Get-Sha256 $path)
    }
    Write-Host ("   open={0} right={1} background={2}" -f $status.Open, ($status.Right -join ","), ($status.Background -join ","))
}

$closedName = "$Prefix-sheet-closed-after-dark"
$closedPath = Invoke-Capture $closedName "dark" @($OpenClick, $CloseClick)
$closedStatus = Test-SheetOpen $closedPath
$summary[$closedName] = [ordered]@{
    open       = $closedStatus.Open
    background = $closedStatus.Background
    right_edge = $closedStatus.Right
    size       = (Get-ImageSize $closedPath)
    sha256     = (Get-Sha256 $closedPath)
}
Write-Host ("   open={0} (expected false after the close click)" -f $closedStatus.Open)

$summaryPath = Join-Path $OutDir "summary.json"
$summary | ConvertTo-Json -Depth 5 | Set-Content -Path $summaryPath -Encoding UTF8
Write-Host "summary: $summaryPath"

if ($SkipVerify) { exit 0 }

$ok = $summary["$Prefix-sheet-open-dark"].open -and $summary["$Prefix-sheet-open-light"].open -and (-not $summary[$closedName].open)
if (-not $ok) {
    Write-Host "VERDICT: FAILED — an open capture does not show the sheet, or the close click did not close it." -ForegroundColor Red
    Write-Host "If the sheet did not open, the click likely missed the trigger: the box above shows the right-edge colour." -ForegroundColor Yellow
    exit 1
}
Write-Host "VERDICT: OK — sheet opens in both themes and closes again." -ForegroundColor Green
exit 0