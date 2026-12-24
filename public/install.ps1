$ErrorActionPreference = 'Stop'

# Ensure TLS 1.2 on Windows PowerShell 5.1
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {
}

$Repo = 'honneground/duplicate-document-cleaner'
$Mode = if ($env:DFC_MODE) { $env:DFC_MODE.ToLowerInvariant() } else { 'portable' }
$Tag = $env:DFC_VERSION

if ($Mode -ne 'portable' -and $Mode -ne 'setup') {
    throw "Invalid DFC_MODE '$Mode' (expected 'portable' or 'setup')."
}

function Get-TargetArch {
    $raw = $null
    try {
        $raw = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    } catch {
    }
    if (-not $raw) {
        if ($env:PROCESSOR_ARCHITEW6432) {
            $raw = $env:PROCESSOR_ARCHITEW6432
        } else {
            $raw = $env:PROCESSOR_ARCHITECTURE
        }
    }
    switch ($raw.ToLowerInvariant()) {
        'arm64' { return 'arm64' }
        'x64' { return 'x64' }
        'amd64' { return 'x64' }
        default { throw "Unsupported Windows architecture: $raw" }
    }
}

$Arch = Get-TargetArch
$Headers = @{ 'User-Agent' = 'duplicate-document-cleaner-installer' }

if (-not $Tag) {
    $Release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $Headers
    $Tag = $Release.tag_name
    if (-not $Tag) {
        throw 'Could not determine the latest release version from GitHub.'
    }
}

$Version = $Tag.TrimStart('v')
$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"

if ($Mode -eq 'setup') {
    $Asset = "duplicate-document-cleaner-$Tag-windows-$Arch-setup.exe"
    $TempExe = Join-Path $env:TEMP $Asset
    Write-Host "Downloading $Asset..."
    Invoke-WebRequest -Uri "$BaseUrl/$Asset" -Headers $Headers -OutFile $TempExe -UseBasicParsing
    Write-Host "Launching installer..."
    Start-Process -FilePath $TempExe -Wait
    Remove-Item -LiteralPath $TempExe -Force -ErrorAction SilentlyContinue
    Write-Host "Finished running $Asset."
    return
}

if (-not $env:LOCALAPPDATA) {
    throw 'LOCALAPPDATA environment variable is unavailable.'
}

$AppDirName = 'Duplicate Document Cleaner'
$ExeName = 'duplicate-document-cleaner.exe'
$InstallDir = Join-Path (Join-Path $env:LOCALAPPDATA 'Programs') $AppDirName
$TargetExe = Join-Path $InstallDir $ExeName
$TempDownload = Join-Path $InstallDir "$ExeName.download"
$Asset = "duplicate-document-cleaner-$Tag-windows-$Arch-portable.exe"

New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
Write-Host "Downloading $Asset..."
Invoke-WebRequest -Uri "$BaseUrl/$Asset" -Headers $Headers -OutFile $TempDownload -UseBasicParsing

try {
    Move-Item -LiteralPath $TempDownload -Destination $TargetExe -Force
} catch {
    Remove-Item -LiteralPath $TempDownload -Force -ErrorAction SilentlyContinue
    throw "Close Duplicate Document Cleaner first, then run the installer again."
}

if ($env:APPDATA) {
    $ShortcutDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    $ShortcutPath = Join-Path $ShortcutDir "$AppDirName.lnk"
    New-Item -ItemType Directory -Path $ShortcutDir -Force | Out-Null
    $Shell = New-Object -ComObject WScript.Shell
    $Shortcut = $Shell.CreateShortcut($ShortcutPath)
    $Shortcut.TargetPath = $TargetExe
    $Shortcut.WorkingDirectory = $InstallDir
    $Shortcut.IconLocation = "$TargetExe,0"
    $Shortcut.Save()
}

$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DuplicateDocumentCleaner'
if (-not (Test-Path -LiteralPath $UninstallKey)) {
    New-Item -Path $UninstallKey -Force | Out-Null
}
New-ItemProperty -Path $UninstallKey -Name 'DisplayName' -Value $AppDirName -PropertyType String -Force | Out-Null
New-ItemProperty -Path $UninstallKey -Name 'DisplayVersion' -Value $Version -PropertyType String -Force | Out-Null
New-ItemProperty -Path $UninstallKey -Name 'Publisher' -Value 'honneground' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $UninstallKey -Name 'DisplayIcon' -Value "$TargetExe,0" -PropertyType String -Force | Out-Null
New-ItemProperty -Path $UninstallKey -Name 'InstallLocation' -Value $InstallDir -PropertyType String -Force | Out-Null
New-ItemProperty -Path $UninstallKey -Name 'UninstallString' -Value "`"$TargetExe`" --uninstall" -PropertyType String -Force | Out-Null
New-ItemProperty -Path $UninstallKey -Name 'NoModify' -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path $UninstallKey -Name 'NoRepair' -Value 1 -PropertyType DWord -Force | Out-Null

Write-Host "Installed Duplicate Document Cleaner $Tag ($Arch) to $InstallDir"
