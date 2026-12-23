# Installs Nawia on Windows. In PowerShell:
#
#   irm https://zorzalabs.github.io/nawia/install.ps1 | iex
#
# It downloads one program, checks that it arrived whole, puts it in
# %LOCALAPPDATA%\Programs\nawia, and adds that folder to your PATH. It needs no
# administrator. To remove Nawia again, delete that folder.
#
#   $env:NAWIA_VERSION      a version such as 1.0.0. The newest one by default.
#   $env:NAWIA_INSTALL_DIR  another folder for the program.
#   $env:NAWIA_DOWNLOAD     another address to download from, for tests.

# In a function, so that a script that was cut short runs nothing, and so that
# its settings don't stay behind in the window of the person who runs it.
function Install-Nawia {
  $ErrorActionPreference = 'Stop'
  # The progress bar makes downloads in Windows PowerShell many times slower.
  $ProgressPreference = 'SilentlyContinue'
  # Windows PowerShell 5 may start with versions that GitHub doesn't accept.
  [Net.ServicePointManager]::SecurityProtocol =
    [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $withRust = "with Rust installed, this builds Nawia on your computer:`n" +
    '      cargo install --git https://github.com/zorzalabs/nawia nawia'

  if ([Environment]::OSVersion.Platform -ne 'Win32NT') {
    throw "this script is for Windows`n`nhelp: on macOS and Linux, run`n" +
      '      curl -fsSL https://zorzalabs.github.io/nawia/install.sh | sh'
  }
  if (-not [Environment]::Is64BitOperatingSystem) {
    throw "there is no ready-made Nawia for 32-bit Windows`n`nhelp: $withRust"
  }

  # Windows on ARM runs this one too.
  $name = 'nawia-x86_64-pc-windows-msvc'
  $from = if ($env:NAWIA_DOWNLOAD) {
    $env:NAWIA_DOWNLOAD
  } elseif ($env:NAWIA_VERSION) {
    "https://github.com/zorzalabs/nawia/releases/download/v$($env:NAWIA_VERSION -replace '^v', '')"
  } else {
    'https://github.com/zorzalabs/nawia/releases/latest/download'
  }
  $folder = if ($env:NAWIA_INSTALL_DIR) {
    $env:NAWIA_INSTALL_DIR
  } else {
    Join-Path $env:LOCALAPPDATA 'Programs\nawia'
  }

  $work = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
  New-Item -ItemType Directory -Path $work | Out-Null
  try {
    Write-Host "Downloading $name"
    foreach ($file in "$name.zip", 'SHA256SUMS') {
      try {
        Invoke-WebRequest -UseBasicParsing -Uri "$from/$file" -OutFile (Join-Path $work $file)
      } catch {
        throw "could not download $from/$file`n`nhelp: check your connection and try again. " +
          "If the file is not there, look at`n" +
          "      https://github.com/zorzalabs/nawia/releases`n      or, $withRust"
      }
    }

    $line = Get-Content (Join-Path $work 'SHA256SUMS') |
      Where-Object { $_ -match "^[0-9a-f]{64} [ *]$([regex]::Escape($name))\.zip$" }
    $found = (Get-FileHash -Algorithm SHA256 (Join-Path $work "$name.zip")).Hash
    if (-not $line -or "$line".Substring(0, 64) -ne $found) {
      throw "the download is damaged: its checksum is not the one of the release`n`nhelp: try again"
    }

    Expand-Archive -Path (Join-Path $work "$name.zip") -DestinationPath $work
    $new = Join-Path $work "$name\nawia.exe"
    # Try it before it replaces one that works.
    $version = & $new --version
    if ($LASTEXITCODE -ne 0) {
      throw "the downloaded program doesn't start on this system`n`nhelp: $withRust"
    }

    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    try {
      Copy-Item -Force $new (Join-Path $folder 'nawia.exe')
    } catch {
      throw "could not write to $folder`n`nhelp: if Nawia is running, close it. " +
        'An editor with the Nawia extension runs it too'
    }
    Write-Host "Installed $version in $folder"
  } finally {
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
  }

  # For new windows, and for this one. The registry gives the text as it is,
  # with parts like %USERPROFILE% in it. The simpler calls would replace those.
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
  $path = [string] $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
  if (($path -split ';') -notcontains $folder) {
    $longer = if ($path) { "$($path.TrimEnd(';'));$folder" } else { $folder }
    $key.SetValue('Path', $longer, 'ExpandString')
    # This changes nothing, but it tells Windows that the variables are new.
    [Environment]::SetEnvironmentVariable('NAWIA_INSTALLED', $null, 'User')
    Write-Host 'Added it to your PATH. Terminals that are open already have to be opened again.'
  }
  $key.Close()
  if (($env:Path -split ';') -notcontains $folder) { $env:Path = "$env:Path;$folder" }

  Write-Host ''
  Write-Host 'Try it:  nawia repl'
}

try {
  Install-Nawia
} catch {
  Write-Host "error: $($_.Exception.Message)" -ForegroundColor Red
  # When it runs as a file, as in CI, the exit code has to say so. With
  # `irm | iex`, `exit` would close the window before anyone can read this.
  if ($PSCommandPath) { exit 1 }
}
