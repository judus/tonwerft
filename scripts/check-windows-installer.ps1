param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][string]$PortableExe
)

$ErrorActionPreference = 'Stop'
$staging = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) "tonwerft-check-$([guid]::NewGuid())")
$installDir = Join-Path $staging.FullName 'Tonwerft Install'
$installLog = Join-Path $staging.FullName 'setup.log'
$arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/DIR=""$installDir""", "/LOG=""$installLog""")
$installedExe = Join-Path $installDir 'Tonwerft.exe'
$uninstaller = Join-Path $installDir 'unins000.exe'
$classes = 'Registry::HKEY_CLASSES_ROOT'
$progId = 'Tonwerft.Rack'
try {
    $setup = Start-Process -FilePath $Installer -ArgumentList $arguments -Wait -PassThru
    if ($setup.ExitCode -ne 0) { throw "Tonwerft Setup exited with code $($setup.ExitCode)" }
    if ((Get-FileHash -LiteralPath $installedExe).Hash -ne (Get-FileHash -LiteralPath $PortableExe).Hash) {
        throw 'Setup and ZIP do not contain the same executable.'
    }
    $association = (Get-Item -LiteralPath "$classes\.twf").GetValue('')
    $command = (Get-Item -LiteralPath "$classes\$progId\shell\open\command").GetValue('')
    if ($association -ne $progId -or $command -cne ('"{0}" "%1"' -f $installedExe)) {
        throw "Unexpected rack association or command: $association / $command"
    }
    Select-String -LiteralPath $installLog -Pattern 'Microsoft Visual C\+\+ x64 Runtime' | ForEach-Object Line
    'Verified that Setup installs the release executable and registers the .twf open command.'
} catch {
    if (Test-Path -LiteralPath $installLog) { Get-Content -LiteralPath $installLog -Tail 65 }
    throw
} finally {
    if (Test-Path -LiteralPath $uninstaller) {
        $uninstall = Start-Process -FilePath $uninstaller -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -Wait -PassThru
        if ($uninstall.ExitCode -ne 0) { throw "Tonwerft uninstaller exited with code $($uninstall.ExitCode)" }
    }
}
if ((Test-Path -LiteralPath $installedExe) -or (Test-Path -LiteralPath "$classes\$progId")) {
    throw 'Uninstall did not remove the executable and its rack handler.'
}
if ((Test-Path -LiteralPath "$classes\.twf") -and (Get-Item -LiteralPath "$classes\.twf").GetValue('') -eq $progId) {
    throw 'Uninstall left Tonwerft registered as the .twf handler.'
}
Remove-Item -LiteralPath $staging.FullName -Recurse -Force
'Verified that uninstall removes the executable and .twf association.'
