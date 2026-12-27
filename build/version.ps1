param([Parameter(Mandatory)][ValidateRange(1,65535)][int]$Patch)
$ErrorActionPreference='Stop'
$version="0.3.$Patch"
$root=Split-Path -Parent $PSScriptRoot
function Update-FlickVersion([string]$relative,[string]$pattern,[string]$replacement) {
    $path=Join-Path $root $relative
    $text=[IO.File]::ReadAllText($path)
    if ($text -notmatch $pattern) { throw "Version field missing in $relative" }
    [IO.File]::WriteAllText($path,($text -creplace $pattern,$replacement))
}
Update-FlickVersion 'rust/Cargo.toml' '(?m)^version = "0\.3\.\d+"' "version = ""$version"""
Update-FlickVersion 'rust/Cargo.lock' '(?m)(^name = "flick"\r?\nversion = ")0\.3\.\d+"' ('${1}'+$version+'"')
Update-FlickVersion 'rust/Flick.rc' '0,3,\d+,0' "0,3,$Patch,0"
Update-FlickVersion 'rust/Flick.rc' '"0\.3\.\d+"' """$version"""
Update-FlickVersion 'build/Flick-Rust.wxs' 'Version="0\.3\.\d+"' "Version=""$version"""
