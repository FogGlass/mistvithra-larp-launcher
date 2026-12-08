# Push that survives the flaky path to github.com.
#
# This network resolves github.com to an address that intermittently refuses
# connections ("Recv failure: Connection was reset"), while api.github.com and
# uploads.github.com stay reachable. A plain `git push` then fails, and pushing
# the same content through the REST API used to leave the repository with a
# *different* commit id, so the local clone and origin disagreed forever.
#
# This script tries three transports in order and never leaves a divergence:
#   1. plain `git push`
#   2. `git push` through the local proxy (Bettbox/Clash on 127.0.0.1:7890)
#   3. the Git Data API, rebuilding the exact same commit object (same tree,
#      parents, author, committer and message), so the resulting SHA equals the
#      local HEAD instead of approximating it
#
# Usage: pwsh -File scripts/push.ps1 [-Branch main] [-Remote origin]
param(
  [string]$Branch = 'main',
  [string]$Remote = 'origin',
  [string]$Proxy = $(if ($env:GIT_PROXY) { $env:GIT_PROXY } else { 'http://127.0.0.1:7890' })
)

$ErrorActionPreference = 'Stop'
# Work from the repository that contains the current directory (or the script).
$root = (& git rev-parse --show-toplevel 2>$null)
if (-not $root) { $root = (& git -C $PSScriptRoot rev-parse --show-toplevel 2>$null) }
if (-not $root) { throw 'scripts/push.ps1 must run inside the git repository' }
Push-Location ($root.Trim())
$env:GIT_TERMINAL_PROMPT = '0'

function Invoke-Git([string[]]$Arguments) {
  $output = & git @Arguments 2>&1
  return [pscustomobject]@{ Code = $LASTEXITCODE; Output = ($output -join "`n").Trim() }
}

function Get-Remote([string]$Url) {
  $cred = ("protocol=https`nhost=github.com`n`n" | git credential fill) 2>$null
  $token = ($cred | Where-Object { $_ -like 'password=*' }) -replace '^password=', ''
  if (-not $token) { throw 'no GitHub credential available' }
  return [pscustomobject]@{
    Token   = $token
    Headers = @{
      Authorization          = "Bearer $token"
      Accept                 = 'application/vnd.github+json'
      'User-Agent'           = 'Mistvithra-LARPCITY-Launcher'
      'X-GitHub-Api-Version' = '2022-11-28'
    }
    Api     = $Url
  }
}

$remoteUrl = (Invoke-Git @('remote', 'get-url', $Remote)).Output
if ($remoteUrl -notmatch 'github\.com[/:](?<owner>[^/]+)/(?<repo>[^/.]+)') {
  throw "not a github remote: $remoteUrl"
}
$api = "https://api.github.com/repos/$($Matches['owner'])/$($Matches['repo'])"
$gh = Get-Remote $api

$localHead = (Invoke-Git @('rev-parse', 'HEAD')).Output
$localTree = (Invoke-Git @('rev-parse', 'HEAD^{tree}')).Output
$status = (Invoke-Git @('status', '--porcelain')).Output
if ($status) {
  Write-Host 'working tree is dirty; commit before pushing' -ForegroundColor Yellow
  exit 1
}

# --- what does origin actually have? ---------------------------------------
# NOTE: PowerShell variable names are case-insensitive, so $remote would clobber
# the [string]$Remote parameter. Keep every API value under a distinct name.
$branchInfo = $null
try {
  $branchInfo = Invoke-RestMethod -Uri "$api/branches/$Branch" -Headers $gh.Headers -TimeoutSec 45
} catch {
  Write-Host "cannot read remote branch ($($_.Exception.Response.StatusCode.value__))" -ForegroundColor Yellow
}
$remoteHead = if ($branchInfo) { $branchInfo.commit.sha } else { '' }
$remoteTree = if ($branchInfo) { $branchInfo.commit.commit.tree.sha } else { '' }

if ($remoteHead -eq $localHead) {
  Write-Host "already up to date: $($localHead.Substring(0, 7))" -ForegroundColor Green
  Pop-Location; exit 0
}

# Same content, different commit object: repair the divergence instead of
# generating yet another commit.
if ($remoteTree -and $remoteTree -eq $localTree) {
  Write-Host "remote has the same tree at $($remoteHead.Substring(0, 7)); pointing $Branch at $($localHead.Substring(0, 7))"
  $null = Invoke-RestMethod -Uri "$api/git/refs/heads/$Branch" -Method Patch -Headers $gh.Headers `
    -Body (@{ sha = $localHead; force = $true } | ConvertTo-Json) -ContentType 'application/json' -TimeoutSec 60
  Write-Host 'divergence repaired' -ForegroundColor Green
  Pop-Location; exit 0
}

# --- transport 1: direct ----------------------------------------------------
Write-Host 'push: direct'
$r = Invoke-Git @('push', $Remote, $Branch)
if ($r.Code -eq 0) { Write-Host 'push: ok (direct)' -ForegroundColor Green; Pop-Location; exit 0 }
Write-Host "  failed: $(($r.Output -split "`n")[0])" -ForegroundColor DarkYellow

# --- transport 2: local proxy ----------------------------------------------
$proxyPort = if ($Proxy -match ':(\d+)') { [int]$Matches[1] } else { 0 }
$proxyUp = $proxyPort -gt 0 -and (Get-NetTCPConnection -State Listen -LocalPort $proxyPort -ErrorAction SilentlyContinue)
if ($proxyUp) {
  Write-Host "push: via proxy $Proxy"
  $r = Invoke-Git @('-c', "http.https://github.com/.proxy=$Proxy", 'push', $Remote, $Branch)
  if ($r.Code -eq 0) { Write-Host 'push: ok (proxy)' -ForegroundColor Green; Pop-Location; exit 0 }
  Write-Host "  failed: $(($r.Output -split "`n")[0])" -ForegroundColor DarkYellow
} else {
  Write-Host "push: proxy $Proxy not listening, skipping" -ForegroundColor DarkYellow
}

# --- transport 3: Git Data API with the identical commit object ------------
Write-Host 'push: Git Data API (identical commit)'
$parentCheck = Invoke-Git @('merge-base', '--is-ancestor', $remoteHead, $localHead)
if ($parentCheck.Code -ne 0) {
  Write-Host "remote $($remoteHead.Substring(0,7)) is not an ancestor of HEAD; rebase first:" -ForegroundColor Red
  Write-Host "  git fetch $Remote; git rebase $Remote/$Branch"
  Pop-Location; exit 1
}
if ((Invoke-Git @('rev-parse', 'HEAD^')).Output -ne $remoteHead) {
  Write-Host 'HEAD is not directly on top of origin; use the two commands above' -ForegroundColor Red
  Pop-Location; exit 1
}

# Upload only the blobs that differ, on top of the remote tree.
$changed = (Invoke-Git @('diff', '--name-only', "$remoteHead..HEAD")).Output -split "`n" | Where-Object { $_ }
$utf8 = New-Object System.Text.UTF8Encoding($false, $true)
$entries = New-Object System.Collections.Generic.List[object]
foreach ($file in $changed) {
  $path = Join-Path $root ($file -replace '/', '\')
  if (-not (Test-Path $path)) { throw "missing $file" }
  $text = $utf8.GetString([System.IO.File]::ReadAllBytes($path))
  if ($text.Contains([char]0)) { throw "binary file would be corrupted by the API path: $file" }
  $entries.Add([pscustomobject]@{
    path = $file; mode = '100644'; type = 'blob'; content = $text.Replace("`r`n", "`n")
  })
}
Write-Host "  uploading $($entries.Count) changed file(s)"
$tree = Invoke-RestMethod -Uri "$api/git/trees" -Method Post -Headers $gh.Headers `
  -Body (@{ base_tree = $remoteTree; tree = $entries } | ConvertTo-Json -Depth 6 -Compress) `
  -ContentType 'application/json' -TimeoutSec 180
if ($tree.sha -ne $localTree) { throw "rebuilt tree $($tree.sha) != local $localTree" }

$commit = Invoke-RestMethod -Uri "$api/git/commits" -Method Post -Headers $gh.Headers `
  -Body (@{
    message   = ((Invoke-Git @('log', '-1', '--pretty=%B')).Output + "`n")
    tree      = $localTree
    parents   = @($remoteHead)
    author    = @{
      name  = (Invoke-Git @('log', '-1', '--pretty=%an')).Output
      email = (Invoke-Git @('log', '-1', '--pretty=%ae')).Output
      date  = (Invoke-Git @('log', '-1', '--pretty=%aI')).Output
    }
    committer = @{
      name  = (Invoke-Git @('log', '-1', '--pretty=%cn')).Output
      email = (Invoke-Git @('log', '-1', '--pretty=%ce')).Output
      date  = (Invoke-Git @('log', '-1', '--pretty=%cI')).Output
    }
  } | ConvertTo-Json -Depth 5 -Compress) -ContentType 'application/json' -TimeoutSec 120
if ($commit.sha -ne $localHead) {
  throw "API produced $($commit.sha) instead of $localHead - refusing to move the branch"
}

$null = Invoke-RestMethod -Uri "$api/git/refs/heads/$Branch" -Method Patch -Headers $gh.Headers `
  -Body (@{ sha = $localHead; force = $true } | ConvertTo-Json) -ContentType 'application/json' -TimeoutSec 60
Write-Host "push: ok (api, identical commit $($localHead.Substring(0,7)))" -ForegroundColor Green
Pop-Location
exit 0
