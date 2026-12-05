# Builds resources/template.apk: a minimal WebView wrapper that loads
# assets/www/index.html. Uses only the Android SDK that is preinstalled on
# GitHub's windows runners (aapt2 + d8) and the runner's JDK (javac).
# The desktop app later injects the user's files into this template's
# assets/www/ and signs the result, so this template stays unsigned.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$sdk = $env:ANDROID_HOME
if (-not $sdk) { $sdk = $env:ANDROID_SDK_ROOT }
if (-not $sdk) { throw "ANDROID_HOME / ANDROID_SDK_ROOT is not set" }

$btDir = Get-ChildItem (Join-Path $sdk "build-tools") -Directory |
    Sort-Object Name -Descending | Select-Object -First 1
$aapt2 = Join-Path $btDir.FullName "aapt2.exe"
$d8 = Join-Path $btDir.FullName "d8.bat"
$platDir = Get-ChildItem (Join-Path $sdk "platforms") -Directory |
    Sort-Object Name -Descending | Select-Object -First 1
$androidJar = Join-Path $platDir.FullName "android.jar"

Write-Host "build-tools: $($btDir.Name)"
Write-Host "platform:    $($platDir.Name)"
Write-Host "javac:       $(javac -version 2>&1)"

$work = Join-Path $root "template\build"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work, "$work\classes", "$work\dex", "$work\gen" | Out-Null

& $aapt2 compile --dir (Join-Path $root "template\res") -o "$work\compiled.zip"
if ($LASTEXITCODE -ne 0) { throw "aapt2 compile failed" }

& $aapt2 link -o "$work\template-nodex.apk" `
    -I $androidJar `
    --manifest (Join-Path $root "template\AndroidManifest.xml") `
    --java "$work\gen" `
    "$work\compiled.zip"
if ($LASTEXITCODE -ne 0) { throw "aapt2 link failed" }

$javaFiles = @()
$javaFiles += Get-ChildItem -Recurse (Join-Path $root "template\src") -Filter *.java | ForEach-Object { $_.FullName }
$javaFiles += Get-ChildItem -Recurse "$work\gen" -Filter R.java | ForEach-Object { $_.FullName }
& javac --release 8 -cp $androidJar -d "$work\classes" $javaFiles
if ($LASTEXITCODE -ne 0) { throw "javac failed" }

$classFiles = Get-ChildItem -Recurse "$work\classes" -Filter *.class | ForEach-Object { $_.FullName }
& $d8 --release --min-api 24 --lib $androidJar --output "$work\dex" $classFiles
if ($LASTEXITCODE -ne 0) { throw "d8 failed" }

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open("$work\template-nodex.apk", "Update")
try {
    $entry = $zip.CreateEntry("classes.dex")
    $stream = $entry.Open()
    try {
        $bytes = [System.IO.File]::ReadAllBytes("$work\dex\classes.dex")
        $stream.Write($bytes, 0, $bytes.Length)
    } finally {
        $stream.Close()
    }
} finally {
    $zip.Dispose()
}

$resDir = Join-Path $root "resources"
New-Item -ItemType Directory -Force $resDir | Out-Null
Copy-Item "$work\template-nodex.apk" (Join-Path $resDir "template.apk") -Force
$size = (Get-Item (Join-Path $resDir "template.apk")).Length
Write-Host "template.apk written: $size bytes"
if ($size -lt 1000) { throw "template.apk looks too small" }
