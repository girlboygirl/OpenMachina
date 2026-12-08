# Creates the OpenMachina keyboard loopback through Windows MIDI Services.
#
# Requirements:
#   - Windows 11 25H2 (build 26200) or later
#   - Windows MIDI Services Tools from https://aka.ms/midireleases
#
# Run from an elevated PowerShell window. The loopback is saved to the MIDI
# service configuration, so it survives reboots and does not need this script
# again.

[CmdletBinding()]
param(
    [string]$Name = "OpenMachina Keyboard",
    [string]$UniqueIdentifier = "OpenMachinaKeyboard"
)

$ErrorActionPreference = "Stop"

function Find-MidiConsole {
    $command = Get-Command midi.exe -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    foreach ($candidate in @(
        (Join-Path $env:ProgramFiles "Windows MIDI Services\midi.exe"),
        (Join-Path ${env:ProgramFiles(x86)} "Windows MIDI Services\midi.exe"),
        (Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps\midi.exe")
    )) {
        if (Test-Path $candidate) { return $candidate }
    }
    return $null
}

$midi = Find-MidiConsole
if (-not $midi) {
    Write-Host "Windows MIDI Services Tools are not installed." -ForegroundColor Yellow
    Write-Host "Install 'Windows MIDI Services Tools' from https://aka.ms/midireleases,"
    Write-Host "then run this script again."
    exit 1
}

$principal = New-Object Security.Principal.WindowsPrincipal(
    [Security.Principal.WindowsIdentity]::GetCurrent()
)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Host "Saving a loopback writes to the Windows MIDI Services configuration." -ForegroundColor Yellow
    Write-Host "Open an elevated PowerShell window and run this script again."
    exit 1
}

$endpointA = "$Name (A)"
$existing = (& $midi loopback list 2>&1 | Out-String)
if ($existing -match [regex]::Escape($endpointA)) {
    Write-Host "Loopback '$Name' already exists."
    Write-Host "Point OpenMachina's Keyboard output at '$endpointA'."
    exit 0
}

& $midi loopback create `
    --root-name $Name `
    --unique-identifier $UniqueIdentifier `
    --save-to-config

if ($LASTEXITCODE -ne 0) {
    Write-Host "Loopback creation failed." -ForegroundColor Red
    Write-Host "Check that the MIDI service is running and that the Windows MIDI Services"
    Write-Host "Transports package from the same release is installed."
    exit $LASTEXITCODE
}

& $midi loopback list

Write-Host ""
Write-Host "Next steps:"
Write-Host "  1. OpenMachina Settings -> Keyboard output = '$endpointA'"
Write-Host "  2. Live Preferences -> Link, Tempo & MIDI"
Write-Host "  3. Enable Track and MPE on '$Name (B)', leave Remote and Sync off"
