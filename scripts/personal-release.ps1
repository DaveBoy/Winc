<#
.SYNOPSIS
同步主仓库、合并个人分支，并构建/发布 Windows x64 setup.exe。

.DESCRIPTION
1. 将 upstream/dev 快进合并到本地 dev 并推送。
2. 将 dev 合并到个人分支并推送；冲突时停下，保留冲突现场供手动处理。
3. 运行搜索相关测试。
4. 创建一个 personal-v<版本>.<序号> 标签并推送。
5. 由 GitHub Actions 构建 setup.exe，生成包含上一个个人标签以来提交记录的草稿 Release。
6. 默认发布附带更新记录的 Release；使用 -Draft 保留草稿。

构建在 GitHub Actions 的 Windows 运行器上完成，不在本机生成便携 zip。
#>
param(
    [string]$PersonalBranch = 'personal/search-empty-and-options',
    [string]$UpstreamBranch = 'dev',
    [string]$Tag,
    [switch]$Draft,
    [switch]$SkipTests,
    [switch]$NoWait
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Invoke-Git {
    param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Arguments)
    & git @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "git $($Arguments -join ' ') failed with exit code $LASTEXITCODE"
    }
}

function Require-CleanWorktree {
    $dirty = @(git status --porcelain)
    if ($dirty.Count -gt 0) {
        throw "工作区有未提交的修改，请先处理：`n$($dirty -join "`n")"
    }
}

function Initialize-BuildTools {
    if (-not $env:CARGO_HOME) {
        $env:CARGO_HOME = 'D:\Tools\Rust\cargo'
    }
    if (-not $env:RUSTUP_HOME) {
        $env:RUSTUP_HOME = 'D:\Tools\Rust\rustup'
    }
    $env:Path = "$env:CARGO_HOME\bin;$env:Path"
    $cargo = Join-Path $env:CARGO_HOME 'bin\cargo.exe'
    if (-not (Test-Path $cargo)) {
        $cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
    }
    if (-not $cargo) {
        throw '找不到 cargo。请先完成 Rust 构建环境配置。'
    }
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($vs) {
            $vcvars = Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat'
            if (Test-Path $vcvars) {
                $lines = & cmd.exe /d /c "`"$vcvars`" >nul 2>&1 && set"
                foreach ($line in $lines) {
                    if ($line -match '^([^=]+)=(.*)$') {
                        Set-Item -Path ("Env:" + $matches[1]) -Value $matches[2]
                    }
                }
            }
        }
    }
    return $cargo
}

function Get-NextTag {
    param([string]$Version, [string]$ExplicitTag)
    if ($ExplicitTag) {
        if ($ExplicitTag -notmatch '^personal-v(.+)\.(\d+)$') {
            throw "标签必须形如 personal-v<版本>.<序号>：$ExplicitTag"
        }
        if ($Matches[1] -ne $Version) {
            throw "标签 $ExplicitTag 与 VERSION $Version 不匹配"
        }
        return $ExplicitTag
    }
    $escaped = [regex]::Escape($Version)
    $max = 0
    foreach ($candidate in @(git tag --list "personal-v$Version.*")) {
        if ($candidate -match "^personal-v$escaped\.(\d+)$") {
            $max = [Math]::Max($max, [int]$Matches[1])
        }
    }
    return "personal-v$Version.$($max + 1)"
}

function Wait-ForWorkflow {
    param([string]$Repo, [string]$Commit)
    Write-Host "等待 GitHub Actions 中的 Personal Windows Setup 工作流..." -ForegroundColor Cyan
    $deadline = (Get-Date).AddMinutes(5)
    $run = $null
    while ((Get-Date) -lt $deadline) {
        $runs = gh run list --repo $Repo --workflow 'Personal Windows Setup' --limit 30 --json databaseId,headSha,status,conclusion,url | ConvertFrom-Json
        $run = @($runs) | Where-Object { $_.headSha -eq $Commit } | Select-Object -First 1
        if ($run) { break }
        Start-Sleep -Seconds 5
    }
    if (-not $run) {
        throw '没有找到工作流运行。请到 GitHub 的 Actions 页面检查 Personal Windows Setup。'
    }
    Write-Host "工作流：$($run.url)" -ForegroundColor Cyan
    gh run watch $run.databaseId --repo $Repo --exit-status
    if ($LASTEXITCODE -ne 0) {
        throw "工作流失败：$($run.url)"
    }
    return $run
}

function Get-ReleaseNotes {
    param([string]$Repo, [string]$PreviousTag, [string]$NextTag, [string]$Version, [int]$Build)
    $range = if ($PreviousTag) { "$PreviousTag..$NextTag" } else { $NextTag }
    $commits = @(git log --no-merges --format='%H%x09%s' $range)
    if ($LASTEXITCODE -ne 0) {
        throw "无法读取 $range 的提交记录，停止创建 Release。"
    }
    $lines = @(
        "Winc $Version · Personal Build $Build"
        ''
        '本次更新：'
    )
    if ($commits.Count -eq 0) {
        $lines += '- 同步上游更新。'
    } else {
        foreach ($entry in $commits) {
            $parts = $entry -split "`t", 2
            $sha = $parts[0]
            $subject = if ($parts.Count -gt 1) { $parts[1] } else { '更新' }
            $short = $sha.Substring(0, [Math]::Min(7, $sha.Length))
            $lines += "- $subject ([$short](https://github.com/$Repo/commit/$sha))"
        }
    }
    $lines += @(
        ''
        "版本：$Version"
        "个人构建：$Build"
        "提交：$(git rev-parse HEAD)"
        ''
        '个人 Windows x64 安装包；未签名，未启用应用内更新。'
    )
    return ($lines -join "`n")
}

Require-CleanWorktree
Invoke-Git remote get-url origin | Out-Null
Invoke-Git remote get-url upstream | Out-Null
Invoke-Git rev-parse --verify "refs/heads/$PersonalBranch" | Out-Null

$original = git branch --show-current
Write-Host "当前分支：$original" -ForegroundColor Cyan

Write-Host "`n[1/5] 同步主仓库 dev" -ForegroundColor Cyan
Invoke-Git switch $UpstreamBranch
Invoke-Git fetch upstream --prune
try {
    Invoke-Git merge --ff-only "upstream/$UpstreamBranch"
} catch {
    throw "dev 无法快进到 upstream/$UpstreamBranch。请手动处理 dev 上的本地提交后重试。"
}
Invoke-Git push origin $UpstreamBranch

Write-Host "`n[2/5] 合并到个人分支" -ForegroundColor Cyan
Invoke-Git switch $PersonalBranch
& git merge $UpstreamBranch
if ($LASTEXITCODE -ne 0) {
    $conflicts = @(git diff --name-only --diff-filter=U)
    Write-Host "`n合并冲突，已停止。" -ForegroundColor Yellow
    Write-Host "冲突文件：" -ForegroundColor Yellow
    $conflicts | ForEach-Object { Write-Host "  $_" }
    Write-Host @"

请手动处理：
  git status
  修改冲突文件
  git add <冲突文件>
  git commit
  git push origin $PersonalBranch

处理完后再运行本脚本。
"@ -ForegroundColor Yellow
    exit 2
}
Invoke-Git push origin $PersonalBranch

if (-not $SkipTests) {
    Write-Host "`n[3/5] 运行测试" -ForegroundColor Cyan
    $cargo = Initialize-BuildTools
    & $cargo test -p winc-app -p winc-config --locked
    if ($LASTEXITCODE -ne 0) {
        throw '测试失败，已停止，不创建 Release。'
    }
} else {
    Write-Host "`n[3/5] 已跳过测试" -ForegroundColor Yellow
}

$version = (Get-Content VERSION -Raw).Trim()
Invoke-Git fetch origin --tags --prune
$previousTag = @(git tag --list 'personal-v*' --sort=-version:refname | Select-Object -First 1)
$Tag = Get-NextTag -Version $version -ExplicitTag $Tag
if (git rev-parse -q --verify "refs/tags/$Tag") {
    throw "标签已存在：$Tag"
}
$build = [int]($Tag -replace '^.*\.(\d+)$', '$1')
$repo = (gh repo view --json nameWithOwner --jq .nameWithOwner).Trim()
$commit = (git rev-parse HEAD).Trim()
$previousTagValue = if ($previousTag.Count -gt 0) { $previousTag[0] } else { '' }
$notes = Get-ReleaseNotes -Repo $repo -PreviousTag $previousTagValue -NextTag HEAD -Version $version -Build $build
$notesPath = Join-Path $env:TEMP "winc-personal-release-notes-$Tag.md"
Set-Content -LiteralPath $notesPath -Value $notes -Encoding utf8

Write-Host "`n[4/5] 创建并推送标签 $Tag" -ForegroundColor Cyan
Write-Host "版本：$version，个人构建序号：$build"
& git tag -a $Tag -m "Personal build $version build $build"
if ($LASTEXITCODE -ne 0) {
    throw "创建标签 $Tag 失败"
}
Invoke-Git push origin "refs/tags/$Tag"

if ($NoWait) {
    Write-Host "`n标签已推送，未等待工作流。用以下命令查看：" -ForegroundColor Yellow
    Write-Host "  gh run list --repo $repo --limit 5"
    exit 0
}

Write-Host "`n[5/5] 构建并上传 Release" -ForegroundColor Cyan
$run = Wait-ForWorkflow -Repo $repo -Commit $commit

if ($Draft) {
    gh release edit $Tag --repo $repo --notes-file $notesPath
} else {
    gh release edit $Tag --repo $repo --draft=false --notes-file $notesPath
}
if ($LASTEXITCODE -ne 0) {
    throw "Release 已创建，但更新说明或发布失败：$Tag"
}

$url = (gh release view $Tag --repo $repo --json url --jq .url).Trim()
Remove-Item -LiteralPath $notesPath -ErrorAction SilentlyContinue
Write-Host "`n完成：$url" -ForegroundColor Green
if ($Draft) {
    Write-Host "当前是草稿 Release；检查后可在 GitHub 页面发布。" -ForegroundColor Yellow
}
