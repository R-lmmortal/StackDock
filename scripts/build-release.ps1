param([string]$OutputDirectory = ".")

$ErrorActionPreference = "Stop"
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $config = Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
    $version = $config.version
    $uiVersion = (Get-Content frontend/package.json -Raw | ConvertFrom-Json).version
    $metadata = cargo metadata --manifest-path src-tauri/Cargo.toml --no-deps --format-version 1 --locked
    if ($LASTEXITCODE -ne 0) { throw "Cargo metadata failed" }
    $crate = ($metadata | ConvertFrom-Json).packages[0]
    if ($version -ne $uiVersion -or $version -ne $crate.version) { throw "Package versions disagree" }
    if ($env:GITHUB_REF -like 'refs/tags/*' -and $env:GITHUB_REF -cne "refs/tags/v$version") {
        throw "Expected tag v$version"
    }

    $dest = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName
    $outputExe = Join-Path $dest "$($crate.name).exe"
    if (Get-Process -Name $crate.name -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $outputExe }) {
        throw "The destination executable is running. Choose another -OutputDirectory."
    }
    $tauriCmd = ".\frontend\node_modules\.bin\tauri.cmd"
    if (-not (Test-Path -LiteralPath $tauriCmd)) {
        pnpm --dir frontend install --frozen-lockfile
        if ($LASTEXITCODE -ne 0) { throw "Frontend install failed" }
    }
    & $tauriCmd build --bundles nsis -- --locked
    if ($LASTEXITCODE -ne 0) { throw "Tauri build failed ($LASTEXITCODE)" }

    $setupName = "$($config.productName)_$($version)_x64-setup.exe"
    $sources = @(
        "src-tauri\target\release\$($crate.name).exe"
        "src-tauri\target\release\bundle\nsis\$setupName"
        "frontend\dist\THIRD_PARTY_NOTICES.txt"
    )
    $hashes = foreach ($src in $sources) {
        $file = Copy-Item -LiteralPath $src -Destination $dest -PassThru -Force
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $($file.Name)"
    }
    $sumPath = Join-Path $dest "SHA256SUMS.txt"
    [IO.File]::WriteAllText($sumPath, (($hashes -join "`n") + "`n"), [Text.UTF8Encoding]::new($false))
    Write-Host "Release files in $dest"
    $hashes
} finally {
    Pop-Location
}
