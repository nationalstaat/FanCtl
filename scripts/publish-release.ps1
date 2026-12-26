# Publie le code deja prepare pour FanCtl 1.2.0. A executer dans votre PowerShell local.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
function Git-Checked { & git @args; if ($LASTEXITCODE -ne 0) { throw "Git a echoue : $args" } }
$branch = git branch --show-current
if ($branch -ne 'main') { throw 'La branche courante doit etre main.' }
if ((git remote get-url origin) -ne 'https://github.com/nationalstaat/FanCtl.git') { throw 'Depot origin inattendu.' }
if (-not (Select-String -Path Cargo.toml -Pattern '^version = "1\.2\.0"$')) { throw 'Version inattendue.' }
Git-Checked fetch origin --tags
Git-Checked merge-base --is-ancestor origin/main HEAD
Git-Checked push --dry-run origin HEAD:main
if (git diff --cached --name-only) { throw 'Des changements sont deja indexes. Verifiez-les avant de publier.' }
if (git tag --list v1.2.0) { throw 'Le tag v1.2.0 existe deja. Ne pas le remplacer.' }
Git-Checked add -- Cargo.toml Cargo.lock README.md assets/icon.ico assets/icon.png docs/capture.png src/app.rs src/backdrop.rs src/icon.rs src/main.rs src/theme.rs src/widgets.rs src/rotor.rs packaging/arch/PKGBUILD .github/workflows/release.yml scripts/build-installer.ps1 scripts/publish-release.ps1
Git-Checked diff --cached --check
Git-Checked diff --cached --stat
Git-Checked commit -m 'Release FanCtl 1.2.0: dashboard, rotors et fonds GIF'
Git-Checked push origin main
Git-Checked tag -a v1.2.0 -m 'FanCtl 1.2.0'
Git-Checked push origin v1.2.0
Write-Host 'Publication lancee : https://github.com/nationalstaat/FanCtl/actions'
