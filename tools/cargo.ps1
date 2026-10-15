# Build helper.
#
# The gnu toolchain's `dlltool` cannot build the import libraries that a few
# native crates need, so the MSVC toolchain (Visual Studio 2022 is installed)
# is used for the GUI. Override with: .\tools\cargo.ps1 +<toolchain> test
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
Set-Location (Join-Path $PSScriptRoot "..")
if ($args.Count -gt 0 -and $args[0] -like "+*") {
    cargo @args 2>&1 | ForEach-Object { "$_" }
} else {
    cargo "+stable-x86_64-pc-windows-msvc" @args 2>&1 | ForEach-Object { "$_" }
}
exit $LASTEXITCODE
