# Create or update the GitHub release for rig2d and attach the windows zip.
# The token comes from git's credential store and is never printed.
$ErrorActionPreference = 'Stop'

$repo     = 'tanhieuno41/rig2d-rs'
$tag      = 'v0.2.0'
$zip      = "$env:TEMP\rig2d-0.2.0-windows-x64.zip"
$bodyFile = "$env:TEMP\rel-body.md"

# --- token -----------------------------------------------------------------
$credIn = Join-Path $env:TEMP 'cred-in.txt'
Set-Content -LiteralPath $credIn -Value ("protocol=https`nhost=github.com`n") -NoNewline -Encoding ascii
# git reads its query from stdin, so go through cmd, which can redirect a file.
$raw = cmd /c "git credential fill < `"$credIn`" 2>&1" | Out-String
Remove-Item -LiteralPath $credIn -ErrorAction SilentlyContinue
if ($raw -notmatch 'password=(\S+)') { throw 'no stored GitHub credential' }
$token = $Matches[1].Trim()

$h = @{ Authorization = "token $token"; 'User-Agent' = 'rig2d'; Accept = 'application/vnd.github+json' }

function Show-Failure($what, $err) {
    $code = $null
    try { $code = $err.Exception.Response.StatusCode.value__ } catch { }
    $text = $err.ErrorDetails.Message
    if (-not $text) {
        try {
            $stream = $err.Exception.Response.GetResponseStream()
            $text = (New-Object System.IO.StreamReader($stream)).ReadToEnd()
        } catch { }
    }
    if ($text -and $text.Length -gt 500) { $text = $text.Substring(0, 500) + '...' }
    Write-Output "$what failed (HTTP $code): $text"
}

try {
    $me = Invoke-RestMethod -Uri 'https://api.github.com/user' -Headers $h
    Write-Output "authenticated as $($me.login)"
} catch { Show-Failure 'auth' $_; exit 1 }

# --- release ---------------------------------------------------------------
$bodyText = [System.IO.File]::ReadAllText($bodyFile)
$payload = @{
    tag_name   = $tag
    name       = "rig2d $tag"
    body       = [string]$bodyText
    draft      = $false
    prerelease = $false
} | ConvertTo-Json -Depth 2

$existing = $null
try { $existing = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases/tags/$tag" -Headers $h } catch { }

try {
    if ($existing) {
        $release = Invoke-RestMethod -Method Patch -Uri "https://api.github.com/repos/$repo/releases/$($existing.id)" -Headers $h -Body $payload -ContentType 'application/json'
        Write-Output "updated release $($release.id)"
    } else {
        $release = Invoke-RestMethod -Method Post -Uri "https://api.github.com/repos/$repo/releases" -Headers $h -Body $payload -ContentType 'application/json'
        Write-Output "created release $($release.id)"
    }
} catch { Show-Failure 'release' $_; exit 1 }

# --- asset -----------------------------------------------------------------
$assetName = Split-Path $zip -Leaf
foreach ($a in $release.assets) {
    if ($a.name -eq $assetName) {
        try {
            Invoke-RestMethod -Method Delete -Uri "https://api.github.com/repos/$repo/releases/assets/$($a.id)" -Headers $h | Out-Null
            Write-Output "removed old $assetName"
        } catch { Show-Failure 'delete asset' $_ }
    }
}

try {
    $asset = Invoke-RestMethod -Method Post `
        -Uri "https://uploads.github.com/repos/$repo/releases/$($release.id)/assets?name=$assetName" `
        -Headers $h -ContentType 'application/zip' -InFile $zip
    Write-Output "uploaded $($asset.name) ($([math]::Round($asset.size/1MB,2)) MB)"
} catch { Show-Failure 'upload' $_; exit 1 }

Write-Output "url: $($release.html_url)"
