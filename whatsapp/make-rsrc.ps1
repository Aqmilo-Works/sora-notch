# Turns sora-wa.rc and ../telegram/sora-tg.rc into rsrc_windows_amd64.syso next to each, which go build links in
# (name and icon in Task Manager). Uses only the Windows SDK's rc.exe and MSVC's cvtres.exe. Run again after editing a .rc.
$ErrorActionPreference = 'Stop'
$rc = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\rc.exe" | Sort-Object FullName | Select-Object -Last 1
$cvtres = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC\*\bin\Hostx64\x64\cvtres.exe" | Select-Object -Last 1
if (-not $rc -or -not $cvtres) { throw 'rc.exe (Windows SDK) or cvtres.exe (MSVC Build Tools) not found.' }
foreach ($script in @((Join-Path $PSScriptRoot 'sora-wa.rc'), (Join-Path $PSScriptRoot '..\telegram\sora-tg.rc')) | Where-Object { Test-Path $_ }) {
  $dir = Split-Path $script -Parent
  # cvtres writes the .res path and the working folder into the .syso. Both run in a copy under a shared folder, so neither
  # the user name nor the project path ends up in the public repo.
  $name = [IO.Path]::GetFileNameWithoutExtension($script)
  $stage = Join-Path $env:PUBLIC "sora-rsrc\$name"
  Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force "$stage\w", "$stage\icons" | Out-Null
  Copy-Item $script "$stage\w\$name.rc"
  Copy-Item (Join-Path $dir '..\icons\icon.ico') "$stage\icons\icon.ico"
  $out = Join-Path $dir 'rsrc_windows_amd64.syso'
  $res = Join-Path $stage "$name.res"
  $script = "$stage\w\$name.rc"
  Push-Location "$stage\w"
  try {
    & $rc.FullName /nologo /fo $res $script; if ($LASTEXITCODE -ne 0) { throw "rc failed for $script" }
    $syso = Join-Path $stage 'rsrc_windows_amd64.syso'
    & $cvtres.FullName /nologo /machine:x64 "/out:$syso" $res; if ($LASTEXITCODE -ne 0) { throw "cvtres failed for $script" }
    # cvtres adds two "absolute" marker symbols (@comp.id, @feat.00) that Go's linker refuses ("sectnum < 0"): point them
    # at section 1 (.debug$S, which Go skips) with value 0. COFF symbol records are 18 bytes, aux records follow them.
    $b = [IO.File]::ReadAllBytes($syso)
    $table = [BitConverter]::ToUInt32($b, 8); $count = [BitConverter]::ToUInt32($b, 12); $i = 0
    while ($i -lt $count) {
      $o = $table + 18 * $i
      if ([BitConverter]::ToInt16($b, $o + 12) -eq -1) { for ($k = 8; $k -lt 12; $k++) { $b[$o + $k] = 0 }; $b[$o + 12] = 1; $b[$o + 13] = 0 }
      $i += 1 + $b[$o + 17]
    }
    [IO.File]::WriteAllBytes($out, $b)
  } finally { Pop-Location; Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue }
  "made $out"
}
