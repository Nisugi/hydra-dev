# The docs site, built here and handed to the clone of the public hydra
# repository beside this folder, at hydra-public: rustdoc for every crate,
# an index page naming them, and the guide. This source repository is
# private, as hydra-dev; the public hydra holds the releases and this
# output, which GitHub Pages serves from its main branch. The script
# commits there and never pushes: the push is the author's.
#
#   .\docs.ps1
#
# Rustdoc runs with warnings as errors, so a doc link that resolves to
# nothing stops the build here rather than ship.

$ErrorActionPreference = "Stop"
$hydra = $PSScriptRoot
$docs = Join-Path (Split-Path $hydra -Parent) "hydra-public"

if (-not (Test-Path (Join-Path $docs ".git"))) {
    throw "the public hydra repository is not cloned beside this folder: expected $docs"
}

$env:RUSTDOCFLAGS = "-D warnings"
& (Join-Path $hydra "cargo-half.cmd") doc --workspace --no-deps
if ($LASTEXITCODE -ne 0) { throw "cargo doc failed" }

$built = Join-Path $hydra "target\doc"
$sha = (git -C $hydra rev-parse --short HEAD).Trim()

# Rustdoc writes one folder per crate and no page at the root.
$crates = Get-ChildItem $built -Directory |
    Where-Object { Test-Path (Join-Path $_.FullName "index.html") } |
    Sort-Object Name
$items = ($crates | ForEach-Object { "  <li><a href=`"$($_.Name)/index.html`">$($_.Name)</a></li>" }) -join "`n"
$guideLink = ""
if (Test-Path (Join-Path $hydra "guide")) {
    $guideLink = "<p><a href=`"guide/index.html`">The guide</a>: how Hydra is used.</p>"
}
@"
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Hydra docs</title>
<style>body{font:16px/1.5 system-ui,sans-serif;max-width:40rem;margin:2rem auto;padding:0 1rem}</style>
<h1>Hydra</h1>
<p>A multi-session GemStone IV client. These pages are built from Hydra's source at <code>$sha</code>.</p>
<p><a href="https://github.com/Nisugi/hydra/releases">Downloads</a>: every release, for Windows, macOS and Linux. The phone app is on TestFlight.</p>
$guideLink
<h2>API reference</h2>
<p>Rustdoc for every crate, lowest first in the table of crates in each one's own page.</p>
<ul>
$items
</ul>
</html>
"@ | Set-Content -Path (Join-Path $built "index.html") -Encoding utf8

# The clone's contents replaced, its .git kept.
Get-ChildItem $docs -Force | Where-Object { $_.Name -ne ".git" } | Remove-Item -Recurse -Force
robocopy $built $docs /e /nfl /ndl /njh /njs | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed: $LASTEXITCODE" }
if (Test-Path (Join-Path $hydra "guide")) {
    robocopy (Join-Path $hydra "guide") (Join-Path $docs "guide") /e /nfl /ndl /njh /njs | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy failed: $LASTEXITCODE" }
}
# Pages serves every file as it is, nothing filtered as Jekyll would; and
# git keeps every line ending as rustdoc wrote it.
New-Item -ItemType File -Path (Join-Path $docs ".nojekyll") -Force | Out-Null
Set-Content -Path (Join-Path $docs ".gitattributes") -Value "* -text" -Encoding ascii

git -C $docs add -A
git -C $docs commit -q -m "Docs from hydra $sha"
if ($LASTEXITCODE -ne 0) {
    Write-Host "Nothing changed since the last build."
} else {
    Write-Host "Committed in $docs. Push it when ready: git -C $docs push"
}
