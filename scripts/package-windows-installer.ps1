param(
    [Parameter(Mandatory)][string]$AppDir,
    [Parameter(Mandatory)][string]$OutputDir
)

$ErrorActionPreference = 'Stop'
$programFilesX86 = [Environment]::GetEnvironmentVariable('ProgramFiles(x86)')
$compiler = Join-Path $programFilesX86 'Inno Setup 6\ISCC.exe'
$manifest = Join-Path $PSScriptRoot '../Cargo.toml'
$metadata = cargo metadata --locked --no-deps --format-version 1 --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { throw 'Could not read the Tonwerft package version.' }
$appVersion = (($metadata | ConvertFrom-Json).packages | Where-Object name -eq tonwerft).version
if (!$appVersion) { throw 'Tonwerft is missing from the Cargo workspace metadata.' }

$appFiles = (Resolve-Path -LiteralPath $AppDir).Path
$output = (Resolve-Path -LiteralPath $OutputDir).Path
$definition = Join-Path $PSScriptRoot '../assets/windows/Tonwerft.iss'
$vswhere = Join-Path $programFilesX86 'Microsoft Visual Studio\Installer\vswhere.exe'
$redistributables = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Redist.14.Latest -find 'VC\Redist\MSVC\**\vc_redist.x64.exe'
if ($LASTEXITCODE -ne 0 -or !$redistributables) {
    throw 'The Visual Studio x64 Visual C++ redistributable could not be located.'
}
$version = $redistributables |
    ForEach-Object { (Get-Item -LiteralPath $_).VersionInfo } |
    Sort-Object FileMajorPart, FileMinorPart, FileBuildPart, FilePrivatePart -Descending |
    Select-Object -First 1

$signature = Get-AuthenticodeSignature -LiteralPath $version.FileName
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '(^|,\s*)O=Microsoft Corporation(,|$)') {
    throw 'The Visual C++ redistributable must have a valid Microsoft signature.'
}
$runtimeVersion = '{0}.{1}.{2}.{3}' -f $version.FileMajorPart, $version.FileMinorPart, $version.FileBuildPart, $version.FilePrivatePart
if ($version.FileMajorPart -ne 14) { throw "Unexpected Visual C++ runtime version $runtimeVersion" }
"Bundling Microsoft Visual C++ x64 Runtime $runtimeVersion."

& $compiler "/DAppVersion=$appVersion" "/DAppFiles=$appFiles" "/DRedistFile=$($version.FileName)" "/DRedistVersion=$runtimeVersion" "/O$output" $definition
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed with exit code $LASTEXITCODE" }
