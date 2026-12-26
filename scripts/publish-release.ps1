# Publie le code deja prepare pour FanCtl 1.3.0. A executer dans votre PowerShell local.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
function Git-Checked { & git @args; if ($LASTEXITCODE -ne 0) { throw "Git a echoue : $args" } }
$branch = git branch --show-current
if ($branch -ne 'main') { throw 'La branche courante doit etre main.' }
if ((git remote get-url origin) -ne 'https://github.com/nationalstaat/FanCtl.git') { throw 'Depot origin inattendu.' }
if (-not (Select-String -Path Cargo.toml -Pattern '^version = "1\.3\.0"$')) { throw 'Version inattendue.' }
Git-Checked fetch origin --tags
Git-Checked merge-base --is-ancestor origin/main HEAD
Git-Checked push --dry-run origin HEAD:main
if (git diff --cached --name-only) { throw 'Des changements sont deja indexes. Verifiez-les avant de publier.' }
if (git tag --list v1.3.0) { throw 'Le tag v1.3.0 existe deja. Ne pas le remplacer.' }
Git-Checked add -- Cargo.toml Cargo.lock README.md cpp/fanbridge.cpp cpp/fb_api.h cpp/fb_internal.hpp cpp/hardware.cpp cpp/nvml.cpp src/app.rs src/engine.rs src/main.rs src/tray.rs src/widgets.rs packaging/arch/PKGBUILD scripts/publish-release.ps1
Git-Checked diff --cached --check
Git-Checked diff --cached --stat
Git-Checked commit -m 'Release FanCtl 1.3.0: zone de notification Windows et controle GPU NVIDIA'
Git-Checked tag -a v1.3.0 -m 'FanCtl 1.3.0'
Git-Checked push --atomic origin HEAD:main refs/tags/v1.3.0
Write-Host 'Publication lancee : https://github.com/nationalstaat/FanCtl/actions'
