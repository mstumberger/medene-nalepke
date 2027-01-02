# Sestavi paket MSIX za Microsoft Store iz že prevedenega programa (cargo build --features store).
# Paketa ne podpiše: podpiše ga Store. Vrednosti identitete vzame iz okolja:
#   STORE_IDENTITY_NAME, STORE_PUBLISHER, STORE_PUBLISHER_DISPLAY
# Uporaba: packaging/msix/build-msix.ps1 -Version 1.0.5 -Exe <pot do .exe> -Out <datoteka.msix>
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Out
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# Store zahteva štiri številke, prva ne sme biti 0, četrta mora biti 0
if ($Version -notmatch '^[1-9][0-9]{0,4}\.[0-9]{1,5}\.[0-9]{1,5}$') {
    throw "The version must look like X.Y.Z with X of 1 or more, got '$Version'."
}
foreach ($part in $Version.Split('.')) {
    if ([int]$part -gt 65535) { throw "A version part is larger than 65535: '$Version'." }
}

$values = @{}
foreach ($pair in @(
        @('@NAME@', 'STORE_IDENTITY_NAME'),
        @('@PUBLISHER@', 'STORE_PUBLISHER'),
        @('@PUBLISHER_DISPLAY@', 'STORE_PUBLISHER_DISPLAY'))) {
    $value = [Environment]::GetEnvironmentVariable($pair[1])
    if ([string]::IsNullOrWhiteSpace($value)) { throw "The environment variable $($pair[1]) is not set." }
    $values[$pair[0]] = [System.Security.SecurityElement]::Escape($value)
}
$values['@VERSION@'] = "$Version.0"

$here = $PSScriptRoot
$repo = (Resolve-Path (Join-Path $here '../..')).Path
$template = Join-Path $here 'AppxManifest.xml'
$assets = Join-Path $here 'Assets'
foreach ($need in @($Exe, $template, $assets, (Join-Path $repo 'LICENSE'))) {
    if (-not (Test-Path $need)) { throw "Missing: $need" }
}

# najnovejše orodje iz Windows SDK; ni v PATH
function Find-SdkTool([string]$name) {
    $bin = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $found = Get-ChildItem -Path (Join-Path $bin "*\x64\$name") -ErrorAction SilentlyContinue |
        Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
    if (-not $found) { throw "$name was not found under $bin." }
    return $found.FullName
}
$makeappx = Find-SdkTool 'makeappx.exe'
$makepri = Find-SdkTool 'makepri.exe'

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("medene-nalepke-msix-" + [guid]::NewGuid())
try {
    $stage = Join-Path $work 'package'
    New-Item -ItemType Directory -Path (Join-Path $stage 'Assets'), (Join-Path $stage 'licence-pisav') | Out-Null

    Copy-Item $Exe (Join-Path $stage 'medene-nalepke.exe')
    Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $stage 'LICENSE.txt')
    $logos = @(Get-ChildItem (Join-Path $assets '*.png'))
    if ($logos.Count -eq 0) { throw "No logos in $assets." }
    $logos | Copy-Item -Destination (Join-Path $stage 'Assets')

    $fonts = @(Get-ChildItem (Join-Path $repo 'fonts') -Directory)
    if ($fonts.Count -eq 0) { throw 'No font folders found.' }
    foreach ($font in $fonts) {
        Copy-Item (Join-Path $font.FullName 'LICENSE') (Join-Path $stage "licence-pisav/$($font.Name)-LICENSE.txt")
    }

    $manifest = Get-Content -Raw -Encoding UTF8 $template
    foreach ($key in $values.Keys) { $manifest = $manifest.Replace($key, $values[$key]) }
    if ($manifest -match '@[A-Z_]+@') { throw "A placeholder is left in the manifest: $($Matches[0])" }
    $null = [xml]$manifest
    $manifestPath = Join-Path $stage 'AppxManifest.xml'
    [System.IO.File]::WriteAllText($manifestPath, $manifest, [System.Text.UTF8Encoding]::new($false))

    # resources.pri pove Windows, katera od velikosti logotipa je katera
    $config = Join-Path $work 'priconfig.xml'
    & $makepri createconfig /cf $config /dq sl-SI /o
    if ($LASTEXITCODE -ne 0) { throw "makepri createconfig failed ($LASTEXITCODE)." }
    # brez razdelka <packaging>, sicer gredo večje velikosti v ločene datoteke, ki jih en sam paket ne naloži
    [xml]$xml = Get-Content -Raw $config
    $packaging = $xml.SelectSingleNode('/resources/packaging')
    if ($packaging) { $null = $packaging.ParentNode.RemoveChild($packaging) }
    $xml.Save($config)
    & $makepri new /pr $stage /cf $config /mn $manifestPath /of (Join-Path $stage 'resources.pri') /o
    if ($LASTEXITCODE -ne 0) { throw "makepri new failed ($LASTEXITCODE)." }

    $outPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
    & $makeappx pack /v /o /h SHA256 /d $stage /p $outPath
    if ($LASTEXITCODE -ne 0) { throw "MakeAppx failed ($LASTEXITCODE)." }
    if (-not (Test-Path $outPath)) { throw "MakeAppx made no file: $outPath" }
    Write-Host "Package: $outPath"
}
finally {
    if (Test-Path $work) { Remove-Item -Recurse -Force $work }
}
