param([string]$Source='D:\wamp64\bin\php', [string[]]$Versions=@('8.0.30','8.1.33','8.2.29'))
$ErrorActionPreference='Stop'
$root=Join-Path $PSScriptRoot '..\php'
foreach ($version in $Versions) {
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid version' }
    $from=Join-Path $Source "php$version"
    $to=Join-Path $root "php$version"
    if (Test-Path -LiteralPath $to) {throw "Already exists: $to"}
    if (!(Test-Path -LiteralPath "$from\php.exe")) { throw "Not found: $from" }
    New-Item -ItemType Directory -Path $to | Out-Null
    Get-ChildItem -LiteralPath $from | Where-Object { $_.Name -notin @('php.ini','phpForApache.ini','wampserver.conf') } | Copy-Item -Destination $to -Recurse
    $ini=(Get-Content -Raw -LiteralPath "$to\php.ini-development") -replace '(?m)^;extension_dir = "ext"','extension_dir = "ext"'
    $ini=$ini -replace '(?m)^;extension=(curl|fileinfo|gd|intl|mbstring|exif|mysqli|openssl|pdo_mysql|pdo_sqlite|sockets|sqlite3|zip)\s*$','extension=$1'
    [IO.File]::WriteAllText("$to\php.ini",$ini,[Text.Encoding]::ASCII)
    & "$to\php.exe" -c "$to\php.ini" -r 'echo PHP_VERSION, " ", ini_get("extension_dir"), " / ", count(get_loaded_extensions()), " modules", PHP_EOL;'
}
