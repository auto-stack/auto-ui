# Run after age-p4-check, age-p4-retopo, age-p4-detail and age-p4-gallery.
param(
    [Parameter(Mandatory)][string]$Result,
    [Parameter(Mandatory)][string]$UnpackInto
)
$ErrorActionPreference = 'Stop'
$folder = (Resolve-Path -LiteralPath $Result).Path
$target = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($UnpackInto)
if (Test-Path -LiteralPath $target) { throw 'Choose a new extraction directory' }
$crate = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../../crates/autographics-prototype')).Path
$examples = Join-Path $crate 'examples/asset3d'
Push-Location -LiteralPath $folder
try {
    $summary = Get-Content -LiteralPath summary.json -Raw | ConvertFrom-Json
    if (!$summary.passed -or !(Test-Path -LiteralPath index.html)) { throw 'Finish the comparison gallery first' }
    $core = @('age-asset.exe','human_p4.age3d.at','crew.age3d.at','sizes.age3d.at','stage.age3d.at',
              'build0.age3d.at','build1.age3d.at','build2.age3d.at','smooth.age3d.at','wind.age3d.at',
              'calm.age3d.at','river.json','summary.json','P4.md','ACTION.md','RETOPO.md','HM08.md','README.txt')
    if ($summary.dialogue) { $core += 'track.json','dialogue.age3d.at' }
    $demo = 'AGE-P4-Windows.zip'
    $review = 'AGE-P4-Review.zip'
    foreach ($item in @($demo,$review,'README.txt','HM08.md','P4.md','ACTION.md','RETOPO.md')) {
        if (Test-Path -LiteralPath $item) { throw "Already exists $item" }
    }
    foreach ($doc in 'ACTION.md','RETOPO.md') { Copy-Item -LiteralPath (Join-Path $examples $doc) -Destination $doc }
    Copy-Item -LiteralPath (Join-Path $crate 'src/asset3d/human/HM08.md') -Destination HM08.md
    (Get-Content -LiteralPath (Join-Path $examples 'P4.md') -Raw -Encoding UTF8).Replace('../../src/asset3d/human/HM08.md','HM08.md') |
        Set-Content -LiteralPath P4.md -Encoding UTF8
    @'
AGE P4  |  Windows x64
Extract the entire archive, then open PowerShell in the extracted folder.

.\age-asset.exe view crew.age3d.at
.\age-asset.exe view human_p4.age3d.at
.\age-asset.exe view smooth.age3d.at
.\age-asset.exe check human_p4.age3d.at local-check --ssaa 2
.\age-asset.exe base-mesh human_p4.age3d.at river quad-output

Use Escape to exit the viewer. The three-person scene reads four other local Atom files.
The demo contains recipes and a shared runtime with HM08. It generates its meshes and
material maps locally. Voice cues, when present, control the mouth without playing audio.
See P4.md for the workflow, ACTION.md for speech, RETOPO.md for imported static models,
and HM08.md for the origin of the shared CC0 data.
The separate review archive includes index.html, rendered images, export files and reports.
'@ | Set-Content -LiteralPath README.txt -Encoding UTF8
    Compress-Archive -LiteralPath $core -DestinationPath $demo -CompressionLevel Optimal
    Expand-Archive -LiteralPath $demo -DestinationPath $target
    foreach ($item in $core) {
        $src=(Get-FileHash -LiteralPath $item).Hash
        $dst=(Get-FileHash -LiteralPath (Join-Path $target $item)).Hash
        if ($src -ne $dst) { throw "Unpacked file mismatch $item" }
    }
    $output = Join-Path $target 'check'
    & (Join-Path $target 'age-asset.exe') check (Join-Path $target 'crew.age3d.at') $output --ssaa 2 --baseline (Join-Path $folder 'crew') | Out-Null
    if ($LASTEXITCODE) { throw "Unpacked scene failed $LASTEXITCODE" }
    $inspection = Get-Content -Raw -LiteralPath (Join-Path $output 'report.json') | ConvertFrom-Json
    if (!$inspection.passed -or $inspection.shots.Count -ne 2) { throw 'Missing scene captures after unpacking' }
    foreach ($shot in $inspection.shots) {
        $baseline = (Get-FileHash -LiteralPath (Join-Path $folder "crew/$($shot.file)")).Hash
        $capture = (Get-FileHash -LiteralPath (Join-Path $output $shot.file)).Hash
        if ($baseline -ne $capture -or $shot.inspection.baseline_mae -ne 0) {
            throw "Unexpected frame difference after unpacking $($shot.name)"
        }
    }
    $items = Get-ChildItem | Where-Object { $_.Name -notin @($demo, 'age-asset.exe', 'river.static.glb') }
    Compress-Archive -LiteralPath $items.FullName -DestinationPath $review -CompressionLevel Optimal
    Get-Item -LiteralPath $demo,$review | Select-Object Name,Length
} finally {
    Pop-Location
}
