param([switch]$Test,[switch]$WithModels,[switch]$Package,[switch]$Offline)
$ErrorActionPreference = 'Stop'
$base=Split-Path -Parent $PSScriptRoot
Push-Location $base
try {
    if (Test-Path .tools/cargo/bin/cargo.exe) {
        $env:CARGO_HOME="$base\.tools\cargo"
        $env:RUSTUP_HOME="$base\.tools\rustup"
        $env:PATH="$env:CARGO_HOME\bin;$env:PATH"
    }
    if (Test-Path .tools/mingw/bin/windres.exe) {
        $env:PATH="$base\.tools\mingw\bin;$env:PATH"
    }
    $sys=rustc --print sysroot
    if ($LASTEXITCODE -ne 0 -or !(rustc -vV | Select-String 'host: x86_64-pc-windows-gnu')) {
        throw 'Use Rust x86_64-pc-windows-gnu'
    }
    $env:PATH="$sys\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:PATH"
    $env:CARGO_ENCODED_RUSTFLAGS=@(
        '-Clink-self-contained=yes','-Cdlltool=llvm-dlltool.exe','-Clinker=ld.lld.exe','-Clinker-flavor=ld',
        "--remap-path-prefix=$env:USERPROFILE=/user","--remap-path-prefix=$base=/flick"
    ) -join [char]31
    $env:CARGO_BUILD_JOBS='5'
    $flags=@('--locked','--release')
    if ($Offline) {$flags+='--offline'}
    Set-Location rust
    $out=New-Item -ItemType Directory -Force "$base\dist\Rust"
    $pack="$base\dist\Flick-Offline-EN-RU.zip"
    if ($Package -or $WithModels) {
        if (!(Test-Path -LiteralPath $pack)) {
            if ($Offline) {throw 'Offline build requires dist/Flick-Offline-EN-RU.zip'}
            curl.exe -fsSL --retry 3 -o $pack https://github.com/SheraInf/Flick/releases/download/v0.3.0/Flick-Offline-EN-RU.zip
            if ($LASTEXITCODE) {throw 'Language pack download failed'}
        }
        if ((Get-FileHash -LiteralPath $pack).Hash -ne '06d5fc4276e6395a2878d4b98d58b5b5fd7a65aa67b683120f0d09ad85ea462e') {throw 'Language pack SHA-256 mismatch'}
    }
    if ($WithModels -and !(Test-Path "$out\Offline\python.exe")) {
        if (Test-Path ../dist/Flick-Offline-EN-RU.zip) {
            Expand-Archive -LiteralPath ../dist/Flick-Offline-EN-RU.zip -DestinationPath $out
        } else {throw 'Place the language pack in dist/Rust/Offline'}
    }
    if ($Test) {
        cargo test @flags
        if ($LASTEXITCODE) {throw 'Tests failed'}
        if ($WithModels) {
            cargo test @flags -- --ignored windows_ocr_ real_models --nocapture --test-threads=1
            if ($LASTEXITCODE) {throw 'Offline model or OCR check failed'}
        }
    }
    cargo build @flags --bin Flick
    if ($LASTEXITCODE) {throw 'Rust build failed'}
    Copy-Item -LiteralPath target/release/Flick.exe -Destination $out
    if (!$Package) {return}
    $lock=cargo metadata --offline --locked --format-version 1 --filter-platform x86_64-pc-windows-gnu
    if ($LASTEXITCODE) {throw 'Cannot enumerate packages'}
    $deps=($lock | ConvertFrom-Json -AsHashtable -Depth 100).packages
    $notices=[System.Text.StringBuilder]::new()
    [void]$notices.AppendLine("Flick Rust · third party notices")
    [void]$notices.AppendLine((Get-Content ../src/Assets/LUCIDE-LICENSE -Raw))
    foreach($dep in $deps | Sort-Object name,version) {
        if (!$dep.source) {continue}
        [void]$notices.AppendLine("`n$($dep.name) $($dep.version)   $($dep.license)   https://crates.io/crates/$($dep.name)/$($dep.version)")
        $path=Split-Path -Parent $dep.manifest_path
        foreach($file in Get-ChildItem -LiteralPath $path -File | Where-Object Name -Match '^(license|copying|notice)([._-].*)?$') {
            [void]$notices.AppendLine([IO.File]::ReadAllText($file.FullName))
        }
    }
    [IO.File]::WriteAllText("$out\NOTICES.txt",$notices.ToString())
    # Generate a trusted uninstall list only from verified distribution files.
    New-Item -ItemType Directory -Force "$base\.tools" | Out-Null
    $manifest="$base\.tools\installed-files.txt"
    $list=[Text.StringBuilder]::new()
    [void]$list.AppendLine((Get-FileHash "$out\NOTICES.txt").Hash+'  NOTICES.txt')
    $zip=[IO.Compression.ZipFile]::OpenRead($pack)
    try {
        foreach($entry in $zip.Entries) {
            if (!$entry.Name) {continue}
            $relative=$entry.FullName.Replace('\','/')
            if (!$relative.StartsWith('Offline/')) {throw "Invalid language pack path"}
            $stream=$entry.Open()
            try {$hash=(Get-FileHash -InputStream $stream).Hash} finally {$stream.Dispose()}
            [void]$list.AppendLine($hash+'  '+$relative)
        }
    } finally {$zip.Dispose()}
    [IO.File]::WriteAllText($manifest,$list.ToString())
    $env:FLICK_FILE_LIST=$manifest
    try {
        cargo build @flags --bin Uninstall
        if ($LASTEXITCODE) {throw 'Uninstall build failed'}
    } finally {Remove-Item Env:FLICK_FILE_LIST}
    Copy-Item -LiteralPath target/release/Uninstall.exe -Destination $out
    Set-Location $base
    if (Test-Path .tools/sdk/dotnet.exe) {
        $env:DOTNET_ROOT=(Resolve-Path .tools/sdk)
        $env:PATH="$env:DOTNET_ROOT;$env:PATH"
    }
    $env:DOTNET_ROLL_FORWARD='Major'
    $wixArgs=@('build','build/Flick-Rust.wxs','-arch','x64','-out','dist/Flick-Rust-Setup-x64.msi','-pdbtype','none','-intermediateFolder','.tools/msiRust')
    if ($env:FLICK_WIX_DLL) {dotnet $env:FLICK_WIX_DLL @wixArgs}
    elseif (Test-Path .tools/wix/wix.exe) {& .tools/wix/wix.exe @wixArgs}
    else {wix @wixArgs}
    if($LASTEXITCODE){throw 'WiX failed'}
    tar.exe -a -cf dist/Flick-Rust-Portable-x64.zip -C dist/Rust Flick.exe Uninstall.exe NOTICES.txt
    if ($LASTEXITCODE){throw 'Portable archive failed'}
    # Reuse the original zip entries. Never publish a working Offline directory.
    $full="$base\dist\Flick-Rust-Portable-Offline-x64.zip"
    Copy-Item -LiteralPath $pack -Destination $full -Force
    $zip=[IO.Compression.ZipFile]::Open($full,[IO.Compression.ZipArchiveMode]::Update)
    try {
        foreach ($name in 'Flick.exe','Uninstall.exe','NOTICES.txt'){
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,"$out\$name",$name)
        }
    } finally {$zip.Dispose()}
    tar.exe -a -cf dist/Flick-Rust-Source.zip .github/workflows/windows.yml .gitignore rust/.gitignore rust/src rust/build.rs rust/Flick.rc rust/Cargo.toml rust/Cargo.lock build/Flick-Rust.wxs build/rust.ps1 build/check-tray.ps1 build/version.ps1 src/Assets src/app.manifest src/Extras/translate_local.py README.md README.ru.md docs/flick-ru.png docs/flick-en.png docs/radial-menu-ru.gif docs/radial-menu-en.gif ROADMAP.md RUST.md
    if ($LASTEXITCODE){throw 'Source archive failed'}
    Get-FileHash dist/Flick-Rust-Portable-x64.zip,dist/Flick-Rust-Portable-Offline-x64.zip,dist/Flick-Rust-Source.zip,dist/Flick-Offline-EN-RU.zip,dist/Flick-Rust-Setup-x64.msi,dist/Rust/Flick.exe,dist/Rust/Uninstall.exe,dist/Rust/NOTICES.txt | ForEach-Object {"$($_.Hash)  $([IO.Path]::GetFileName($_.Path))"} | Set-Content -Encoding ascii dist/SHA256-Rust.txt
} finally { Pop-Location }
