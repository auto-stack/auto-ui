# Compare AGE's original JSON, handwritten Atom, migrated source and packed runtime.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Output,
    [string]$Exe=(Join-Path $PSScriptRoot '..\..\age-asset.exe'),
    [string]$Project=(Join-Path $PSScriptRoot '..\relay')
)
$ErrorActionPreference='Stop'
$Exe=(Resolve-Path -LiteralPath $Exe).Path
$Project=(Resolve-Path -LiteralPath $Project).Path
if(Test-Path -LiteralPath $Output){throw "Expected a new directory, got $Output"}
$dest=(New-Item -ItemType Directory -Path $Output).FullName

function Invoke-AgeAtom([string[]]$Arguments) {
    $result=& $Exe @Arguments
    if($LASTEXITCODE -ne 0){throw "AGE failed ($LASTEXITCODE) $($Arguments -join ' ')"}
    return (($result -join [Environment]::NewLine) | ConvertFrom-Json)
}

$json=Join-Path $Project 'entities.age3d.json'
$manual=Join-Path $Project 'relay.age3d.at'
$folder=Join-Path $dest 'editable'
$base=Join-Path $dest 'reference'
$reference=Invoke-AgeAtom @('check',$json,$base)
$at=Invoke-AgeAtom @('atomize',$json,$folder)
$null=Invoke-AgeAtom @('convert',(Join-Path $Project 'relay.json'),(Join-Path $folder 'relay.at'))
$packed=Invoke-AgeAtom @('bundle',$at.entry,(Join-Path $dest 'bundle'))

$versions=[ordered]@{manual=$manual;migrated=$at.entry;packed=$packed.entry}
$comparisons=foreach($label in $versions.Keys){
    $file=$versions[$label]
    $run=Invoke-AgeAtom @('check',$file,(Join-Path $dest $label),'--baseline',$base)
    if($run.stats.entities -ne $reference.stats.entities -or
       $run.stats.instanced_triangles -ne $reference.stats.instanced_triangles -or
       $run.shots.Count -ne $reference.shots.Count){throw "Scene changed in $label"}
    [pscustomobject]@{
        source=$label;gpu=$run.adapter;passed=$run.passed;shots=$run.shots.Count
        mae=($run.shots.inspection.baseline_mae | Measure-Object -Maximum).Maximum
        triangles=$run.stats.instanced_triangles;entities=$run.stats.entities
        packedBytes=$run.stats.packed_bytes
    }
}
foreach($file in 'charger.glb','crystal.gltf','crystal.bin','crystal.png'){
    $hash=(Get-FileHash -LiteralPath (Join-Path $Project "assets/$file")).Hash
    foreach($name in 'editable','bundle'){
        if($hash -ne (Get-FileHash -LiteralPath (Join-Path $dest "$name/assets/$file")).Hash){throw "Content changed for $file in $name"}
    }
}
$game=Invoke-AgeAtom @('replay',$folder,(Join-Path $dest 'replay'))
if(!$game.won -or !$game.timeout -or !$game.reset){throw 'Replay check failed'}
$comparisons | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $dest 'results.json') -Encoding UTF8
$comparisons | Format-Table source,gpu,passed,shots,mae,triangles,entities,packedBytes
