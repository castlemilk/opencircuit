# OpenCircuit installer for Windows 10 / 11 (x86_64)
# Usage:
#   irm https://raw.githubusercontent.com/castlemilk/opencircuit/main/scripts/install.ps1 | iex
$ErrorActionPreference = "Stop"

$Repo = "castlemilk/opencircuit"
$Version = if ($env:OPENCIRCUIT_VERSION) { $env:OPENCIRCUIT_VERSION.TrimStart("v") } else { "0.10.0-beta.1" }
$Tag = "v$Version"
$Archive = "opencircuit-v$Version-windows-x64.zip"
$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
$InstallRoot = if ($env:OPENCIRCUIT_INSTALL_DIR) { $env:OPENCIRCUIT_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "OpenCircuit\bin" }

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("opencircuit-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TmpDir | Out-Null

try {
    Write-Host "Installing OpenCircuit $Tag (windows-x64) into $InstallRoot..."
    $ZipPath = Join-Path $TmpDir $Archive
    Invoke-WebRequest -Uri "$BaseUrl/$Archive" -OutFile $ZipPath -UseBasicParsing

    try {
        $SumsPath = Join-Path $TmpDir "SHA256SUMS.txt"
        Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS.txt" -OutFile $SumsPath -UseBasicParsing
        $ExpectedLine = Select-String -Path $SumsPath -Pattern " $Archive$" | Select-Object -First 1
        if ($ExpectedLine) {
            $Expected = ($ExpectedLine.Line -split "\s+")[0].ToLower()
            $Actual = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLower()
            if ($Expected -ne $Actual) {
                throw "SHA-256 mismatch for $Archive (expected $Expected, got $Actual)"
            }
            Write-Host "Verified SHA-256 ($($Actual.Substring(0, 12))...)"
        }
    } catch {
        Write-Warning "Skipping SHA256SUMS verification: $_"
    }

    Expand-Archive -Path $ZipPath -DestinationPath $TmpDir -Force
    $SrcDir = Join-Path $TmpDir "opencircuit-v$Version-windows-x64"
    New-Item -ItemType Directory -Path $InstallRoot -Force | Out-Null

    foreach ($bin in @("opencircuit-desktop.exe", "opencircuit-engine.exe", "opencircuit-server.exe")) {
        Copy-Item -Path (Join-Path $SrcDir $bin) -Destination (Join-Path $InstallRoot $bin) -Force
    }

    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($UserPath -notlike "*$InstallRoot*") {
        [Environment]::SetEnvironmentVariable("Path", "$UserPath;$InstallRoot", "User")
        $env:Path = "$env:Path;$InstallRoot"
    }

    # Create Start Menu shortcut for OpenCircuit Studio
    try {
        $StartMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
        $WshShell = New-Object -ComObject WScript.Shell
        $Shortcut = $WshShell.CreateShortcut((Join-Path $StartMenu "OpenCircuit.lnk"))
        $Shortcut.TargetPath = Join-Path $InstallRoot "opencircuit-desktop.exe"
        $Shortcut.WorkingDirectory = $InstallRoot
        $Shortcut.Description = "OpenCircuit Hardware Studio"
        $Shortcut.Save()
    } catch {}

    Write-Host ""
    Write-Host "Installed OpenCircuit $Tag to $InstallRoot"
    Write-Host "  Desktop Studio: opencircuit-desktop.exe"
    Write-Host "  CLI & MCP:      opencircuit-engine.exe"
    Write-Host "  API Gateway:    opencircuit-server.exe"
} finally {
    Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
