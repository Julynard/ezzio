<#
.SYNOPSIS
  Mirror the Ezzio repo from WSL to a Windows folder for building.

.DESCRIPTION
  Windows builds run from a Windows path, never from \\wsl.localhost
  (slow, and file watching fails there). Build output, dependencies and
  git data are not copied.

.EXAMPLE
  .\scripts\win-sync.ps1 -WslUser dev
  .\scripts\win-sync.ps1 -WslUser dev -Distro Ubuntu -RepoPath personal/ezzio -Target C:\dev\ezzio
#>
param(
  [Parameter(Mandatory = $true)][string]$WslUser,
  [string]$Distro = "Ubuntu",
  [string]$RepoPath = "personal/ezzio",
  [string]$Target = "C:\dev\ezzio"
)

$source = "\\wsl.localhost\$Distro\home\$WslUser\" + ($RepoPath -replace '/', '\')
if (-not (Test-Path $source)) {
  Write-Error "Not found: $source (is WSL running and the path right?)"
  exit 1
}

robocopy $source $Target /MIR /XD target node_modules dist .git .superpowers /NFL /NDL /NJH /NP
# robocopy exit codes 0-7 mean success; 8 and above mean failure.
if ($LASTEXITCODE -ge 8) { exit $LASTEXITCODE }
Write-Host "Synced $source -> $Target"
exit 0
