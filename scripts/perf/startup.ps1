#requires -Version 7.0
# 已构建两版 winc.exe 后，用项目现有的静默 startup 测量钩子记录首帧。
param(
    [Parameter(Mandatory)][string]$File,
    [string]$Baseline='D:\Git\Winc-baseline',
    [string]$Development='D:\Git\Winc',
    [string]$Output='D:\WincPerfReport'
)
$ErrorActionPreference='Stop'
$File=(Resolve-Path -LiteralPath $File).Path
$config=New-Item -ItemType Directory -Force (Join-Path $Output 'empty-home')
$roots=@{baseline=$Baseline; development=$Development}
$rows=foreach ($round in 1..5) {
    $order=@('baseline','development')
    if ($round%2 -eq 0) { [array]::Reverse($order) }
    foreach ($variant in $order) {
        $exe=Join-Path $roots[$variant] 'target\release\winc.exe'
        $psi=[Diagnostics.ProcessStartInfo]::new($exe)
        $psi.UseShellExecute=$false
        $psi.RedirectStandardOutput=$true
        $psi.ArgumentList.Add($File)
        $psi.Environment['WINC_BENCH']='startup'
        foreach ($key in 'HOME','APPDATA','LOCALAPPDATA','XDG_CONFIG_HOME','XDG_CACHE_HOME') {
            $psi.Environment[$key]=$config.FullName
        }
        $begin=([DateTime]::UtcNow.Ticks-[DateTime]::UnixEpoch.Ticks)/1e4
        $p=[Diagnostics.Process]::Start($psi)
        try {
            if (!$p.WaitForExit(60000)) { $p.Kill(); throw '启动计时超时' }
            $text=$p.StandardOutput.ReadToEnd()
            if ($p.ExitCode -ne 0 -or $text -notmatch 'first_present_epoch_ms=([\d.]+)') { throw "缺少首帧时间：$text" }
            [pscustomobject]@{variant=$variant; round=$round; first_frame_ms=[math]::Round(([double]$Matches[1]-$begin),3)}
        } finally { $p.Dispose() }
    }
}
$rows | Export-Csv -NoTypeInformation (Join-Path $Output 'startup.csv')
$rows | Group-Object variant | ForEach-Object { [pscustomobject]@{variant=$_.Name;median_ms=($_.Group.first_frame_ms|Sort-Object)[2]} }
