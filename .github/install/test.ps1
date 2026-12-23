# Tests install.ps1 the way a person uses it, and runs a program with what was
# installed. It changes the PATH of the user, so it is for CI machines.
#
#   .github/install/test.ps1          the script and the release that are public
#   .github/install/test.ps1 FOLDER   the archives in this folder, before a release

param([string] $Folder)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '../..')

function Check($what, $ok) {
  if (-not $ok) { throw "failed: $what" }
  Write-Host "ok: $what"
}

# This same PowerShell, for a new window each time.
$shell = (Get-Process -Id $PID).Path
$page = 'https://zorzalabs.github.io/nawia'
$server = $null
try {
  if ($Folder) {
    $site = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
    Copy-Item -Recurse $Folder $site
    Copy-Item install/install.ps1 $site
    $page = 'http://127.0.0.1:8765'
    $env:NAWIA_DOWNLOAD = $page
    $server = Start-Process python -PassThru -WindowStyle Hidden -ArgumentList `
      '-m', 'http.server', '8765', '--bind', '127.0.0.1', '--directory', "`"$site`""
    foreach ($try in 1..50) {
      try { Invoke-WebRequest -UseBasicParsing "$page/SHA256SUMS" | Out-Null; break } catch { Start-Sleep -Milliseconds 200 }
    }
  }

  $install = "irm $page/install.ps1 | iex"
  $program = Join-Path $env:LOCALAPPDATA 'Programs\nawia\nawia.exe'
  $expected = (Get-Content examples/bank.out) -join "`n"

  # In the same window, right after the one line. `nawia` has to be found.
  $out = (& $shell -NoProfile -Command "$install; nawia run examples/bank.nwa") -join "`n"
  Write-Host $out
  Check 'the one line installs, and nawia is found at once' ($out.EndsWith($expected))
  Check 'the program is where it should be' (Test-Path $program)
  $out = (& $program run --wasm examples/bank.nwa) -join "`n"
  Check 'it runs a program as WebAssembly' ($out -eq $expected)

  & $shell -NoProfile -Command $install | Out-Null
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment')
  $path = $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
  $count = @($path -split ';' | Where-Object { $_ -eq (Split-Path $program) }).Count
  Check 'after a second time, the folder is on the PATH once' ($count -eq 1)

  if ($Folder) {
    $before = (Get-FileHash $program).Hash
    Add-Content (Join-Path $site 'nawia-x86_64-pc-windows-msvc.zip') 'damaged'
    $out = (& $shell -NoProfile -File install/install.ps1) -join "`n"
    Write-Host $out
    Check 'a damaged download is an error' ($LASTEXITCODE -eq 1 -and $out -match 'the download is damaged')
    Check 'and changes nothing' ((Get-FileHash $program).Hash -eq $before)
    Remove-Item (Join-Path $site '*.zip')
    $out = (& $shell -NoProfile -File install/install.ps1) -join "`n"
    Check 'a missing download says so' ($LASTEXITCODE -eq 1 -and $out -match 'could not download')
  }
} finally {
  if ($server) { Stop-Process -Id $server.Id -ErrorAction SilentlyContinue }
}
Write-Host 'All good'
# The last program that ran was meant to fail.
exit 0
