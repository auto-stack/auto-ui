param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string]$ExtractTo
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Directory).Path
$unpacked = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($ExtractTo)
if (Test-Path -LiteralPath $unpacked) { throw 'Choose a fresh extraction path' }
$crate = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../../crates/autographics-prototype')).Path
Push-Location -LiteralPath $root
try {
    $summary = Get-Content -LiteralPath summary.json -Raw | ConvertFrom-Json
    if (!$summary.passed -or !(Test-Path -LiteralPath index.html)) { throw 'Complete the gallery before packaging' }
    $demo='AGE-Identity-Windows.zip'
    $review='AGE-Identity-Review.zip'
    foreach ($file in @($demo,$review,'README.txt','HM08.md','IDENTITY.md','ACTION.md')) {
        if(Test-Path -LiteralPath $file) { throw "Already exists $file" }
    }
    Copy-Item -LiteralPath (Join-Path $crate 'src/asset3d/human/HM08.md') -Destination HM08.md
    Copy-Item -LiteralPath (Join-Path $crate 'examples/asset3d/ACTION.md') -Destination ACTION.md
    (Get-Content -LiteralPath (Join-Path $crate 'examples/asset3d/IDENTITY.md') -Raw -Encoding UTF8).Replace('../../src/asset3d/human/HM08.md','HM08.md') |
        Set-Content -LiteralPath IDENTITY.md -Encoding UTF8
    @'
AGE 3D   |   HM08   |   Windows x64
Extract the whole archive. Run these commands in PowerShell from this folder.

.\age-asset.exe view team.age3d.at
.\age-asset.exe view human_identity.age3d.at
.\age-asset.exe view vest.age3d.at
.\age-asset.exe view jacket.age3d.at

Tab cycles the cameras. Escape closes the window.
The first scene uses five actors and an Atom stage. Keep the files together.
The single-character recipe contains a seed. editable.age3d.at holds equivalent
explicit parameters. See IDENTITY.md for changing the face, build and costume.
The separate review archive contains the offline index.html gallery and GLB.
'@ | Set-Content -LiteralPath README.txt -Encoding UTF8
    $files = @('age-asset.exe','README.txt','IDENTITY.md','ACTION.md','HM08.md','summary.json','packed.json')
    $files += (Get-ChildItem -File -Filter '*.age3d.at' | Where-Object Name -ne 'imported.age3d.at').Name
    Compress-Archive -LiteralPath $files -DestinationPath $demo -CompressionLevel Optimal
    Expand-Archive -LiteralPath $demo -DestinationPath $unpacked
    foreach ($file in $files) {
        $check = (Get-FileHash -LiteralPath (Join-Path $unpacked $file)).Hash
        if ($check -ne (Get-FileHash -LiteralPath $file).Hash) { throw "File mismatch $file" }
    }
    $checkpath=Join-Path $unpacked 'check'
    & (Join-Path $unpacked 'age-asset.exe') check (Join-Path $unpacked 'team.age3d.at') $checkpath --ssaa 2 --baseline (Join-Path $root 'team') | Out-Null
    if ($LASTEXITCODE) { throw "Could not render unpacked demo $LASTEXITCODE" }
    $report = Get-Content -LiteralPath (Join-Path $checkpath 'report.json') -Raw | ConvertFrom-Json
    if (!$report.passed -or $report.shots.Count -ne 2) { throw 'Unexpected frame count' }
    foreach ($shot in $report.shots) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $checkpath $shot.file)).Hash
        if ($hash -ne (Get-FileHash -LiteralPath (Join-Path $root "team/$($shot.file)")).Hash) { throw 'Demo image mismatch' }
    }
    $data = Get-ChildItem | Where-Object {
        $_.Name -notin @($demo,'age-asset.exe','guide.static.glb','editable','README.txt') -and $_.Name -notlike '*-second'
    }
    Compress-Archive -LiteralPath $data.FullName -DestinationPath $review -CompressionLevel Optimal
    $archive=[IO.Compression.ZipFile]::OpenRead((Join-Path $root $review))
    try {
        foreach($entry in $archive.Entries) {
            if (!$entry.Name) { continue }
            $stream = $entry.Open()
            try {
                $digest=(Get-FileHash -InputStream $stream).Hash
                $expected=(Get-FileHash -LiteralPath (Join-Path $root $entry.FullName)).Hash
                if($expected -ne $digest) { throw "Review file mismatch $($entry.FullName)" }
            } finally { $stream.Dispose() }
        }
        "Verified $($archive.Entries.Count) review entries"
    } finally { $archive.Dispose() }
    Get-Item -LiteralPath $demo,$review | Select-Object Name,Length
} finally {
    Pop-Location
}
