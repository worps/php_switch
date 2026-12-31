param([switch]$Test)
$ErrorActionPreference='Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    foreach ($tool in 'cargo','rustc') {
        if (!(Get-Command $tool -CommandType Application -ErrorAction SilentlyContinue)) {
            throw "Cannot find $tool on PATH. Install Rust and reopen the terminal."
        }
    }
    cargo build --release --locked
    if($LASTEXITCODE){throw 'Rust build failed'}
    $target=(cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory
    if (!(Test-Path php)){New-Item -ItemType Directory -Path php | Out-Null}
    if (!(Test-Path bin)){New-Item -ItemType Directory -Path bin | Out-Null}
    Copy-Item -LiteralPath "$target\release\php-switch.exe" -Destination . -Force
    Copy-Item -LiteralPath "$target\release\php.exe" -Destination bin -Force
    if ((rustc -vV) -match 'host: x86_64-pc-windows-gnu') {
        $loader=Get-ChildItem "$target\release\build\webview2-com-sys*\*\out\x64\WebView2Loader.dll","$target\release\build\webview2-com-sys*\out\x64\WebView2Loader.dll" -ErrorAction SilentlyContinue | Select-Object -First 1
        if(!$loader){throw 'Missing GNU WebView2 loader'}
        Copy-Item -LiteralPath $loader.FullName -Destination . -Force
    }
    if($Test){
        cargo test --release --locked
        if($LASTEXITCODE){throw 'Unit tests failed'}
        $app=Start-Process -FilePath '.\php-switch.exe' -ArgumentList '--self-test' -WindowStyle Hidden -Wait -PassThru
        Write-Output "Desktop self-test exit code: $($app.ExitCode)"
        if($app.ExitCode -ne 0){throw 'Desktop self-test failed'}
    }
} finally { Pop-Location }
