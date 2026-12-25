#requires -Version 7.0
[CmdletBinding()]
param(
  [string]$Baseline = 'D:\Git\Winc-baseline',
  [string]$Development = 'D:\Git\Winc',
  [string]$SampleRoot = 'D:\WincPerfSamples',
  [string]$Output = 'D:\WincPerfReport',
  [ValidateRange(256,16384)][int]$LargeMiB = 256,
  [int]$Rounds = 5,
  [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
if ($Rounds -lt 5) { throw '至少需要五轮' }
foreach ($tree in @($Baseline,$Development)) {
  if (!(Test-Path (Join-Path $tree 'Cargo.toml'))) { throw "找不到工作树：$tree" }
}
New-Item -ItemType Directory -Force -Path $SampleRoot,$Output | Out-Null
$SampleRoot=Join-Path (Resolve-Path $SampleRoot).Path ([guid]::NewGuid().ToString('N'))
$source = Join-Path $PSScriptRoot 'log_perf.rs'
$tools = @()
  foreach ($tree in @($Baseline,$Development)) {
    Push-Location $tree
    try {
      $tools += "$tree Rust=$(rustc -Vv)"
      if ($SkipBuild) { continue }
      Write-Host "构建 Release 示例：$tree"
      $example = New-Item -ItemType Directory -Force -Path 'crates\winc-editor\examples'
      $dest = Join-Path $example.FullName 'log_perf.rs'
      [IO.File]::Copy($source,$dest,$false)
      try {
        & cargo build --release --locked -p winc-editor --example log_perf --target-dir target
        if ($LASTEXITCODE -ne 0) { throw "构建失败：$tree" }
      } finally {
        if ((Resolve-Path -LiteralPath $dest).Path -eq $dest -and (Get-FileHash $dest).Hash -eq (Get-FileHash $source).Hash) {
          Remove-Item -LiteralPath $dest
        }
      }
    } finally { Pop-Location }
  }
  $baseExe=Join-Path $Baseline 'target\release\examples\log_perf.exe'
  $devExe=Join-Path $Development 'target\release\examples\log_perf.exe'
  & $devExe $SampleRoot generate $LargeMiB | Out-Null
  if ($LASTEXITCODE -ne 0) { throw '样本生成失败' }
  $meta=Get-ComputerInfo
  $envFile=Join-Path $Output 'environment.txt'
  @(
    "CapturedUtc=$([DateTime]::UtcNow.ToString('o'))", "Computer=$env:COMPUTERNAME",
    "OS=$($meta.WindowsProductName) $($meta.WindowsVersion) build=$($meta.OsBuildNumber)",
    "CPU=$($meta.CsProcessors.Name -join '; ')", "LogicalProcessors=$($meta.CsNumberOfLogicalProcessors)",
    "RAM_GiB=$([math]::Round($meta.CsTotalPhysicalMemory/1GB,2))", "SampleRoot=$SampleRoot",
    "LargeMiB=$LargeMiB", "Rounds=$Rounds", "CargoBuild=--release --locked -p winc-editor --example log_perf",
    "Filesystem=$((Get-Volume -DriveLetter ((Split-Path -Qualifier $SampleRoot).TrimEnd(':'))).FileSystem)",
    "Disk=$((Get-CimInstance Win32_DiskDrive).Model -join '; ')", $tools,
    "Baseline=$Baseline $(git -C $Baseline rev-parse HEAD)", "Development=$Development $(git -C $Development rev-parse HEAD)",
    "BaseExe=$((Get-FileHash $baseExe).Hash)", "DevExe=$((Get-FileHash $devExe).Hash)",
    'CachePolicy=同一磁盘缓存；每轮交错基线/开发版，未清理系统页缓存'
  ) | Set-Content -Encoding utf8 $envFile
  $scenarios=@('large','small','long','dense','encoding','zero','stop','regex')
  $rows=[System.Collections.Generic.List[object]]::new()
  for ($round=1; $round -le $Rounds; $round++) {
    foreach ($scenario in $scenarios) {
      $order = @('baseline','development')
      if ($round % 2 -eq 0) { [array]::Reverse($order) }
      foreach ($variant in $order) {
        $exe=if($variant -eq 'baseline'){$baseExe}else{$devExe}
        $psi=[Diagnostics.ProcessStartInfo]::new($exe)
        $psi.ArgumentList.Add($SampleRoot); $psi.ArgumentList.Add($scenario); $psi.ArgumentList.Add([string]$LargeMiB)
        $psi.RedirectStandardOutput=$true; $psi.RedirectStandardInput=$true; $psi.UseShellExecute=$false
        $p=[Diagnostics.Process]::Start($psi)
        $line=$p.StandardOutput.ReadLine()
        if (!$line) { throw "没有测量结果：$variant/$scenario/$round" }
        $parts=$line.Split(',')
        $p.Refresh(); $peak=[double]$p.PeakWorkingSet64/1MB
        $null=$p.StandardInput.WriteLine(); $p.WaitForExit()
        if ($p.ExitCode -ne 0) { throw "场景失败：$variant/$scenario/$round exit=$($p.ExitCode)" }
        $rows.Add([pscustomobject]@{variant=$variant;round=$round;scenario=$scenario;scanned=[int]$parts[1];hits=[int]$parts[2];truncated=$parts[3];first_ms=$parts[4];complete_ms=$parts[5];stop_ms=$parts[6];open_load_ms=$parts[7];locate_ms=$parts[8];peak_mib=[math]::Round($peak,3)})
      }
    }
  }
  $raw=Join-Path $Output 'raw.csv'; $rows | Export-Csv -NoTypeInformation -Encoding utf8 $raw
  $summary=[System.Collections.Generic.List[object]]::new()
  foreach ($g in ($rows | Group-Object variant,scenario)) {
    $items=$g.Group
    $median={param($name)
      $v=@($items | Where-Object { $_.$name -ne '' -or $_.$name -isnot [string] } | ForEach-Object { [double]$_.$name } | Sort-Object)
      if ($v.Count) { ($v[($v.Count-1) -shr 1]+$v[$v.Count -shr 1])/2 }
    }
    $summary.Add([pscustomobject]@{variant=$items[0].variant;scenario=$items[0].scenario;scanned=(& $median 'scanned');hits=(& $median 'hits');first_ms=(& $median 'first_ms');complete_ms=(& $median 'complete_ms');stop_ms=(& $median 'stop_ms');open_load_ms=(& $median 'open_load_ms');locate_ms=(& $median 'locate_ms');peak_mib=(& $median 'peak_mib')})
  }
  $summary | Export-Csv -NoTypeInformation -Encoding utf8 (Join-Path $Output 'median.csv')
  $summary | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 (Join-Path $Output 'summary.json')
  Write-Host "原始数据：$raw`n中位数：$(Join-Path $Output 'median.csv')`n环境：$envFile"
