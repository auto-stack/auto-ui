# Rebuild examples from recipes and test with the AGE executable in this kit.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Output,
    [string]$Exe = (Join-Path $PSScriptRoot 'age-asset.exe'),
    [string]$Examples = (Join-Path $PSScriptRoot 'examples'),
    [switch]$ExportMaps
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $Output) { throw "Choose a new output directory. $Output already exists." }
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$Examples = (Resolve-Path -LiteralPath $Examples).Path
$Root = (New-Item -ItemType Directory -Path $Output).FullName
function Invoke-AgeAssetCommand([string[]]$Arguments) {
    $json = & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "AGE returned $LASTEXITCODE for $($Arguments -join ' ')" }
    return (($json -join [Environment]::NewLine) | ConvertFrom-Json)
}
$Results = foreach ($plan in 'humanoid','quadruped','vehicle','crew') {
    $source = Join-Path $Examples "$plan.age3d.json"
    $out = (New-Item -ItemType Directory -Path (Join-Path $Root $plan)).FullName
    $bundle = Join-Path $out 'scene.json'
    $direct = Join-Path $out 'original'
    $check = Join-Path $out 'packed'
    $info = Invoke-AgeAssetCommand @('validate',$source)
    $s = $info.stats
    if ($s.unique_skins -ne 1 -or $s.skin_vertices -lt 1) { throw "Expected one set of weights for $plan" }
    if (($plan -eq 'vehicle') -ne ($s.mixed_vertices -eq 0)) { throw "Unexpected rigid/smooth result for $plan" }
    if ($plan -eq 'crew') {
        if ($s.skinned_draws -ne 3 -or $s.pbr_sets -ne 1 -or $s.estimated_pbr_bytes -ne 268435452) {
            throw 'Expected three actors sharing one 4K material'
        }
    } else {
        $mesh = Join-Path $out 'static.glb'
        $motion = Join-Path $out 'animated.glb'
        $null = Invoke-AgeAssetCommand @('figure',$plan,$mesh)
        $null = Invoke-AgeAssetCommand @('rig',$plan,$mesh,$motion)
    }
    $null = Invoke-AgeAssetCommand @('pack',$source,$bundle)
    $null = Invoke-AgeAssetCommand @('check',$source,$direct)
    $verified = Invoke-AgeAssetCommand @('check',$bundle,$check,'--baseline',$direct)
    $diff = ($verified.shots.inspection.baseline_mae | Measure-Object -Maximum).Maximum
    [pscustomobject]@{
        plan=$plan; gpu=$verified.adapter; backend=$verified.backend; bones=$s.bones; packedBytes=$s.packed_bytes
        shots=$verified.shots.Count; maxMAE=$diff; motion=$verified.shots[1].inspection.motion_fraction
        skinVertices=$s.skin_vertices; mixedVertices=$s.mixed_vertices; instances=$s.skinned_draws
    }
}
if ($ExportMaps) {
    foreach ($size in '2048','4096') {
        $maps = Invoke-AgeAssetCommand @('bake',(Join-Path $Examples 'crew.age3d.json'),'finish',$size,(Join-Path $Root $size))
        if ($maps.size -ne [int]$size) { throw "Wrong map size for $size" }
    }
}
$Results | ConvertTo-Json -Depth 4 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $Root 'results.json')
$Results | Format-Table plan,bones,skinVertices,mixedVertices,packedBytes,instances,shots,maxMAE,motion
