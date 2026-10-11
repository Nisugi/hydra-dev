# The docs site, built here and handed to the clone of the public hydra
# repository beside this folder, at hydra-public: the guide (mdBook, from
# guide/) at the site's root, with its pictures drawn by the GUI's tests,
# and rustdoc for every crate under api/. This source repository is
# private; the public hydra holds the releases and this output, which
# GitHub Pages serves from its main branch. The script commits there and
# never pushes: that is the author's.
#
#   .\docs.ps1
#
# Rustdoc runs with warnings as errors, so a doc link that resolves to
# nothing stops the build here rather than ship.

$ErrorActionPreference = "Stop"
$hydra = $PSScriptRoot
$docs = Join-Path (Split-Path $hydra -Parent) "hydra-public"
$cargo = Join-Path $hydra "cargo-half.cmd"

if (-not (Test-Path (Join-Path $docs ".git"))) {
    throw "the public hydra repository is not cloned beside this folder: expected $docs"
}
if (-not (Get-Command mdbook -ErrorAction SilentlyContinue)) {
    throw "mdbook is not on the PATH: cargo install mdbook mdbook-tabs"
}

# The API reference.
$env:RUSTDOCFLAGS = "-D warnings"
& $cargo doc --workspace --no-deps
if ($LASTEXITCODE -ne 0) { throw "cargo doc failed" }

# The guide's pictures: the GUI's test scenes, written where the variable
# says. Without it those tests do nothing, so a plain cargo test never
# writes here.
$images = Join-Path $hydra "guide\src\images"
$env:HYDRA_GUIDE_IMAGES = $images
try {
    & $cargo test -p hydra-gui --lib guide_pictures -- --ignored
    if ($LASTEXITCODE -ne 0) { throw "the guide's pictures failed to draw" }
} finally {
    Remove-Item Env:HYDRA_GUIDE_IMAGES
}
# Two pictures are drawn by an integration test, as its snapshots.
foreach ($name in "bars", "orbs") {
    $from = Join-Path $hydra "crates\hydra-gui\tests\snapshots\$name.png"
    if (Test-Path $from) { Copy-Item $from (Join-Path $images "$name.png") -Force }
}

# The guide.
$book = Join-Path $hydra "target\guide"
mdbook build (Join-Path $hydra "guide") --dest-dir $book
if ($LASTEXITCODE -ne 0) { throw "mdbook build failed" }

# The clone's contents replaced, its .git kept: the guide at the root, the
# API reference under api/.
Get-ChildItem $docs -Force | Where-Object { $_.Name -ne ".git" } | Remove-Item -Recurse -Force
robocopy $book $docs /e /nfl /ndl /njh /njs | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed: $LASTEXITCODE" }
robocopy (Join-Path $hydra "target\doc") (Join-Path $docs "api") /e /nfl /ndl /njh /njs | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed: $LASTEXITCODE" }
# Pages serves every file as it is, nothing filtered as Jekyll would; and
# git keeps every line ending as the files were written.
New-Item -ItemType File -Path (Join-Path $docs ".nojekyll") -Force | Out-Null
Set-Content -Path (Join-Path $docs ".gitattributes") -Value "* -text" -Encoding ascii

$sha = (git -C $hydra rev-parse --short HEAD).Trim()
git -C $docs add -A
git -C $docs commit -q -m "Docs from hydra $sha"
if ($LASTEXITCODE -ne 0) {
    Write-Host "Nothing changed since the last build."
} else {
    Write-Host "Committed in $docs; it is yours to send up when ready."
}
