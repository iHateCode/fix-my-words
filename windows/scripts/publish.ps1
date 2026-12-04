<#
.SYNOPSIS
  Builds unsigned zips of the Windows app: one per architecture and mode.

.DESCRIPTION
  Uses the publish profiles in windows/publish. Output: <OutDir>/FixMyWords-<Version>-win-<arch>-<mode>.zip
    framework-dependent: needs the .NET 10 Desktop Runtime installed (about 6.5 MB zipped)
    self-contained:      one .exe with the runtime inside (about 50 MB zipped)
  No signing. Windows will show "Windows protected your PC" until the build is signed (plan Stage 4).

.EXAMPLE
  pwsh windows/scripts/publish.ps1 -Version 0.1.0
  pwsh windows/scripts/publish.ps1 -Architectures x64 -Modes framework-dependent
#>
param(
    [string]$Version = '0.0.0-dev',
    [string]$OutDir = (Join-Path $PSScriptRoot '..\..\artifacts'),
    [ValidateSet('x64', 'arm64')][string[]]$Architectures = @('x64', 'arm64'),
    [ValidateSet('framework-dependent', 'self-contained')][string[]]$Modes = @('framework-dependent', 'self-contained')
)
$ErrorActionPreference = 'Stop'

$windows = Resolve-Path (Join-Path $PSScriptRoot '..')
$project = Join-Path $windows 'src\FixMyWords.Windows\FixMyWords.Windows.csproj'
$OutDir = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$staging = Join-Path ([IO.Path]::GetTempPath()) ("fixmywords-publish-" + [guid]::NewGuid().ToString('N'))

foreach ($arch in $Architectures) {
    foreach ($mode in $Modes) {
        $name = "win-$arch-$mode"
        $profilePath = Join-Path $windows "publish\$name.pubxml"
        $folder = Join-Path $staging $name
        Write-Host "== $name"
        dotnet publish $project "-p:PublishProfileFullPath=$profilePath" "-p:Version=$Version" -o $folder
        if ($LASTEXITCODE -ne 0) { throw "dotnet publish failed for $name" }

        $zip = Join-Path $OutDir "FixMyWords-$Version-$name.zip"
        if (Test-Path $zip) { Remove-Item $zip }
        Compress-Archive -Path (Join-Path $folder '*') -DestinationPath $zip
        $mb = [math]::Round((Get-Item $zip).Length / 1MB, 1)
        Write-Host "   $zip ($mb MB)"
    }
}
Remove-Item -Recurse -Force $staging
