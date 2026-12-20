[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Output,
    [string]$Exe=(Join-Path $PSScriptRoot '..\..\age-asset.exe')
)
$ErrorActionPreference='Stop'
$Exe=(Resolve-Path -LiteralPath $Exe).Path
if(Test-Path -LiteralPath $Output){throw 'Choose a fresh directory for replay and camera checks'}
$dir=(New-Item -Path $Output -ItemType Directory).FullName
function Invoke-RelayTool([string[]]$Arguments) {
    $data = & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "AGE failed $($Arguments -join ' ') with code $LASTEXITCODE" }
    return (($data -join [Environment]::NewLine) | ConvertFrom-Json)
}
$entry=Join-Path $PSScriptRoot 'entities.age3d.json'
$src=Join-Path $dir 'scene'
$dist=Join-Path $dir 'bundle'
$cmp=Join-Path $dir 'comparison'
$play=Join-Path $dir 'play'
$world=Invoke-RelayTool @('validate',$entry)
$stats=$world.stats
if(!$stats.model_entities -or !$stats.procedural_entities -or !$stats.attachments -or !$stats.retargets -or !$stats.material_overrides -or !$stats.cache_hits) {
    throw 'Missing mixed assets, attachment, retarget, material or cache reuse'
}
$report=Invoke-RelayTool @('check',$entry,$src)
$copy=Invoke-RelayTool @('bundle',$entry,$dist)
$verified=Invoke-RelayTool @('check',$copy.entry,$cmp,'--baseline',$src)
if($report.stats.sha256 -ne $verified.stats.sha256){throw 'Bundle content changed'}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'relay.json') -Destination $dist
$game=Invoke-RelayTool @('replay',$dist,$play)
$result=[pscustomobject]@{
    passed=($verified.passed -and $game.passed);gpu=$report.adapter;backend=$report.backend
    shots=$report.shots.Count;maxMAE=($verified.shots.inspection.baseline_mae|Measure-Object -Maximum).Maximum
    entities=$stats.entities;assets=$stats.unique_assets;cacheHits=$stats.cache_hits;packedBytes=$stats.packed_bytes
    won=$game.won;timeout=$game.timeout;reset=$game.reset
}
$result|ConvertTo-Json|Set-Content -Encoding UTF8 -LiteralPath (Join-Path $dir 'results.json')
$result
